use super::*;
use std::fs;
use yr_formats::audio::decode_wav;

fn shot(s: &Session, host: u32, left: i64, speed: Fix) -> [Command; 3] {
    let mut orders = red_health_hit(s, host);
    let Command::Spawn {
        weapon: Some(hit), ..
    } = &mut orders[0]
    else {
        unreachable!()
    };
    hit.damage = s.sim.buildings().iter().find(|b| b.id == host).unwrap().hp - left;
    hit.rof_ticks = 600;
    hit.projectile_speed = speed;
    orders
}

#[test]
fn two_damage_sounds_follow_the_office_and_only_red_announces_the_exit() {
    let (mut s, _) = full_office();
    s.match_config.speed = yr_app::match_config::GameSpeed::Slow;
    s.sim.drain_events();
    let start = s.sim.tick();
    let max = s.sim.buildings()[0].max_hp;
    let dir = PreferenceDirectory::new();
    let mut app = office_scene();
    app.audio = Some(entry_audio::record_with_rules(
        &s,
        &dir,
        "BuildingDamageSound=Door\n",
    ));
    app.session = Some(s);
    app.selected = [HOST].into();
    point_at(&mut app, HOST, SIZE);
    app.pointer.inside = false;
    app.view.cam_x += 72.;
    for n in 0..=60 {
        if n == 26 {
            app.view.cam_x -= 144.;
        }
        if let Some(hp) = match n {
            10 => Some(max / 2),
            22 => Some(max / 2 - 1),
            36 => Some(max / 4),
            _ => None,
        } {
            let session = app.session.as_ref().unwrap();
            let source = session.sim.next_id_peek();
            app.pending.extend(shot(session, HOST, hp, Fix::ZERO));
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.sim.buildings()[0].hp, hp);
            assert_eq!(s.sim.occupants(HOST).is_empty(), n == 36);
            app.pending.push(Command::Remove { id: source });
        } else if n != 0 {
            app.tick_session();
        }
        capture(&app, &format!("hit-{n:02}"));
    }
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let red = start + 36;
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [
            format!("{}\tEffect\tDoor\tclick", start + 10),
            format!("{red}\tEva\tEVA_StructureAbandoned\toutside"),
            format!("{red}\tEffect\tDoor\tclick"),
        ]
    );
    let data = fs::read(dir.0.join("audio.wav")).unwrap();
    let pcm = decode_wav(&data).unwrap();
    assert_eq!((pcm.channels, pcm.sample_rate), (2, 44100));
    let energy = |n: usize| {
        pcm.samples.as_chunks::<2>().0[(n - 1) * 4410..n * 4410]
            .iter()
            .fold([0i64; 2], |[l, r], [a, b]| {
                [l + i64::from(*a).pow(2), r + i64::from(*b).pow(2)]
            })
    };
    let [l, r] = energy(10);
    assert!(l > r && r > 0);
    assert_eq!(energy(22), [0; 2]);
    let [l, r] = energy(36);
    assert!(r > l && l > 0);
    if let Some(out) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
        fs::write(out.join("impact.wav"), data).unwrap();
        fs::write(out.join("impact.tsv"), log).unwrap();
    }
}

#[test]
fn retail_red_health_hit_survives_a_save_in_flight() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    let start = || {
        super::super::super::mobile_opening::match_on_map_with_seed(
            root,
            map,
            Country::America,
            0,
            42,
        )
    };
    let mut s = start();
    let office = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.cell == (70, 37))
        .unwrap();
    let host = office.id;
    let max = office.max_hp;
    for _ in 0..120 {
        s.step(&[]);
    }
    for _ in 0..2 {
        let id = spawn(&mut s, "E1", 70, 36, Loco::Foot);
        s.step(&[Command::EnterBuilding { id, building: host }]);
    }
    let first = s.sim.next_id_peek();
    s.step(&shot(&s, host, max / 2, Fix::ZERO));
    s.step(&[Command::Remove { id: first }]);
    let red = s.sim.condition_red().mul_int(max);
    s.step(&shot(&s, host, red, Fix::from_raw(32)));
    s.sim.drain_events();
    assert_eq!(s.sim.occupants(host).len(), 2);
    let before = s.sim.tick();
    let bytes = snapshot::encode(&s).unwrap();
    let mut copy = start();
    snapshot::restore(&mut copy, &bytes).unwrap();
    let folder = std::env::var_os("OPENYR_DAMAGE_PRIVATE").map(PathBuf::from);
    if let Some(out) = &folder {
        fs::create_dir_all(out).unwrap();
        fs::write(out.join("flight.oyrsave"), &bytes).unwrap();
    }
    let mut logs = Vec::new();
    for session in [&mut s, &mut copy] {
        let temp = PreferenceDirectory::new();
        let mut scene =
            yr_app::audio::AudioScene::capture(root, map, session, temp.0.to_str().unwrap())
                .unwrap();
        let mut exit = None;
        for _ in 0..64 {
            session.step(&[]);
            let events = session.sim.drain_events();
            scene.update(session, &events);
            if session.sim.occupants(host).is_empty() {
                exit.get_or_insert(session.sim.tick());
            }
        }
        scene.finish().unwrap();
        let log = fs::read_to_string(temp.0.join("audio-cues.tsv")).unwrap();
        let tick = exit.unwrap();
        for cue in ["Effect\tBuildingDamaged", "Eva\tEVA_StructureAbandoned"] {
            assert_eq!(log.matches(cue).count(), 1, "{log}");
            assert!(log.contains(&format!("{tick}\t{cue}\t")), "{log}");
        }
        logs.push(log);
        println!(
            "Office shot saved on tick {before}, exit on tick {tick}, end tick {}",
            session.sim.tick()
        );
    }
    assert_eq!(logs[0], logs[1]);
    assert!(snapshot::encode(&s).unwrap() == snapshot::encode(&copy).unwrap());
}

#[test]
fn custom_limits_apply_to_visible_hits_without_replaying_hidden_ones() {
    let rules = "ConditionYellow=62.5%\nConditionRed=37.5%\nBuildingDamageSound=Door\n";
    let mut s = session_with_rules(
        "[Structures]\n0=Neutral,GAPOWR,256,19,18,0\n",
        &format!("[AudioVisual]\n{rules}[E1]\nOccupier=yes\n[GAPOWR]\nTechLevel=-1\nCanBeOccupied=yes\nMaxNumberOccupants=2\n"),
    );
    s.explored_terrain_fog = true;
    s.sim.set_ai(None);
    s.sim.enable_exploration(vec![3; s.kinds.len()]);
    let dir = PreferenceDirectory::new();
    let mut audio = entry_audio::record_with_rules(&s, &dir, rules);
    let hit = |before, after| yr_sim::Event::BuildingDamaged {
        target: HOST,
        before,
        after,
        max_hp: 11,
    };
    assert!(!s.sight().building(&s.sim.buildings()[0]));
    audio.update(&s, &[hit(7, 6)]);
    spawn(&mut s, "E1", 20, 18, Loco::Foot);
    assert!(s.sight().building(&s.sim.buildings()[0]));
    audio.update(&s, &[]);
    // Both thresholds round down. A hit through both still sounds only once.
    for event in [hit(7, 6), hit(6, 5), hit(5, 4), hit(4, 3), hit(11, 1)] {
        s.step(&[]);
        audio.update(&s, &[event]);
    }
    audio.finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let end = s.sim.tick();
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [end - 4, end - 2, end].map(|tick| format!("{tick}\tEffect\tDoor\tclick"))
    );
}
