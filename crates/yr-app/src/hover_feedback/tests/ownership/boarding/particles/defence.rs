use super::*;
use yr_sim::{Event, Role, OWNER_ENEMY};

#[test]
fn retail_missile_defence_launches_from_the_building_and_plays_its_report() {
    check_site("NASAM", Loco::Fly, "PatriotAttack", true);
}

#[test]
fn retail_instant_defences_play_one_report_at_the_site_without_a_flight() {
    for (site, loco, cue) in [
        ("GAPILL", Loco::Track, "PillboxAttack"),
        ("NALASR", Loco::Track, "SentryGunAttack"),
        ("YAREFN", Loco::Track, "WarMinerAttack"),
        ("NAFLAK", Loco::Fly, "FlakCannonAttack"),
        ("TESLA", Loco::Track, "TeslaCoilAttack"),
        ("ATESLA", Loco::Track, "PrismTowerAttack"),
    ] {
        check_site(site, loco, cue, false);
    }
}

fn check_site(name: &str, loco: Loco, report: &str, travelling: bool) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let primary = rules.techno(name).unwrap().primary.as_deref().unwrap();
    let source = rules.weapons.get(primary).unwrap().source_id();
    let map = "XMP29U2.MAP";
    let country = match name {
        "YAREFN" => Country::Yuri,
        "NAFLAK" | "NALASR" | "TESLA" => Country::Russia,
        _ => Country::America,
    };
    // Leave out starting escorts so no other gun can fire at the target.
    let new_match = || mobile_opening::match_on_map(root, map, country, 0);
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
    let tank = kind(country.side().force()[2]);
    s.step(&[
        site(kind(name), 0, -50),
        site(kind(country.side().buildings()[1]), -2, 200),
    ]);
    s.sim.drain_events();
    let capture = crate::menu_flow::Scratch::new();
    let mut audio =
        yr_app::audio::AudioScene::capture(root, map, &s, capture.0.to_str().unwrap()).unwrap();
    let victim = Command::Spawn {
        kind: tank,
        x: Fix::from_int(x + 3),
        y: Fix::from_int(y),
        loco,
        speed: Fix::ZERO,
        hp: 1000,
        armor: 4,
        weapon: None,
    };
    s.step(&[
        victim,
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
    ]);
    let fired = Event::Fired {
        shooter,
        target,
        mode: None,
        secondary: false,
        follow_up: false,
        elite: false,
    };
    // The target is 4.5 cells east and half a cell north, at 57 of 256. A
    // gun at 0 is within 4 of that after nine ticks at 6 (ROT 8) and after
    // seven at 8 (ROT 10). Delayed-fire sites wind up for 28 ticks first.
    let turning = match name {
        "TESLA" | "ATESLA" => 29,
        "NASAM" | "NAFLAK" => 9,
        "NALASR" | "GAPILL" => 7,
        _ => 1,
    };
    let mut events = s.sim.drain_events();
    for tick in 1..turning {
        assert!(!events.contains(&fired), "{name} fired on tick {tick}");
        audio.update(&s, &events);
        s.step(&[]);
        events = s.sim.drain_events();
    }
    audio.update(&s, &events);
    assert!(events.contains(&fired), "{name} {events:?}");
    // The two beam guns draw one beam from the building to what they hit.
    let mut effects = yr_app::effects::EffectScene::default();
    effects.update_with_bank(&s, &events, None);
    let beams: Vec<_> = effects.beams.iter().map(|b| (b.shooter, b.to)).collect();
    let hit = (Fix::from_int(x + 3), Fix::from_int(y));
    if matches!(name, "TESLA" | "ATESLA") {
        assert_eq!(beams, [(shooter, hit)], "{name}");
    } else {
        assert!(beams.is_empty(), "{name} {beams:?}");
    }
    let (bodies, trails) = s.flight_layer();
    if travelling {
        let trail = trails.iter().find(|t| t.shooter == Some(shooter)).unwrap();
        assert!(trail.launch.is_some());
        assert_eq!(trail.from, s.sim.target_pos(shooter).unwrap());
        assert_ne!(trail.offsets[0], (0., 0.));
    } else {
        assert!(s.sim.projectiles().is_empty(), "{name} {events:?}");
        assert!(bodies.is_empty() && trails.is_empty());
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Impact { target: id, origin: Some(o), flight_from: None, .. }
                if *id == target && o.shooter == shooter && o.weapon == Some(source)
        )));
    }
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
        hits += events
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    Event::Impact { target: id, origin: Some(o), .. }
                        if *id == target && o.shooter == shooter
                )
            })
            .count();
    }
    assert_eq!(hits, usize::from(travelling));
    audio.finish().unwrap();
    let log = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    println!("REPORT {name} {report}");
    assert_eq!(log.matches(&format!("\t{report}\t")).count(), 1, "{log}");
    if let Some(wind_up_cue) = match name {
        "TESLA" => Some("TeslaCoilPowerUp"),
        "ATESLA" => Some("PrismTowerPowerUp"),
        _ => None,
    } {
        assert_eq!(
            log.matches(&format!("\t{wind_up_cue}\t")).count(),
            1,
            "{name} wind-up sound: {log}"
        );
    }
    assert_eq!(
        log.matches("\tExplosion13\t").count(),
        usize::from(travelling),
        "{log}"
    );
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

fn emplacement(line: bool, instant: bool) -> App {
    turning_emplacement(line, instant, 0)
}

fn turning_emplacement(line: bool, instant: bool, rot: u8) -> App {
    let rules = ROCKET.replace(
        "Primary=Rocket",
        &format!("[GAPOWR]\nPrimary=Rocket\nPowered=yes\nSight=10\nROT={rot}"),
    );
    let rules = if instant {
        rules
            .replace("ROF=240", "ROF=12\nAnim=PUFF")
            .replace("Image=DART", "Image=DART\nInviso=yes")
            .replace("Rocker=yes", "Bullets=yes\nRocker=yes")
    } else {
        rules.replace("Damage=80", "Damage=80\nBurst=2")
    };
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

fn place_target(app: &mut App, supply: bool) -> (u32, u32) {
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
    (shooter, target)
}

#[test]
fn instant_fire_shows_a_muzzle_and_impact_together_and_resumes_on_reload() {
    let proof = std::env::var_os("OPENYR_INSTANT_PROOF").map(PathBuf::from);
    for supply in [false, true] {
        let mut app = emplacement(true, true);
        let mut copy = emplacement(true, true);
        let (shooter, target) = place_target(&mut app, supply);
        for step in 0..27 {
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            if step == 0 {
                let mut restored = copy.session.take().unwrap();
                snapshot::restore(&mut restored, &snapshot::encode(s).unwrap()).unwrap();
                copy.install_session(restored);
            } else {
                copy.tick_session();
            }
            assert_eq!(
                s.sim.state_hash(),
                copy.session.as_ref().unwrap().sim.state_hash()
            );
            let (bodies, trails) = s.flight_layer();
            assert!(bodies.is_empty() && trails.is_empty() && s.sim.projectiles().is_empty());
            let health = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
            let fired = supply && step % 12 == 0;
            assert_eq!(
                health,
                if supply {
                    400 - 80 * (step / 12 + 1)
                } else {
                    400
                }
            );
            let fresh: Vec<_> = app
                .effects
                .active
                .iter()
                .filter(|e| e.born == s.sim.tick())
                .collect();
            assert_eq!(
                fresh.len(),
                if fired { 2 } else { 0 },
                "step {step} supply {supply}"
            );
            if fired {
                let flash = fresh.iter().find(|e| e.foundation.is_some()).unwrap();
                assert_ne!(flash.offset, (0., 0.));
                assert_eq!(Some((flash.x, flash.y)), s.sim.target_pos(shooter));
                let hit = fresh.iter().find(|e| e.foundation.is_none()).unwrap();
                assert_eq!(Some((hit.x, hit.y)), s.sim.target_pos(target));
            }
            let frame = appearance::paint(&app);
            assert!(
                frame == appearance::paint(&copy),
                "step {step} supply {supply}"
            );
            if let Some(dir) = &proof {
                let stem = if supply { "powered" } else { "offline" };
                std::fs::write(
                    dir.join(format!("{stem}-{step:02}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                )
                .unwrap();
                println!(
                    "GUN {stem} {step} {health} {} {}",
                    bodies.len(),
                    fresh.len()
                );
            }
        }
    }
}

#[test]
fn the_flash_of_a_turning_gun_stays_where_the_shot_left() {
    let mut app = turning_emplacement(true, true, 5);
    let (shooter, _) = place_target(&mut app, true);
    // The target is at 32. At 5 a tick the gun is within 4 of it on the
    // sixth, at 30, and turns the last two units during its reload.
    for tick in 1..=8 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.sim.defence_facing(shooter), Some((tick * 5).min(32)));
        let flashes = |app: &App| -> Vec<_> {
            (app.effects.active.iter())
                .filter(|e| e.foundation.is_some())
                .map(|e| (e.born, e.offset))
                .collect()
        };
        // A loaded match draws the same flash from its saved history.
        let mut copy = turning_emplacement(true, true, 5);
        let mut restored = copy.session.take().unwrap();
        snapshot::restore(&mut restored, &snapshot::encode(s).unwrap()).unwrap();
        copy.install_session(restored);
        assert_eq!(flashes(&copy), flashes(&app), "tick {tick}");
        let flashes = flashes(&app);
        if tick < 6 {
            assert!(flashes.is_empty(), "tick {tick}");
        } else {
            let muzzle = yr_render::firing_offset(30, [90, 30, 210]);
            assert_ne!(muzzle, yr_render::firing_offset(32, [90, 30, 210]));
            let born = s.sim.tick() - u64::from(tick - 6);
            assert_eq!(flashes, [(born, muzzle)], "tick {tick}");
        }
    }
}

#[test]
fn building_volley_uses_both_muzzles_and_preserves_the_second_shot_on_reload() {
    let proof = std::env::var_os("OPENYR_DEFENCE_PROOF").map(PathBuf::from);
    for (line, supply) in [(true, true), (false, true), (true, false)] {
        let mut app = emplacement(line, false);
        let mut copy = emplacement(line, false);
        let (shooter, target) = place_target(&mut app, supply);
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
