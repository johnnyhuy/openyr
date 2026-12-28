use super::*;

fn chooser() -> App {
    let mut app = new_app(String::new(), String::new(), 1);
    app.menu.front = true;
    app.menu.set(Page::ChooseMap);
    app.menu.maps.entries = (0..40)
        .map(|i| yr_app::menu::maps::MapChoice {
            asset: format!("M{i}.MAP"),
            title: format!("Map {i}"),
        })
        .collect();
    app.menu.maps.top = 4;
    app
}

#[test]
fn invalid_surface_mapping_cancels_every_pointer_gesture() {
    for mapped in [
        None,
        Some((-1.0, 30.0)),
        Some((1280.0, 30.0)),
        Some((30.0, -1.0)),
        Some((30.0, 800.0)),
        Some((f64::NAN, 30.0)),
        Some((30.0, f64::INFINITY)),
    ] {
        let mut app = chooser();
        app.pointer_moved((500.0, 300.0));
        app.left_down = Some(app.cursor);
        app.right_down = Some(app.cursor);
        app.right_panning = true;
        app.radar_drag = true;
        app.menu.pressed = Some(yr_app::menu::Button::UseMap);
        app.menu.maps.drag = Some((200, 4));
        app.camera.edge_armed = true;
        app.pointer_frame_moved(mapped);
        assert!(!app.pointer.inside && !app.camera.edge_armed);
        assert!(app.left_down.is_none() && app.right_down.is_none());
        assert!(!app.right_panning && !app.radar_drag);
        assert!(app.menu.pressed.is_none() && app.menu.maps.drag.is_none());
        app.pointer_button(ElementState::Released, MouseButton::Left);
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
        assert_eq!(app.menu.maps.top, 4);
        assert_eq!(app.menu.page, Page::ChooseMap);
    }
}

#[test]
fn wheel_requires_fresh_in_frame_motion_and_ignores_empty_or_invalid_deltas() {
    let mut app = chooser();
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    assert_eq!(app.menu.maps.top, 4);
    app.pointer_moved((500.0, 300.0));
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    assert_eq!(app.menu.maps.top, 5);
    for y in [0.0, f32::NAN, f32::INFINITY] {
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, y));
    }
    assert_eq!(app.menu.maps.top, 5);
    app.focus_changed(false);
    app.pointer_moved((500.0, 300.0));
    assert!(!app.pointer.inside);
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    app.focus_changed(true);
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    assert_eq!(app.menu.maps.top, 5);
    app.pointer_moved((500.0, 300.0));
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    assert_eq!(app.menu.maps.top, 6);
    for physical in [(f64::NAN, 0.0), (f64::MAX, 0.0), (0.0, f64::NEG_INFINITY)] {
        app.pointer_moved(physical);
        assert!(!app.pointer.inside);
    }
}

#[test]
fn surface_change_between_press_and_release_cannot_activate_a_menu_control() {
    let mut app = new_app(String::new(), String::new(), 1);
    app.menu.front = true;
    app.menu.set(Page::Main);
    let index = app
        .menu
        .buttons()
        .iter()
        .position(|b| b.0 == yr_app::menu::Button::Quit)
        .unwrap();
    let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
    let (x, y, _, _) = layout.button(index, yr_app::menu::Button::Quit);
    let position = (
        layout.origin.0 + f64::from(x + 10) * layout.scale,
        layout.origin.1 + f64::from(y + 10) * layout.scale,
    );
    app.pointer_moved(position);
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    assert_eq!(app.menu.pressed, Some(yr_app::menu::Button::Quit));
    app.invalidate_pointer();
    app.pointer_button(ElementState::Released, MouseButton::Left);
    app.pointer_moved(position);
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.page, Page::Main);
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.page, Page::Exit);
}

#[test]
fn unusable_resize_blocks_pointer_until_fresh_motion_after_restore() {
    use yr_app::menu::Button;

    for (unusable, scale) in [
        ((0, 800), 1.0),
        ((1280, 0), 1.0),
        ((0, 0), 1.0),
        ((1280, 800), f64::NAN),
    ] {
        let mut app = chooser();
        let (width, height) = app.camera_size();
        let layout = Layout::for_state(&app.menu, width, height);
        let index = app
            .menu
            .buttons()
            .iter()
            .position(|b| b.0 == Button::Back)
            .unwrap();
        let (x, y, _, _) = layout.button(index, Button::Back);
        let back = (
            layout.origin.0 + f64::from(x + 10) * layout.scale,
            layout.origin.1 + f64::from(y + 10) * layout.scale,
        );
        let wheel = MouseScrollDelta::LineDelta(0.0, -1.0);

        app.pointer_moved(back);
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert_eq!(app.menu.pressed, Some(Button::Back));
        app.resize_window(unusable, scale).unwrap();
        assert_eq!(app.camera_size(), (width, height));
        app.pointer_moved(back);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        app.pointer_wheel(wheel);
        assert_eq!(app.menu.maps.top, 4, "{unusable:?} at {scale}");
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert!(app.menu.pressed.is_none());
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.page, Page::ChooseMap);
        assert!(!app.pointer.inside);

        app.resize_window((width, height), 1.0).unwrap();
        app.pointer_wheel(wheel);
        assert_eq!(app.menu.maps.top, 4);
        app.pointer_moved(back);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.page, Page::ChooseMap);
        app.pointer_wheel(wheel);
        assert_eq!(app.menu.maps.top, 5);
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.page, Page::SinglePlayer);
    }
}

#[test]
fn menu_motion_keeps_the_first_match_pan_delta_local() {
    let mut app = new_app(String::new(), String::new(), 1);
    app.map = Some(yr_render::RenderedMap {
        width: 4000,
        height: 4000,
        rgba: Vec::new(),
        terrain_coverage: None,
        lighting: None,
        summary: String::new(),
        origin_x: 0,
        origin_y: 0,
        scale: 1,
    });
    app.view.cam_x = 100.0;
    app.view.cam_y = 100.0;
    app.view.zoom = 1.0;
    app.menu.front = true;
    app.menu.set(Page::Main);
    app.pointer_moved((250.0, 250.0));
    app.menu.front = false;
    app.menu.set(Page::Closed);
    app.selected.insert(17);
    app.pointer_button(ElementState::Pressed, MouseButton::Right);
    app.pointer_moved((260.0, 255.0));
    assert_eq!((app.view.cam_x, app.view.cam_y), (90.0, 95.0));
    app.pointer_button(ElementState::Released, MouseButton::Right);
    assert!(app.selected.contains(&17));
    app.pointer_button(ElementState::Pressed, MouseButton::Right);
    app.invalidate_pointer();
    app.pointer_moved((700.0, 400.0));
    app.pointer_button(ElementState::Released, MouseButton::Right);
    assert!(app.selected.contains(&17));
    assert_eq!((app.view.cam_x, app.view.cam_y), (90.0, 95.0));
}

#[test]
fn retail_pointer_guards_preserve_match_saves_and_valid_world_actions() {
    let directory = crate::menu_flow::retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let mut app = new_app(directory.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let unit = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .units()
        .iter()
        .find(|u| u.owner == yr_sim::OWNER_PLAYER)
        .unwrap()
        .clone();
    app.view.center_on_ground(
        app.map.as_ref().unwrap(),
        app.session.as_ref().unwrap().sim.terrain(),
        (unit.x.raw() as f32 / 256.0, unit.y.raw() as f32 / 256.0),
        (WIN_W - SIDEBAR_W, WIN_H),
    );
    let position = (f64::from((WIN_W - SIDEBAR_W) / 2), f64::from(WIN_H / 2));
    app.pointer_moved(position);
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert!(app.selected.contains(&unit.id));
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    app.invalidate_pointer();
    app.pointer_button(ElementState::Released, MouseButton::Left);
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, 1.0));
    assert!(app.pending.is_empty());
    assert!(app.selected.contains(&unit.id));
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
}

mod drag;

mod cancel;

#[test]
fn menu_wheel_ignores_margins_inside_the_framebuffer() {
    let mut differences = Vec::new();
    for (width, height) in [(1280, 800), (700, 480)] {
        for (name, front, page) in [
            ("map chooser", true, Page::ChooseMap),
            ("saved matches", false, Page::Load),
            (
                "pause recovery",
                false,
                Page::Message {
                    text: "Diagnostic line\n".repeat(80),
                    back: Box::new(Page::Save),
                },
            ),
            (
                "recovery message",
                true,
                Page::Message {
                    text: "Diagnostic line\n".repeat(80),
                    back: Box::new(Page::Main),
                },
            ),
        ] {
            let mut app = chooser();
            app.resize_window((width, height), 1.0).unwrap();
            app.menu.front = front;
            app.menu.set(page);
            app.menu.slots = (0..40)
                .map(|i| yr_app::menu::Slot {
                    name: format!("Match {i}"),
                    path: PathBuf::from(format!("Match {i}.oyrsave")),
                })
                .collect();
            app.menu.select_slot(2);
            let size = app.camera_size();
            assert_eq!(size, (width, height));
            let layout = Layout::for_state(&app.menu, width, height);
            let current = |app: &App| {
                let top = match app.menu.page {
                    Page::ChooseMap => app.menu.maps.top,
                    Page::Load => app.menu.scroll,
                    _ => app.menu.message_scroll,
                };
                (top, app.menu.wheel_remainder)
            };
            let middle = (f64::from(width) / 2.0, f64::from(height) / 2.0);
            let margin = (layout.origin.0 - 1.0, middle.1);
            assert!(layout.local(middle).is_some() && layout.local(margin).is_none());
            let half_row = MouseScrollDelta::LineDelta(0.0, -0.5);
            app.pointer_moved(middle);
            let top = current(&app).0;
            app.pointer_wheel(half_row);
            assert_eq!(current(&app), (top, 0.5));
            app.pointer_moved(margin);
            assert!(app.pointer.active(size, app.cursor));
            app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -2.25));
            let after_margin = current(&app);

            if let Some(out) = std::env::var_os("OPENYR_MENU_MARGIN_WHEEL_PROOF")
                .filter(|_| width == 1280 && name == "map chooser")
            {
                let mut frame = vec![0; (width * height * 4) as usize];
                app.compose(&mut frame, width, height);
                std::fs::write(
                    PathBuf::from(out).join("menu-margin-wheel.png"),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }

            app.pointer_moved(middle);
            app.pointer_wheel(half_row);
            let after_return = current(&app);
            println!("{width}x{height} {name}: top began at {top}, margin {after_margin:?}, return {after_return:?}");
            if after_margin != (top, 0.5) || after_return != (top + 1, 0.0) {
                differences.push((width, height, name, after_margin, after_return));
            }
            assert_eq!(app.menu.selected, Some(2));
        }
    }
    assert!(
        differences.is_empty(),
        "menu margins consumed wheel input: {differences:?}"
    );
}

#[test]
fn menu_wheel_accumulates_pixel_and_fractional_line_motion() {
    let mut app = chooser();
    app.pointer_moved((500.0, 300.0));
    menu_wheel_proof(&app, "00-start");
    for _ in 0..4 {
        app.pointer_wheel(MouseScrollDelta::PixelDelta(
            winit::dpi::PhysicalPosition::new(0.0, -10.0),
        ));
        assert_eq!(
            app.menu.maps.top, 4,
            "sub-row trackpad motion must accumulate"
        );
    }
    menu_wheel_proof(&app, "01-partial");
    app.pointer_wheel(MouseScrollDelta::PixelDelta(
        winit::dpi::PhysicalPosition::new(0.0, -10.0),
    ));
    assert_eq!(app.menu.maps.top, 5);
    menu_wheel_proof(&app, "02-one-row");
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -3.5));
    assert_eq!(app.menu.maps.top, 8);
    menu_wheel_proof(&app, "03-multi-row");
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -0.5));
    assert_eq!(app.menu.maps.top, 9);
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, f32::MAX));
    assert_eq!(app.menu.maps.top, 0);
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -f32::MAX));
    assert_eq!(app.menu.maps.top, 22);
    for y in [0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        app.pointer_wheel(MouseScrollDelta::PixelDelta(
            winit::dpi::PhysicalPosition::new(0.0, y),
        ));
        assert_eq!(app.menu.maps.top, 22);
    }
}

#[test]
fn battle_scrollbar_remains_visible_without_stock_art() {
    let mut app = chooser();
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.maps.selected = 7;
    app.menu.maps.ready = Some(7);
    let initial_top = app.menu.maps.top;
    let initial_thumb = app.menu.maps.thumb().0;
    let pixel = |app: &App, x: usize, y: usize| {
        let mut frame = vec![0; 800 * 600 * 4];
        app.compose(&mut frame, 800, 600);
        let offset = (y * 800 + x) * 4;
        <[u8; 4]>::try_from(&frame[offset..offset + 4]).unwrap()
    };
    let click = |app: &mut App, y: f64| {
        app.pointer_moved((525.5, y));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        app.pointer_button(ElementState::Released, MouseButton::Left);
    };

    menu_wheel_proof(&app, "scrollbar-initial");
    let glyph = [216, 232, 240, 255];
    assert_eq!(pixel(&app, 524, 136), glyph, "up arrow tip");
    assert_eq!(pixel(&app, 521, 140), glyph, "up arrow base");
    assert_eq!(pixel(&app, 524, 461), glyph, "down arrow tip");
    assert_eq!(pixel(&app, 521, 457), glyph, "down arrow base");
    let track = pixel(&app, 525, 420);
    let thumb = pixel(&app, 525, initial_thumb as usize + 12);
    assert_ne!(thumb, track, "thumb must contrast with the track");

    click(&mut app, 139.5);
    assert_eq!(app.menu.maps.top, initial_top - 1);
    click(&mut app, 460.5);
    assert_eq!(app.menu.maps.top, initial_top);
    app.pointer_moved((525.5, f64::from(initial_thumb + 12) + 0.5));
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    assert!(app.menu.maps.drag.is_some());
    app.pointer_moved((525.5, 420.5));
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.maps.top, app.menu.maps.last_top());
    assert_eq!(pixel(&app, 525, 420), thumb);
    assert_eq!(pixel(&app, 525, initial_thumb as usize + 12), track);
    assert_eq!(app.menu.maps.selected, 7);
    assert_eq!(app.menu.maps.ready, Some(7));
    assert!(app.menu.maps.drag.is_none() && app.chooser_job.is_none());
    menu_wheel_proof(&app, "scrollbar-last-page");
    println!("Both scrollbar arrows are visible and clickable. Dragging the visible thumb from row {initial_top} shows the last page at row {} and keeps the selected preview.", app.menu.maps.top);
}

#[test]
fn battle_thumb_drag_tracks_through_menu_margins() {
    for size in [(WIN_W, WIN_H), (1000, 700)] {
        let mut app = chooser();
        app.resize_window(size, 1.0).unwrap();
        app.menu.maps.selected = 7;
        app.menu.maps.ready = Some(7);
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let margin_x = layout.origin.0 - 10.0;
        let to_y = |y| layout.origin.1 + y * layout.scale;
        let start = app.menu.maps.top;
        let grab_y = to_y(f64::from(app.menu.maps.thumb().0) + 12.5);

        app.pointer_moved((margin_x, grab_y));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.maps.top, start);
        assert!(app.menu.maps.drag.is_none());

        app.pointer_moved((layout.origin.0 + 525.5 * layout.scale, grab_y));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert!(app.menu.maps.drag.is_some());
        app.pointer_moved((margin_x, to_y(420.5)));
        println!(
            "{size:?} Battle side margin: row {start} to {}",
            app.menu.maps.top
        );
        if size == (WIN_W, WIN_H) {
            menu_wheel_proof(&app, "battle-margin");
        }
        assert_eq!(app.menu.maps.top, app.menu.maps.last_top());
        assert_eq!(app.menu.maps.selected, 7);
        assert_eq!(app.menu.maps.ready, Some(7));

        app.pointer_button(ElementState::Released, MouseButton::Left);
        app.pointer_moved((margin_x, to_y(155.0)));
        assert!(app.menu.maps.drag.is_none());
        assert_eq!(app.menu.maps.top, app.menu.maps.last_top());
        assert_eq!(app.menu.page, Page::ChooseMap);
    }
}

#[test]
fn skirmish_slider_drag_tracks_through_menu_margins() {
    use yr_app::menu::setup::Field;
    for size in [(WIN_W, WIN_H), (1000, 700)] {
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.menu.set(Page::Skirmish);
        app.menu.setup.set(Field::Credits, 7500);
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let margin_y = layout.origin.1 - 10.0;
        let to_x = |x| layout.origin.0 + x * layout.scale;
        let grab_x = to_x(f64::from(app.menu.setup.thumb_x(Field::Credits)) + 5.5);
        app.pointer_moved((grab_x, layout.origin.1 + 320.5 * layout.scale));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert!(app.menu.setup.drag.is_some());

        app.pointer_moved((to_x(600.5), margin_y));
        let credits = app.menu.setup.value(Field::Credits);
        println!("{size:?} Skirmish top margin: 7500 to {credits} credits");
        if size == (WIN_W, WIN_H) {
            menu_wheel_proof(&app, "skirmish-margin");
        }
        assert_eq!(credits, 10000);
        app.pointer_moved((to_x(300.5), margin_y));
        assert_eq!(app.menu.setup.value(Field::Credits), 5000);

        app.pointer_moved((to_x(300.5), -1.0));
        app.pointer_moved((to_x(600.5), margin_y));
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert!(app.menu.setup.drag.is_none());
        assert_eq!(app.menu.setup.value(Field::Credits), 5000);
        assert_eq!(app.menu.page, Page::Skirmish);
    }
}

#[test]
fn options_tab_continues_from_a_mouse_selected_slider() {
    use yr_app::menu::{options::Slider, Button};

    let slider = Button::Slider(Slider::Sound);
    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.menu.set(Page::Options);
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let focused = |app: &App| app.menu.buttons()[app.menu.focus].0;
        let tab = |app: &mut App, shift| {
            app.modifiers_changed(if shift {
                winit::keyboard::ModifiersState::SHIFT
            } else {
                winit::keyboard::ModifiersState::empty()
            });
            let key = PhysicalKey::Code(KeyCode::Tab);
            app.keyboard_input(key, ElementState::Pressed, None, false, false);
            app.keyboard_input(key, ElementState::Released, None, false, false);
        };

        tab(&mut app, false);
        assert_eq!(focused(&app), Button::Keyboard);
        app.menu.set(Page::Options);
        tab(&mut app, true);
        assert_eq!(focused(&app), Button::Back);

        let (_, y, _, _) = Slider::Sound.rect();
        let grab_x = Slider::Sound.thumb(app.menu.settings.volume[1]) + 5;
        let position = (
            layout.origin.0 + (f64::from(grab_x) + 0.5) * layout.scale,
            layout.origin.1 + (f64::from(y) + 10.5) * layout.scale,
        );
        for (shift, expected) in [(false, Slider::Voice), (true, Slider::Music)] {
            app.modifiers_changed(winit::keyboard::ModifiersState::empty());
            app.pointer_moved(position);
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert_eq!(focused(&app), slider);
            assert!(!app.menu.keyboard_focus);
            tab(&mut app, shift);
            assert_eq!(
                focused(&app),
                Button::Slider(expected),
                "{size:?}, Shift={shift}"
            );
            assert!(app.menu.keyboard_focus);
            assert_eq!(app.menu.settings.volume, [10; 3]);
            println!("{size:?}: click Sound, Shift={shift} Tab -> {expected:?}, volume unchanged");
            if size == (800, 600) {
                let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
                app.compose(&mut frame, size.0, size.1);
                let (x, y, _, height) = expected.rect();
                let offset = ((y + height - 1) * size.0 as i32 + x + 4) as usize * 4;
                // The front compositor presents yellow in RGB565.
                assert_eq!(&frame[offset..offset + 4], &[248, 252, 0, 255]);
                if let Some(dir) = std::env::var_os("OPENYR_OPTIONS_FOCUS_PROOF") {
                    let dir = PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    let name = if shift {
                        "shift-tab-music"
                    } else {
                        "tab-voice"
                    };
                    std::fs::write(
                        dir.join(format!("{name}.png")),
                        yr_render::png::encode_rgba(size.0, size.1, &frame),
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[test]
fn options_keyboard_focus_shows_the_control_hint_without_hover() {
    use yr_app::menu::{options::Slider, Button};

    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(Page::Options);
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let render = |app: &App| {
            let (w, h) = size;
            let mut frame = vec![0; (w * h * 4) as usize];
            app.compose(&mut frame, w, h);
            frame
        };
        let status_start =
            (layout.origin.1 + 578.0 * layout.scale).ceil() as usize * size.0 as usize * 4;
        let cursor = |x, y| {
            (
                layout.origin.0 + x * layout.scale,
                layout.origin.1 + y * layout.scale,
            )
        };
        app.pointer_moved(cursor(50.5, 50.5));
        let idle = render(&app);
        for _ in 0..6 {
            let tab = PhysicalKey::Code(KeyCode::Tab);
            app.keyboard_input(tab, ElementState::Pressed, None, false, false);
            app.keyboard_input(tab, ElementState::Released, None, false, false);
        }
        assert!(app.menu.keyboard_focus);
        assert_eq!(
            app.menu.buttons()[app.menu.focus].0,
            Button::Slider(Slider::Sound)
        );
        let focused = render(&app);
        assert!(
            focused[status_start..] != idle[status_start..],
            "{size:?}: focused Sound needs its hint"
        );

        let (x, y, _, _) = Slider::Sound.rect();
        app.pointer_moved(cursor(f64::from(x + 8), f64::from(y + 8)));
        assert!(render(&app)[status_start..] == focused[status_start..]);
        app.pointer_moved(cursor(660.5, 210.5));
        assert!(render(&app)[status_start..] != focused[status_start..]);
        assert_eq!(app.menu.settings.volume, [10; 3]);

        if size == (800, 600) {
            if let Some(dir) = std::env::var_os("OPENYR_OPTIONS_FOCUS_PROOF") {
                let dir = PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                for (name, frame) in [("options-idle", idle), ("options-keyboard-hint", focused)] {
                    std::fs::write(
                        dir.join(format!("{name}.png")),
                        yr_render::png::encode_rgba(size.0, size.1, &frame),
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[test]
fn battle_map_thumb_reaches_the_drawn_track_ends() {
    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        for (length, start) in [(40, 4), (91, 37), (320, 1)] {
            let mut app = chooser();
            app.resize_window(size, 1.0).unwrap();
            app.menu.maps.entries = (0..length)
                .map(|i| yr_app::menu::maps::MapChoice {
                    asset: format!("M{i}.MAP"),
                    title: format!("Map {i:03}"),
                })
                .collect();
            app.menu.maps.top = start;
            app.menu.maps.selected = start;
            app.menu.maps.ready = Some(start);
            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let position = |y: i32| {
                (
                    layout.origin.0 + 525.5 * layout.scale,
                    layout.origin.1 + (f64::from(y) + 0.5) * layout.scale,
                )
            };
            let (thumb_y, _) = app.menu.maps.thumb();
            let grab = thumb_y + 12;
            let last = app.menu.maps.last_top();
            let capture = size == (WIN_W, WIN_H) && length == 91;
            if capture {
                menu_wheel_proof(&app, "chooser-01-before");
            }

            app.pointer_moved(position(grab));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert!(app.menu.maps.drag.is_some());
            app.pointer_moved(position(grab));
            assert_eq!(app.menu.maps.top, start, "stationary grab");
            app.pointer_moved(position(grab + 40));
            assert_eq!(app.menu.maps.top, start + 40 * last / 258);

            // A long list can already share the first row's thumb pixel.
            // In that case, move one pixel up to request the first page.
            app.pointer_moved(position(162.min(grab - 1)));
            println!(
                "{size:?}, {length} maps, row {start}: drag to top shows row {}",
                app.menu.maps.top
            );
            assert_eq!(app.menu.maps.top, 0, "top edge must show the first row");
            assert_eq!(app.menu.maps.row_at((341, 128)), Some(0));
            if capture {
                menu_wheel_proof(&app, "chooser-02-first-page");
            }

            app.pointer_moved(position(420));
            assert_eq!(app.menu.maps.top, last, "bottom edge shows the last page");
            assert_eq!(app.menu.maps.row_at((341, 128 + 17 * 19)), Some(length - 1));
            if capture {
                menu_wheel_proof(&app, "chooser-03-last-page");
            }
            app.pointer_button(ElementState::Released, MouseButton::Left);
            app.pointer_moved(position(grab));
            assert_eq!(app.menu.maps.top, last, "release ends the drag");
            assert!(app.menu.maps.drag.is_none());
            assert_eq!(app.menu.maps.selected, start);
            assert_eq!(app.menu.maps.ready, Some(start));
            assert!(app.chooser_job.is_none() && app.session.is_none());
        }
    }
}

#[test]
fn menu_map_thumb_drag_owns_scroll_until_release() {
    for size in [(WIN_W, WIN_H), (800, 600), (640, 480)] {
        let mut app = chooser();
        app.frame_size = size;
        app.menu.maps.selected = 5;
        app.menu.maps.ready = Some(5);
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let thumb_y = app.menu.maps.thumb().0 + 10;
        let position = |y: i32| {
            (
                layout.origin.0 + 525.0 * layout.scale,
                layout.origin.1 + f64::from(y) * layout.scale,
            )
        };
        let half_row = MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, -25.0));
        app.pointer_moved(position(thumb_y));
        app.pointer_wheel(half_row);
        assert_eq!(app.menu.wheel_remainder, 0.5);

        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert!(app.menu.maps.drag.is_some());
        app.pointer_moved(position(thumb_y + 60));
        let dragged_top = app.menu.maps.top;
        assert!(dragged_top > 4);
        let proof = size == (WIN_W, WIN_H);
        if proof {
            menu_wheel_proof(&app, "thumb-drag");
        }

        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -2.0));
        app.pointer_wheel(half_row);
        let wheel_state = (app.menu.maps.top, app.menu.wheel_remainder);
        if proof {
            menu_wheel_proof(&app, "thumb-wheel");
        }
        app.pointer_moved(position(thumb_y + 61));
        if proof {
            menu_wheel_proof(&app, "thumb-next-motion");
        }
        assert_eq!(app.menu.maps.top, dragged_top);
        assert_eq!(wheel_state, (dragged_top, 0.0), "{size:?}");
        assert!(app.menu.maps.drag.is_some());

        app.pointer_moved(position(thumb_y + 120));
        let final_top = app.menu.maps.top;
        assert!(final_top > dragged_top);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert!(app.menu.maps.drag.is_none());
        app.pointer_wheel(half_row);
        assert_eq!(app.menu.maps.top, final_top);
        app.pointer_wheel(half_row);
        assert_eq!(app.menu.maps.top, final_top + 1);
        assert_eq!(app.menu.maps.selected, 5);
        assert_eq!(app.menu.maps.ready, Some(5));
        if proof {
            menu_wheel_proof(&app, "thumb-released-wheel");
        }
    }
    println!("Three layouts kept the dragged row stable during wheel input and accepted fresh fractional scrolling after release.");
}

#[test]
fn menu_list_wheel_reverses_immediately_after_fractional_overscroll() {
    for page in [Page::ChooseMap, Page::Save, Page::Load, Page::Delete] {
        for at_start in [true, false] {
            for approach in [false, true] {
                let mut app = chooser();
                app.menu.set(page.clone());
                let is_chooser = page == Page::ChooseMap;
                let last = if is_chooser { 22 } else { 30 };
                app.menu.slots = (0..40)
                    .map(|i| yr_app::menu::Slot {
                        name: format!("Match {i}"),
                        path: PathBuf::from(format!("Match {i}.oyrsave")),
                    })
                    .collect();
                app.menu.select_slot(2);
                let selected = (app.menu.selected, app.menu.save_slot_path.clone());
                let endpoint = if at_start { 0 } else { last };
                let inward = if at_start { 1 } else { -1 };
                let start = (endpoint as i32 + inward * i32::from(approach)) as usize;
                if is_chooser {
                    app.menu.maps.top = start;
                } else {
                    app.menu.scroll = start;
                }
                let current = |app: &App| {
                    if is_chooser {
                        app.menu.maps.top
                    } else {
                        app.menu.scroll
                    }
                };
                let proof = is_chooser && at_start && !approach;
                app.pointer_moved((500.0, 300.0));
                let outward_pixels = if approach { 75.0 } else { 25.0 };
                app.pointer_wheel(MouseScrollDelta::PixelDelta(
                    winit::dpi::PhysicalPosition::new(0.0, outward_pixels * f64::from(inward)),
                ));
                assert_eq!(current(&app), endpoint);
                if proof {
                    menu_wheel_proof(&app, "endpoint-before-reversal");
                }
                app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -inward as f32));
                if proof {
                    menu_wheel_proof(&app, "endpoint-after-reversal");
                }
                assert_eq!(
                    current(&app),
                    (endpoint as i32 + inward) as usize,
                    "{page:?}, at_start={at_start}, approach={approach}"
                );
                assert_eq!(app.menu.selected, selected.0);
                assert_eq!(app.menu.save_slot_path, selected.1);
            }
        }
    }
    println!("Both endpoints reverse immediately after fractional overscroll in the map and three saved-match lists.");
}

#[test]
fn menu_wheel_discards_partial_gestures_on_input_and_page_changes() {
    for reset in 0..6 {
        let mut app = chooser();
        app.pointer_moved((500.0, 300.0));
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -0.75));
        assert_eq!(app.menu.maps.top, 4);
        match reset {
            0 => {
                app.menu.set(Page::Pause);
                app.menu.set(Page::ChooseMap);
            }
            1 => app.invalidate_pointer(),
            2 => {
                app.focus_changed(false);
                app.focus_changed(true);
            }
            3 => app.menu_key_code(KeyCode::Tab, None, false),
            4 => {
                app.pointer_moved((800.0, 600.0));
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                app.pointer_button(ElementState::Released, MouseButton::Left);
            }
            _ => app.cancel_pointer_action(),
        }
        assert_eq!(app.menu.page, Page::ChooseMap);
        app.pointer_moved((500.0, 300.0));
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -0.25));
        assert_eq!(app.menu.maps.top, 4, "reset {reset}");
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -0.75));
        assert_eq!(app.menu.maps.top, 5, "fresh gesture after reset {reset}");
    }
}

#[test]
fn menu_wheel_preserves_slots_and_scrolls_dialogs_by_complete_rows() {
    for page in [Page::Save, Page::Load, Page::Delete] {
        let mut app = chooser();
        app.menu.set(page);
        app.menu.slots = (0..40)
            .map(|i| yr_app::menu::Slot {
                name: format!("Match {i}"),
                path: PathBuf::from(format!("Match {i}.oyrsave")),
            })
            .collect();
        app.menu.select_slot(2);
        let name = app.menu.name.clone();
        let path = app.menu.save_slot_path.clone();
        app.pointer_moved((500.0, 300.0));
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -3.5));
        assert_eq!(app.menu.scroll, 3);
        assert_eq!(app.menu.selected, Some(2));
        assert_eq!(app.menu.name, name);
        assert_eq!(app.menu.save_slot_path, path);
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -f32::MAX));
        assert_eq!(app.menu.scroll, 30);
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, 1.0));
        assert_eq!(app.menu.scroll, 29, "overscroll must not delay reversal");
    }
    for page in [
        Page::Message {
            text: "diagnostic line\n".repeat(100),
            back: Box::new(Page::Pause),
        },
        Page::Confirm(yr_app::menu::Intent::Load(PathBuf::from("W".repeat(5000)))),
    ] {
        let mut app = chooser();
        app.menu.front = false;
        app.menu.set(page);
        app.pointer_moved((500.0, 300.0));
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -3.5));
        assert_eq!(app.menu.message_scroll, 3);
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -0.5));
        assert_eq!(app.menu.message_scroll, 4);
    }
}

#[test]
fn dialog_wheel_reverses_immediately_at_both_text_edges() {
    use winit::dpi::PhysicalPosition;

    for front in [false, true] {
        for (name, page) in [
            (
                "message",
                Page::Message {
                    text: (1..=100)
                        .map(|i| format!("Diagnostic line {i:03}\n"))
                        .collect(),
                    back: Box::new(Page::Pause),
                },
            ),
            (
                "confirmation",
                Page::Confirm(yr_app::menu::Intent::Load(PathBuf::from("W".repeat(5000)))),
            ),
        ] {
            let mut app = chooser();
            app.menu.front = front;
            app.menu.set(page.clone());
            app.pointer_moved((500.0, 300.0));
            let focus = app.menu.focus;
            let skin = if front { "front" } else { "pause" };
            let wheel = |app: &mut App, y| {
                app.pointer_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, y)));
            };

            wheel(&mut app, 37.5);
            menu_wheel_proof(&app, &format!("{skin}-{name}-top-outward"));
            wheel(&mut app, -50.0);
            assert_eq!(app.menu.message_scroll, 1, "{skin} {name} top reversal");
            menu_wheel_proof(&app, &format!("{skin}-{name}-top-reversed"));

            app.menu_scroll(i32::MAX);
            let last = app.menu.message_scroll;
            assert!(last > 1);
            wheel(&mut app, -37.5);
            menu_wheel_proof(&app, &format!("{skin}-{name}-bottom-outward"));
            wheel(&mut app, 50.0);
            assert_eq!(
                app.menu.message_scroll,
                last - 1,
                "{skin} {name} bottom reversal"
            );
            menu_wheel_proof(&app, &format!("{skin}-{name}-bottom-reversed"));
            assert_eq!(app.menu.page, page);
            assert_eq!(app.menu.focus, focus);
            println!(
                "{skin} {name}: top 0 to 1 and bottom {last} to {} on the first reversed row",
                last - 1
            );
        }
    }
}

#[test]
fn auxiliary_menu_clicks_preserve_fractional_wheel_input() {
    let mut interrupted = 0;
    for size in [(WIN_W, WIN_H), (700, 480)] {
        for (front, page) in [
            (true, Page::ChooseMap),
            (false, Page::Load),
            (
                true,
                Page::Message {
                    text: "Diagnostic line\n".repeat(80),
                    back: Box::new(Page::Main),
                },
            ),
        ] {
            for button in [
                MouseButton::Middle,
                MouseButton::Back,
                MouseButton::Forward,
                MouseButton::Other(8),
            ] {
                let mut app = chooser();
                app.resize_window(size, 1.0).unwrap();
                app.menu.front = front;
                app.menu.set(page.clone());
                app.menu.slots = (0..12)
                    .map(|i| yr_app::menu::Slot {
                        name: format!("Match {i}"),
                        path: PathBuf::from(format!("Match {i}.oyrsave")),
                    })
                    .collect();
                app.menu.select_slot(2);
                app.menu.maps.selected = 5;
                let scroll = |app: &App| match app.menu.page {
                    Page::ChooseMap => app.menu.maps.top,
                    Page::Load => app.menu.scroll,
                    _ => app.menu.message_scroll,
                };
                let top = scroll(&app);
                let half =
                    MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, -25.0));
                app.pointer_moved((f64::from(size.0) / 2.0, f64::from(size.1) / 2.0));
                app.pointer_wheel(half);
                assert_eq!((scroll(&app), app.menu.wheel_remainder), (top, 0.5));

                let record = size == (WIN_W, WIN_H)
                    && page == Page::ChooseMap
                    && button == MouseButton::Middle;
                if record {
                    menu_wheel_proof(&app, "aux-wheel-first-half");
                }
                app.pointer_button(ElementState::Pressed, button);
                app.pointer_button(ElementState::Released, button);
                let after_click = (scroll(&app), app.menu.wheel_remainder);
                app.pointer_wheel(half);
                let after_wheel = (scroll(&app), app.menu.wheel_remainder);
                if record {
                    menu_wheel_proof(&app, "aux-wheel-second-half");
                    println!("Battle top {top}; middle click {after_click:?}; second half {after_wheel:?}");
                }
                if after_click != (top, 0.5) || after_wheel != (top + 1, 0.0) {
                    interrupted += 1;
                }
                assert_eq!(app.menu.page, page);
                assert_eq!(app.menu.maps.selected, 5);
                assert_eq!(app.menu.selected, Some(2));
                assert!(app.menu.pressed.is_none() && app.session.is_none());
            }
        }
    }
    assert_eq!(interrupted, 0, "auxiliary button interrupted wheel input");
}

fn menu_wheel_proof(app: &App, name: &str) {
    let Some(directory) = std::env::var_os("OPENYR_MENU_WHEEL_PROOF") else {
        return;
    };
    let directory = PathBuf::from(directory);
    std::fs::create_dir_all(&directory).unwrap();
    let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
    app.compose(&mut frame, WIN_W, WIN_H);
    std::fs::write(
        directory.join(format!("{name}.png")),
        yr_render::png::encode_rgba(WIN_W, WIN_H, &frame),
    )
    .unwrap();
    std::fs::write(
        directory.join(format!("{name}.txt")),
        format!(
            "page={:?}\ntop={}\nmessage_scroll={}\nremainder={}\nselected={}\nno Session or retail data\n",
            app.menu.page, app.menu.maps.top, app.menu.message_scroll, app.menu.wheel_remainder, app.menu.maps.selected,
        ),
    )
    .unwrap();
}

mod keyboard_pan;
