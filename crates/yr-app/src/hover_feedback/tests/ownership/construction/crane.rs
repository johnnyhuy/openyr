use super::*;
use yr_app::animation::BuildingAnimations;
use yr_sim::{BuildingSpec, Factory, Product};

// A sliding hoist above the tower. The dial keeps turning behind it and
// the cyan lamp belongs to the idle layer.
fn crane_install() -> super::super::map_unit_lifetime::Fixture {
    let dir = powered::clock_install();
    let art = dir.0.join("ARTMD.INI");
    let text = fs::read_to_string(&art)
        .unwrap()
        .replace("IdleAnim=LAMP", "IdleAnim=LAMP\nProductionAnim=HOIST");
    fs::write(
        art,
        format!("{text}\n[HOIST]\nLoopEnd=12\nLoopCount=1\nRate=300\n"),
    )
    .unwrap();
    let path = dir.0.join("UNITTEM.PAL");
    let mut palette = fs::read(&path).unwrap();
    palette[162..165].copy_from_slice(&[63, 23, 20]);
    fs::write(path, palette).unwrap();
    let mut sheet = tower(&[1; 12]);
    let frames = &mut sheet[8 + 24 * 24..];
    frames.fill(0);
    for (i, frame) in frames
        .as_chunks_mut::<{ 112 * 104 }>()
        .0
        .iter_mut()
        .take(12)
        .enumerate()
    {
        let x = 50 + i.min(11 - i) * 10;
        let end = 28 + i.abs_diff(6) * 3;
        for y in 0..=end + 6 {
            let row = &mut frame[y * 112..][..112];
            if y < 14 {
                row[43..47].fill(50);
            }
            match y {
                0..=3 => row[42..108].fill(if y == 0 { 51 } else { 50 }),
                4..=7 => row[x - 4..=x + 4].fill(41),
                _ if y <= end => row[x] = 51,
                _ => row[x - 5..=x + 5].fill(if y == end + 1 { 51 } else { 54 }),
            }
        }
    }
    fs::write(dir.0.join("HOIST.SHP"), sheet).unwrap();
    dir
}

fn start(root: &str) -> Session {
    session::load_with_config(
        root,
        MAP,
        42,
        Default::default(),
        MatchConfig {
            mobile_start: true,
            ..Default::default()
        },
    )
    .unwrap()
}

fn prepare(root: &str) -> (Session, u32, u16) {
    let mut s = start(root);
    let kind = s.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16;
    let deploy = s.deploy(s.sim.units()[0].id).unwrap();
    super::super::mobile_opening::deploy_yard(&mut s, deploy);
    let id = s.sim.buildings()[0].id;
    assert_eq!(age(&s, id), None);
    (s, id, kind)
}

fn age(s: &Session, id: u32) -> Option<u64> {
    let b = s.sim.buildings().iter().find(|b| b.id == id).unwrap();
    BuildingAnimations::for_session(s).get(b).production
}

fn order(kind: u16, factory: Factory, ticks: u32) -> Command {
    Command::Produce {
        factory,
        kind,
        cost: 100,
        ticks,
        product: Product::Building(BuildingSpec {
            w: 1,
            h: 1,
            hp: 200,
            armor: 0,
            power: 0,
            role: Role::Combat,
            adjacent: 5,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        }),
    }
}

#[test]
fn yard_crane_plays_once_on_placement_and_restores_exact_pixels() {
    let dir = crane_install();
    let root = dir.0.to_str().unwrap();
    let (s, id, kind) = prepare(root);
    let mut app = new_app(root.into(), MAP.into(), 1);
    let size = (800, 600);
    app.frame_size = size;
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.sprites = load_sprites(root, MAP);
    app.install_session(s);
    point_at(&mut app, id, size);
    app.invalidate_pointer();
    let draw = |app: &App| {
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut frame, size.0, size.1);
        frame
    };
    let proof = std::env::var_os("OPENYR_CRANE_PROOF").map(PathBuf::from);
    if let Some(out) = &proof {
        let fixture = out.join("fixture");
        fs::create_dir_all(&fixture).unwrap();
        for entry in fs::read_dir(&dir.0).unwrap() {
            let file = entry.unwrap();
            fs::copy(file.path(), fixture.join(file.file_name())).unwrap();
        }
    }
    let factory = Factory::Building;
    let mut poses = std::collections::BTreeSet::new();
    for step in 0..=59 {
        let s = app.session.as_mut().unwrap();
        let cmd = match step {
            1 => Some(order(kind, factory, 10)),
            4 | 8 => Some(Command::HoldProduce {
                kind,
                factory,
                held: step == 4,
            }),
            17 => Some(Command::PlaceProduced { kind, x: 21, y: 21 }),
            20 => Some(Command::PlaceProduced { kind, x: 23, y: 21 }),
            _ => None,
        };
        if step != 0 {
            s.step(cmd.as_slice());
        }
        if (14..20).contains(&step) {
            assert!(s.sim.production()[0].done());
        }
        assert_eq!(
            age(s, id),
            (20..56).contains(&step).then(|| step - 20),
            "step {step}"
        );
        let tick = s.sim.tick();
        let saved = snapshot::encode(s).unwrap();
        let pixels = draw(&app);
        let positions = |rgb: [u8; 3]| {
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .filter_map(|(n, p)| (p[..3] == rgb).then_some(n))
                .collect::<Vec<_>>()
        };
        let lamp = positions([48, 235, 235]).len() + positions([12, 73, 97]).len();
        let load = positions([255, 93, 81]);
        if (20..56).contains(&step) {
            assert_eq!(lamp, 0);
            assert_eq!(load.len(), 55);
            assert_eq!(&saved[8..12], &12u32.to_le_bytes());
            poses.insert(load);
        } else {
            assert_ne!(&saved[8..12], &12u32.to_le_bytes());
            assert!(load.is_empty());
            assert!(lamp > 0, "idle lamp missing on tick {tick}");
        }
        if let Some(out) = &proof {
            fs::write(
                out.join(format!("tick-{tick}.png")),
                yr_render::png::encode_rgba(size.0, size.1, &pixels),
            )
            .unwrap();
            fs::write(out.join(format!("tick-{tick}.oyrsave")), &saved).unwrap();
        }
        if [4, 14, 17, 20, 33, 55, 56].contains(&step) {
            let mut loaded = start(root);
            snapshot::restore(&mut loaded, &saved).unwrap();
            assert_eq!(snapshot::encode(&loaded).unwrap(), saved);
            app.install_session(loaded);
            assert!(pixels == draw(&app), "changed on reload at tick {tick}");
        }
    }
    assert!(poses.len() >= 12);
}

#[test]
fn yard_crane_follows_the_accepting_host_across_both_pages() {
    let dir = crane_install();
    let root = dir.0.to_str().unwrap();
    let (mut s, first, kind) = prepare(root);
    let yard = s.sim.buildings()[0].kind;
    let second = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: yard,
        x: 20,
        y: 23,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::ConstructionYard,
    }]);
    let factory = Factory::Building;
    s.step(&[order(kind, factory, 8)]);
    s.step(&[
        Command::HoldProduce {
            factory,
            kind,
            held: true,
        },
        Command::CancelProduce { factory, kind },
    ]);
    assert!(s.sim.production().is_empty());
    assert_eq!(age(&s, first), None);
    for (page, y) in [(Factory::Defence, 20), (factory, 21)] {
        s.step(&[order(kind, page, 1)]);
        s.step(&[
            Command::SetPrimary { id: second },
            Command::PlaceProduced { kind, x: 23, y },
            Command::SetPrimary { id: first },
        ]);
        assert_eq!(age(&s, first), None);
        assert_eq!(age(&s, second), Some(0));
        s.step(&[]);
        assert_eq!(age(&s, second), Some(1));
    }
    s.step(&[Command::Destroy { id: second }]);
    assert_eq!(age(&s, first), None);
    assert_ne!(&snapshot::encode(&s).unwrap()[8..12], &12u32.to_le_bytes());
}

#[test]
fn yard_crane_rejects_invalid_save_records() {
    let dir = crane_install();
    let root = dir.0.to_str().unwrap();
    let (mut s, id, kind) = prepare(root);
    for _ in 0..40 {
        s.step(&[]);
    }
    s.step(&[order(kind, Factory::Building, 1)]);
    s.step(&[Command::PlaceProduced { kind, x: 23, y: 21 }]);
    let saved = snapshot::encode(&s).unwrap();
    let tick = s.sim.tick();
    let row =
        |id: u32, tick: u64| [id.to_le_bytes().as_slice(), tick.to_le_bytes().as_slice()].concat();
    let timing = row(id, tick);
    let pos = saved
        .windows(timing.len())
        .position(|b| b == timing)
        .unwrap();
    assert_eq!(&saved[pos - 4..pos], &12u32.to_le_bytes());
    let replace = |bytes: &[u8]| {
        let mut bad = saved[..pos - 4].to_vec();
        bad.extend((bytes.len() as u32).to_le_bytes());
        bad.extend(bytes);
        bad.extend(&saved[pos + 12..]);
        bad
    };
    let mut huge = saved.clone();
    huge[pos - 4..pos].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut loaded = start(root);
    for bad in [
        huge,
        saved[..pos + 11].to_vec(),
        replace(&[]),
        replace(&timing[..11]),
        replace(&row(id, 0)),
        replace(&row(id, tick + 1)),
        replace(&row(id, tick - 36)),
        replace(&row(id + 1, tick)),
        replace(&row(0, tick)),
        replace(&timing.repeat(2)),
    ] {
        assert!(snapshot::restore(&mut loaded, &bad).is_err());
    }
}
