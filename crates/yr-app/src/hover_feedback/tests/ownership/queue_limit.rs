use super::*;

#[test]
fn capped_production_refuses_extra_clicks_and_explains_why() {
    let (width, height) = (640, 480);
    let (mut app, _, _) = scene((width, height));
    boarding::prepare_scene(&mut app);
    let mut session = session_with_rules("", "[General]\nMaximumQueuedObjects=1\nBuildSpeed=1\n");
    session.sim.set_ai(None);
    let find = |id: &str| session.kinds.iter().position(|k| k == id).unwrap();
    let tank = find("MTNK");
    let miner = find("CMIN");
    let factory = find("GAWEAP");
    session.step(&[Command::PlaceBuilding {
        kind: factory as u16,
        x: 5,
        y: 5,
        w: 1,
        h: 1,
        hp: 500,
        armor: 0,
        power: 0,
        owner: yr_sim::OWNER_PLAYER,
        role: yr_sim::Role::WarFactory,
    }]);
    app.install_session(session);
    app.sidebar_view.select(Category::Vehicles);
    app.sidebar_click(tank);
    app.sidebar_click(miner);
    assert_eq!(app.pending.len(), 2);
    let pending = std::mem::take(&mut app.pending);
    app.session.as_mut().unwrap().step(&pending);

    app.sidebar_click(tank);
    let now = Instant::now();
    let message = app.order_feedback.message(now);
    let session = app.session.as_ref().unwrap();
    eprintln!(
        "tick {}: {} queued, {} extra, feedback {message:?}",
        session.sim.tick(),
        session.sim.production().len(),
        app.pending.len()
    );
    if let Some(dir) = std::env::var_os("OPENYR_QUEUE_LIMIT_PROOF") {
        let mut frame = vec![0; (width * height * 4) as usize];
        app.compose_at(&mut frame, width, height, now);
        let file = std::path::PathBuf::from(dir).join("queue.png");
        std::fs::write(file, yr_render::png::encode_rgba(width, height, &frame)).unwrap();
    }
    assert_eq!(session.sim.production().len(), 2);
    assert!(app.pending.is_empty(), "third order should be refused");
    assert_eq!(message, Some("Production queue full"));

    let cancel = session.cancel(miner).unwrap();
    app.pending.push(cancel);
    app.sidebar_click(tank);
    assert_eq!(app.pending.len(), 2, "a pending cancel frees space");
    let pending = std::mem::take(&mut app.pending);
    let session = app.session.as_mut().unwrap();
    session.step(&pending);
    assert_eq!(session.slot_status(tank).0, 2);

    app.sidebar_right_click(tank);
    app.sidebar_click(tank);
    assert!(matches!(
        app.pending.as_slice(),
        [
            Command::HoldProduce { held: true, .. },
            Command::HoldProduce { held: false, .. }
        ]
    ));
}
