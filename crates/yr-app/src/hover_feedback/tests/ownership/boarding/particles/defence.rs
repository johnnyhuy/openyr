use super::*;
use yr_sim::{Event, Role, OWNER_ENEMY};

#[test]
fn retail_missile_defence_launches_from_the_building_and_plays_its_report() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    let new_match = || mobile_opening::match_on_map(root, map, Country::America, 10);
    let mut s = new_match();
    s.sim.set_ai(None);
    let (x, y) = clear_boarding_area(&s);
    let kind = |id| {
        s.kinds
            .iter()
            .position(|k| k == id)
            .unwrap_or_else(|| panic!("missing {id}")) as u16
    };
    let site = |kind, dy, power| Command::PlaceBuilding {
        kind,
        x: (x - 2) as u16,
        y: (y + dy) as u16,
        w: 1,
        h: 1,
        hp: 500,
        armor: 0,
        power,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    };
    let shooter = s.sim.next_id_peek();
    let target = shooter + 2;
    let tank = kind("MTNK");
    s.step(&[site(kind("NASAM"), 0, -50), site(kind("GAPOWR"), -2, 200)]);
    s.sim.drain_events();
    let capture = crate::menu_flow::Scratch::new();
    let mut audio =
        yr_app::audio::AudioScene::capture(root, map, &s, capture.0.to_str().unwrap()).unwrap();
    let aircraft = Command::Spawn {
        kind: tank,
        x: Fix::from_int(x + 3),
        y: Fix::from_int(y),
        loco: Loco::Fly,
        speed: Fix::ZERO,
        hp: 1000,
        armor: 4,
        weapon: None,
    };
    s.step(&[
        aircraft,
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
    ]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert!(
        events.contains(&Event::Fired {
            shooter,
            target,
            mode: None,
            secondary: false,
            follow_up: false
        }),
        "{events:?}"
    );
    let (_, trails) = s.flight_layer();
    let trail = trails.iter().find(|t| t.shooter == Some(shooter)).unwrap();
    assert!(trail.launch.is_some());
    assert_eq!(trail.from, s.sim.target_pos(shooter).unwrap());
    assert_ne!(trail.offsets[0], (0., 0.));
    let mut copy = new_match();
    snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
    let mut hits = 0;
    for _ in 0..6 {
        s.step(&[]);
        copy.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        assert_eq!(events, copy.sim.drain_events());
        assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
        hits+=events.iter().filter(|e|matches!(e,Event::Impact{target:id,origin:Some(o),..} if *id==target && o.shooter==shooter)).count();
    }
    assert_eq!(hits, 1);
    audio.finish().unwrap();
    let log = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(log.matches("\tPatriotAttack\t").count(), 1, "{log}");
    assert_eq!(log.matches("\tExplosion13\t").count(), 1, "{log}");
}

// An authored two-tube launcher with a diamond plinth.
fn tower() -> Vec<u8> {
    let mut sheet = sidebar_overrides::shp(55, 55, 2, 0);
    for y in 0..55i32 {
        for x in -27..=27i32 {
            let side = x.abs();
            let base = side + 2 * (y - 37).abs();
            let colour = match (x, y) {
                (-8..=15, 9..=13 | 16..=20) => {
                    if x >= 13 {
                        1
                    } else if x >= 10 {
                        6
                    } else if y == 9 || y == 16 {
                        14
                    } else {
                        3
                    }
                }
                (-14..=4, 8..=20) => {
                    if x < -10 {
                        8
                    } else if y == 8 {
                        14
                    } else {
                        10
                    }
                }
                (-12..=9, 21..=23) => 8,
                (-8..=7, 24..=36) => {
                    if x > 1 {
                        8
                    } else if y == 26 {
                        6
                    } else {
                        3
                    }
                }
                _ if base < 19 => 8,
                _ if base < 24 => 3,
                _ if base < 27 => 1,
                _ if side + 2 * (y - 41).abs() < 27 => {
                    if x > 0 {
                        8
                    } else {
                        10
                    }
                }
                _ => 0,
            };
            sheet[56 + (y * 55 + x + 27) as usize] = colour;
        }
    }
    sheet
}

fn emplacement(line: bool) -> App {
    let rules = ROCKET
        .replace(
            "Primary=Rocket",
            "[GAPOWR]\nPrimary=Rocket\nPowered=yes\nSight=10",
        )
        .replace("Damage=80", "Damage=80\nBurst=2");
    let mut app = rocket_with_art(line, "[GAPOWR]\nPrimaryFireFLH=90,30,210\n", &rules);
    let mut files = rocket_files();
    files.push(("GAPOWR.SHP".into(), tower()));
    let mut bank = appearance::van_bank_with_art(
        &format!("[BuildingTypes]\n0=GAPOWR\n{rules}"),
        "[GAPOWR]\nFoundation=1x1\n",
        files,
    );
    assert!(bank
        .get_building("GAPOWR", [0; 3], Default::default())
        .is_some());
    app.sprites = Some(std::cell::RefCell::new(bank));
    app
}

#[test]
fn building_volley_uses_both_muzzles_and_preserves_the_second_shot_on_reload() {
    let proof = std::env::var_os("OPENYR_DEFENCE_PROOF").map(PathBuf::from);
    for (line, supply) in [(true, true), (false, true), (true, false)] {
        let mut app = emplacement(line);
        let mut copy = emplacement(line);
        let s = app.session.as_ref().unwrap();
        let kind = |name| s.kinds.iter().position(|k| k == name).unwrap() as u16;
        let site = |x, y, power| Command::PlaceBuilding {
            kind: kind(if power < 0 { "GAPOWR" } else { "GAPILE" }),
            x,
            y,
            w: 1,
            h: 1,
            hp: 400,
            armor: 0,
            power,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        };
        let shooter = s.sim.next_id_peek();
        let target = shooter + 2;
        let vehicle = kind("MTNK");
        app.pending
            .extend([site(15, 19, -50), site(6, 9, if supply { 100 } else { 0 })]);
        app.tick_session();
        app.pending.extend([
            Command::Spawn {
                kind: vehicle,
                x: Fix::from_int(19),
                y: Fix::from_int(16),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 400,
                armor: 3,
                weapon: None,
            },
            Command::AssignOwner {
                id: target,
                owner: OWNER_ENEMY,
            },
        ]);
        let mut hits = Vec::new();
        let mut hp = 400;
        let mut starts = Vec::new();
        for step in 0..27 {
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.sim.low_power(), !supply);
            if step == 0 {
                let mut restored = copy.session.take().unwrap();
                snapshot::restore(&mut restored, &snapshot::encode(s).unwrap()).unwrap();
                copy.install_session(restored);
            } else {
                copy.tick_session();
            }
            assert_eq!(
                copy.session.as_ref().unwrap().sim.state_hash(),
                s.sim.state_hash()
            );
            let frame = appearance::paint(&app);
            assert!(
                frame == appearance::paint(&copy),
                "step {step}, trail {line}, supply {supply}"
            );
            let health = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
            if hp != health {
                hits.push((step, hp - health));
                hp = health;
            }
            let (bodies, trails) = s.flight_layer();
            if step < 2 && supply {
                assert_eq!(
                    bodies.len(),
                    step + 1,
                    "flight {line} step {step} eligible {} visible {} rounds {} facing {:?}",
                    s.sim.can_order_defence_attack(shooter, target),
                    s.sight().point(Fix::from_int(19), Fix::from_int(16)),
                    s.sim.projectiles().len(),
                    s.sim.defence_facing(shooter)
                );
                let shot = bodies.last().unwrap();
                assert_ne!(shot.offset, (0., 0.));
                starts.push(shot.offset);
                if line {
                    let first = trails.last().unwrap();
                    assert_eq!(first.shooter, Some(shooter));
                    assert!(first.launch.is_some());
                } else {
                    assert!(trails.is_empty());
                }
            }
            if let Some(dir) = proof.as_ref().filter(|_| line) {
                let stem = if supply { "powered" } else { "offline" };
                std::fs::write(
                    dir.join(format!("{stem}-{step:02}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                )
                .unwrap();
                println!("TOWER {stem} {step} {hp} {}", bodies.len());
            }
        }
        if supply {
            assert_ne!(starts[0], starts[1]);
            assert_eq!(hits.len(), 2, "{hits:?}");
            assert_eq!(hits[1].0, hits[0].0 + 1);
            assert_eq!(hp, 240);
        } else {
            assert!(hits.is_empty());
        }
    }
}
