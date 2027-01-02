use super::*;
use crate::{session::save_tests::fresh, snapshot};
use yr_sim::TerrainGrid;

fn unit(tick: u64) -> Cue {
    Cue {
        born: tick,
        x: Fix::ONE,
        y: Fix::ONE,
        source: Source::Unit {
            site: None,
            tilt: [0; 2],
            follow_up: false,
            elite: false,
            secondary: false,
            kind: 0,
            facing: 16,
            mode: None,
            altitude: 0,
        },
    }
}

#[test]
fn malformed_effect_history_does_not_replace_a_live_session() {
    let make = || fresh("Scout", 100, None);
    let mut s = make();
    s.step(&[]);
    s.step(&[]);
    let original = snapshot::encode(&s).unwrap();
    assert_ne!(&original[8..12], &9u32.to_le_bytes());
    s.effect_history.cues.push_back(unit(2));
    let save = snapshot::encode(&s).unwrap();
    assert_eq!(&save[8..12], &9u32.to_le_bytes());
    let mut loaded = make();
    snapshot::restore(&mut loaded, &save).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), save);
    let cues = s.effect_history.encode(&s.sim).unwrap();
    let start = save.windows(cues.len()).position(|b| b == cues).unwrap();
    let replacement = |data: &[u8]| {
        let mut bad = save[..start - 2].to_vec();
        bad.extend(u16::try_from(data.len()).unwrap().to_le_bytes());
        bad.extend(data);
        bad.extend(&save[start + cues.len()..]);
        bad
    };
    let mut oversized = save.clone();
    oversized[start - 2..start].copy_from_slice(&u16::MAX.to_le_bytes());
    let bad_row = |text: &str| replacement(text.as_bytes());
    let rows = std::str::from_utf8(&cues).unwrap();
    for corrupt in [
        oversized,
        save[..start - 1].to_vec(),
        replacement(&[]),
        bad_row("[]"),
        bad_row(&rows.replace("\"born\":2", "\"born\":3")),
        bad_row(&rows.replace("\"kind\":0", "\"kind\":1")),
        bad_row(&rows.replace("\"x\":256", "\"x\":-1")),
        bad_row(&rows.replace("\"facing\":16", "\"other\":16")),
        bad_row(&rows.replace("\"facing\":16", "\"facing\":16,\"tilt\":[-128,0]")),
        bad_row(&rows.replace("\"facing\":16", "\"facing\":16,\"tilt\":[100,100]")),
        replacement(&serde_json::to_vec(&[unit(2), unit(1)]).unwrap()),
        replacement(
            &serde_json::to_vec(&(0..=MAX_EFFECTS).map(|_| unit(1)).collect::<Vec<_>>()).unwrap(),
        ),
    ] {
        assert!(snapshot::restore(&mut loaded, &corrupt).is_err());
        assert_eq!(snapshot::encode(&loaded).unwrap(), save);
    }
    snapshot::restore(&mut loaded, &original).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), original);
}

#[test]
fn a_leap_keeps_the_pose_it_was_fired_from() {
    let s = crate::session::save_tests::drone_and_tank(yr_sim::OWNER_PLAYER, yr_sim::OWNER_ENEMY);
    assert!(s.sim.leaper(1).is_some() && s.sim.units().iter().all(|u| u.id != 1));
    let event = Event::Fired {
        follow_up: false,
        elite: false,
        secondary: false,
        mode: None,
        shooter: 1,
        target: 2,
    };
    let cue = Cue::observe(
        s.sight(),
        (&s.animations, &s.particles),
        &s.particle_sources,
        &[],
        &Default::default(),
        &event,
    )
    .unwrap();
    assert_eq!((cue.x, cue.y), (Fix::from_int(5), Fix::from_int(5)));
}

#[test]
fn history_expires_without_a_renderer() {
    let mut s = fresh("Scout", 100, None);
    s.step(&[]);
    let mut history = History::default();
    for _ in 0..MAX_EFFECTS {
        history.cues.push_back(unit(1));
    }
    s.effect_history = history;
    let bytes = snapshot::encode(&s).unwrap();
    let mut resumed = fresh("Scout", 100, None);
    snapshot::restore(&mut resumed, &bytes).unwrap();
    assert_eq!(snapshot::encode(&resumed).unwrap(), bytes);
    for _ in 1..HISTORY_TICKS {
        resumed.step(&[]);
    }
    assert_eq!(resumed.effect_history.cues.len(), MAX_EFFECTS);
    resumed.step(&[]);
    assert!(resumed.effect_history.cues.is_empty());
    let bytes = snapshot::encode(&resumed).unwrap();
    assert_ne!(&bytes[8..12], &9u32.to_le_bytes());
    assert!(History::decode(
        &serde_json::to_vec(&[unit(1)]).unwrap(),
        resumed.sight(),
        &resumed.particle_sources,
        1
    )
    .is_err());
}

#[test]
fn unobserved_activity_never_enters_history() {
    let mut s = fresh("Scout", 100, None);
    s.sim.set_terrain(TerrainGrid::new(0, 0, 12, 12));
    s.sim.enable_exploration(vec![2]);
    s.step(&[yr_sim::Command::Spawn {
        kind: 0,
        x: Fix::from_int(8),
        y: Fix::from_int(9),
        hp: 100,
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ONE,
        armor: 0,
        weapon: None,
    }]);
    let event = Event::Fired {
        follow_up: false,
        elite: false,
        secondary: false,
        mode: None,
        shooter: s.sim.units()[0].id,
        target: 2,
    };
    let no_crashes = std::collections::BTreeMap::new();
    let cue = Cue::observe(
        s.sight(),
        (&s.animations, &s.particles),
        &s.particle_sources,
        &[],
        &no_crashes,
        &event,
    )
    .unwrap();
    assert!(!s.sight().point(cue.x, cue.y));
    let mut history = History::default();
    history.observe(
        s.sight(),
        (&s.animations, &s.particles),
        &s.particle_sources,
        s.kinds.len(),
        &[false],
        &no_crashes,
        &event,
    );
    assert!(history.cues.is_empty());
}

#[test]
fn visible_cues_evict_the_oldest_before_writing_a_save() {
    let mut s = fresh("Scout", 100, None);
    s.step(&[yr_sim::Command::Spawn {
        kind: 0,
        x: Fix::ONE,
        y: Fix::ONE,
        hp: 100,
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ONE,
        armor: 0,
        weapon: None,
    }]);
    let mut history = History::default();
    let target = s.sim.units()[0].id;
    for i in 0..=MAX_EFFECTS {
        let event = Event::Impact {
            flight_from: None,
            target,
            x: Fix::ONE,
            y: Fix::ONE,
            origin: Some(yr_sim::ShotOrigin {
                shooter: target,
                weapon: Some(u64::MAX - i as u64),
                damage: i64::MAX,
            }),
        };
        let no_crashes = std::collections::BTreeMap::new();
        history.observe(
            s.sight(),
            (&s.animations, &s.particles),
            &s.particle_sources,
            s.kinds.len(),
            &[false],
            &no_crashes,
            &event,
        );
    }
    assert_eq!(history.cues.len(), MAX_EFFECTS);
    assert!(
        matches!(history.cues[0].source, Source::Impact { weapon, .. } if weapon == u64::MAX - 1)
    );
    s.effect_history = history;
    let saved = snapshot::encode(&s).unwrap();
    let mut restored = fresh("Scout", 100, None);
    snapshot::restore(&mut restored, &saved).unwrap();
    assert_eq!(snapshot::encode(&restored).unwrap(), saved);
}

#[test]
fn gunner_flash_keeps_the_launch_mode_across_reload() {
    let mut s = fresh("Scout", 100, None);
    s.step(&[]);
    let mut cue = unit(1);
    let Source::Unit { ref mut mode, .. } = cue.source else {
        unreachable!()
    };
    *mode = Some(16);
    s.effect_history.cues.push_back(cue);
    let saved = snapshot::encode(&s).unwrap();
    let mut copy = fresh("Scout", 100, None);
    snapshot::restore(&mut copy, &saved).unwrap();
    assert!(matches!(
        copy.effect_history.cues[0].source,
        Source::Unit { mode: Some(16), .. }
    ));
    let invalid = serde_json::to_vec(&[serde_json::json!({"born":1,"x":256,"y":256,
        "source":{"Unit":{"kind":0,"facing":16,"mode":64}}})])
    .unwrap();
    assert!(History::decode(&invalid, copy.sight(), &copy.particle_sources, 1).is_err());
}

#[test]
fn particles_keep_a_visible_vehicle_blast_without_restoring_the_unit() {
    let mut s = fresh("Scout", 100, None);
    s.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    s.sim.enable_exploration(vec![4]);
    let spawn = |n| yr_sim::Command::Spawn {
        kind: 0,
        x: Fix::from_int(n),
        y: Fix::from_int(n),
        hp: 50,
        loco: yr_sim::terrain::Loco::Track,
        speed: Fix::ONE,
        armor: 0,
        weapon: None,
    };
    s.step(&[
        spawn(1),
        yr_sim::Command::AssignOwner {
            id: 1,
            owner: yr_sim::OWNER_PLAYER,
        },
        spawn(3),
        spawn(12),
    ]);
    assert!(s.sight().unit(&s.sim.units()[1]));
    assert!(!s.sight().unit(&s.sim.units()[2]));
    s.step(&[
        yr_sim::Command::Destroy { id: 2 },
        yr_sim::Command::Destroy { id: 3 },
    ]);
    assert_eq!(s.effect_history.cues.len(), 1);
    let mut loaded = fresh("Scout", 100, None);
    let save = snapshot::encode(&s).unwrap();
    assert_eq!(&save[8..12], &13u32.to_le_bytes());
    snapshot::restore(&mut loaded, &save).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), save);
    let cue = &loaded.effect_history.cues[0];
    assert!(matches!(cue.source, Source::VehicleDestroyed { kind: 0 }));
    assert_eq!(
        (cue.x, cue.y, cue.born),
        (Fix::from_int(3), Fix::from_int(3), 2)
    );
    assert_eq!(loaded.sim.units().len(), 1);
    assert_eq!(loaded.sim.events(), s.sim.events());
}

#[test]
fn destruction_history_checks_the_site_and_format_before_replacing_the_match() {
    let mut s = fresh("Office", 100, None);
    s.blast_kinds[0] = true;
    s.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    let place = |x| yr_sim::Command::PlaceBuilding {
        kind: 0,
        x,
        y: 2,
        w: 2,
        h: 2,
        hp: 50,
        armor: 0,
        power: 0,
        owner: yr_sim::OWNER_ENEMY,
        role: yr_sim::Role::Combat,
    };
    s.step(&[place(2), place(7)]);
    s.step(&[yr_sim::Command::Destroy { id: 1 }]);
    let bytes = snapshot::encode(&s).unwrap();
    assert_eq!(&bytes[8..12], &14u32.to_le_bytes());
    let block = s.effect_history.encode(&s.sim).unwrap();
    let at = bytes.windows(block.len()).position(|v| v == block).unwrap();
    let json = std::str::from_utf8(&block).unwrap();
    let change = |from: &str, to: &str| {
        assert!(json.contains(from));
        let altered = json.replace(from, to);
        let mut bad = bytes[..at - 2].to_vec();
        bad.extend((altered.len() as u16).to_le_bytes());
        bad.extend(altered.as_bytes());
        bad.extend(&bytes[at + block.len()..]);
        bad
    };
    let mut previous = bytes.clone();
    previous[8] = 13;
    for bad in [
        previous,
        change("\"seen\":15", "\"seen\":16"),
        change("\"seen\":15", "\"seen\":0"),
        change("\"size\":[2,2]", "\"size\":[0,2]"),
        change("\"cell\":[2,2]", "\"cell\":[65535,2]"),
        change("\"cell\":[2,2]", "\"cell\":[3,2]"),
        change("\"id\":1", "\"id\":2"),
        change("\"kind\":0", "\"kind\":1"),
    ] {
        assert!(snapshot::restore(&mut s, &bad).is_err());
        assert!(snapshot::encode(&s).unwrap() == bytes);
    }
    snapshot::restore(&mut s, &bytes).unwrap();
    for _ in 0..HISTORY_TICKS {
        s.step(&[]);
    }
    assert_ne!(&snapshot::encode(&s).unwrap()[8..12], &14u32.to_le_bytes());
}

#[test]
fn destruction_history_caps_large_foundations_and_skips_hidden_sites() {
    let mut s = fresh("Depot", 100, None);
    s.blast_kinds[0] = true;
    s.sim.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.sim.enable_exploration(vec![2]);
    let site = yr_sim::Command::PlaceBuilding {
        kind: 0,
        x: 8,
        y: 8,
        w: 10,
        h: 10,
        hp: 50,
        armor: 0,
        power: 0,
        owner: yr_sim::OWNER_ENEMY,
        role: yr_sim::Role::Combat,
    };
    s.step(&[site]);
    let f = foundation(&s.sim.buildings()[0]);
    assert_eq!(f.samples().count(), 64);
    assert_eq!(f.visible_samples(s.sight()), 0);
    s.step(&[yr_sim::Command::Destroy { id: 1 }]);
    assert!(s.effect_history.cues.is_empty());
    let clips: Vec<_> = (0..MAX_EFFECTS)
        .map(|i| Cue {
            born: u64::MAX,
            x: Fix::from_raw(0xffffff),
            y: Fix::from_raw(0xffffff),
            source: Source::BuildingDestroyed {
                site: Site {
                    id: u32::MAX - i as u32,
                    kind: u16::MAX,
                    foundation: Foundation {
                        cell: (50000, 50000),
                        size: (15000, 15000),
                    },
                },
                seen: u64::MAX,
            },
        })
        .collect();
    let mut full = WithFlights {
        cues: clips,
        arcs: Vec::new(),
        legs: vec![(u32::MAX, (Fix::from_raw(0xffffff), Fix::from_raw(0xffffff))); aims::MAX_LEGS],
        aims: vec![
            (u32::MAX, (Fix::from_raw(0xffffff), Fix::from_raw(0xffffff)));
            aims::MAX_AIMS - 1
        ],
        aim_altitudes: vec![(u32::MAX, MAX_ALTITUDE)],
        shells: vec![
            (
                u32::MAX,
                crate::effects::TrailLaunch {
                    kind: u16::MAX,
                    facing: u8::MAX,
                    mode: None,
                    secondary: false,
                    follow_up: false,
                    elite: false,
                    travelled: 1.2345678e22,
                    height: 65536,
                    tilt: [-45; 2]
                }
            );
            shells::MAX_SHELLS
        ],
    };
    // No cue of an elite shot takes more room than the ruins above.
    let widest = serde_json::to_vec(&full.cues[0]).unwrap().len();
    for source in [
        Source::Unit {
            site: None,
            tilt: [-45; 2],
            follow_up: false,
            secondary: false,
            elite: true,
            kind: u16::MAX,
            facing: u8::MAX,
            mode: None,
            altitude: MAX_ALTITUDE,
        },
        Source::Window {
            building: u32::MAX,
            kind: u16::MAX,
            slot: u8::MAX,
            elite: true,
        },
    ] {
        let cue = Cue {
            source,
            ..full.cues[0]
        };
        assert!(serde_json::to_vec(&cue).unwrap().len() <= widest);
    }
    // Both optional keys can coexist. Check every split of the shared cap.
    for n in 0..=aims::MAX_LEGS {
        full.legs.truncate(aims::MAX_LEGS - n);
        full.arcs.resize(
            n,
            (
                u32::MAX,
                (Fix::from_raw(0xffffff), Fix::from_raw(0xffffff)),
                aims::ARC_TICKS - 1,
            ),
        );
        let bytes = serde_json::to_vec(&full).unwrap().len();
        assert!(u16::try_from(bytes).is_ok(), "{n} arcs need {bytes} bytes");
    }
}

#[test]
fn infantry_death_needs_a_visible_victim_and_a_known_lethal_weapon() {
    let mut s = fresh("Scout", 100, None);
    s.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    s.sim.enable_exploration(vec![2]);
    s.step(&[yr_sim::Command::Spawn {
        kind: 0,
        x: Fix::ONE,
        y: Fix::ONE,
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    }]);
    let mut history = History::default();
    let hit = |weapon| Event::FatalHit {
        target: 1,
        kind: 0,
        owner: yr_sim::OWNER_ENEMY,
        facing: 192,
        x: Fix::ONE,
        y: Fix::ONE,
        origin: Some(yr_sim::ShotOrigin {
            shooter: 2,
            weapon,
            damage: 100,
        }),
    };
    let no_crashes = std::collections::BTreeMap::new();
    history.observe(
        s.sight(),
        (&s.animations, &s.particles),
        &s.particle_sources,
        1,
        &[false],
        &no_crashes,
        &hit(Some(17)),
    );
    assert!(history.cues.is_empty());
    s.step(&[yr_sim::Command::AssignOwner {
        id: 1,
        owner: yr_sim::OWNER_PLAYER,
    }]);
    history.observe(
        s.sight(),
        (&s.animations, &s.particles),
        &s.particle_sources,
        1,
        &[false],
        &no_crashes,
        &hit(None),
    );
    assert!(history.cues.is_empty());
    history.observe(
        s.sight(),
        (&s.animations, &s.particles),
        &s.particle_sources,
        1,
        &[false],
        &no_crashes,
        &hit(Some(17)),
    );
    assert!(matches!(
        history.cues[0].source,
        Source::InfantryDeath {
            weapon: 17,
            facing: 192,
            ..
        }
    ));
}

fn cannon_session(travelling: bool) -> crate::session::Session {
    use yr_formats::IniFile;
    use yr_sim::{terrain::Loco, Fix, Role, TerrainGrid};
    let weapons = if travelling {
        "[G1]\nDamage=1\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=AP\n\
         [G2]\nDamage=1\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=AP\n\
         [G3]\nDamage=1\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=AP\n\
         [A1]\nDamage=1\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=AP\n\
         [A2]\nDamage=1\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=AP\n\
         [A3]\nDamage=1\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=AP\n\
         [Dart]\nImage=Dart\nAA=yes\n"
    } else {
        "[G1]\nDamage=1\nROF=1\nRange=6\nProjectile=Low\nWarhead=AP\n\
         [G2]\nDamage=1\nROF=1\nRange=6\nProjectile=Low\nWarhead=AP\n\
         [G3]\nDamage=1\nROF=1\nRange=6\nProjectile=Low\nWarhead=AP\n\
         [A1]\nDamage=1\nROF=1\nRange=9\nProjectile=High\nWarhead=AP\n\
         [A2]\nDamage=1\nROF=1\nRange=9\nProjectile=High\nWarhead=AP\n\
         [A3]\nDamage=1\nROF=1\nRange=9\nProjectile=High\nWarhead=AP\n\
         [Low]\nInviso=yes\n[High]\nInviso=yes\nAA=yes\nAG=no\n"
    };
    let text = format!(
        "[BuildingTypes]\n0=Cannon\n1=Plant\n\
         [Cannon]\nPowered=yes\nIsGattling=yes\nWeaponCount=6\nWeaponStages=3\n\
         Weapon1=G1\nWeapon2=A1\nWeapon3=G2\nWeapon4=A2\nWeapon5=G3\nWeapon6=A3\n\
         Stage1=30\nStage2=60\nStage3=90\nRateUp=1\nRateDown=1\n[Plant]\n{weapons}[AP]\nBullets=yes\n"
    );
    let rules = yr_rules::Rules::load(&IniFile::parse(&text), &IniFile::default());
    let mut session = fresh("Cannon", 200, None);
    session.kinds = ["Cannon", "Plant", "Target"].map(str::to_owned).to_vec();
    session.sim.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    let kinds = session.kinds.clone();
    session.sim.configure_target_rules(&kinds, &rules);
    session.sim.configure_minimum_ranges(&kinds, &rules);
    session.sim.configure_bursts(&kinds, &rules);
    session.sim.configure_gattlings(&kinds, &rules);
    session.sim.configure_defences(&kinds, &rules);
    session.sim.configure_defence_gattlings(&kinds, &rules);
    let site = |kind, x, power| yr_sim::Command::PlaceBuilding {
        kind,
        x,
        y: 8,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power,
        owner: yr_sim::OWNER_PLAYER,
        role: Role::Combat,
    };
    session.step(&[site(0, 8, -50), site(1, 2, 50)]);
    let target = session.sim.next_id_peek();
    session.step(&[yr_sim::Command::Spawn {
        kind: 2,
        x: Fix::from_int(14),
        y: Fix::from_int(9),
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 100_000,
        armor: 0,
        weapon: None,
    }]);
    session.step(&[yr_sim::Command::AssignOwner {
        id: target,
        owner: yr_sim::OWNER_ENEMY,
    }]);
    session
}

#[test]
fn a_cannon_flash_survives_a_save() {
    let mut s = cannon_session(false);
    // The first stage fires and its flash enters the history.
    for _ in 0..5 {
        if !s.effect_history.cues.is_empty() {
            break;
        }
        s.step(&[]);
    }
    let recorded = s.effect_history.cues.len();
    assert!(recorded >= 1);
    assert!(matches!(
        s.effect_history.cues[0].source,
        Source::Unit {
            site: Some(1),
            mode: Some(0),
            follow_up: false,
            ..
        }
    ));
    let saved = snapshot::encode(&s).unwrap();
    let mut copy = fresh("Cannon", 200, None);
    snapshot::restore(&mut copy, &saved).unwrap();
    assert_eq!(copy.effect_history.cues.len(), recorded);
    assert!(matches!(
        copy.effect_history.cues[0].source,
        Source::Unit {
            site: Some(1),
            mode: Some(0),
            ..
        }
    ));
    assert_eq!(snapshot::encode(&copy).unwrap(), saved);
}

#[test]
fn a_cannon_burst_round_keeps_its_launch_mode_across_a_save() {
    let mut s = cannon_session(true);
    // Fire until a follow-up round leaves, so its launch point is a cue.
    let mut follow_up = false;
    for _ in 0..10 {
        s.step(&[]);
        if s.sim.events().iter().any(|e| {
            matches!(
                e,
                Event::Fired {
                    shooter: 1,
                    follow_up: true,
                    ..
                }
            )
        }) {
            follow_up = true;
            break;
        }
    }
    assert!(follow_up);
    assert!(s.effect_history.cues.iter().any(|cue| matches!(
        cue.source,
        Source::Unit {
            site: Some(1),
            mode: Some(0),
            follow_up: true,
            ..
        }
    )));
    let saved = snapshot::encode(&s).unwrap();
    let mut copy = fresh("Cannon", 200, None);
    snapshot::restore(&mut copy, &saved).unwrap();
    assert!(copy.effect_history.cues.iter().any(|cue| matches!(
        cue.source,
        Source::Unit {
            site: Some(1),
            mode: Some(0),
            follow_up: true,
            ..
        }
    )));
    assert_eq!(snapshot::encode(&copy).unwrap(), saved);
}

#[test]
fn a_hidden_submarine_leaves_no_muzzle_cue() {
    let mut s = fresh("Scout", 100, None);
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[General]\nCloakDelay=.001\nCloakingStages=1\n[VehicleTypes]\n0=E1\n\
             [E1]\nUnderwater=yes\nCloakable=yes\n",
        ),
        &Default::default(),
    );
    s.sim.configure_diving(&s.kinds, &rules);
    let owners = [yr_sim::OWNER_PLAYER, yr_sim::OWNER_ENEMY];
    let boats = owners.map(|owner| {
        let id = s.sim.next_id_peek();
        s.step(&[
            yr_sim::Command::Spawn {
                kind: 0,
                x: Fix::from_int(8 + i32::from(owner)),
                y: Fix::from_int(9),
                hp: 100,
                loco: yr_sim::terrain::Loco::Ship,
                speed: Fix::ZERO,
                armor: 0,
                weapon: None,
            },
            yr_sim::Command::AssignOwner { id, owner },
        ]);
        id
    });
    for _ in 0..5 {
        s.step(&[]);
    }
    let cued = boats.map(|shooter| {
        assert!(s.sim.submerged(shooter));
        let event = Event::Fired {
            follow_up: false,
            elite: false,
            secondary: false,
            mode: None,
            shooter,
            target: 0,
        };
        Cue::observe(
            s.sight(),
            (&s.animations, &s.particles),
            &Default::default(),
            &[],
            &Default::default(),
            &event,
        )
        .is_some()
    });
    assert_eq!(cued, [true, false]);
}
