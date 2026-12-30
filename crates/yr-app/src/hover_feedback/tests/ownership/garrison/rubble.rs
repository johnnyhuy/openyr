use super::*;

const SIZE: (u32, u32) = (800, 600);
const HOST: u32 = 1;
const GROUND: [u8; 3] = [34, 52, 44];

fn site(extra: &str) -> Session {
    let mut s = session_with_rules(
        "[Structures]\n0=Neutral,GAPOWR,256,19,18,0\n",
        &format!("[E1]\nOccupier=yes\n[GAPOWR]\nTechLevel=-1\nCanBeOccupied=yes\nMaxNumberOccupants=2\nLeaveRubble=yes\n{extra}"),
    );
    s.sim.set_ai(None);
    s
}

fn setup() -> App {
    let (mut app, _, _) = scene(SIZE);
    app.selected.clear();
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(house_bank()));
    app.session = Some(site(""));
    point_at(&mut app, HOST, SIZE);
    app.invalidate_pointer();
    app
}

fn image_at(app: &App, now: Instant) -> Vec<u8> {
    let (w, h) = app.frame_size;
    let mut frame = vec![0; (w * h * 4) as usize];
    app.compose_at(&mut frame, w, h, now);
    frame
}

fn pixel(frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let at = (((SIZE.1 / 2 - 15 + y - 4) * SIZE.0 + (SIZE.0 - SIDEBAR_W) / 2 + x - 4) * 4) as usize;
    frame[at..at + 3].try_into().unwrap()
}

#[test]
fn garrison_rubble_survives_reload_without_a_live_building_or_hit_target() {
    let mut app = setup();
    let walker = spawn(app.session.as_mut().unwrap(), "E1", 14, 17, Loco::Foot);
    capture(&app, "rubble-empty");
    app.session
        .as_mut()
        .unwrap()
        .sim
        .step(&[Command::EnterBuilding {
            id: walker,
            building: HOST,
        }]);
    for _ in 0..20 {
        app.tick_session();
    }
    assert_eq!(app.session.as_ref().unwrap().sim.occupants(HOST).len(), 1);
    capture(&app, "rubble-inside");
    assert_eq!(pixel(&image_at(&app, app.last_tick), 2, 4)[0], 255);
    app.pending.push(Command::Destroy { id: HOST });
    app.tick_session();
    app.effects = Default::default();
    let before = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    // Model the attack notice left on screen when the office falls.
    let sent = app.last_tick;
    let expired = sent + Duration::from_secs(2);
    app.order_feedback
        .follow("Attack order sent (1 unit)", sent);
    let with_notice = image_at(&app, sent);
    let debris = image_at(&app, expired);
    assert!(with_notice != debris);
    capture_at(&app, "rubble-notice", sent);
    capture_at(&app, "rubble-destroyed", expired);
    assert_eq!(pixel(&debris, 4, 2), GROUND);
    assert_eq!(pixel(&debris, 2, 4), [199, 182, 142], "missing fourth body");
    assert_eq!(pixel(&debris, 8, 5), [17, 26, 22]);
    let session = app.session.as_ref().unwrap();
    assert!(session.sim.buildings().iter().all(|b| b.id != HOST));
    assert!(session.sim.occupants(HOST).is_empty());
    assert!(
        !session
            .sim
            .terrain()
            .unwrap()
            .cell(19, 18)
            .unwrap()
            .building
    );
    assert_eq!(snapshot::encode(session).unwrap(), before);
    assert!(session.sim.terrain().unwrap().passable(Loco::Foot, 19, 18));
    let mut loaded = site("");
    snapshot::restore(&mut loaded, &before).unwrap();
    app.install_session(loaded);
    assert!(image_at(&app, sent) == with_notice);
    assert!(image_at(&app, expired) == debris);
    capture_at(&app, "rubble-notice-reloaded", sent);
    capture_at(&app, "rubble-reloaded", expired);
    let brick = (app.cursor.0 - 2., app.cursor.1 - 15.);
    assert!(app.building_point(brick).is_none());
    app.pointer_moved(brick);
    assert!(app.hover_target(SIZE).is_none());
    click(&mut app);
    assert!(app.selected.is_empty() && app.pending.is_empty());
}

#[test]
fn garrison_rubble_respects_fog_and_a_replacement_foundation() {
    let mut s = site("");
    s.sim.enable_exploration(vec![2; s.kinds.len()]);
    s.explored_terrain_fog = true;
    s.step(&[Command::Destroy { id: HOST }]);
    assert!(!s.sight().cell(19, 18));
    assert!(s.cleared_civilian_sites().next().is_none());
    let scout = spawn(&mut s, "E1", 18, 18, Loco::Foot);
    let visible =
        |s: &Session| s.cleared_civilian_sites().collect::<Vec<_>>() == [("GAPOWR", (19, 18))];
    assert!(visible(&s));
    s.step(&[Command::Destroy { id: scout }]);
    assert!(s.cleared_civilian_sites().next().is_none());
    s.explored_terrain_fog = false;
    assert!(visible(&s));
    let kind = s.kinds.iter().position(|k| k == "GACNST").unwrap() as u16;
    s.step(&[Command::PlaceBuilding {
        kind,
        x: 18,
        y: 17,
        w: 2,
        h: 2,
        hp: 100,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: yr_sim::Role::Combat,
    }]);
    assert!(s.sim.terrain().unwrap().cell(19, 18).unwrap().building);
    assert!(s.cleared_civilian_sites().next().is_none());
}

#[test]
fn garrison_rubble_ignores_hidden_capturable_and_buildable_sites() {
    for flags in [
        "InvisibleInGame=yes",
        "Capturable=yes",
        "TechLevel=1",
        "CanBeOccupied=no",
    ] {
        let mut s = site(flags);
        spawn(&mut s, "E1", 18, 18, Loco::Foot);
        s.sim.step(&[Command::Destroy { id: HOST }]);
        assert!(s.sight().cell(19, 18));
        assert!(s.cleared_civilian_sites().next().is_none(), "{flags}");
    }
}

pub(super) fn check_office(app: &mut App, b: &yr_sim::Building, proof: Option<&std::path::Path>) {
    app.pending.clear();
    app.pending.push(Command::Destroy { id: b.id });
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s
        .cleared_civilian_sites()
        .any(|site| site == ("CATEXS07", b.cell)));
    assert!(s.sim.occupants(b.id).is_empty());
    let bytes = snapshot::encode(s).unwrap();
    // A slow reload can outlast the order notice. Sample both frames at one instant.
    let now = Instant::now();
    let frame = image_at(app, now);
    let hits = app.object_hits.borrow().ids().to_vec();
    assert!(app.building_point(app.cursor).is_none());
    let mut loaded = yr_app::session::load_with_config(
        &app.gamedir,
        &app.map_name,
        42,
        Default::default(),
        s.match_config.clone(),
    )
    .unwrap();
    snapshot::restore(&mut loaded, &bytes).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), bytes);
    if let Some(out) = proof {
        snapshot::save(&loaded, &out.join("destroyed.oyrsave")).unwrap();
        eprintln!(
            "Office removed at tick {}, hash {:016x}",
            loaded.sim.tick(),
            loaded.sim.state_hash()
        );
    }
    app.install_session(loaded);
    assert!(image_at(app, now) == frame);
    assert!(app.object_hits.borrow().ids() == hits);
}
