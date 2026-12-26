use super::super::map_unit_lifetime::Fixture;
use super::*;
use yr_app::audio::AudioScene;
use yr_sim::terrain::Loco;

const SIZE: (u32, u32) = (640, 480);

fn move_order() -> (Fixture, App, u32) {
    let dir = rollout::garage();
    let root = dir.0.to_str().unwrap();
    for (file, extra) in [
        ("ARTMD.INI", "Voxel=yes"),
        ("RULESMD.INI", "ROT=5\nVoiceMove=Reply\nMoveSound=Start"),
    ] {
        let path = dir.0.join(file);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path, text.replace("[AMCV]", &format!("[AMCV]\n{extra}"))).unwrap();
    }
    fs::copy(dir.0.join("MTNK.VXL"), dir.0.join("AMCV.VXL")).unwrap();
    let mut s = rollout::start(root);
    let id = s.sim.units()[0].id;
    s.step(&[
        Command::SetMapUnitFacing { id, facing: 128 },
        s.deploy(id).unwrap(),
    ]);
    for _ in 0..18 {
        s.step(&[]);
    }
    let yard = &s.sim.buildings()[0];
    assert_eq!(s.construction_frame(yard), None);
    let id = yard.id;
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.frame_size = SIZE;
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.sprites = load_sprites(root, MAP);
    app.install_session(s);
    app.selected = [id].into();
    point_cell(&mut app, (18.5, 21.5), SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::Move);
    click(&mut app);
    assert!(matches!(
        &app.pending[..],
        [Command::Undeploy {
            destination: Some((18, 21)),
            ..
        }]
    ));
    app.invalidate_pointer();
    app.order_feedback.clear();
    app.center_world_at((20., 21.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    (dir, app, id)
}

fn draw(app: &App) -> Vec<u8> {
    let mut pixels = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut pixels, SIZE.0, SIZE.1);
    pixels
}

#[test]
fn packing_yard_keeps_its_footprint_and_click_targets_until_the_vehicle_turns() {
    let (dir, mut app, yard) = move_order();
    let (_other, mut resumed, _) = move_order();
    resumed.pending.clear();
    let proof = std::env::var_os("OPENYR_PACKING_PROOF").map(PathBuf::from);
    if let Some(out) = &proof {
        let fixture = out.join("fixture");
        fs::create_dir_all(&fixture).unwrap();
        for entry in fs::read_dir(&dir.0).unwrap() {
            let file = entry.unwrap();
            fs::copy(file.path(), fixture.join(file.file_name())).unwrap();
        }
    }
    for step in 0..=36 {
        if step != 0 {
            app.tick_session();
        }
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let pixels = draw(&app);
        if let Some(dir) = &proof {
            if matches!(step, 1 | 8 | 36) {
                snapshot::save(s, &dir.join(format!("tick-{tick}.oyrsave"))).unwrap();
            }
            fs::write(
                dir.join(format!("{step:02}.png")),
                yr_render::png::encode_rgba(SIZE.0, SIZE.1, &pixels),
            )
            .unwrap();
        }
        let b = s.sim.buildings().iter().find(|b| b.id == yard);
        let frame = b.and_then(|b| s.construction_frame(b));
        let vehicle = s.sim.units().iter().find(|u| u.owner == OWNER_PLAYER);
        let free = s.sim.terrain().unwrap().passable(Loco::Track, 21, 21);
        assert_eq!(b.is_some(), step <= 18, "tick {tick} yard presence");
        assert_eq!(free, step > 18, "tick {tick} footprint");
        assert_eq!(
            frame,
            (1..=18).contains(&step).then(|| (18 - step) / 3),
            "tick {tick}"
        );
        assert_eq!(vehicle.is_some(), step > 18, "tick {tick} vehicle presence");
        if step == 19 {
            assert!(vehicle.unwrap().steering());
        }
        let selected = vehicle.map_or(yard, |u| u.id);
        assert_eq!(app.selected, [selected].into(), "tick {tick} selection");
        let hits = app.object_hits.borrow();
        assert!(hits.ids().contains(&selected), "tick {tick} pick map");
        if step == 8 {
            snapshot::restore(
                resumed.session.as_mut().unwrap(),
                &snapshot::encode(s).unwrap(),
            )
            .unwrap();
        } else if step > 8 {
            resumed.tick_session();
        }
        if step >= 8 {
            let other = resumed.session.as_ref().unwrap();
            assert_eq!(s.sim.state_hash(), other.sim.state_hash(), "tick {tick}");
            assert_eq!(app.selected, resumed.selected);
            assert!(pixels == draw(&resumed), "tick {tick} RGBA");
            assert!(
                hits.ids() == resumed.object_hits.borrow().ids(),
                "tick {tick} picks"
            );
        }
        if step <= 1 || step == 18 || step == 19 || step == 36 {
            println!("step {step} tick {tick} frame {frame:?} free {free} selected {selected}");
        }
    }
}

#[test]
fn packing_replies_at_the_order_and_starts_the_engine_once_after_reload() {
    use yr_formats::audio::{encode_wav, Pcm};
    let (dir, mut app, _) = move_order();
    let root = dir.0.to_str().unwrap();
    fs::write(
        dir.0.join("SOUNDMD.INI"),
        "[Reply]\nSounds=voice\n[Start]\nSounds=engine",
    )
    .unwrap();
    for (file, level) in [("voice.wav", 1000), ("engine.wav", 2000)] {
        let wav = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![level; 256],
        })
        .unwrap();
        fs::write(dir.0.join(file), wav).unwrap();
    }
    let capture = |s: &Session, dir: &PreferenceDirectory| {
        AudioScene::capture(root, MAP, s, dir.0.to_str().unwrap()).unwrap()
    };
    let first = PreferenceDirectory::new();
    let second = PreferenceDirectory::new();
    app.audio = Some(capture(app.session.as_ref().unwrap(), &first));
    for _ in 0..8 {
        app.tick_session();
    }
    app.audio.take().unwrap().finish().unwrap();
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut resumed = rollout::start(root);
    snapshot::restore(&mut resumed, &saved).unwrap();
    app.audio = Some(capture(&resumed, &second));
    app.session = Some(resumed);
    for _ in 0..36 {
        app.tick_session();
    }
    app.audio.take().unwrap().finish().unwrap();
    for (dir, expected) in [
        (first, "21\tResponse\tReply\tvoice"),
        (second, "39\tEffect\tStart\tengine"),
    ] {
        let cues = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let movement: Vec<_> = cues
            .lines()
            .filter(|l| l.contains("\tReply\t") || l.contains("\tStart\t"))
            .collect();
        assert_eq!(movement, [expected], "{cues}");
    }
}

#[test]
fn stop_cancels_a_packing_yard_and_resumes_paid_work() {
    let (_dir, mut app, id) = move_order();
    let s = app.session.as_mut().unwrap();
    let slot = s.buildables.iter().position(|b| b.id == "GAWEAP").unwrap();
    let mut order = s.produce(slot).unwrap();
    let Command::Produce { ticks, .. } = &mut order else {
        unreachable!()
    };
    *ticks = 60;
    s.step(&[order]);
    let work = s.sim.production()[0];
    assert!(work.paid > 0);
    for _ in 0..6 {
        app.tick_session();
        assert_eq!(app.session.as_ref().unwrap().sim.production(), &[work]);
    }
    point_cell(&mut app, (23.5, 21.5), SIZE);
    click(&mut app);
    assert!(matches!(
        app.pending.as_slice(),
        [Command::Undeploy {
            destination: Some((23, 21)),
            ..
        }]
    ));
    press_key(&mut app, KeyCode::KeyS);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(app.selected, [id].into());
    let b = s
        .sim
        .production_host(OWNER_PLAYER, Role::ConstructionYard)
        .unwrap();
    assert!(b.packing.is_none());
    assert_eq!(s.construction_frame(b), None);
    assert!(s.sim.production()[0].progress > work.progress);
    press_key(&mut app, KeyCode::KeyD);
    for _ in 0..18 {
        app.tick_session();
        assert_eq!(app.selected, [id].into());
    }
    app.tick_session();
    let u = &app.session.as_ref().unwrap().sim.units()[0];
    assert!(u.target.is_none() && !u.steering());
    assert_eq!(app.selected, [u.id].into());
}
