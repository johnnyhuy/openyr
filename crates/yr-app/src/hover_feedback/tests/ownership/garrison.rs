use super::*;
use yr_app::{
    match_config::{Country, MatchConfig},
    snapshot,
};
use yr_sim::{terrain::Loco, GarrisonType, OWNER_NEUTRAL, OWNER_PLAYER};

fn fixture(capacity: &str) -> Session {
    session_with_rules("[Structures]\n0=Neutral,GAPOWR,256,19,18,0,None,1,0,1,0,0,None,None,None,0,0\n",
       &format!("[E1]\nOccupier=yes\n[GAPOWR]\nCanBeOccupied=yes\nMaxNumberOccupants={capacity}\n[MTNK]\nOccupier=yes\n"))
}

#[test]
fn garrison_pointer_orders_reserve_only_eligible_people_and_restore_inside() {
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    let mut session = fixture("2");
    session.sim.set_ai(None);
    let host = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_NEUTRAL)
        .unwrap()
        .id;
    let mut ids = vec![];
    for (name, x, y, loco) in [
        ("E1", 14, 17, Loco::Foot),
        ("E1", 14, 19, Loco::Foot),
        ("MTNK", 16, 21, Loco::Track),
        ("E1", 14, 21, Loco::Foot),
    ] {
        let kind = session.kinds.iter().position(|k| k == name).unwrap() as u16;
        let id = session.sim.next_id_peek();
        session.sim.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(y),
                loco,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
        ]);
        ids.push(id);
    }
    // Give the neutral footprint a static backdrop, as it would have on a baked map.
    let map = app.map.as_mut().unwrap();
    let (x, y) = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.id == host)
        .unwrap()
        .centre();
    let (cx, cy) = map.cell_to_px(x.raw() as f32 / 256.0, y.raw() as f32 / 256.0);
    blend_diamond(
        &mut map.rgba,
        1600,
        1200,
        cx,
        cy,
        32.0,
        [151, 135, 105, 255],
    );
    app.selected = ids.iter().copied().collect();
    app.session = Some(session);
    point_at(&mut app, host, size);
    app.shift = true;
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    app.shift = false;
    app.attack_move = true;
    assert_ne!(app.cursor_kind(size), Kind::Enter);
    app.attack_move = false;
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    assert_eq!(app.hover_target(size).unwrap().id, host);
    capture(&app, "garrison-1-enter");
    click(&mut app);
    assert_eq!(
        app.pending,
        ids[..2]
            .iter()
            .map(|&id| Command::EnterBuilding { id, building: host })
            .collect::<Vec<_>>()
    );
    app.tick_session();
    assert_eq!(app.cursor_kind(size), Kind::Blocked);
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    for capacity in ["1", "0"] {
        let mut changed = fixture(capacity);
        assert!(snapshot::restore(&mut changed, &saved)
            .unwrap_err()
            .contains("garrison"));
    }
    let mut fresh = fixture("2");
    snapshot::restore(&mut fresh, &saved).unwrap();
    app.session = Some(fresh);
    for _ in 0..55 {
        app.tick_session()
    }
    assert_eq!(app.selected, ids[2..].iter().copied().collect());
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.occupants(host).len(), 2);
    let bytes = snapshot::encode(s).unwrap();
    let mut fresh = fixture("2");
    snapshot::restore(&mut fresh, &bytes).unwrap();
    assert_eq!(snapshot::encode(&fresh).unwrap(), bytes);
    app.session = Some(fresh);
    app.selected.clear();
    app.order_feedback.clear();
    assert_eq!(app.cursor_kind(size), Kind::Evacuate);
    assert_eq!(app.hover_target(size).unwrap().id, host);
    capture(&app, "garrison-2-inside");
    let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
    app.compose(&mut pixels, size.0, size.1);
    assert_eq!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p == [96, 236, 100, 255])
            .count(),
        32
    );
    click(&mut app);
    assert_eq!(app.pending, [Command::Evacuate { building: host }]);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.occupants(host).is_empty());
    assert!(ids
        .iter()
        .all(|&id| s.sim.units().iter().any(|u| u.id == id)));
    capture(&app, "garrison-3-out");
}

#[test]
fn garrison_rejects_bad_capacity_and_concealed_targets() {
    for n in ["-1", "0", "256", "bad"] {
        let s = fixture(n);
        assert!(s.sim.garrison_types().is_empty());
    }
    let mut s = fixture("2");
    let unit = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|v| v == "E1").unwrap() as u16;
    s.sim.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_int(2),
            y: Fix::from_int(2),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: unit,
            owner: OWNER_PLAYER,
        },
    ]);
    s.sim.enable_exploration(vec![1; s.kinds.len()]);
    let action = yr_app::interaction::at(
        &s,
        &[unit].into(),
        (19, 18),
        false,
        false,
        sidebar::ServiceMode::None,
    );
    assert!(action
        .commands
        .iter()
        .all(|c| matches!(c, Command::Move { .. })));
}

#[test]
fn retail_garrison_all_three_sides_enter_and_evacuate_on_the_alamo() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let map = "XMP29U2.MAP";
    for (country, infantry) in [
        (Country::America, "E1"),
        (Country::Russia, "E2"),
        (Country::Yuri, "INIT"),
    ] {
        let mut config = MatchConfig::default();
        config.players[0].country = country;
        let mut s = yr_app::session::load_with_config(
            dir.to_str().unwrap(),
            map,
            42,
            Default::default(),
            config,
        )
        .unwrap();
        let sim = &s.sim;
        let infantry_unit = sim
            .units()
            .iter()
            .find(|u| u.owner == OWNER_PLAYER && s.kinds[usize::from(u.kind)] == infantry)
            .unwrap();
        let id = infantry_unit.id;
        assert_eq!(
            sim.garrison_types()[usize::from(infantry_unit.kind)],
            GarrisonType::Infantry
        );
        let hosts: Vec<_> = sim
            .buildings()
            .iter()
            .filter(|b| sim.garrison_capacity(b).is_some())
            .collect();
        assert_eq!(hosts.len(), 38);
        let host = hosts
            .into_iter()
            .filter(|b| sim.can_enter(infantry_unit, b))
            .min_by_key(|b| {
                let (x, y) = b.centre();
                x.raw().abs_diff(infantry_unit.x.raw()) + y.raw().abs_diff(infantry_unit.y.raw())
            })
            .unwrap()
            .clone();
        let (x, y) = host.centre();
        let selected = [id].into();
        let at = |s: &Session, ids: &BTreeSet<u32>| {
            yr_app::interaction::at(
                s,
                ids,
                (x.to_int_floor(), y.to_int_floor()),
                false,
                false,
                sidebar::ServiceMode::None,
            )
        };
        if !s.sight().cell(x.to_int_floor(), y.to_int_floor()) {
            s.step(&[Command::Move { id, x, y }]);
            for _ in 0..600 {
                if s.sight().cell(x.to_int_floor(), y.to_int_floor()) {
                    break;
                }
                s.step(&[]);
            }
        }
        let a = at(&s, &selected);
        assert_eq!(a.cursor, Kind::Enter, "{country:?} at {:?}", host.cell);
        let keep = |session: &Session, stage: &str| {
            if let Some(path) = std::env::var_os("OPENYR_GARRISON_PRIVATE") {
                let file = PathBuf::from(path).join(format!("{infantry}-{stage}.oyrsave"));
                snapshot::save(session, &file).unwrap();
            }
        };
        let start = s.sim.tick();
        keep(&s, "approach");
        s.step(&a.commands);
        for _ in 0..500 {
            if !s.sim.occupants(host.id).is_empty() {
                break;
            }
            s.step(&[]);
        }
        assert_eq!(s.sim.occupants(host.id).first().map(|u| u.id), Some(id));
        let inside = s.sim.tick();
        let temp = PreferenceDirectory::new();
        let file = temp.0.join("inside.oyrsave");
        snapshot::save(&s, &file).unwrap();
        let mut loaded = snapshot::load(dir.to_str().unwrap(), map, &file).unwrap();
        assert_eq!(
            snapshot::encode(&loaded).unwrap(),
            snapshot::encode(&s).unwrap()
        );
        keep(&loaded, "inside");
        let leave = at(&loaded, &BTreeSet::new());
        assert_eq!(leave.cursor, Kind::Evacuate);
        loaded.step(&leave.commands);
        assert!(loaded.sim.units().iter().any(|u| u.id == id));
        assert_eq!(loaded.sim.occupants(host.id).len(), 0);
        keep(&loaded, "outside");
        println!("{country:?} {infantry} unit {id} entered {}. Order {start}, inside {inside}, restored and outside {}.",loaded.kinds[usize::from(host.kind)],loaded.sim.tick());
    }
}
