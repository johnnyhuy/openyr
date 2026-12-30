use super::*;
use yr_app::snapshot;
use yr_sim::{terrain::Loco, OWNER_PLAYER};

pub(super) fn bank() -> yr_render::sprites::SpriteBank {
    // A small courier with a raised hand in one gesture and a red cap in the other.
    let mut palette = vec![0u8; 768];
    for (i, rgb) in [
        [4, 8, 12],
        [59, 44, 24],
        [18, 45, 49],
        [55, 20, 8],
        [52, 62, 61],
    ]
    .into_iter()
    .enumerate()
    {
        palette[(i + 1) * 3..(i + 2) * 3].copy_from_slice(&rgb);
    }
    let sheet = courier_sheet();
    let fs=AssetFs::from_files(vec![
        ("UNITTEM.PAL".into(),palette.clone()),("ISOTEM.PAL".into(),palette),
        ("E1.SHP".into(),sheet),
        ("RULESMD.INI".into(),b"[InfantryTypes]\n0=E1\n[E1]\nStrength=100\n".to_vec()),
        ("ARTMD.INI".into(),b"[E1]\nSequence=Courier\n[Courier]\nReady=0,1,0\nWalk=1,1,0\nIdle1=2,1,0\nIdle2=3,1,0\n".to_vec())
    ]);
    let map=MapFile::parse("[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n").unwrap();
    yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(fs, &map, &|| false).unwrap()
}

pub(super) fn courier_sheet() -> Vec<u8> {
    let mut sheet = map_unit_lifetime::shp(4);
    for (i, frame) in sheet[8 + 24 * 8..]
        .as_chunks_mut::<81>()
        .0
        .iter_mut()
        .take(4)
        .enumerate()
    {
        let body = [
            b"000111000",
            b"001333100",
            b"001222100",
            b"000121000",
            b"001333100",
            b"012353210",
            b"001333100",
            b"001101100",
            b"001101100",
        ];
        for (p, b) in frame.iter_mut().zip(body.into_iter().flatten()) {
            *p = *b - b'0';
        }
        if i == 1 {
            frame[65] = 0;
            frame[64] = 1;
        }
        if i == 2 {
            frame[12..15].fill(4);
        }
        if i == 3 {
            frame[52] = 0;
            frame[43] = 3;
            frame[34] = 2;
            frame[25] = 2;
        }
    }
    sheet
}

fn fixture() -> Session {
    let mut s = session();
    s.sim.set_ai(None);
    s
}

fn resume(s: &Session) -> Session {
    let bytes = snapshot::encode(s).unwrap();
    let mut loaded = fixture();
    snapshot::restore(&mut loaded, &bytes).unwrap();
    assert_eq!(loaded.sim.state_hash(), s.sim.state_hash());
    assert!(snapshot::encode(&loaded).unwrap() == bytes);
    loaded
}

fn view(s: Session, unit: u32) -> App {
    let size = (640, 480);
    let (mut app, _, _) = scene(size);
    app.selected.clear();
    app.map.as_mut().unwrap().rgba = [35, 52, 60, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(bank()));
    app.session = Some(s);
    point_at(&mut app, unit, size);
    app.invalidate_pointer();
    app
}

fn pixels(app: &App, unit: u32, name: &str) -> Vec<u8> {
    let (w, h) = app.frame_size;
    let mut frame = vec![0; (w * h * 4) as usize];
    app.compose(&mut frame, w, h);
    capture(app, name);
    let s = app.session.as_ref().unwrap();
    eprintln!("{name} tick {} {:?}", s.sim.tick(), s.animations.get(unit));
    let cx = (w - SIDEBAR_W) / 2;
    let cy = h / 2;
    (cy - 6..=cy + 6)
        .flat_map(|y| {
            let start = ((y * w + cx - 6) * 4) as usize;
            frame[start..start + 13 * 4].iter().copied()
        })
        .collect()
}

#[test]
fn idle_reload_walk_stop_and_both_gestures_match_the_uninterrupted_compositor() {
    let mut live = fixture();
    let id = garrison::spawn(&mut live, "E1", 14, 16, Loco::Foot);
    live.step(&[Command::Move {
        id,
        x: Fix::from_int(22),
        y: Fix::from_int(16),
    }]);
    live.step(&[]);
    let walk = live.animations.get(id);
    assert!(walk.moving && walk.elapsed == 1, "{walk:?}");
    let mut mid = resume(&live);
    assert_eq!(mid.animations.get(id), walk);
    assert!(!mid.animations.present(0.5));
    for s in [&mut live, &mut mid] {
        s.step(&[Command::Stop { id }]);
        assert!(!s.animations.get(id).moving);
        assert_eq!(s.animations.get(id).elapsed, 0);
        for _ in 0..58 {
            s.step(&[]);
        }
    }
    let late = resume(&mid);
    let mut apps = [live, mid, late].map(|s| view(s, id));
    let mut samples = Vec::new();
    for age in 59..=181 {
        for app in &mut apps {
            app.tick_session();
        }
        if !matches!(age, 89 | 90 | 92 | 93 | 179 | 180 | 181) {
            continue;
        }
        let mut frames = Vec::new();
        for (i, app) in apps.iter().enumerate() {
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.animations.get(id).elapsed, age);
            assert_eq!(
                s.sim.state_hash(),
                apps[0].session.as_ref().unwrap().sim.state_hash()
            );
            frames.push(pixels(app, id, &format!("idle-{i}-{age}")));
        }
        assert!(
            frames[0] == frames[1] && frames[1] == frames[2],
            "different pose at {age}"
        );
        samples.push(frames.remove(0));
    }
    let [ready, wave, held, rest, stand, cap, end] = samples.as_slice() else {
        unreachable!()
    };
    assert!(ready != wave && wave == held && ready == rest && rest == stand);
    assert!(cap != ready && cap != wave && end == ready);
}

#[test]
fn idle_reload_shot_survives_first_redraw_and_dead_units_drop_out() {
    let mut live = fixture();
    let id = live.sim.next_id_peek();
    let kind = live.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    let target = id + 1;
    let unit = |x, weapon| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(15),
        loco: Loco::Foot,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon,
    };
    let shot = yr_sim::WeaponSpec {
        source: None,
        damage: 1,
        rof_ticks: 8,
        range: Fix::from_int(4),
        projectile_speed: Fix::ZERO,
        verses: [yr_rules::Decimal::ONE; 11],
    };
    live.step(&[
        unit(14, Some(shot)),
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    live.step(&[
        unit(16, None),
        Command::AssignOwner {
            id: target,
            owner: yr_sim::OWNER_ENEMY,
        },
        Command::Attack { id, target },
    ]);
    assert_eq!(live.animations.get(id).since_shot, Some(0));
    let mut restored = resume(&live);
    for _ in 0..10 {
        assert_eq!(live.animations.get(id), restored.animations.get(id));
        live.step(&[]);
        restored.step(&[]);
    }
    restored.step(&[Command::Remove { id }, Command::Remove { id: target }]);
    assert_eq!(restored.animations.get(id), Default::default());
    assert_ne!(snapshot::encode(&restored).unwrap()[8], 6);
}

#[test]
fn idle_reload_rejects_corrupt_history_before_replacing_match() {
    let mut live = fixture();
    let first = garrison::spawn(&mut live, "E1", 14, 16, Loco::Foot);
    garrison::spawn(&mut live, "E1", 16, 14, Loco::Foot);
    let vehicle = garrison::spawn(&mut live, "MTNK", 18, 14, Loco::Track);
    live.step(&[]);
    let bytes = snapshot::encode(&live).unwrap();
    assert_eq!(bytes[8], 6);
    assert_eq!(&bytes[38..42], &42u32.to_le_bytes());
    let mut old = fixture();
    let before = snapshot::encode(&old).unwrap();
    let mut reject = |bad: &[u8]| {
        assert!(snapshot::restore(&mut old, bad).is_err());
        assert!(snapshot::encode(&old).unwrap() == before);
    };
    for end in 37..84 {
        reject(&bytes[..end]);
    }
    for (pos, value) in [(37, 6), (46, 2), (47, 0), (47, 255), (55, 1)] {
        let mut bad = bytes.clone();
        bad[pos] = value;
        reject(&bad);
    }
    for (pos, value) in [
        (38, u32::MAX),
        (38, 0),
        (38, 41),
        (42, 0),
        (63, first),
        (63, vehicle),
        (63, u32::MAX),
    ] {
        let mut bad = bytes.clone();
        bad[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
        reject(&bad);
    }
}

#[test]
fn idle_reload_new_contact_never_interpolates_from_hidden_ground() {
    let mut s = fixture();
    s.sim.enable_exploration(vec![2; s.kinds.len()]);
    let kind = s.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    let spawn = |x, y| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(y),
        loco: Loco::Foot,
        speed: Fix::from_raw(40),
        hp: 100,
        armor: 0,
        weapon: None,
    };
    let rival = s.sim.next_id_peek();
    s.step(&[
        spawn(14, 16),
        Command::AssignOwner {
            id: rival,
            owner: yr_sim::OWNER_ENEMY,
        },
    ]);
    s.step(&[Command::Move {
        id: rival,
        x: Fix::from_int(20),
        y: Fix::from_int(16),
    }]);
    let mut loaded = resume(&s);
    for current in [&mut s, &mut loaded] {
        assert!(current.animations.get(rival).moving);
        assert!(current.sight().target_position(rival).is_none());
        let scout = current.sim.next_id_peek();
        current.step(&[
            spawn(14, 15),
            Command::AssignOwner {
                id: scout,
                owner: OWNER_PLAYER,
            },
        ]);
        let (x, y) = current.sight().target_position(rival).unwrap();
        current.animations.present(0.0);
        let u = current.sim.units().iter().find(|u| u.id == rival).unwrap();
        assert_eq!(
            current.animations.pose(u).0,
            (x.raw() as f32 / 256., y.raw() as f32 / 256.)
        );
    }
    assert_eq!(s.animations.get(rival), loaded.animations.get(rival));
}
