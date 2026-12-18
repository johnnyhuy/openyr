use super::*;
use std::fs;
use yr_formats::audio::decode_wav;

fn levels(samples: &[i16], tick: u64) -> [i64; 2] {
    let begin = (tick as usize - 1) * 4410;
    samples.as_chunks::<2>().0[begin..begin + 4410]
        .iter()
        .fold([0i64; 2], |[l, r], [a, b]| {
            [l + i64::from(*a).abs(), r + i64::from(*b).abs()]
        })
}

fn repair_scene() -> Session {
    let mut s = session_with_rules(
        "[Structures]\n0=Neutral,GAPOWR,96,19,18,0,None,1,0,1,0,0,None,None,None,0,0\n",
        "[General]\nRepairStep=32\n[E1]\nEngineer=yes\nSight=10\n[GAPOWR]\nCapturable=yes\nRepairable=yes\n",
    );
    s.match_config.speed = yr_app::match_config::GameSpeed::Slow;
    s.sim.set_ai(None);
    let id = garrison::spawn(&mut s, "E1", 18, 18, Loco::Foot);
    s.step(&[Command::Engineer {
        id,
        building: 1,
        action: EngineerAction::Capture,
    }]);
    assert_eq!(s.sim.buildings()[0].owner, OWNER_PLAYER);
    s.sim.drain_events();
    s
}

#[test]
fn engineer_replies_to_the_order_then_repairs_at_the_current_camera_position() {
    let mut s = repair_scene();
    let engineer = garrison::spawn(&mut s, "E1", 12, 18, Loco::Foot);
    let start = s.sim.tick();
    let dir = PreferenceDirectory::new();
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    boarding::prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(garrison::house_bank()));
    app.audio = Some(garrison::record_with_rules(
        &s,
        &dir,
        "BuildingRepairedSound=Door\n[E1]\nVoiceCapture=Ready\nVoiceEnter=Walk\n",
    ));
    app.session = Some(s);
    app.selected = [engineer].into();
    point_at(&mut app, 1, size);
    let mut arrival = None;
    for n in 1..=35 {
        if n == 6 {
            assert_eq!(app.cursor_kind(size), Kind::EngineerRepair);
            click(&mut app);
        }
        if n == 8 {
            let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            let mut loaded = repair_scene();
            snapshot::restore(&mut loaded, &bytes).unwrap();
            assert!(loaded.sim.buildings()[0].hp < 100);
            app.session = Some(loaded);
            app.view.cam_x += 100.;
            app.selected = [1].into();
            app.pointer.inside = false;
        }
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        if s.sim.buildings()[0].hp == 100 {
            arrival.get_or_insert(n);
        }
        capture(&app, &format!("engineer-job-{n:02}"));
    }
    let arrival = arrival.unwrap();
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let wav = fs::read(dir.0.join("audio.wav")).unwrap();
    let pcm = decode_wav(&wav).unwrap();
    let [l, r] = levels(&pcm.samples, 6);
    assert!(l > 0 && l == r);
    let [l, r] = levels(&pcm.samples, arrival);
    assert!(l > r && r > 0, "{log} at {arrival}, {l} {r}");
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [
            format!("{}\tResponse\tReady\tinside", start + 5),
            format!("{}\tEffect\tDoor\tclick", start + arrival)
        ]
    );
    if let Some(out) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
        fs::write(out.join("engineer-job.wav"), wav).unwrap();
        fs::write(out.join("engineer-job.tsv"), log).unwrap();
    }
}

#[test]
fn wrench_clicks_only_on_accepted_toggles_and_announces_only_starts() {
    let s = repair_scene();
    let start = s.sim.tick();
    let enable = s.repair(1).unwrap();
    let cancel = Command::Repair { id: 1, spec: None };
    let dir = PreferenceDirectory::new();
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    boarding::prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(garrison::house_bank()));
    app.audio = Some(garrison::record_with_rules(
        &s,
        &dir,
        "GenericClick=Walk\nBuildingRepairedSound=Door\n",
    ));
    app.session = Some(s);
    app.selected = [1].into();
    point_at(&mut app, 1, size);
    app.pointer.inside = false;
    app.view.cam_x -= 100.;
    for n in 1..=45 {
        match n {
            5 | 6 | 22 | 44 => app.pending.push(enable),
            11 | 12 => app.pending.push(cancel),
            25 => {
                let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
                let mut loaded = repair_scene();
                snapshot::restore(&mut loaded, &bytes).unwrap();
                assert!(loaded.sim.repairing(1));
                app.session = Some(loaded);
            }
            _ => {}
        }
        app.tick_session();
        capture(&app, &format!("wrench-{n:02}"));
    }
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.buildings()[0].hp, 100);
    assert!(!s.sim.repairing(1));
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let click = |n: u64| format!("{}\tEffect\tWalk\toutside", start + n);
    let voice = |n: u64| format!("{}\tEva\tEVA_Repairing\tinside", start + n);
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [click(5), voice(5), click(11), click(22), voice(22)]
    );
    let wav = fs::read(dir.0.join("audio.wav")).unwrap();
    let pcm = decode_wav(&wav).unwrap();
    let [l, r] = levels(&pcm.samples, 11);
    assert!(r > l && l > 0);
    assert!(pcm.samples[24 * 4410 * 2..].iter().all(|&x| x == 0));
    if let Some(out) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
        fs::write(out.join("wrench.wav"), wav).unwrap();
        fs::write(out.join("wrench.tsv"), log).unwrap();
    }
}

// Damage the yard in a validated fixture so each faction uses its trained engineer.
pub(super) fn repair_base(root: &str, id: u32, kind: &str, s: &mut Session) {
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::ConstructionYard)
        .unwrap()
        .id;
    let bytes = s.sim.save_bytes().unwrap();
    let mut state: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    let b = state["buildings"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|b| b["id"] == yard)
        .unwrap();
    b["hp"] = (b["max_hp"].as_i64().unwrap() / 2).into();
    let mut bytes = bytes[..12].to_vec();
    bytes.extend(serde_json::to_vec(&state).unwrap());
    s.sim = yr_sim::Sim::from_save_bytes(&bytes).unwrap();
    // Leave the production cues and credit counter out of the repair recording.
    for _ in 0..30 {
        s.step(&[]);
    }
    s.sim.drain_events();
    let temp = PreferenceDirectory::new();
    let proof = std::env::var_os("OPENYR_REPAIR_PRIVATE").map(|out| PathBuf::from(out).join(kind));
    let out = proof.as_ref().unwrap_or(&temp.0);
    fs::create_dir_all(out).unwrap();
    let mut audio =
        yr_app::audio::AudioScene::capture(root, MAP, s, out.to_str().unwrap()).unwrap();
    let order = Command::Engineer {
        id,
        building: yard,
        action: EngineerAction::Repair,
    };
    let start = s.sim.tick();
    audio.set_volumes([0, 10, 0]);
    audio.commands(s, &[order]);
    for i in 0..600 {
        s.step(if i == 0 {
            std::slice::from_ref(&order)
        } else {
            &[]
        });
        let events = s.sim.drain_events();
        audio.update(s, &events);
        if i == 0 && proof.is_some() {
            snapshot::save(s, &out.join("start.oyrsave")).unwrap();
        }
        if !s.sim.units().iter().any(|u| u.id == id) {
            break;
        }
    }
    let b = s.sim.buildings().iter().find(|b| b.id == yard).unwrap();
    assert_eq!(b.hp, b.max_hp, "{kind}");
    let arrival = s.sim.tick();
    if proof.is_some() {
        // Keep the tail of the effect, including arrivals on the first step.
        while s.sim.tick() < start + 240 {
            s.step(&[]);
            let events = s.sim.drain_events();
            audio.update(s, &events);
        }
    }
    audio.finish().unwrap();
    let log = fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    let response = match kind {
        "ENGINEER" => "EngAllAttackCommand",
        "SENGINEER" => "EngSovAttackCommand",
        "YENGINEER" => "EngYuriCapture",
        _ => unreachable!(),
    };
    assert!(
        log.contains(&format!("{start}\tResponse\t{response}\t")),
        "{log}"
    );
    assert!(
        log.contains(&format!("{arrival}\tEffect\tBuildingRepaired\turepair")),
        "{log}"
    );
    assert!(!log.contains("EVA_Repairing"), "{log}");
    eprintln!("{kind} repair order tick {start}, arrival tick {arrival}");
}
