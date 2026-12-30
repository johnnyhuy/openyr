use super::*;
use sidebar::Category;

#[test]
fn paid_orders_wait_for_a_usable_yard_and_survive_reload() {
    let mut app = yard_pair(256, session_with_rules("", "[GAPILE]\nBuildCat=Combat\n"));
    let s = app.session.as_mut().unwrap();
    let [plant, defence] =
        ["GAPOWR", "GAPILE"].map(|id| s.buildables.iter().position(|b| b.id == id).unwrap());
    let yard_kind = s.sim.buildings()[0].kind;
    let building = |kind, role, x, y| Command::PlaceBuilding {
        kind,
        role,
        x,
        y,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
    };
    // A separate foundation keeps the site legal even after both yards go.
    let anchor = s.kinds.iter().position(|k| k == "GAWEAP").unwrap() as u16;
    s.sim.set_credits(200);
    app.pending.push(building(anchor, Role::WarFactory, 14, 16));
    app.sidebar_click(plant);
    app.sidebar_click(defence);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.credits(), 0);
    let paid = s.sim.production().to_vec();
    assert_eq!(paid.len(), 2);
    assert!(paid.iter().all(|o| o.done() && o.paid == 100));

    let site = (14, 15);
    app.sidebar_click(plant);
    point_cell(&mut app, (14.5, 15.5), SIZE);
    // Cross into the flashing tab phase on the tick the last yard goes.
    for _ in 2..10 {
        app.tick_session();
    }
    app.pending.push(Command::Destroy { id: 1 });
    app.tick_session();
    assert_eq!(app.placement_target(), Some((plant, site, true)));
    let stale = app.session.as_ref().unwrap().place(plant, site).unwrap();
    let centre = ((SIZE.1 / 2 * SIZE.0 + (SIZE.0 - SIDEBAR_W) / 2) * 4) as usize;
    let green = [44, 132, 67, 255];
    let one = show(&app, "one-yard", false);
    assert_eq!(one[centre..centre + 4], green);

    app.pending.push(Command::Destroy { id: 2 });
    app.tick_session();
    let lost = show(&app, "no-yard", false);
    assert!(show(&app, "redraw", false) == lost);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.tick(), 12);
    let yr_sim::Product::Building(spec) = paid[0].product else {
        panic!()
    };
    assert!(s.sim.can_place(OWNER_PLAYER, &spec, site.0, site.1));
    println!(
        "tick {} target {:?} ready {:?} place {:?}",
        s.sim.tick(),
        app.placement_target(),
        sidebar::ready_categories(s).collect::<Vec<_>>(),
        s.place(plant, site)
    );
    assert_eq!(
        app.placement_target(),
        None,
        "tick {} without an owned yard",
        s.sim.tick()
    );
    assert_eq!(app.placing, None);
    assert_eq!(lost[centre..centre + 4], [30, 40, 46, 255]);
    assert_eq!(app.order_feedback.message(Instant::now()), None);
    assert_eq!(sidebar::ready_categories(s).next(), None);
    assert!(!s.can_place(plant, site));
    assert_eq!(s.place(plant, site), None);
    assert_eq!(s.sim.production(), paid);
    let saved = snapshot::encode(s).unwrap();
    // A stale command issued with a host cannot consume the paid order.
    app.pending.push(stale);
    app.tick_session();
    assert_eq!(app.session.as_ref().unwrap().sim.production(), paid);
    snapshot::restore(app.session.as_mut().unwrap(), &saved).unwrap();
    let s = app.session.as_ref().unwrap();
    assert_eq!(snapshot::encode(s).unwrap(), saved);
    assert_eq!(s.sim.production(), paid);
    assert_eq!(s.sim.credits(), 0);
    for (slot, page) in [(plant, Category::Structures), (defence, Category::Defences)] {
        app.sidebar_view.select(page);
        let s = app.session.as_ref().unwrap();
        let index = sidebar::slots(s, page).position(|id| id == slot).unwrap();
        let (x, y) = sidebar::slot_origin(SIZE.0, index);
        assert_eq!(
            app.sidebar_slot_at((f64::from(x + 5), f64::from(y + 5)), SIZE),
            Some(slot)
        );
        assert!(!s.slot_available(slot));
        app.sidebar_click(slot);
        assert_eq!(app.placing, None);
        assert!(app.pending.is_empty());
    }
    app.sidebar_right_click(defence);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.credits(), 100);
    assert_eq!(s.sim.production(), &paid[..1]);
    assert!(!s.slot_ready(plant));

    app.pending
        .push(building(yard_kind, Role::ConstructionYard, 10, 15));
    app.tick_session();
    app.sidebar_view.select(Category::Structures);
    app.sidebar_click(plant);
    assert_eq!(app.placement_target(), Some((plant, site, true)));
    let restored = show(&app, "restored-yard", false);
    assert_eq!(restored[centre..centre + 4], green);
    click(&mut app);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.production().is_empty());
    assert_eq!(s.sim.credits(), 100);
    assert_eq!(
        s.sim.buildings().iter().filter(|b| b.cell == site).count(),
        1
    );
}
