use super::*;
use std::fs;

#[test]
fn group_click_uses_one_reply_then_captures_and_repairs_in_arrival_order() {
    let mut s = fixture("yes");
    s.sim.set_ai(None);
    s.match_config.speed = yr_app::match_config::GameSpeed::Slow;
    let [spare, first, second] = [(11, 17), (16, 18), (14, 20)]
        .map(|(x, y)| garrison::spawn(&mut s, "E1", x, y, Loco::Foot));
    let tank = garrison::spawn(&mut s, "MTNK", 17, 16, Loco::Track);
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    boarding::prepare_scene(&mut app);
    app.view.zoom = 1.;
    app.sprites = Some(std::cell::RefCell::new(garrison::house_with_courier()));
    let dir = PreferenceDirectory::new();
    app.audio = Some(garrison::record_with_rules(
        &s,
        &dir,
        "BuildingRepairedSound=Door\n[E1]\nVoiceCapture=Ready\n",
    ));
    let start = s.sim.tick();
    let credits = s.sim.credits();
    let damage = s.sim.buildings()[0].hp;
    app.session = Some(s);
    app.selected = [first, second, spare, tank].into();
    point_at(&mut app, 1, size);
    let mut captured = None;
    let mut repaired = None;
    for n in 1..=55 {
        if n == 6 {
            assert_eq!(app.cursor_kind(size), Kind::Enter);
            click(&mut app);
            assert_eq!(
                app.pending,
                [spare, first, second].map(|id| Command::Engineer {
                    id,
                    building: 1,
                    action: EngineerAction::Capture,
                })
            );
        }
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let b = &s.sim.buildings()[0];
        assert_eq!(s.sim.credits(), credits);
        if captured.is_none() && b.owner == OWNER_PLAYER {
            assert_eq!(app.selected, [spare, second, tank].into());
            assert_eq!(b.hp, damage);
            assert_eq!(app.cursor_kind(size), Kind::EngineerRepair);
            captured = Some(s.sim.tick());
            let bytes = snapshot::encode(s).unwrap();
            let mut loaded = fixture("yes");
            loaded.match_config.speed = yr_app::match_config::GameSpeed::Slow;
            snapshot::restore(&mut loaded, &bytes).unwrap();
            assert_eq!(snapshot::encode(&loaded).unwrap(), bytes);
            app.session = Some(loaded);
        } else if repaired.is_none() && b.hp == b.max_hp {
            assert_eq!(app.selected, [spare, tank].into());
            assert_eq!(app.cursor_kind(size), Kind::NoRepair);
            assert!(s
                .sim
                .units()
                .iter()
                .any(|u| u.id == spare && u.target.is_some()));
            repaired = Some(s.sim.tick());
        }
        capture(&app, &format!("engineers-{n:02}"));
    }
    let (captured, repaired) = (captured.unwrap(), repaired.unwrap());
    assert!(captured < repaired);
    assert_eq!(app.selected, [spare, tank].into());
    let s = app.session.as_ref().unwrap();
    let worker = s.sim.units().iter().find(|u| u.id == spare).unwrap();
    assert!(worker.target.is_none() && worker.x.to_int_floor() >= 18);
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [
            format!("{}\tResponse\tReady\tinside", start + 5),
            format!("{captured}\tEva\tEVA_BuildingCaptured\toutside"),
            format!("{repaired}\tEffect\tDoor\tclick")
        ]
    );
    if let Some(out) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
        fs::copy(dir.0.join("audio.wav"), out.join("engineers.wav")).unwrap();
        fs::write(out.join("engineers.tsv"), log).unwrap();
    }
}

pub(super) fn damaged_derrick(root: &str, trained: &yr_sim::Unit) {
    let mut s = skirmish(root, Country::America);
    let site = oil_site(&s);
    damage(&mut s, site.id);
    let [spare, second, first] = [9, 6, 3].map(|d| stage_engineer(&mut s, trained, &site, d));
    let mut app = new_app(root.to_owned(), MAP.into(), 1);
    let size = app.frame_size;
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    let proof = std::env::var_os("OPENYR_ENGINEER_GROUP_PRIVATE").map(PathBuf::from);
    let temp = PreferenceDirectory::new();
    let out = proof.as_ref().unwrap_or(&temp.0);
    fs::create_dir_all(out).unwrap();
    if proof.is_some() {
        app.sprites = load_sprites(root, MAP);
        app.boundary_masks = yr_render::load_boundary_masks(root);
    }
    let mut audio =
        yr_app::audio::AudioScene::capture(root, MAP, &s, out.to_str().unwrap()).unwrap();
    audio.set_volumes([0, 10, 10]);
    app.audio = Some(audio);
    let start = s.sim.tick();
    let money = s.sim.credits();
    app.session = Some(s);
    app.selected = [first, second, spare].into();
    point_at(&mut app, site.id, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    click(&mut app);
    assert_eq!(app.pending.len(), 3);
    let mut captured = None;
    let mut repaired = None;
    for i in 0..240 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let b = s.sim.buildings().iter().find(|b| b.id == site.id).unwrap();
        if b.owner == OWNER_PLAYER && captured.is_none() {
            assert_eq!(app.selected, [spare, second].into());
            assert_eq!(b.hp, b.max_hp / 2);
            assert_eq!(s.sim.credits(), money + 1000);
            captured = Some(tick);
        }
        if b.hp == b.max_hp && repaired.is_none() {
            assert_eq!(app.selected, [spare].into());
            assert_eq!(s.sim.credits(), money + 1000);
            repaired = Some(tick);
        }
        if let Some(out) = &proof {
            if i == 0 {
                snapshot::save(s, &out.join("start.oyrsave")).unwrap();
            }
            if i % 3 == 0 {
                let (w, h) = size;
                let mut pixels = vec![0; (w * h * 4) as usize];
                app.compose(&mut pixels, w, h);
                fs::write(
                    out.join(format!("tick-{tick:05}.png")),
                    yr_render::png::encode_rgba(w, h, &pixels),
                )
                .unwrap();
            }
        } else if repaired.is_some() {
            break;
        }
    }
    app.audio.take().unwrap().finish().unwrap();
    let (captured, repaired) = (captured.unwrap(), repaired.unwrap());
    let cues = fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    let relevant: Vec<_> = cues
        .lines()
        .filter(|l| {
            l.contains("\tResponse\t")
                || l.contains("Captured\t")
                || l.contains("\tBuildingRepaired\t")
        })
        .collect();
    assert_eq!(relevant.len(), 3, "{cues}");
    assert!(
        relevant[0].starts_with(&format!("{start}\tResponse\tEngAllAttackCommand\t")),
        "{cues}"
    );
    assert!(
        relevant[1].starts_with(&format!("{captured}\tEva\tEVA_OilRefineryCaptured\t")),
        "{cues}"
    );
    assert_eq!(
        relevant[2],
        format!("{repaired}\tEffect\tBuildingRepaired\turepair")
    );
    eprintln!("Group order tick {start}, capture tick {captured}, repair tick {repaired}");
}
