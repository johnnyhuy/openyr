use super::*;
use sidebar::Category::{self, Defences, Structures};
use yr_app::{match_config::Country, snapshot};

fn record(s: &Session, country: Country, label: &str) {
    let Some(dir) = std::env::var_os("OPENYR_SIDEBAR_PRIVATE") else {
        return;
    };
    let path = PathBuf::from(dir).join(country.id());
    std::fs::create_dir_all(&path).unwrap();
    snapshot::save(s, &path.join(format!("{label}.oyrsave"))).unwrap();
}

// Select the observed coverage without assuming a particular factory speed.
fn reach_mask(s: &mut Session, slot: usize, mask: i64) {
    for _ in 0..1000 {
        let (done, total) = s.slot_status(slot).1.unwrap();
        if 1 + 54 * done / total == mask {
            return;
        }
        s.step(&[]);
    }
    panic!("production never reached mask {mask}");
}

fn tap(app: &mut App, code: KeyCode) {
    key(app, code, ElementState::Pressed);
    key(app, code, ElementState::Released);
}

#[test]
fn retail_sidebar_mobile_tabs_follow_available_orders_and_keep_paid_work() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for country in [Country::America, Country::Russia, Country::Yuri] {
        let (mut app, _, _) = scene((640, 480));
        let mut s = super::mobile_opening::match_on(root, country, 10);
        let [_, power, ..] = country.side().buildings();
        assert!(Category::ALL
            .into_iter()
            .all(|c| !sidebar::tab_enabled(&s, c)));
        assert_eq!(s.displayed_credits(), 143);
        assert_eq!(s.sim.credits(), 10_000);
        record(&s, country, "empty");
        let deploy = s.sim.units().iter().find_map(|u| s.deploy(u.id)).unwrap();
        // Start aligned so the first plant is available while the counter
        // still shows less than its price. The opening tests cover the turn.
        let Command::Deploy { id, .. } = deploy else {
            unreachable!()
        };
        s.step(&[Command::SetMapUnitFacing { id, facing: 128 }, deploy]);
        record(&s, country, "yard");
        let bunker = country != Country::America;
        assert_eq!(
            Category::ALL.map(|c| sidebar::tab_enabled(&s, c)),
            [true, bunker, false, false]
        );
        let slot = sidebar::slots(&s, Structures).next().unwrap();
        assert_eq!(s.buildables[slot].id, power);
        assert!(s.displayed_credits() < s.buildables[slot].cost);
        assert!(
            s.slot_available(slot),
            "affordability uses the actual balance"
        );
        let before = snapshot::encode(&s).unwrap();
        app.session = Some(s);
        let left = 640. - f64::from(sidebar::WIDTH);
        for (x, expected) in [
            (100., Structures),
            (65., if bunker { Defences } else { Structures }),
            (130., if bunker { Defences } else { Structures }),
        ] {
            app.pointer_moved((left + x, 210.));
            click(&mut app);
            assert_eq!(app.sidebar_view.category, expected);
        }
        tap(&mut app, KeyCode::KeyE);
        tap(&mut app, KeyCode::KeyR);
        assert_eq!(
            app.sidebar_view.category,
            if bunker { Defences } else { Structures }
        );
        tap(&mut app, KeyCode::KeyQ);
        assert_eq!(app.sidebar_view.category, Structures);
        assert!(app.pending.is_empty());
        assert!(snapshot::encode(app.session.as_ref().unwrap()).unwrap() == before);
        app.pointer_moved((left + 22., 228.));
        click(&mut app);
        assert_eq!(app.pending.len(), 1);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        // Allied and Yuri reference captures. Exercise the shared gold
        // panel at the same phases on the Soviet side.
        let (paid_mask, held_mask) = if bunker { (17, 50) } else { (12, 33) };
        reach_mask(s, slot, paid_mask);
        assert!(s.slot_head(slot).unwrap().paid > 0);
        record(s, country, "paid");
        reach_mask(s, slot, held_mask);
        app.sidebar_right_click(slot);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        let held = *s.slot_head(slot).unwrap();
        assert!(held.held);
        record(s, country, "held");
        for _ in 0..15 {
            s.step(&[])
        }
        assert_eq!(s.slot_head(slot), Some(&held));
        app.sidebar_click(slot);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        assert!(!s.slot_head(slot).unwrap().held);
        assert_eq!(s.slot_status(slot).0, 1);
        for _ in 0..1000 {
            if s.ready_structure() == Some(slot) {
                break;
            }
            s.step(&[]);
        }
        assert_eq!(s.ready_structure(), Some(slot));
        record(s, country, "ready");
        app.sidebar_right_click(slot);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        assert!(s.slot_head(slot).is_none());
        assert_eq!(s.sim.credits(), 10_000);
        assert!(s.displayed_credits() < s.sim.credits());
        record(s, country, "refund");
        for _ in 0..60 {
            s.step(&[]);
        }
        assert_eq!(s.displayed_credits(), s.sim.credits());
        record(s, country, "settled");
    }
}

fn order_first(app: &mut App, code: KeyCode, right: bool) {
    tap(app, code);
    app.pointer_moved((505., 239.));
    let button = if right {
        MouseButton::Right
    } else {
        MouseButton::Left
    };
    app.pointer_button(ElementState::Pressed, button);
    app.pointer_button(ElementState::Released, button);
    assert_eq!(app.pending.len(), 1);
    app.tick_session();
}

#[test]
fn retail_sidebar_yard_queues_hold_and_refund_independently() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let country = Country::Yuri;
    let mut s = super::mobile_opening::match_on(dir.to_str().unwrap(), country, 10);
    let deploy = s.sim.units().iter().find_map(|u| s.deploy(u.id)).unwrap();
    super::mobile_opening::deploy_yard(&mut s, deploy);
    let power = sidebar::slots(&s, Structures).next().unwrap();
    let bunker = sidebar::slots(&s, Defences).next().unwrap();
    assert_eq!(
        (s.buildables[power].cost, s.buildables[bunker].cost),
        (600, 400)
    );
    let (mut app, _, _) = scene((640, 480));
    app.session = Some(s);
    order_first(&mut app, KeyCode::KeyW, false);
    record(app.session.as_ref().unwrap(), country, "defence");
    order_first(&mut app, KeyCode::KeyQ, false);
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.sim.production().len(), 2);
    for _ in 0..60 {
        if s.slot_head(power).unwrap().paid >= 44 {
            break;
        }
        s.step(&[]);
    }
    order_first(&mut app, KeyCode::KeyQ, true);
    let s = app.session.as_mut().unwrap();
    let held = *s.slot_head(power).unwrap();
    assert!(held.held);
    assert_eq!(held.paid, 44);
    record(s, country, "held-pair");
    let saved = snapshot::encode(s).unwrap();
    s.step(&[]);
    snapshot::restore(s, &saved).unwrap();
    assert!(saved == snapshot::encode(s).unwrap());
    for _ in 0..600 {
        if s.slot_head(bunker).unwrap().done() {
            break;
        }
        s.step(&[]);
    }
    assert!(s.slot_head(bunker).unwrap().done());
    assert_eq!(s.slot_head(power), Some(&held));
    assert_eq!(s.sim.credits(), 9600 - held.paid);
    record(s, country, "held-ready");
    order_first(&mut app, KeyCode::KeyQ, true);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.credits(), 9600);
    assert!(s.slot_head(bunker).unwrap().done());
    record(s, country, "single-ready");
    order_first(&mut app, KeyCode::KeyW, true);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.credits(), 10000);
    assert!(s.sim.production().is_empty());
    record(s, country, "cleared");
}

#[test]
fn retail_sidebar_yard_queues_place_either_ready_order_after_load() {
    let Some(dir) = retail_directory() else {
        return;
    };
    for country in [Country::Russia, Country::Yuri] {
        let mut s = super::mobile_opening::match_on(dir.to_str().unwrap(), country, 10);
        let deploy = s.sim.units().iter().find_map(|u| s.deploy(u.id)).unwrap();
        super::mobile_opening::deploy_yard(&mut s, deploy);
        let power = sidebar::slots(&s, Structures).next().unwrap();
        let defence = sidebar::slots(&s, Defences).next().unwrap();
        let (mut app, _, _) = scene((640, 480));
        app.session = Some(s);
        order_first(&mut app, KeyCode::KeyQ, false);
        order_first(&mut app, KeyCode::KeyW, false);
        let s = app.session.as_mut().unwrap();
        record(s, country, "pair");
        for _ in 0..800 {
            if s.slot_ready(power) && s.slot_ready(defence) {
                break;
            }
            s.step(&[]);
        }
        assert_eq!(s.ready_structures().collect::<Vec<_>>(), [power, defence]);
        assert_eq!(
            s.sim.credits(),
            10000 - s.buildables[power].cost - s.buildables[defence].cost
        );
        record(s, country, "dual-ready");
        let saved = snapshot::encode(s).unwrap();
        for (key, slot, other) in [
            (KeyCode::KeyQ, power, defence),
            (KeyCode::KeyW, defence, power),
        ] {
            snapshot::restore(app.session.as_mut().unwrap(), &saved).unwrap();
            tap(&mut app, key);
            app.pointer_moved((505., 239.));
            click(&mut app);
            assert_eq!(app.placing, Some(slot));
            app.tick_session();
            assert_eq!(app.placing, Some(slot));
            let origin = super::placement::valid(&app, slot);
            let s = app.session.as_ref().unwrap();
            app.pending.push(s.place(slot, origin).unwrap());
            app.tick_session();
            assert_eq!(app.placing, None);
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.ready_structures().collect::<Vec<_>>(), [other]);
            assert!(s
                .sim
                .buildings()
                .iter()
                .any(|b| b.cell == origin && usize::from(b.kind) == slot));
            record(
                s,
                country,
                if slot == power {
                    "placed-power"
                } else {
                    "placed-defence"
                },
            );
        }
    }
}

#[test]
fn sidebar_yard_queues_migrate_a_legacy_defence_after_hash_verification() {
    let mut s = session_with_rules("", "[GAPILE]\nBuildCat=Combat\n");
    let def = sidebar::slots(&s, Defences).next().unwrap();
    let power = sidebar::slots(&s, Structures).next().unwrap();
    let mut legacy = s.produce(def).unwrap();
    let Command::Produce {
        ref mut factory, ..
    } = legacy
    else {
        unreachable!()
    };
    *factory = yr_sim::Factory::Building;
    s.step(&[legacy]);
    assert!(s.sim.production()[0].done());
    let old = snapshot::encode(&s).unwrap();
    let mut damaged = old.clone();
    damaged[28] ^= 1;
    assert!(snapshot::restore(&mut s, &damaged)
        .unwrap_err()
        .contains("state hash mismatch"));
    assert!(snapshot::encode(&s).unwrap() == old);
    snapshot::restore(&mut s, &old).unwrap();
    assert!(s.slot_ready(def));
    assert_eq!(s.slot_head(def).unwrap().factory, yr_sim::Factory::Defence);
    assert!(s.produce(power).is_some());
    let current = snapshot::encode(&s).unwrap();
    snapshot::restore(&mut s, &current).unwrap();
    assert!(snapshot::encode(&s).unwrap() == current);
    s.step(&[s.cancel(def).unwrap()]);
    assert!(s.sim.production().is_empty());
}
