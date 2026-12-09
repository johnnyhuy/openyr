use super::*;
use crate::menu_flow::Scratch;
use yr_app::frontend::Preview;
use yr_app::menu::{maps::MapChoice, Button};

#[test]
fn obsolete_chooser_worker_releases_slot_without_publishing_after_return() {
    let root = Scratch::new();
    let directory = root.0.to_str().unwrap();
    let map = "[Map]\nTheater=TEMPERATE\nSize=0,0,2,2\nLocalSize=0,0,2,2\n        [IsoMapPack5]\n1=EwAPACABAAEAAAAAAAAAAAAAAAARAAA=\n        [Preview]\nSize=0,0,2,2\n[PreviewPack]\n1=EAAMAB0KFB4KFB4KFB4KFB4RAAA=\n";
    std::fs::write(root.0.join("FIRST.MAP"), map).unwrap();
    let expected = [10, 20, 30, 255].repeat(4);

    for reopen in [false, true] {
        let mut app = new_app(directory.into(), "FIRST.MAP".into(), 1);
        app.menu.front = true;
        app.menu.maps.entries = ["FIRST", "SECOND"]
            .into_iter()
            .map(|title| MapChoice {
                asset: format!("{title}.MAP"),
                title: title.into(),
            })
            .collect();
        app.prepare_map_chooser();
        app.open_menu(Page::ChooseMap);

        let (send, receiver) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        app.chooser_job = Some(Job {
            index: 0,
            epoch: app.chooser_epoch,
            asset: "FIRST.MAP".into(),
            stop: stop.clone(),
            receiver,
        });

        if reopen {
            app.menu_key_code(KeyCode::Escape, None, false);
            assert_eq!(app.menu.page, Page::SinglePlayer);
            app.open_map_chooser();
        } else {
            app.menu_key_code(KeyCode::ArrowDown, None, false);
            assert_eq!(app.menu.maps.selected, 1);
            app.menu_key_code(KeyCode::ArrowUp, None, false);
        }
        assert_eq!(app.menu.page, Page::ChooseMap);
        assert_eq!(app.menu.maps.selected, 0);
        assert!(stop.load(Ordering::Relaxed));
        assert!(Arc::ptr_eq(&app.chooser_job.as_ref().unwrap().stop, &stop));
        assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));
        app.menu_key_code(KeyCode::Enter, None, false);
        assert_eq!(app.menu.page, Page::ChooseMap);

        let late = if reopen {
            Err("obsolete renderer error".into())
        } else {
            Ok(Preview {
                width: 2,
                height: 2,
                rgba: [255, 20, 10, 255].repeat(4),
                authored: false,
                setup: Default::default(),
                starts: [None; 8],
                free_for_all_starts: [false; 8],
                map_rect: (0, 0, 2, 2),
                local_rect: (0, 0, 2, 2),
                generated_start_pixels: [None; 8],
            })
        };
        send.send(late).ok().unwrap();
        app.poll_map_chooser();
        let replacement = app.chooser_job.as_ref().unwrap();
        assert_ne!(Arc::as_ptr(&replacement.stop), Arc::as_ptr(&stop));
        assert!(!replacement.stop.load(Ordering::Relaxed));
        assert!(app.chooser_preview.is_none() && app.menu.maps.error.is_none());
        assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));

        let deadline = Instant::now() + Duration::from_secs(5);
        while app.chooser_job.is_some() {
            app.poll_map_chooser();
            assert!(
                Instant::now() < deadline,
                "replacement preview did not settle"
            );
            std::thread::yield_now();
        }
        assert!(app.menu.maps.error.is_none());
        assert_eq!(app.menu.maps.ready, Some(0));
        assert_eq!(app.chooser_preview.as_ref().unwrap().rgba, expected);
        assert!(app.menu.buttons().contains(&(Button::UseMap, true)));
        app.menu_key_code(KeyCode::Enter, None, false);
        assert_eq!(app.menu.page, Page::Skirmish);
        assert_eq!(app.front_preview.as_ref().unwrap().rgba, expected);
        assert_eq!(app.map_name, "FIRST.MAP");
        let case = if reopen {
            "close/reopen and late error"
        } else {
            "A/B/A and late success"
        };
        println!("{case}. Cancelled worker retained its slot until completion. The fresh preview alone enabled Use Map.");
    }
}
