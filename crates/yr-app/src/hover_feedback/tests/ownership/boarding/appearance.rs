use super::*;
use map_unit_lifetime::voxel_part;

// A postal van with a flat rack and two interchangeable cargo boxes.
pub(in super::super) fn van_bank() -> yr_render::sprites::SpriteBank {
    van_bank_with("", Vec::new())
}

pub(super) fn van_bank_with(
    extra_rules: &str,
    files: Vec<(String, Vec<u8>)>,
) -> yr_render::sprites::SpriteBank {
    van_bank_with_art(extra_rules, "", files)
}

pub(in super::super) fn van_bank_with_art(
    extra_rules: &str,
    extra_art: &str,
    mut files: Vec<(String, Vec<u8>)>,
) -> yr_render::sprites::SpriteBank {
    let mut pal = vec![0u8; 768];
    for (i, rgb) in [
        [4, 8, 12],
        [59, 44, 24],
        [18, 45, 49],
        [55, 20, 8],
        [52, 62, 61],
        [63, 52, 21],
        [35, 24, 9],
        [17, 30, 36],
        [59, 33, 5],
        [9, 55, 48],
        [2, 32, 31],
        [61, 16, 16],
        [40, 8, 12],
        [63, 62, 48],
        [25, 48, 61],
    ]
    .into_iter()
    .enumerate()
    {
        pal[(i + 1) * 3..(i + 2) * 3].copy_from_slice(&rgb);
    }
    let van = voxel_part([32, 16, 15], [-16., -8., 0.], |x, y, z| {
        let edge = y.min(15 - y);
        let axle = x.abs_diff(6).min(x.abs_diff(25));
        match z {
            0..=6 if edge <= 3 && axle <= 3 && axle + z.abs_diff(3) <= 5 => {
                if axle + z.abs_diff(3) < 3 {
                    8
                } else {
                    1
                }
            }
            _ if edge == 0 => 0,
            3..=4 => 1,
            5 if x == 31 && edge <= 4 => 14,
            5..=7 => 9,
            8..=9 if x > 19 => 6,
            10..=12 if (21..30).contains(&x) => {
                if x == 21 || edge == 1 && x == 29 {
                    1
                } else {
                    3
                }
            }
            13..=14 if (21..30).contains(&x) && edge >= 2 => 6,
            _ => 0,
        }
    });
    let rack = voxel_part([18, 12, 2], [-15., -6., 8.], |_, y, z| {
        if z == 0 || y == 0 || y == 11 {
            8
        } else {
            0
        }
    });
    let parcel = voxel_part([18, 12, 11], [-15., -6., 8.], |x, _, z| {
        if (7..=10).contains(&x) || z == 5 {
            14
        } else if z == 10 {
            10
        } else {
            11
        }
    });
    let bag = voxel_part([14, 12, 15], [-13., -6., 8.], |x, y, z| {
        if z >= 11 {
            if (4..10).contains(&x) && (5..7).contains(&y) && (z == 14 || x == 4 || x == 9) {
                1
            } else {
                0
            }
        } else if (4..=5).contains(&x) || (8..=9).contains(&x) {
            6
        } else if z == 10 {
            12
        } else {
            13
        }
    });
    let rules = b"[VehicleTypes]\n0=MTNK\n[InfantryTypes]\n0=E1\n1=RUNNER\n\
        [MTNK]\nImage=VAN\nGunner=yes\nTurretCount=3\n\
        BoxTurretWeapon=7\nBoxTurretIndex=1\nBagTurretWeapon=3\nBagTurretIndex=2\n\
        [E1]\nIFVMode=7\n[RUNNER]\nIFVMode=3\n";
    let art = b"[BRIG]\nVoxel=yes\n[VAN]\nVoxel=yes\n[E1]\nSequence=Courier\n[RUNNER]\nSequence=Courier\n\
        [Courier]\nReady=0,1,0\nWalk=1,1,0\n";
    files.extend([
        ("UNITTEM.PAL".into(), pal.clone()),
        ("ISOTEM.PAL".into(), pal),
        ("VAN.VXL".into(), van),
        ("VANTUR.VXL".into(), rack),
        ("VANTUR1.VXL".into(), parcel),
        ("VANTUR2.VXL".into(), bag),
        ("E1.SHP".into(), idle_reload::courier_sheet()),
        ("RUNNER.SHP".into(), idle_reload::courier_sheet()),
        (
            "RULESMD.INI".into(),
            [rules.as_slice(), extra_rules.as_bytes()].concat(),
        ),
        (
            "ARTMD.INI".into(),
            [art.as_slice(), extra_art.as_bytes()].concat(),
        ),
    ]);
    let fs = AssetFs::from_files(files);
    let map = MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
        [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n",
    )
    .unwrap();
    yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(fs, &map, &|| false).unwrap()
}

fn delivery() -> Session {
    let mut s = session_with_rules(
        "",
        "[InfantryTypes]\n1=RUNNER\n[RUNNER]\nEngineer=yes\nSize=1\nOwner=Americans\n\
        Strength=100\nCost=100\nSpeed=4\nTechLevel=1\n[MTNK]\nPassengers=1\nSizeLimit=1\n[E1]\nSize=1\n",
    );
    s.sim.set_ai(None);
    s
}

pub(super) fn paint(app: &App) -> Vec<u8> {
    paint_at(app, Instant::now())
}

pub(super) fn compare_views(
    moving: &mut App,
    control: &mut App,
    id: u32,
    phase: f32,
) -> (Vec<u8>, Vec<u8>, usize, usize) {
    moving.session.as_mut().unwrap().present_motion(phase);
    control.session.as_mut().unwrap().present_motion(phase);
    let image = paint(moving);
    let reference = paint(control);
    let hits = moving.object_hits.borrow();
    assert!(hits.ids().contains(&id));
    let picks = hits
        .ids()
        .iter()
        .zip(control.object_hits.borrow().ids())
        .filter(|(a, b)| a != b)
        .count();
    let pixels = image
        .as_chunks::<4>()
        .0
        .iter()
        .zip(reference.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    (image, reference, pixels, picks)
}

fn paint_at(app: &App, now: Instant) -> Vec<u8> {
    let (w, h) = SIZE;
    let mut frame = vec![0; (w * h * 4) as usize];
    app.compose_at(&mut frame, w, h, now);
    frame
}

#[test]
fn passenger_appearance_follows_arrival_selection_reload_and_exit() {
    let mut poses = Vec::new();
    for (passenger, label) in [("E1", "box"), ("RUNNER", "bag")] {
        let (mut app, _, _) = scene(SIZE);
        prepare_scene(&mut app);
        app.view.zoom = 2.;
        app.sprites = Some(std::cell::RefCell::new(van_bank()));
        let mut s = delivery();
        let host = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
        let id = garrison::spawn(&mut s, passenger, 14, 16, Loco::Foot);
        app.session = Some(s);
        point_at(&mut app, host, SIZE);
        app.pointer.inside = false;
        app.selected.clear();
        let empty = paint(&app);
        let roof_points = |app: &App| {
            let hits = app.object_hits.borrow();
            (235..299)
                .flat_map(|y| (275..349).map(move |x| (x as f64, y as f64)))
                .filter(|&point| hits.at(app, point) == Some(host))
                .collect::<Vec<_>>()
        };
        let base = roof_points(&app);
        assert!(!base.is_empty());
        capture(&app, &format!("van-{label}-empty"));
        app.pending.push(Command::Board { id, carrier: host });
        for step in 0..48 {
            app.tick_session();
            capture(&app, &format!("van-{label}-board-{step:02}"));
            if !app
                .session
                .as_ref()
                .unwrap()
                .sim
                .passengers(host)
                .is_empty()
            {
                break;
            }
            if step == 0 {
                paint(&app);
                assert_eq!(base, roof_points(&app));
            }
        }
        assert_eq!(app.session.as_ref().unwrap().sim.passengers(host).len(), 1);
        let frame_time = Instant::now();
        let full = paint_at(&app, frame_time);
        let panel = roof_points(&app);
        let tip = panel
            .iter()
            .copied()
            .find(|p| !base.contains(p))
            .expect("new pixels on the roof");
        assert!(app.selected.is_empty());
        capture(&app, &format!("van-{label}-loaded"));
        poses.push(panel);
        let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let mut fresh = delivery();
        snapshot::restore(&mut fresh, &saved).unwrap();
        app.session = Some(fresh);
        app.sprites = Some(std::cell::RefCell::new(van_bank()));
        assert!(
            paint_at(&app, frame_time) == full,
            "loaded appearance changed after restore"
        );
        capture(&app, &format!("van-{label}-restore"));
        app.pointer_moved(tip);
        assert_eq!(app.hover_target(SIZE).unwrap().id, host);
        click(&mut app);
        assert_eq!(app.selected, [host].into());
        capture(&app, &format!("van-{label}-select"));
        app.selected.clear();
        app.pointer.inside = false;
        app.pending.push(Command::Unload { id: host });
        for _ in 0..12 {
            app.tick_session();
        }
        let unloaded = paint(&app);
        assert!(app
            .session
            .as_ref()
            .unwrap()
            .sim
            .passengers(host)
            .is_empty());
        assert_ne!(app.object_hits.borrow().at(&app, tip), Some(host));
        for y in 240..294 {
            let i = (800 * y + 277) * 4;
            assert_eq!(
                &empty[i..i + 76 * 4],
                &unloaded[i..i + 76 * 4],
                "empty roof row {y}"
            );
        }
        capture(&app, &format!("van-{label}-out"));
        snapshot::restore(app.session.as_mut().unwrap(), &saved).unwrap();
        drive(&mut app, host, label);
    }
    assert_ne!(poses[0], poses[1]);
}

fn drive(app: &mut App, host: u32, label: &str) {
    let mut headings = std::collections::BTreeSet::new();
    for (leg, (x, y)) in [(18, 20), (21, 20)].into_iter().enumerate() {
        let (x, y) = (Fix::from_int(x), Fix::from_int(y));
        app.pending.push(Command::Move { id: host, x, y });
        for n in 0..48 {
            app.tick_session();
            point_at(app, host, SIZE);
            app.pointer.inside = false;
            capture(app, &format!("van-{label}-leg{leg}-{n:02}"));
            // Check the cargo colour as the van turns, even without a capture.
            let frame = paint(app);
            let mut pixels = frame.as_chunks::<4>().0.as_chunks::<800>().0[236..307]
                .iter()
                .flat_map(|row| &row[266..365]);
            assert!(
                pixels.any(|p| match label {
                    "box" => p[0] < 90 && p[1] > 165 && p[2] > 130,
                    _ => p[0] > 175 && p[1] < 90 && p[2] < 90,
                }),
                "missing {label} at {leg}/{n}"
            );
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.sim.passengers(host).len(), 1);
            let van = s.sim.units().iter().find(|u| u.id == host).unwrap();
            headings.insert(s.animations.pose(van).1);
            if van.target.is_none() {
                break;
            }
        }
        let s = app.session.as_ref().unwrap();
        let van = s.sim.units().iter().find(|u| u.id == host).unwrap();
        assert_eq!(
            (van.x.to_int_floor(), van.y.to_int_floor()),
            (x.to_int_floor(), y.to_int_floor())
        );
    }
    assert!(headings.len() >= 2);
}

#[test]
fn van_turn_and_courier_exit_match_across_a_reload() {
    for (heading, dx, dy) in [(0, 0, 2), (64, -2, 0), (128, 0, -2), (192, 2, 0)] {
        let (mut app, _, _) = scene(SIZE);
        prepare_scene(&mut app);
        app.view.zoom = 2.0;
        app.sprites = Some(std::cell::RefCell::new(van_bank()));
        let mut s = delivery();
        let host = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
        let id = garrison::spawn(&mut s, "E1", 17, 16, Loco::Foot);
        s.sim.set_field_timing(vec![5; s.kinds.len()]);
        s.step(&[
            Command::SetMapUnitFacing {
                id: host,
                facing: heading,
            },
            Command::Board { id, carrier: host },
        ]);
        assert_eq!(s.sim.passengers(host).len(), 1);
        app.session = Some(s);
        app.selected = [host].into();
        point_at(&mut app, host, SIZE);
        assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
        if heading == 0 {
            press_key(&mut app, KeyCode::KeyD);
        } else {
            click(&mut app);
        }
        assert_eq!(app.pending, [Command::Unload { id: host }]);
        app.pointer.inside = false;
        for step in 0..=24 {
            let s = app.session.as_ref().unwrap();
            let vehicle = s.sim.units().iter().find(|u| u.id == host).unwrap();
            let expected = if heading == 0 {
                (step * 4).min(32)
            } else {
                heading
            };
            assert_eq!(vehicle.facing, expected);
            capture(&app, &format!("drop-{heading}-{step:02}"));
            if step == 2 || step == 5 {
                let frame_time = Instant::now();
                let frame = paint_at(&app, frame_time);
                let bytes = snapshot::encode(s).unwrap();
                let mut restored = delivery();
                restored.sim.set_field_timing(vec![5; restored.kinds.len()]);
                snapshot::restore(&mut restored, &bytes).unwrap();
                app.session = Some(restored);
                assert!(
                    paint_at(&app, frame_time) == frame,
                    "heading {heading}, step {step}"
                );
            }
            app.tick_session();
        }
        let s = app.session.as_ref().unwrap();
        let walker = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(
            (walker.x.to_int_floor(), walker.y.to_int_floor()),
            (18 + dx, 16 + dy)
        );
        assert!(walker.target.is_none() && !walker.disembarking());
    }
}

#[test]
fn five_couriers_can_be_selected_together_and_individually_after_unloading() {
    for (label, parked) in [("open", false), ("parked", true)] {
        let (mut app, _, _) = scene(SIZE);
        prepare_scene(&mut app);
        app.view.zoom = 2.;
        app.sprites = Some(std::cell::RefCell::new(van_bank()));
        let mut s = fixture("5");
        let host = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
        let people = [(18, 15), (19, 16), (17, 16), (18, 17), (19, 17)]
            .map(|(x, y)| garrison::spawn(&mut s, "E1", x, y, Loco::Foot));
        if parked {
            garrison::spawn(&mut s, "MTNK", 16, 18, Loco::Track);
        }
        s.sim.set_field_timing(vec![5; s.kinds.len()]);
        s.step(&people.map(|id| Command::Board { id, carrier: host }));
        s.step(&[Command::SetMapUnitFacing {
            id: host,
            facing: 32,
        }]);
        assert_eq!(s.sim.passengers(host).len(), 5);
        app.session = Some(s);
        app.selected = [host].into();
        point_at(&mut app, host, SIZE);
        assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
        click(&mut app);
        assert_eq!(app.pending, [Command::Unload { id: host }]);
        app.pointer.inside = false;
        for n in 0..=96 {
            capture(&app, &format!("party-{label}-{n:02}"));
            let s = app.session.as_ref().unwrap();
            let released = [1, 16, 31, 46, 61].partition_point(|&tick| tick <= n);
            assert_eq!(
                s.sim.passengers(host).len(),
                people.len() - released,
                "{label}, step {n}"
            );
            if n == 31 || n == 63 {
                // Sample the transient order notice at the same time on both frames.
                let frame_time = Instant::now();
                let before = paint_at(&app, frame_time);
                let mut restored = fixture("5");
                restored.sim.set_field_timing(vec![5; restored.kinds.len()]);
                snapshot::restore(&mut restored, &snapshot::encode(s).unwrap()).unwrap();
                app.session = Some(restored);
                assert!(
                    paint_at(&app, frame_time) == before,
                    "{label}, unload step {n}"
                );
            }
            if n < 96 {
                app.tick_session();
            }
        }
        let s = app.session.as_ref().unwrap();
        let first = if parked { (16, 16) } else { (16, 18) };
        let second = if parked { (16, 14) } else { (16, 16) };
        for (id, expected) in people
            .into_iter()
            .rev()
            .zip([first, first, first, second, second])
        {
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), expected);
            assert!(u.target.is_none() && !u.disembarking());
        }
        app.selected.clear();
        paint(&app);
        let mut hits = std::collections::BTreeMap::new();
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 - SIDEBAR_W {
                let pos = (f64::from(x), f64::from(y));
                if let Some(id) = app.object_hits.borrow().at(&app, pos) {
                    hits.entry(id).or_insert(pos);
                }
            }
        }
        for id in people {
            app.selected.clear();
            app.pointer_moved(hits[&id]);
            assert_eq!(app.hover_target(SIZE).unwrap().id, id);
            click(&mut app);
            assert_eq!(app.selected, [id].into());
        }
        app.pointer.inside = false;
        app.selected.clear();
        let (x, y) = (f64::from(SIZE.0 - SIDEBAR_W) / 2., f64::from(SIZE.1) / 2.);
        let (cx, cy) = if parked {
            (x - 120., y - 30.)
        } else {
            (x - 240., y + 30.)
        };
        app.select_box((cx - 38., cy - 18.), (cx + 38., cy + 18.), false);
        assert_eq!(app.selected, people[2..].iter().copied().collect());
        capture(&app, &format!("party-{label}-trio"));
    }
}
