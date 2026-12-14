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
        s.step(&[deploy]);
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
