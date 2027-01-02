use super::*;
use crate::{session::save_tests::fresh, snapshot};
use yr_sim::{terrain::Loco, Command, ShotOrigin, Sim, TerrainGrid, OWNER_PLAYER};

mod blast;

fn sources() -> Sources {
    Sources {
        trails: [(
            99,
            LineTrail {
                color: [80, 20, 5],
                decrement: 20,
            },
        )]
        .into(),
        ..Default::default()
    }
}

fn flight(to: Point) -> Event {
    Event::ProjectileMoved {
        from: (Fix::ONE, Fix::ONE),
        to,
        origin: Some(ShotOrigin {
            shooter: 1,
            weapon: Some(99),
            damage: 15,
        }),
    }
}

#[test]
fn a_fading_line_only_passes_the_launch_to_one_visible_continuation() {
    let mut rules = sources();
    rules.trails.get_mut(&99).unwrap().decrement = 255;
    let a = (Fix::ONE, Fix::ONE);
    let b = (Fix::from_int(4), Fix::from_int(5));
    let c = (Fix::from_int(5), Fix::from_int(5));
    let mut first = rules.trail(99, Some(1), a, b, 1).unwrap();
    let launch = TrailLaunch {
        kind: 0,
        facing: 32,
        mode: Some(16),
        secondary: false,
        follow_up: true,
        elite: false,
        travelled: 100.,
        height: 768,
        tilt: [12, -8],
    };
    first.launch = Some(launch);
    let next = rules.trail(99, Some(1), b, c, 2).unwrap();
    let mut sim = Sim::new(0);
    sim.step(&[]);
    sim.step(&[]);
    let mut particles = Particles {
        trails: vec![first],
        ..Default::default()
    };
    let movement = Event::ProjectileMoved {
        from: b,
        to: c,
        origin: Some(ShotOrigin {
            shooter: 1,
            weapon: Some(99),
            damage: 5,
        }),
    };
    particles.update(&rules, Sight::new(&sim, false), &[movement]);
    assert_eq!(particles.trails.len(), 1);
    assert_eq!(
        particles.trails[0].launch,
        Some(TrailLaunch {
            travelled: 1380.,
            ..launch
        })
    );
    for (incoming, outgoing) in [(1, 2), (2, 1)] {
        let mut faded = Faded::default();
        for _ in 0..incoming {
            faded.advance(&first);
        }
        let mut lines = vec![next; outgoing];
        faded.attach(&mut lines);
        assert!(lines.iter().all(|t| t.launch.is_none()));
    }
    let mut faded = Faded::default();
    faded.advance(&first);
    let mut lines = [
        Trail { born: 3, ..next },
        Trail {
            source: 100,
            ..next
        },
        Trail { from: a, ..next },
        Trail {
            shooter: Some(2),
            ..next
        },
    ];
    faded.attach(&mut lines);
    assert!(lines.iter().all(|t| t.launch.is_none()));
    let mut faded = Faded::default();
    faded.advance(&Trail {
        shooter: None,
        ..first
    });
    let mut newer = [next];
    faded.attach(&mut newer);
    assert!(newer[0].launch.is_some());
}

#[test]
fn particles_require_sight_at_both_ends_and_do_not_return_from_fog() {
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 15, 15));
    sim.enable_exploration(vec![3]);
    sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::ONE,
            y: Fix::ONE,
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
    ]);
    let mut particles = Particles::default();
    let rules = sources();
    let far = Fix::from_int(10);
    let sight = Sight::new(&sim, true);
    let events = [flight((Fix::from_int(2), Fix::ONE)), flight((far, far))];
    particles.update(&rules, sight, &events);
    particles.update(&rules, sight, &events);
    assert_eq!(particles.trails.len(), 1);
    let bytes = particles.encode(sight).unwrap();
    assert!(!bytes.is_empty());
    sim.step(&[Command::Remove { id: 1 }]);
    let fog = Sight::new(&sim, true);
    particles.update(&rules, fog, &[]);
    assert!(particles.trails.is_empty());
    assert!(Particles::decode(&bytes, &rules, fog, 1)
        .unwrap()
        .trails
        .is_empty());
    let explored = Sight::new(&sim, false);
    let mut loaded = Particles::decode(&bytes, &rules, explored, 1).unwrap();
    assert_eq!(loaded.trails[0].color(sim.tick()), Some([60, 0, 0]));
    for _ in 0..3 {
        sim.step(&[]);
    }
    loaded.update(&rules, Sight::new(&sim, false), &[]);
    assert!(loaded.trails.is_empty());
}

#[test]
fn saved_trail_times_include_skipped_and_legacy_movements() {
    let mut sim = Sim::new(5);
    sim.step(&[Command::Spawn {
        kind: 0,
        x: Fix::ONE,
        y: Fix::ONE,
        loco: Loco::Foot,
        speed: Fix::ZERO,
        hp: 100,
        armor: 0,
        weapon: None,
    }]);
    for _ in 0..5 {
        sim.step(&[]);
    }
    let rules = sources();
    let sight = Sight::new(&sim, false);
    // The first visible line is from an older save. The following unknown
    // weapon must still advance the emission clock.
    let bytes = br#"[[],[
        [3,99,[0,0],[1,0]],
        [[1,1],88,[1,0],[2,0]],
        [[1,1],99,[2,0],[3,0]],
        [[0,1],99,[2,0],[2,1]]
    ]]"#;
    let loaded = Particles::decode(bytes, &rules, sight, 1).unwrap();
    let times = |p: &Particles| {
        p.trails
            .iter()
            .map(|t| (t.born, t.shooter))
            .collect::<Vec<_>>()
    };
    assert_eq!(times(&loaded), [(3, None), (5, Some(1)), (5, Some(1))]);
    let saved = loaded.encode(sight).unwrap();
    let copy = Particles::decode(&saved, &rules, sight, 1).unwrap();
    assert_eq!(times(&copy), times(&loaded));
    assert_eq!(copy.encode(sight).unwrap(), saved);
}

#[test]
fn particles_reject_bad_blocks_before_replacing_the_live_session() {
    let mut s = fresh("Scout", 100, None);
    s.step(&[Command::Spawn {
        kind: 0,
        x: Fix::ONE,
        y: Fix::ONE,
        loco: Loco::Foot,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    }]);
    let old = snapshot::encode(&s).unwrap();
    s.particle_sources = sources();
    s.particles = Particles::default();
    s.particles.update(
        &s.particle_sources,
        Sight::new(&s.sim, false),
        &[flight((Fix::ONE, Fix::from_int(2)))],
    );
    let good = snapshot::encode(&s).unwrap();
    assert_eq!(&good[8..12], &13u32.to_le_bytes());
    let block = s.particles.encode(s.sight()).unwrap();
    let start = good
        .windows(block.len())
        .position(|slice| slice == block)
        .unwrap();
    let replace = |body: &[u8]| {
        let mut bytes = good[..start - 2].to_vec();
        bytes.extend(u16::try_from(body.len()).unwrap().to_le_bytes());
        bytes.extend(body);
        bytes.extend(&good[start + block.len()..]);
        bytes
    };
    let mut truncated = good.clone();
    truncated[start - 2..start].copy_from_slice(&u16::MAX.to_le_bytes());
    for bad in [
        truncated,
        good[..start - 1].to_vec(),
        replace(&[]),
        replace(b"[[],[]]"),
        replace(b"[[[1,0,0,[0,0]]],[]]"),
        replace(b"[[],[[2,99,[0,0],[256,0]]]]"),
        replace(b"[[],[[[1,0],99,[0,0],[256,0]]]]"),
        replace(b"[[],[[[1,4294967295],99,[0,0],[256,0]]]]"),
        replace(b"[[],[[[0,1],99,[0,0],[256,0]]]]"),
        replace(b"[[],[[1,99,[0,0],[1,0]],[[18446744073709551615,1],99,[1,0],[2,0]]]]"),
        replace(b"[[],[[[2,1],99,[0,0],[256,0]]]]"),
        replace(b"[[],[[[1,1,[[2049,0],[0,0]]],99,[0,0],[1,0]]]]"),
        replace(b"[[],[[[1,1,[[0,-6145],[0,0]]],99,[0,0],[1,0]]]]"),
        replace(b"[[],[[[1,1,[[0,5],[0,0]]],99,[0,0],[1,0],[0,0,null,false,false,0]]]]"),
        replace(
            &serde_json::to_vec(&serde_json::json!([
                [],
                (0..=MAX_TRAILS / 2)
                    .map(|i| (
                        (usize::from(i == 0), 1, [[0, -50], [0, -40]]),
                        99,
                        [0, 0],
                        [1, 0]
                    ))
                    .collect::<Vec<_>>()
            ]))
            .unwrap(),
        ),
        replace(b"[[],[[1,99,[0,0],[0,0]]]]"),
        replace(b"[[],[[1,99,[-1,0],[0,1]]]]"),
        replace(b"[[],[[1,99,[0,0],[0,1],[65535,0,null,false,false,0]]]]"),
        replace(b"[[],[[1,99,[0,0],[0,1],[0,0,1,true,false,0]]]]"),
        replace(b"[[],[[1,99,[0,0],[0,1],[0,0,null,false,false,0,65537]]]]"),
        replace(b"[[],[[1,99,[0,0],[0,1],[0,0,null,false,false,-1]]]]"),
        replace(b"[[],[[1,99,[0,0],[0,1],[0,0,null,false,false,1]]]]"),
        replace(
            &serde_json::to_vec(&serde_json::json!([
                [],
                vec![
                    (1, 99, [0, 0], [0, 1], (0, 0, None::<u8>, false, false, 0));
                    MAX_LAUNCHES + 1
                ]
            ]))
            .unwrap(),
        ),
        replace(
            &serde_json::to_vec(&serde_json::json!([
                [],
                vec![(1, 99, [0, 0], [0, 1]); MAX_TRAILS + 1]
            ]))
            .unwrap(),
        ),
        replace(
            &serde_json::to_vec(&serde_json::json!([
                vec![(1, 1, 0, [0, 0]); MAX_SMOKE + 1],
                []
            ]))
            .unwrap(),
        ),
    ] {
        assert!(snapshot::restore(&mut s, &bad).is_err());
        assert_eq!(snapshot::encode(&s).unwrap(), good);
    }
    let legacy = replace(b"[[],[[1,99,[0,0],[256,0]]]]");
    snapshot::restore(&mut s, &legacy).unwrap();
    assert_eq!(s.particles.trails[0].shooter, None);
    assert_eq!(snapshot::encode(&s).unwrap(), legacy);
    snapshot::restore(&mut s, &old).unwrap();
    assert!(s.particles.trails.is_empty());
    assert_eq!(snapshot::encode(&s).unwrap(), old);
    snapshot::restore(&mut s, &good).unwrap();
    assert_eq!(snapshot::encode(&s).unwrap(), good);
}

#[test]
fn particles_at_all_caps_fit_in_the_history_length() {
    let end = (Fix::from_raw(0xffffff), Fix::from_raw(0xffffff));
    let smoke = (0..MAX_SMOKE)
        .map(|_| Puff(u64::MAX, u32::MAX, u16::MAX, end))
        .collect();
    let trails = (0..MAX_TRAILS)
        .map(|i| {
            Segment(
                if i == 0 {
                    Emission::Shot(u64::MAX, u32::MAX)
                } else {
                    Emission::Legacy(u64::MAX)
                },
                u64::MAX,
                end,
                end,
                (i < MAX_LAUNCHES).then_some(TrailLaunch {
                    kind: u16::MAX,
                    facing: u8::MAX,
                    mode: None,
                    secondary: false,
                    follow_up: false,
                    elite: false,
                    travelled: 12345678.,
                    height: 65536,
                    tilt: [-45; 2],
                }),
            )
        })
        .collect();
    let rocks = vec![
        Rock {
            born: u64::MAX,
            id: u32::MAX,
            weapon: u64::MAX,
            lean: [-64; 2],
            tilt: [-64; 2]
        };
        MAX_ROCKS
    ];
    let mut history = Saved(smoke, trails, rocks);
    let bytes = serde_json::to_vec(&history).unwrap();
    assert!(u16::try_from(bytes.len()).is_ok());

    // Fill the remaining slots with long decimal offsets. The first record
    // also has to fit an absolute tick rather than a single-byte delta.
    history.1.truncate(MAX_LAUNCHES);
    for i in 0..(MAX_TRAILS - MAX_LAUNCHES) / 2 {
        let tick = if i == 0 { u64::MAX } else { 254 };
        history.1.push(Segment(
            Emission::Raised(tick, u32::MAX, [(-1.1754944e-38, -1.1754944e-38); 2]),
            u64::MAX,
            end,
            end,
            None,
        ));
    }
    let bytes = serde_json::to_vec(&history).unwrap();
    assert!(u16::try_from(bytes.len()).is_ok());
}

#[test]
fn a_blast_pushes_nearby_bodies_outwards_and_releases_them_on_loss_of_sight() {
    let mut sim = Sim::new(3);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.enable_exploration(vec![7; 4]);
    let spawn = |x, kind, loco| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(10),
        loco,
        speed: Fix::ZERO,
        hp: 300,
        armor: 3,
        weapon: None,
    };
    sim.step(&[
        spawn(10, 0, Loco::Track),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn(9, 0, Loco::Track),
        spawn(11, 1, Loco::Track),
        spawn(13, 0, Loco::Track),
        spawn(11, 2, Loco::Track),
        spawn(9, 0, Loco::Foot),
    ]);
    let ini = IniFile::parse("[VehicleTypes]\n0=LIGHT\n1=HEAVY\n2=FIXED\n[LIGHT]\nPrimary=Pop\nWeight=1\n[HEAVY]\nWeight=4\nIsTilter=no\n[FIXED]\nWeight=-1\n[Pop]\nWarhead=Blast\n[Blast]\nRocker=yes\nCellSpread=3\n");
    let art = IniFile::parse("[LIGHT]\nVoxel=yes\n[HEAVY]\nVoxel=yes\n[FIXED]\nVoxel=yes\n");
    let rules = Rules::load(&ini, &art);
    let weapon = rules.weapons.get("Pop").unwrap().source_id();
    let sources = Sources::load(
        &AssetFs::from_files(vec![]),
        &rules,
        &ini,
        &art,
        &["LIGHT".into(), "HEAVY".into(), "FIXED".into()],
        &|| false,
    )
    .unwrap();
    let impact = Event::Impact {
        flight_from: None,
        target: 1,
        x: Fix::from_int(10),
        y: Fix::from_int(10),
        origin: Some(ShotOrigin {
            shooter: 2,
            weapon: Some(weapon),
            damage: 64,
        }),
    };
    let mut particles = Particles::default();
    let sight = Sight::new(&sim, true);
    particles.update(&sources, sight, &[impact]);
    // A visible launcher must not substitute for a hidden approach.
    let mut hidden = impact;
    let far = (Fix::from_int(22), Fix::from_int(10));
    assert!(!sight.point(far.0, far.1));
    if let Event::Impact {
        ref mut flight_from,
        ..
    } = hidden
    {
        *flight_from = Some(far);
    }
    let mut masked = Particles::default();
    masked.update(&sources, sight, &[hidden]);
    assert!(!masked.rocks.contains_key(&1));
    assert!(masked.rocks.contains_key(&2));
    let peak = sim.tick() + 3;
    let [left, y] = particles.vehicle_tilt(2, peak, 0.);
    let [right, _] = particles.vehicle_tilt(3, peak, 0.);
    assert!(left < 0 && right > 0 && -left > right);
    assert_eq!(y, 0);
    assert!(particles.vehicle_tilt(1, peak, 0.)[0] > 0);
    for id in [4, 5, 6] {
        assert_eq!(particles.vehicle_tilt(id, peak, 0.), [0; 2]);
    }
    let saved = particles.encode(sight).unwrap();
    assert_eq!(
        Particles::decode(&saved, &sources, sight, 4)
            .unwrap()
            .rocks
            .len(),
        3
    );
    // A second hit reverses the swing without erasing the current lean.
    let before = particles.vehicle_tilt(1, sim.tick() + 1, 0.);
    let nearby = particles.vehicle_tilt(2, sim.tick() + 1, 0.);
    sim.step(&[]);
    let mut reverse = impact;
    if let Event::Impact {
        origin: Some(ref mut origin),
        ..
    } = reverse
    {
        origin.shooter = 3;
    }
    particles.update(&sources, Sight::new(&sim, true), &[reverse]);
    assert_eq!(particles.rocks.len(), 3);
    assert_ne!(before, [0; 2]);
    assert_eq!(particles.vehicle_tilt(1, sim.tick(), 0.), before);
    assert_eq!(particles.vehicle_tilt(2, sim.tick(), 0.), nearby);
    assert!(particles.vehicle_tilt(1, sim.tick() + 3, 0.)[0] < 0);
    sim.step(&[Command::Remove { id: 1 }]);
    let fog = Sight::new(&sim, true);
    particles.update(&sources, fog, &[impact]);
    assert!(particles.rocks.is_empty());
    assert!(Particles::decode(&saved, &sources, fog, 4)
        .unwrap()
        .rocks
        .is_empty());
}

#[test]
fn saved_rocking_rejects_invalid_directions_ticks_and_duplicate_targets() {
    let mut sim = Sim::new(3);
    sim.step(&[Command::Spawn {
        kind: 0,
        x: Fix::ONE,
        y: Fix::ONE,
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 200,
        armor: 0,
        weapon: None,
    }]);
    let sight = Sight::new(&sim, true);
    let rock = Rock {
        born: sim.tick(),
        id: 1,
        weapon: 5,
        tilt: [0, 42],
        lean: [0; 2],
    };
    for invalid in [
        vec![rock, rock],
        vec![Rock {
            born: sim.tick() + 1,
            ..rock
        }],
        vec![Rock {
            lean: [65, 0],
            ..rock
        }],
        vec![Rock {
            tilt: [i8::MIN, 1],
            ..rock
        }],
        vec![Rock {
            tilt: [0, 0],
            ..rock
        }],
        vec![rock; MAX_ROCKS + 1],
    ] {
        let bytes = serde_json::to_vec(&Saved(vec![], vec![], invalid)).unwrap();
        assert!(Particles::decode(&bytes, &sources(), sight, 1).is_err());
    }
}

fn impact_scene() -> (Sim, Sources) {
    let mut sim = Sim::new(3);
    let mut rules = sources();
    rules.rockers = [(4, Blast::default()), (5, Blast::default())].into();
    rules.weights.insert(0, 1.);
    rules.direct = 1.;
    for x in [10, 8, 12] {
        sim.step(&[Command::Spawn {
            kind: 0,
            x: Fix::from_int(x),
            y: Fix::ONE,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 3,
            weapon: None,
        }]);
    }
    (sim, rules)
}

fn hit(shooter: u32, weapon: u64, damage: i64) -> Event {
    Event::Impact {
        flight_from: None,
        target: 1,
        x: Fix::from_int(10),
        y: Fix::ONE,
        origin: Some(ShotOrigin {
            shooter,
            weapon: Some(weapon),
            damage,
        }),
    }
}

#[test]
fn simultaneous_blasts_combine_before_limiting_in_either_order() {
    let (sim, rules) = impact_scene();
    let sight = Sight::new(&sim, true);
    let apply = |events: &[Event]| {
        let mut p = Particles::default();
        p.update(&rules, sight, events);
        p
    };
    let east = hit(2, 4, 64);
    let west = hit(3, 5, 64);
    for pair in [[east, west], [west, east]] {
        let p = apply(&pair);
        assert!(!p.is_rocking());
        assert!(p.encode(sight).unwrap().is_empty());
    }
    let a = apply(&[east, east, west]);
    let b = apply(&[west, east, east]);
    assert_eq!(a.encode(sight).unwrap(), b.encode(sight).unwrap());
    assert_eq!(
        a.encode(sight).unwrap(),
        apply(&[east]).encode(sight).unwrap()
    );
    assert_eq!(apply(&[east; 64]).rocks[&1].tilt, [64, 0]);
    assert!(!apply(&[hit(2, 4, 0), hit(3, 9, 64)]).is_rocking());
}

#[test]
fn two_arrivals_from_one_launcher_can_add_cancel_or_turn() {
    let (sim, rules) = impact_scene();
    let arrival = |x, y| {
        let mut event = hit(2, 4, 16);
        if let Event::Impact {
            ref mut flight_from,
            ..
        } = event
        {
            *flight_from = Some((Fix::from_int(x), Fix::from_int(y)));
        }
        event
    };
    let east = arrival(9, 1);
    let west = arrival(11, 1);
    let south = arrival(10, 0);
    for (a, b, expected) in [
        (east, west, [0, 0]),
        (east, east, [48, 0]),
        (east, south, [24, 24]),
    ] {
        for events in [[a, b], [b, a]] {
            let mut particles = Particles::default();
            particles.update(&rules, Sight::new(&sim, true), &events);
            assert_eq!(particles.rocks.get(&1).map_or([0, 0], |r| r.tilt), expected);
        }
    }
}

#[test]
fn sustained_blasts_keep_fractional_poses_on_both_sides_of_contact_and_reload() {
    let (mut sim, rules) = impact_scene();
    let mut p = Particles::default();
    for n in 0..40 {
        let prior = p.vehicle_tilt(1, sim.tick(), 1.);
        sim.step(&[]);
        let tick = sim.tick();
        let sight = Sight::new(&sim, true);
        p.update(&rules, sight, &[hit(if n % 7 < 5 { 2 } else { 3 }, 4, 64)]);
        assert_eq!(p.vehicle_tilt(1, tick, 0.), prior, "tick {tick}");
        let bytes = p.encode(sight).unwrap();
        let resumed = Particles::decode(&bytes, &rules, sight, 1).unwrap();
        assert_eq!(resumed.encode(sight).unwrap(), bytes);
        for phase in [0., 0.25, 0.5, 0.75, 1.] {
            let tilt = p.vehicle_tilt(1, tick, phase);
            assert!(tilt[0].unsigned_abs() <= 64);
            assert_eq!(tilt[1], 0);
            assert_eq!(resumed.vehicle_tilt(1, tick, phase), tilt);
        }
        if n == 0 {
            assert!(!std::str::from_utf8(&bytes).unwrap().contains("lean"));
            for sub in 0..72 {
                let age = f64::from(sub) * 0.25;
                let decay = 1. - age / 18.;
                let wave = (age * std::f64::consts::FRAC_PI_6).sin() * decay * decay;
                assert_eq!(
                    p.vehicle_tilt(1, tick + sub as u64 / 4, (sub % 4) as f32 * 0.25),
                    [(48. * wave).round() as i8, 0]
                );
            }
        }
    }
    for _ in 0..18 {
        sim.step(&[]);
        p.update(&rules, Sight::new(&sim, true), &[]);
    }
    assert!(!p.is_rocking());
}

#[test]
fn moving_hit_matches_only_an_unambiguous_final_leg() {
    let src = sources();
    let start = (Fix::ONE, Fix::ONE);
    let to = (Fix::from_int(4), Fix::ONE);
    let leg = |who, from, tick| src.trail(99, Some(who), from, to, tick).unwrap();
    let other = (Fix::ONE, Fix::from_int(3));
    let mut p = Particles {
        trails: vec![
            leg(1, start, 9),
            leg(1, start, 10),
            leg(1, other, 10),
            leg(2, start, 10),
            leg(2, start, 10),
            leg(3, start, 10),
        ],
        ..Default::default()
    };
    let hit = |shooter, target, from| Event::Impact {
        target,
        x: to.0,
        y: to.1,
        origin: Some(ShotOrigin {
            shooter,
            weapon: Some(99),
            damage: 10,
        }),
        flight_from: from,
    };
    p.mark_arrivals(
        10,
        None,
        &[
            hit(1, 5, Some(start)),
            hit(1, 6, Some(other)),
            hit(2, 7, Some(start)),
            hit(3, 8, None),
        ],
    );
    assert_eq!(
        p.trails.iter().map(|t| t.impact_target).collect::<Vec<_>>(),
        [None, Some(5), Some(6), None, None, None]
    );
}

/// What one vehicle called `T` does on slopes and under blasts.
fn vehicle(section: &str, art: &str) -> Sources {
    let ini = IniFile::parse(&format!("[VehicleTypes]\n0=T\n[T]\n{section}\n"));
    let art = IniFile::parse(&format!("[T]\n{art}\n"));
    let rules = Rules::load(&ini, &art);
    let fs = yr_assets::AssetFs::from_files(Vec::new());
    Sources::load(&fs, &rules, &ini, &art, &["T".into()], &|| false).unwrap()
}

#[test]
fn each_locomotor_has_its_own_lean_and_rocking() {
    use When::{Always, Driving, Never};
    let grid = TerrainGrid::from_tiles(0, 0, 16, 16, [(8, 8, 2, 13, 1)].into_iter());
    let check = |name: &str, section: &str, expected: Option<(When, When)>| {
        let sprite = vehicle(section, "Voxel=no");
        assert!(sprite.handling.is_empty() && sprite.weights.is_empty());
        let sources = vehicle(section, "Voxel=yes");
        let rocks = expected.is_some_and(|e| e.1 != Never);
        assert_eq!(sources.weights.contains_key(&0), rocks, "{name}");
        for driving in [false, true] {
            let part = |when, tilt| match when {
                Always => tilt,
                Driving if driving => tilt,
                _ => [0; 2],
            };
            let seen = expected.map_or(([0; 2], [0; 2]), |(leans, rocks)| {
                let (lean, rock) = (part(leans, [-99, 0]), part(rocks, [0, 20]));
                ([lean[0] + rock[0], lean[1] + rock[1]], [-99, 0])
            });
            let at = (0, (8.5, 8.5), 0);
            let tilts = sources.unit_tilts(Some(&grid), at, driving, [0, 20]);
            assert_eq!(tilts, seen, "{name} driving {driving}");
        }
    };
    let (both, rock) = (Some((Always, Always)), Some((Never, Always)));
    let (moving, still) = (Some((Never, Driving)), Some((Never, Never)));
    // The ids are those of the installed rules.
    for (name, id, expected) in [
        ("Drive", "4A582741-9839-11d1-B709-00A024DDAFD1", both),
        ("Hover", "4A582742-9839-11d1-B709-00A024DDAFD1", rock),
        ("Tunnel", "4A582743-9839-11d1-B709-00A024DDAFD1", both),
        ("Walk", "4A582744-9839-11d1-B709-00A024DDAFD1", still),
        ("DropPod", "4A582745-9839-11d1-B709-00A024DDAFD1", None),
        ("Fly", "4A582746-9839-11d1-B709-00A024DDAFD1", None),
        ("Teleport", "4A582747-9839-11d1-B709-00A024DDAFD1", moving),
        ("Mech", "55D141B8-DB94-11d1-AC98-006008055BB5", still),
        ("Jumpjet", "92612C46-F71F-11d1-AC9F-006008055BB5", still),
        ("Ship", "2BEA74E1-7CCA-11d3-BE14-00104B62A16C", both),
        ("Rocket", "B7B49766-E576-11d3-9BD9-00104B972FE8", None),
        ("unknown", "00000000-0000-0000-0000-000000000000", moving),
    ] {
        check(name, &format!("Locomotor={{{id}}}"), expected);
    }
    check("no locomotor", "", moving);
    let mech = "Locomotor={55D141B8-DB94-11d1-AC98-006008055BB5}\nTeleporter=yes";
    check("Mech with Teleporter", mech, moving);
}

#[test]
fn a_chrono_miner_leans_and_rocks_only_while_it_drives() {
    let grid = TerrainGrid::from_tiles(0, 0, 16, 16, [(8, 8, 2, 13, 1)].into_iter());
    let miner = "Locomotor={4A582747-9839-11d1-B709-00A024DDAFD1}\nTeleporter=yes";
    let sources = vehicle(miner, "Voxel=yes");
    let tilts = |driving, altitude| {
        let at = (0, (8.5, 8.5), altitude);
        sources.unit_tilts(Some(&grid), at, driving, [-10, 5])
    };
    assert_eq!(tilts(false, 0), ([0, 0], [-99, 0]));
    assert_eq!(tilts(true, 0), ([-109, 5], [-99, 0]));
    // In the air only its shadow is on the slope.
    assert_eq!(tilts(true, 50), ([-10, 5], [-99, 0]));
}

#[test]
fn weight_decides_rocking_and_is_tilter_does_not() {
    let drive = "Locomotor={4A582741-9839-11d1-B709-00A024DDAFD1}";
    let weight = |line: &str| {
        let sources = vehicle(&format!("{drive}\n{line}"), "Voxel=yes");
        sources.weights.get(&0).copied()
    };
    assert_eq!(weight("Weight=3.5"), Some(3.5));
    assert_eq!(weight("Weight=3.5\nIsTilter=no"), Some(3.5));
    assert_eq!(weight("IsTilter=no"), Some(1.));
    assert_eq!(weight("Weight=-1"), None);
}
