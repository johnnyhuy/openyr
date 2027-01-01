use super::*;

#[test]
fn an_air_target_selects_the_secondary_pair_and_restores_the_right_firing_points() {
    let config = ROCKET
        .replace("Primary=Rocket", "Primary=Rocket\nSecondary=Seeker")
        .replace("Projectile=Dart", "Projectile=Slug")
        + "[Slug]\nImage=DART\nAA=no\nAG=yes\n\
        [Seeker]\nDamage=35\nROF=60\nRange=7\nSpeed=16\nBurst=2\nProjectile=Dart\nWarhead=Blast\n\
        [Dart]\nAA=yes\nAG=no\n";
    let rules = yr_rules::Rules::load(
        &IniFile::parse(&format!("[VehicleTypes]\n0=MTNK\n{config}")),
        &IniFile::default(),
    );
    let scene = || {
        rocket_with_art(
            true,
            "[MTNK]\nPrimaryFireFLH=40,0,0\nSecondaryFireFLH=64,96,90\n",
            &config,
        )
    };
    let mut results = Vec::new();
    let proof = std::env::var_os("OPENYR_TARGET_PROOF");
    for (name, loco) in [("ground", Loco::Track), ("air", Loco::Fly)] {
        let mut app = scene();
        let target = fire(&mut app, &config);
        let mut spawns = app.pending.iter_mut().filter_map(|c| match c {
            Command::Spawn { loco, .. } => Some(loco),
            _ => None,
        });
        *spawns.nth(1).unwrap() = loco;
        let mut copy = scene();
        let mut fired = Vec::new();
        let mut hits = Vec::new();
        let mut hp = 400;
        for step in 0..24 {
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            let target_hp = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
            if target_hp != hp {
                hits.push((step, hp - target_hp));
                hp = target_hp;
            }
            let mut slot = "idle";
            for p in s
                .sim
                .projectiles()
                .iter()
                .filter(|p| p.target_id() == target)
            {
                let source = p.origin.unwrap().weapon;
                slot = ["Rocket", "Seeker"]
                    .into_iter()
                    .find(|id| Some(rules.weapons.get(id).unwrap().source_id()) == source)
                    .unwrap();
            }
            let n = s
                .sim
                .units()
                .iter()
                .find(|u| u.id == target - 1)
                .unwrap()
                .shots;
            if fired.len() < n as usize {
                fired.push((step, slot));
            }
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
            let frame = appearance::paint(&app);
            assert!(frame == appearance::paint(&copy), "{name} {step}");
            let (shots, _) = s.flight_layer();
            if shots.len() == 2 {
                assert_ne!(shots[0].offset, shots[1].offset);
                assert_ne!(shots[0].position, shots[1].position);
            }
            if let Some(dir) = &proof {
                eprintln!("TARGET {name} {step} {slot} {n} {} {hp}", shots.len());
                let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
                std::fs::write(
                    PathBuf::from(dir).join(format!("{name}-{step:02}.png")),
                    png,
                )
                .unwrap();
            }
        }
        results.push((fired, hits));
    }
    assert_eq!(results[0], (vec![(0, "Rocket")], vec![(15, 80)]));
    assert_eq!(
        results[1],
        (vec![(0, "Seeker"), (1, "Seeker")], vec![(17, 35), (18, 35)])
    );
}

#[test]
fn retail_air_target_uses_the_secondary_projectile_and_report() {
    use yr_sim::{Event, WeaponSpec};
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    let fs = AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
    let weapon = |slot| ini.value("APOC", slot).unwrap();
    let report = |slot| ini.value(weapon(slot), "Report").unwrap();
    for (loco, secondary) in [(Loco::Fly, true), (Loco::Track, false)] {
        let mut s = mobile_opening::match_on_map(root, map, Country::Russia, 10);
        s.sim.set_ai(None);
        let (x, y) = clear_boarding_area(&s);
        let kind = s.kinds.iter().position(|k| k == "APOC").unwrap() as u16;
        let shooter = s.sim.next_id_peek();
        let target = shooter + 1;
        let spawn = |x, loco, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 4,
            weapon,
        };
        s.step(&[
            spawn(
                x - 2,
                Loco::Track,
                WeaponSpec::trigger(&rules, weapon("Primary")),
            ),
            Command::AssignOwner {
                id: shooter,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing {
                id: shooter,
                facing: 64,
            },
            spawn(x + 3, loco, None),
        ]);
        s.sim.drain_events();
        let capture = crate::menu_flow::Scratch::new();
        let mut audio =
            yr_app::audio::AudioScene::capture(root, map, &s, capture.0.to_str().unwrap()).unwrap();
        let slot = if secondary { "Secondary" } else { "Primary" };
        let other = if secondary { "Primary" } else { "Secondary" };
        let expected = WeaponSpec::trigger(&rules, weapon(slot)).unwrap();
        for follow_up in [false, true] {
            let attack = [Command::Attack {
                id: shooter,
                target,
            }];
            s.step(if follow_up { &[] } else { &attack });
            let events = s.sim.drain_events();
            audio.update(&s, &events);
            assert!(events.contains(&Event::Fired {
                shooter,
                target,
                mode: None,
                secondary,
                follow_up,
                elite: false,
            }));
            let rounds: Vec<_> = s
                .sim
                .projectiles()
                .iter()
                .filter(|p| p.target_id() == target)
                .collect();
            assert_eq!(rounds.len(), if follow_up { 2 } else { 1 });
            assert!(rounds
                .iter()
                .all(|p| p.origin.unwrap().weapon == expected.source));
            let mut copy = mobile_opening::match_on_map(root, map, Country::Russia, 10);
            snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
            assert_eq!(copy.sim.state_hash(), s.sim.state_hash());
            s = copy;
        }
        audio.finish().unwrap();
        let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
        let count = |name: &str| cues.lines().filter(|line| line.contains(name)).count();
        println!(
            "TARGET {loco:?} {} {} cues {}",
            weapon(slot),
            report(slot),
            count(report(slot))
        );
        assert_eq!(count(report(slot)), 2, "{cues}");
        assert_eq!(count(report(other)), 0, "{cues}");
    }
}
