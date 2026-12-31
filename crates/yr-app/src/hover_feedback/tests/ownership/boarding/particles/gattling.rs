use super::*;

/// The installed stages end at 200 and 400 with a reload of 16 on the ground.
/// In the air the reload drops to 8 and then 4. No faction list offers the
/// tank yet, so the match has to get the type from its map.
#[test]
fn retail_gattling_tank_changes_its_report_with_the_stage() {
    use yr_sim::{Event, WeaponSpec};
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let plain = "XMP29U2.MAP";
    let s = mobile_opening::match_on_map(root, plain, Country::Yuri, 10);
    assert!(!s.kinds.iter().any(|k| k == "YTNK") && !s.sim.spins_gattlings());
    let (x, y) = clear_boarding_area(&s);
    let scratch = crate::menu_flow::Scratch::new();
    let map = scratch.0.join("TANK.MAP");
    let mut text = String::from_utf8_lossy(fs.read(plain).unwrap()).into_owned();
    text.push_str(&format!(
        "\n[Units]\n9999=Neutral,YTNK,256,{x},{},64\n",
        y + 2
    ));
    std::fs::write(&map, text).unwrap();
    let map = map.to_str().unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
    let start = || {
        let mut s = mobile_opening::match_on_map(root, map, Country::Yuri, 10);
        s.sim.set_ai(None);
        s
    };
    let steps = |from: u64, to, by| (from..to).step_by(by).collect::<Vec<_>>();
    for (loco, expected) in [
        (
            Loco::Track,
            [steps(1, 209, 16), steps(209, 401, 16), steps(401, 421, 16)],
        ),
        (
            Loco::Fly,
            [steps(1, 209, 16), steps(209, 401, 8), steps(401, 421, 4)],
        ),
    ] {
        let mut s = start();
        assert!(s.sim.spins_gattlings());
        let kind = s.kinds.iter().position(|k| k == "YTNK").unwrap() as u16;
        let tank = s.sim.next_id_peek();
        let target = tank + 1;
        let spawn = |x, loco, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco,
            speed: Fix::ZERO,
            hp: 100_000,
            armor: 0,
            weapon,
        };
        s.step(&[
            spawn(
                x - 2,
                Loco::Track,
                WeaponSpec::trigger(&rules, "AGGattling"),
            ),
            Command::AssignOwner {
                id: tank,
                owner: OWNER_PLAYER,
            },
            spawn(x + 1, loco, None),
        ]);
        s.sim.drain_events();
        let capture = crate::menu_flow::Scratch::new();
        let mut audio =
            yr_app::audio::AudioScene::capture(root, map, &s, capture.0.to_str().unwrap()).unwrap();
        let mut fired = [vec![], vec![], vec![]];
        for tick in 1..=420 {
            let order = Command::Attack { id: tank, target };
            s.step(if tick == 1 {
                std::slice::from_ref(&order)
            } else {
                &[]
            });
            let events = s.sim.drain_events();
            audio.update(&s, &events);
            for e in &events {
                if let Event::Fired {
                    shooter,
                    mode: Some(mode),
                    ..
                } = *e
                {
                    assert_eq!((shooter, mode % 2 == 1), (tank, loco == Loco::Fly));
                    fired[usize::from(mode / 2)].push(tick);
                }
            }
            // Resume on the last tick of a stage, during its flash.
            if tick == 200 || tick == 401 {
                let mut copy = start();
                snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
                assert_eq!(copy.sim.state_hash(), s.sim.state_hash());
                s = copy;
            }
        }
        assert_eq!(fired, expected, "{loco:?}");
        audio.finish().unwrap();
        let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
        let heard: Vec<_> = (cues.lines())
            .filter_map(|line| line.split("\tGattlingGunAttackLoop").nth(1)?.chars().next())
            .collect();
        let named: Vec<_> = (['1', '2', '3'].into_iter().zip(&expected))
            .flat_map(|(n, ticks)| vec![n; ticks.len()])
            .collect();
        assert_eq!(heard, named, "{cues}");
    }
}
