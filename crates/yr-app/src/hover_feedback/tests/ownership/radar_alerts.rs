use super::*;
use yr_sim::{terrain::Loco, Fix, Role, OWNER_ENEMY, OWNER_PLAYER};

const SIZE: (u32, u32) = (640, 480);
const INK: [u8; 4] = [255, 0, 0, 255];

fn cell(x: u16, y: u16) -> (f32, f32) {
    (f32::from(x) + 0.5, f32::from(y) + 0.5)
}

fn strike(app: &mut App, id: u32, (x, y): (u16, u16), damage: i64, owner: u8) {
    let session = app.session.as_mut().unwrap();
    let attacker = session.sim.next_id_peek();
    session.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(i32::from(x)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(y) - 1) + Fix::from_raw(128),
            hp: 100,
            armor: 0,
            speed: Fix::ZERO,
            loco: Loco::Track,
            weapon: Some(yr_sim::WeaponSpec {
                source: None,
                damage,
                rof_ticks: 100,
                range: Fix::from_int(2),
                projectile_speed: Fix::ZERO,
                verses: [yr_rules::Decimal::ONE; 11],
            }),
        },
        Command::AssignOwner {
            id: attacker,
            owner,
        },
        Command::Attack {
            id: attacker,
            target: id,
        },
    ]);
    let target_was_hit = session.sim.drain_events().into_iter().any(|e| {
        matches!(
            e, yr_sim::Event::Hit { target, damage: hit, .. } if target == id && hit > 0
        )
    });
    assert!(
        target_was_hit,
        "authored strike did not reach building {id}"
    );
}

fn paint(app: &App, now: Instant) -> Vec<u8> {
    let mut rgba = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose_at(&mut rgba, SIZE.0, SIZE.1, now);
    rgba
}

fn space(app: &mut App) {
    key(app, KeyCode::Space, ElementState::Pressed);
    key(app, KeyCode::Space, ElementState::Released);
}

#[test]
fn base_attack_flashes_radar_and_space_revisits_distinct_local_hits() {
    let rules = "[GAPOWR]\nRadar=yes\n[General]\n\
        RadarEventSuppressionDistances=0,0,0,3,0,0\n\
        RadarEventVisibilityDurations=0,0,0,20,0,0\n\
        RadarEventDurations=0,0,0,84,0,0\n\
        RadarEventMinRadius=2\nRadarEventSpeed=10\nRadarEventRotationSpeed=0\n\
        RadarEventColorSpeed=0\nFlashFrameTime=3\nRadarCombatFlashTime=15\n";
    let (mut app, _, _) = scene(SIZE);
    boarding::prepare_scene(&mut app);
    let mut session = session_with_rules("", rules);
    session.sim.set_ai(None);
    let provider = session.kinds.iter().position(|id| id == "GAPOWR").unwrap() as u16;
    let first = session.sim.next_id_peek();
    for (at, owner, kind) in [
        ((14, 20), OWNER_PLAYER, 0),
        ((15, 20), OWNER_PLAYER, 0),
        ((24, 20), OWNER_PLAYER, 0),
        ((23, 24), OWNER_ENEMY, 0),
        ((18, 16), OWNER_PLAYER, provider),
    ] {
        session.step(&[Command::PlaceBuilding {
            kind,
            x: at.0,
            y: at.1,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            owner,
            role: Role::Combat,
        }]);
    }
    for _ in 0..65 {
        session.step(&[]);
    }
    assert!(session.radar.ready());
    app.install_session(session);
    app.selected = [first].into();
    app.pointer.inside = false;
    app.view.zoom = 1.0;
    let now = Instant::now();
    space(&mut app);
    assert_eq!(
        app.order_feedback.message(Instant::now()),
        Some("No radar events")
    );
    strike(&mut app, first, (14, 20), 35, OWNER_ENEMY);
    let marked_tick = app.session.as_ref().unwrap().sim.tick();
    let marked = paint(&app, now);
    let alert_pixels = |image: &[u8]| {
        image
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| **p == INK)
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    let pixels = alert_pixels(&marked);
    assert!(
        !pixels.is_empty(),
        "base attack on tick {marked_tick} draws no radar rectangle"
    );
    assert!(pixels
        .iter()
        .all(|i| i % SIZE.0 as usize >= (SIZE.0 - SIDEBAR_W) as usize));
    assert_eq!(alert_pixels(&paint(&app, now)), pixels);
    for _ in 0..6 {
        app.session.as_mut().unwrap().step(&[]);
    }
    let contracted = alert_pixels(&paint(&app, now));
    assert!(!contracted.is_empty() && contracted.len() < pixels.len());

    strike(&mut app, first + 1, (15, 20), 25, OWNER_ENEMY);
    strike(&mut app, first + 2, (24, 20), 150, OWNER_ENEMY);
    strike(&mut app, first + 3, (23, 24), 35, OWNER_PLAYER);
    assert!(!app
        .session
        .as_ref()
        .unwrap()
        .sim
        .buildings()
        .iter()
        .any(|b| b.id == first + 2));
    // Space does not need the picture of the radar.
    let session = app.session.as_mut().unwrap();
    session.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 5,
        y: 5,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: -50,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    session.step(&[]);
    assert!(!session.radar.ready());
    let bytes = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    app.pending.push(Command::Stop { id: first });
    let centered = |app: &App, expected: (f32, f32)| {
        let session = app.session.as_ref().unwrap();
        let map = app.map.as_ref().unwrap();
        let ground = yr_app::interaction::ground_point(map, session.sim.terrain(), expected);
        let actual = app.camera.screen_point(&app.view, ground);
        assert!((actual.0 - (SIZE.0 - SIDEBAR_W) as f32 * 0.5).abs() <= 1.);
        assert!((actual.1 - SIZE.1 as f32 * 0.5).abs() <= 1.);
    };
    space(&mut app);
    centered(&app, cell(24, 20));
    space(&mut app);
    centered(&app, cell(14, 20));
    app.shift = true;
    space(&mut app);
    app.shift = false;
    centered(&app, cell(14, 20));
    space(&mut app);
    centered(&app, cell(24, 20));
    assert_eq!(app.pending, [Command::Stop { id: first }]);
    assert_eq!(app.selected, [first].into());
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        bytes
    );
    for _ in 0..85 {
        app.session.as_mut().unwrap().step(&[]);
    }
    let old_camera = (app.view.cam_x, app.view.cam_y);
    space(&mut app);
    assert_eq!((app.view.cam_x, app.view.cam_y), old_camera);
    assert!(alert_pixels(&paint(&app, now)).is_empty());
}
