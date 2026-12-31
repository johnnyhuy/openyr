use super::*;
use yr_app::{
    match_config::{Country, MatchConfig},
    snapshot,
};
use yr_sim::{terrain::Loco, GarrisonType, OWNER_NEUTRAL, OWNER_PLAYER};

mod arrival;
mod blast;
mod entry_audio;
pub(super) use entry_audio::record_with_rules;
mod evacuation;
mod group_entry;
mod roof;
mod rubble;
mod seats;

pub(super) fn fixture(capacity: &str) -> Session {
    session_with_rules("[Structures]\n0=Neutral,GAPOWR,256,19,18,0,None,1,0,1,0,0,None,None,None,0,0\n",
       &format!("[Colors]\nGold=34,220,255\n[E1]\nOccupier=yes\n[GAPOWR]\nTechLevel=-1\nCanBeOccupied=yes\nMaxNumberOccupants={capacity}\n[MTNK]\nOccupier=yes\n"))
}

#[test]
fn garrison_building_selection_is_exclusive_and_respects_selectable() {
    let size = (800, 600);
    let (mut app, own, _) = scene(size);
    app.selected.clear();
    let buildings = app.session.as_ref().unwrap().sim.buildings();
    let owned = |role| {
        buildings
            .iter()
            .find(|b| b.owner == OWNER_PLAYER && b.role == role)
            .unwrap()
            .id
    };
    let refinery = owned(yr_sim::Role::Refinery);
    let host = owned(yr_sim::Role::ConstructionYard);
    point_at(&mut app, refinery, size);
    assert_eq!(app.cursor_kind(size), Kind::Select);
    click(&mut app);
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    assert!(app.world_action(app.cursor).unwrap().commands.is_empty());
    point_at(&mut app, host, size);
    assert_eq!(app.cursor_kind(size), Kind::Select);
    click(&mut app);
    assert_eq!(app.cursor_kind(size), Kind::Deploy);
    assert_eq!(
        app.world_action(app.cursor).unwrap().commands,
        [Command::SetPrimary { id: host }]
    );
    assert!(app.pending.is_empty());
    app.tick_session();
    assert_eq!(app.selected, [host].into());
    for mode in [sidebar::ServiceMode::Repair, sidebar::ServiceMode::Sell] {
        app.service_mode = mode;
        let action = app.world_action(app.cursor).unwrap();
        assert_eq!(action.building_target, Some(host));
        assert!(action.select.is_none());
        assert!(matches!(
            action.cursor,
            Kind::Repair | Kind::NoRepair | Kind::Sell | Kind::NoSell
        ));
    }
    app.service_mode = sidebar::ServiceMode::None;
    point_cell(&mut app, (15.5, 15.5), size);
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    click(&mut app);
    assert!(app.selected.is_empty());
    assert!(app.pending.is_empty());
    point_at(&mut app, host, size);
    click(&mut app);
    app.shift = true;
    point_at(&mut app, own, size);
    click(&mut app);
    assert_eq!(app.selected, [own].into());
    assert!(app.pending.is_empty());
    app.shift = false;
    app.selected.clear();
    app.session = Some(session_with_rules(
        "[Structures]\n0=Neutral,GAPOWR,256,19,18,0\n",
        "[GAPOWR]\nSelectable=no\n",
    ));
    point_at(&mut app, 1, size);
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    assert!(app.hover_target(size).is_none());
    click(&mut app);
    assert!(app.selected.is_empty());
}

pub(super) fn spawn(session: &mut Session, name: &str, x: i32, y: i32, loco: Loco) -> u32 {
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
    id
}

pub(super) fn house_bank() -> yr_render::sprites::SpriteBank {
    house_scene(None, false)
}

pub(super) fn house_with_courier() -> yr_render::sprites::SpriteBank {
    house_scene(Some(super::idle_reload::courier_sheet()), false)
}

fn house_scene(courier: Option<Vec<u8>>, with_blast: bool) -> yr_render::sprites::SpriteBank {
    // Draw a coloured roof edge and replace open windows with shutters.
    let mut pal = vec![0u8; 768];
    for (i, rgb) in [
        (1, [5, 9, 12]),
        (2, [49, 45, 35]),
        (3, [23, 36, 40]),
        (4, [63, 42, 15]),
        (16, [63, 0, 0]),
    ] {
        pal[i * 3..i * 3 + 3].copy_from_slice(&rgb);
    }
    let mut sheet = super::map_unit_lifetime::shp(4);
    let house = [
        b"001111100",
        b"011333110",
        b"1TTTTTTT1",
        b"122222221",
        b"12WW2WW21",
        b"12WW2WW21",
        b"122211221",
        b"133211331",
        b"111111111",
    ];
    for frame in [0, 1, 2] {
        let start = 8 + 24 * 8 + 81 * frame;
        for (dest, &byte) in sheet[start..start + 81]
            .iter_mut()
            .zip(house.into_iter().flatten())
        {
            *dest = match byte {
                b'1' | b'3' if frame == 1 => 4,
                b'T' => 16,
                b'W' if frame == 2 => 4,
                b'W' => 1,
                _ => byte - b'0',
            };
        }
    }
    // A low pile of bricks. Only the fourth body and its paired shadow use it.
    let start = 8 + 24 * 8 + 81 * 3;
    let debris = [
        b"000000000",
        b"000000000",
        b"000000000",
        b"000000000",
        b"002000000",
        b"023100310",
        b"013232120",
        b"321113123",
        b"011331110",
    ];
    for (i, &pixel) in debris.into_iter().flatten().enumerate() {
        sheet[start + i] = pixel - b'0';
        sheet[start + 4 * 81 + i] = u8::from(i == 53);
    }
    let mut spark = super::map_unit_lifetime::shp(1);
    let start = 8 + 24 * 2;
    spark[start..].fill(0);
    for i in [22, 31, 38, 39, 40, 41, 42, 49, 58] {
        spark[start + i] = 4;
    }
    let rules = b"[InfantryTypes]\n0=E1\n[E1]\nOccupyWeapon=Inside\n[Inside]\nOccupantAnim=SPARK\n\
                  [Colors]\nHouseTint=160,255,200\n[FixtureHouse]\nColor=HouseTint\n\
                  [BuildingTypes]\n0=GAPOWR\n[GAPOWR]\nStrength=100\nTechLevel=-1\nCanBeOccupied=yes\nLeaveRubble=yes\n";
    let mut art =
        b"[GAPOWR]\nFoundation=1x1\nMuzzleFlash0=2,0\nMuzzleFlash1=-2,0\n[SPARK]\nRate=225\nEnd=1\n".to_vec();
    let mut rules = rules.to_vec();
    let mut files = Vec::new();
    if with_blast {
        rules.extend_from_slice(b"Explosion=BURST\n");
        art.extend_from_slice(b"[BURST]\nRate=450\nEnd=12\n");
        files.push(("BURST.SHP".into(), blast::burst(&mut pal)));
    }
    files.extend([
        ("ISOTEM.PAL".into(), pal.clone()),
        ("UNITTEM.PAL".into(), pal.clone()),
        ("ANIM.PAL".into(), pal),
        ("SPARK.SHP".into(), spark),
        ("RULESMD.INI".into(), rules),
        ("GAPOWR.SHP".into(), sheet),
    ]);
    if let Some(sheet) = courier {
        files.push(("E1.SHP".into(), sheet));
        art.extend_from_slice(b"[E1]\nSequence=Walker\n[Walker]\nReady=0,1,0\nWalk=1,1,0\n");
    }
    files.push(("ARTMD.INI".into(), art));
    let fs = AssetFs::from_files(files);
    let map = MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
         [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n[Structures]\n0=FixtureHouse,GAPOWR,256,19,18,0\n",
    )
    .unwrap();
    yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(fs, &map, &|| false).unwrap()
}

#[test]
fn garrison_facade_changes_only_after_arrival_and_restores_the_map_colour() {
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    app.selected.clear();
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    let mut session = fixture("2");
    session.sim.set_ai(None);
    let id = spawn(&mut session, "E1", 14, 17, Loco::Foot);
    let host = 1;
    let bank = house_bank();
    // Index 16 is the lightest shade of each house, including on reload.
    assert_eq!(bank.house_color("FixtureHouse"), [0, 47, 200]);
    assert_eq!(session.owner_colors[0], [170; 3]);
    let empty = [46, 81, 196];
    let team = [167; 3];
    app.sprites = Some(std::cell::RefCell::new(bank));
    app.session = Some(session);
    point_at(&mut app, host, size);
    app.invalidate_pointer();
    let check = |app: &App, name: &str, tint: [u8; 3], occupied: bool| {
        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut pixels, size.0, size.1);
        capture(app, name);
        let pixel = |x: u32, y: u32| {
            let at = (((size.1 / 2 - 15 + y - 4) * size.0 + (size.0 - SIDEBAR_W) / 2 + x - 4) * 4)
                as usize;
            &pixels[at..at + 3]
        };
        assert_eq!(pixel(4, 2), tint);
        assert_eq!(pixel(2, 4)[0], if occupied { 255 } else { 20 });
        let s = app.session.as_ref().unwrap();
        let b = s.sim.buildings().iter().find(|b| b.id == host).unwrap();
        assert_eq!(b.owner, OWNER_NEUTRAL);
        assert_eq!(s.sim.occupants(host).len(), usize::from(occupied));
        for mode in [sidebar::ServiceMode::Repair, sidebar::ServiceMode::Sell] {
            assert!(mode.command(s, (19, 18)).is_none());
        }
    };
    app.session
        .as_mut()
        .unwrap()
        .sim
        .step(&[Command::EnterBuilding { id, building: host }]);
    check(&app, "garrison-approach", empty, false);
    for _ in 0..20 {
        app.tick_session();
    }
    check(&app, "garrison-inside", team, true);
    let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut fresh = fixture("2");
    snapshot::restore(&mut fresh, &bytes).unwrap();
    app.session = Some(fresh);
    check(&app, "garrison-reload", team, true);
    app.session
        .as_mut()
        .unwrap()
        .sim
        .step(&[Command::Evacuate { building: host }]);
    check(&app, "garrison-exit", empty, false);
}

#[test]
fn garrison_pointer_orders_move_the_whole_group_and_restore_inside() {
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
        ids.push(spawn(&mut session, name, x, y, loco));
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
    assert_eq!(app.cursor_kind(size), Kind::Blocked);
    assert_eq!(app.hover_target(size).unwrap().id, host);
    capture(&app, "garrison-1-enter");
    click(&mut app);
    assert_eq!(app.pending.len(), 4);
    assert_eq!(
        app.pending[..3],
        [ids[0], ids[1], ids[3]].map(|id| Command::EnterBuilding { id, building: host })
    );
    assert!(matches!(app.pending[3],Command::Move{id,..} if id==ids[2]));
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
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.occupants(host).len(), 2);
    assert!(app.selected.contains(&ids[2]));
    assert_eq!(
        app.selected,
        ids.iter()
            .copied()
            .filter(|id| !s.sim.occupants(host).iter().any(|u| u.id == *id))
            .collect()
    );
    let bytes = snapshot::encode(s).unwrap();
    let mut fresh = fixture("2");
    snapshot::restore(&mut fresh, &bytes).unwrap();
    assert_eq!(snapshot::encode(&fresh).unwrap(), bytes);
    app.session = Some(fresh);
    app.selected.clear();
    app.order_feedback.clear();
    assert_eq!(app.cursor_kind(size), Kind::Select);
    capture(&app, "garrison-2-hover");
    click(&mut app);
    assert_eq!(app.selected, [host].into());
    assert!(app.pending.is_empty());
    assert_eq!(
        snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        bytes
    );
    assert_eq!(app.cursor_kind(size), Kind::Evacuate);
    assert_eq!(app.hover_target(size).unwrap().id, host);
    capture(&app, "garrison-2-inside");
    let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
    app.compose(&mut pixels, size.0, size.1);
    let pips: Vec<_> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, p)| **p == [96, 236, 100, 255])
        .map(|(i, _)| i as u32 / size.0)
        .collect();
    assert_eq!(pips.len(), 36);
    // Two six-pixel fallback marks descend two pixels between places.
    assert_eq!(pips.first(), Some(&(size.1 / 2 - 8)));
    assert_eq!(pips.last(), Some(&(size.1 / 2 - 1)));
    app.pointer_moved((90.0, 100.0));
    app.tick_session();
    assert_eq!(app.selected, [host].into());
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    assert_eq!(app.session.as_ref().unwrap().sim.occupants(host).len(), 2);
    capture(&app, "garrison-2-selected");
    point_at(&mut app, host, size);
    app.cancel_mode_or_selection();
    assert!(app.selected.is_empty());
    assert_eq!(app.cursor_kind(size), Kind::Select);
    click(&mut app);
    assert!(app.pending.is_empty());
    assert_eq!(app.cursor_kind(size), Kind::Evacuate);
    click(&mut app);
    assert_eq!(app.pending, [Command::Evacuate { building: host }]);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.occupants(host).is_empty());
    assert!(ids
        .iter()
        .all(|&id| s.sim.units().iter().any(|u| u.id == id)));
    capture(&app, "garrison-3-out");
    assert!(app.selected.is_empty());
    let mut restored = fixture("2");
    snapshot::restore(&mut restored, &bytes).unwrap();
    app.session = Some(restored);
    app.selected.insert(host);
    press_key(&mut app, KeyCode::KeyD);
    assert_eq!(app.pending, [Command::Evacuate { building: host }]);
    assert_eq!(
        app.order_feedback.message(Instant::now()),
        Some("Evacuation ordered")
    );
}

#[test]
fn garrison_exit_cursor_order_and_selection_follow_the_host_across_reload() {
    let size = (800, 600);
    for (name, owner, level) in [("office", OWNER_NEUTRAL, -1), ("bunker", OWNER_PLAYER, 1)] {
        let rules = format!(
            "[E1]\nOccupier=yes\n[GAPOWR]\nTechLevel={level}\nCanBeOccupied=yes\nMaxNumberOccupants=3\n"
        );
        let make = || session_with_rules("", &rules);
        for blocked in [false, true] {
            let mut session = make();
            session.sim.set_ai(None);
            let kind = session.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16;
            let host = session.sim.next_id_peek();
            session.sim.step(&[Command::PlaceBuilding {
                kind,
                x: 19,
                y: 18,
                w: 1,
                h: 1,
                hp: 100,
                armor: 0,
                power: 0,
                owner,
                role: yr_sim::Role::Combat,
            }]);
            let ids = [17, 18, 19].map(|y| spawn(&mut session, "E1", 18, y, Loco::Foot));
            session
                .sim
                .step(&ids.map(|id| Command::EnterBuilding { id, building: host }));
            assert_eq!(session.sim.occupants(host).len(), ids.len());
            for x in 18..=20 {
                for y in 17..=19 {
                    if (x, y) != (19, 18) && (blocked || (x, y) != (18, 18)) {
                        spawn(&mut session, "MTNK", x, y, Loco::Track);
                    }
                }
            }
            let saved = snapshot::encode(&session).unwrap();
            let mut expected = None;
            let gap = if blocked { "blocked" } else { "open" };
            for keyboard in [false, true] {
                let (mut app, _, _) = scene(size);
                app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
                app.selected.clear();
                let mut loaded = make();
                snapshot::restore(&mut loaded, &saved).unwrap();
                app.sprites = Some(std::cell::RefCell::new(house_bank()));
                app.session = Some(loaded);
                point_at(&mut app, host, size);
                click(&mut app);
                assert_eq!(app.selected, [host].into());
                assert_eq!(app.cursor_kind(size), Kind::Evacuate);
                if keyboard {
                    press_key(&mut app, KeyCode::KeyD);
                } else {
                    capture(&app, &format!("exit-{name}-{gap}-before"));
                    click(&mut app);
                }
                assert_eq!(app.pending, [Command::Evacuate { building: host }]);
                app.tick_session();
                let state = app.session.as_ref().unwrap();
                assert!(state.sim.occupants(host).is_empty());
                for id in ids {
                    assert_eq!(state.sim.units().iter().any(|u| u.id == id), !blocked);
                }
                let bytes = snapshot::encode(state).unwrap();
                if let Some(first) = &expected {
                    assert_eq!(first, &bytes);
                } else {
                    expected = Some(bytes);
                    capture(&app, &format!("exit-{name}-{gap}-after"));
                }
                if owner == OWNER_PLAYER {
                    assert_eq!(app.selected, [host].into());
                    assert_eq!(app.cursor_kind(size), Kind::Pointer);
                } else {
                    assert!(app.selected.is_empty());
                    assert_eq!(app.cursor_kind(size), Kind::Select);
                }
                click(&mut app);
                assert!(app.pending.is_empty());
                assert_eq!(app.selected, [host].into());
                app.pending.push(Command::Destroy { id: host });
                app.tick_session();
                assert!(app.selected.is_empty());
            }
        }
    }
}

#[test]
fn garrison_red_health_switches_hover_click_and_saved_rules_together() {
    let size = (800, 600);
    for (value, limit) in [("25%", 64), ("0.375", 96), ("invalid", 64), ("101%", 64)] {
        for hp in [limit - 1, limit, limit + 1] {
            let make = |red: &str| {
                session_with_rules(
                &format!("[Structures]\n0=Neutral,GAPOWR,{hp},19,18,0\n"),
                &format!("[AudioVisual]\nConditionRed={red}\n[E1]\nOccupier=yes\n[GAPOWR]\nStrength=256\nCanBeOccupied=yes\nMaxNumberOccupants=5\n"),
            )
            };
            let (mut app, _, _) = scene(size);
            app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
            let mut session = make(value);
            let kind = session.kinds.iter().position(|k| k == "E1").unwrap() as u16;
            let sim = &mut session.sim;
            sim.set_ai(None);
            let id = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind,
                    x: Fix::from_int(14),
                    y: Fix::from_int(17),
                    loco: Loco::Foot,
                    speed: Fix::ONE,
                    hp: 100,
                    armor: 0,
                    weapon: Some(yr_sim::WeaponSpec {
                        source: None,
                        damage: 1,
                        rof_ticks: 10,
                        range: Fix::ONE,
                        projectile_speed: Fix::ZERO,
                        verses: [yr_rules::Decimal::ONE; 11],
                    }),
                },
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
            ]);
            let b = &sim.buildings()[0];
            assert_eq!((b.hp, b.max_hp), (hp, 256));
            let red = hp <= limit;
            assert_eq!(sim.free_garrison_slots(b), if red { 0 } else { 5 });
            assert_eq!(
                yr_app::animation::building_animation(sim, b).red_health,
                red
            );
            assert_eq!(
                yr_app::animation::BuildingAnimations::new(sim)
                    .get(b)
                    .red_health,
                red
            );
            let saved = snapshot::encode(&session).unwrap();
            let mut restored = make(value);
            snapshot::restore(&mut restored, &saved).unwrap();
            assert!(snapshot::restore(&mut make("10%"), &saved)
                .unwrap_err()
                .contains("garrison"));
            app.sprites = Some(std::cell::RefCell::new(house_bank()));
            app.selected = [id].into();
            app.session = Some(restored);
            point_at(&mut app, 1, size);
            let (cursor, order, colour) = if red {
                (
                    Kind::Attack,
                    Command::Attack { id, target: 1 },
                    [255, 60, 24, 255],
                )
            } else {
                (
                    Kind::Enter,
                    Command::EnterBuilding { id, building: 1 },
                    [255, 238, 74, 255],
                )
            };
            assert_eq!(app.cursor_kind(size), cursor);
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            let pixels = frame.as_chunks::<4>().0;
            let centre = ((size.1 / 2 - 15) * size.0 + (size.0 - SIDEBAR_W) / 2) as usize;
            assert_eq!(pixels[centre - 4][0], if red { 255 } else { 20 });
            assert!(pixels.contains(&colour));
            if matches!(value, "25%" | "0.375") {
                capture(&app, &format!("garrison-limit-{limit}-{hp}"));
            }
            click(&mut app);
            assert_eq!(app.pending, [order]);
        }
    }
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
    let hidden = yr_app::interaction::at(
        &s,
        &Default::default(),
        (19, 18),
        false,
        false,
        sidebar::ServiceMode::None,
    );
    assert_eq!(hidden.cursor, Kind::Pointer);
    assert!(hidden.select.is_none() && hidden.building_target.is_none());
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

fn armed_scout(kind: u16, id: u32) -> [Command; 2] {
    [
        Command::Spawn {
            kind,
            x: Fix::from_int(16),
            y: Fix::from_int(18),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: Some(yr_sim::WeaponSpec {
                source: None,
                damage: 1,
                range: Fix::ONE,
                rof_ticks: 1,
                projectile_speed: Fix::ZERO,
                verses: [yr_rules::Decimal::ONE; 11],
            }),
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]
}

#[test]
fn garrison_rival_is_inspectable_but_only_targetable_while_visible() {
    use yr_sim::OWNER_ENEMY;
    let size = (800, 600);
    let host = 1;
    let make = || {
        let mut s = session_with_rules(
            "[Structures]\n0=Neutral,GAPOWR,256,19,18,0,None,1,0,1,0,0,None,None,None,0,0\n",
            "[E1]\nOccupier=yes\nSight=4\n[GAPOWR]\nTechLevel=-1\nCanBeOccupied=yes\nMaxNumberOccupants=2\n",
        );
        s.explored_terrain_fog = true;
        s.sim.set_ai(None);
        s
    };
    let mut s = make();
    let id = spawn(&mut s, "E1", 18, 18, Loco::Foot);
    s.sim.step(&[Command::AssignOwner {
        id,
        owner: OWNER_ENEMY,
    }]);
    let scout = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    let reveal = |id| armed_scout(kind, id);
    s.sim.step(&reveal(scout));
    let (mut app, _, _) = scene(size);
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(house_bank()));
    app.selected = [scout].into();
    app.session = Some(s);
    point_at(&mut app, host, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    capture(&app, "contest-empty");
    let frame = |app: &App| {
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut frame, size.0, size.1);
        frame
    };
    app.pending.push(Command::Destroy { id: scout });
    app.tick_session();
    assert!(app.selected.is_empty());
    assert!(app.hover_target(size).is_none());
    let hidden = frame(&app);
    app.pending
        .push(Command::EnterBuilding { id, building: host });
    app.tick_session();
    assert_eq!(app.session.as_ref().unwrap().sim.occupants(host).len(), 1);
    assert!(app.hover_target(size).is_none());
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    assert!(frame(&app) == hidden);
    // Feed the same event on either side of a reveal. The hidden office
    // must disclose neither a window position nor a sound cue.
    let scratch = PreferenceDirectory::new();
    let dir = scratch.0.to_str().unwrap();
    std::fs::write(
        scratch.0.join("RULESMD.INI"),
        "[E1]\nOccupyWeapon=Inside\n[Inside]\nReport=FixtureShot\n",
    )
    .unwrap();
    std::fs::write(
        scratch.0.join("SOUNDMD.INI"),
        "[FixtureShot]\nSounds=shot\n",
    )
    .unwrap();
    std::fs::write(
        scratch.0.join("SHOT.WAV"),
        yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
            sample_rate: 44100,
            channels: 1,
            samples: vec![12000; 80],
        })
        .unwrap(),
    )
    .unwrap();
    let mut audio =
        yr_app::audio::AudioScene::capture(dir, "", app.session.as_ref().unwrap(), dir).unwrap();
    let mut present = |app: &mut App| {
        let events = [yr_sim::Event::GarrisonFired {
            building: host,
            shooter: id,
            slot: 0,
            elite: false,
            kind,
            target: scout,
        }];
        let s = app.session.as_ref().unwrap();
        audio.update(s, &events);
        app.effects
            .update(s, &events, &mut app.sprites.as_mut().unwrap().borrow_mut());
        app.effects.active.iter().any(|e| e.window.is_some())
    };
    assert!(!present(&mut app));
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut loaded = make();
    snapshot::restore(&mut loaded, &saved).unwrap();
    loaded.owner_colors[usize::from(OWNER_ENEMY)] = [236, 82, 57];
    app.session = Some(loaded);
    point_at(&mut app, host, size);
    assert!(frame(&app) == hidden);
    capture(&app, "contest-fog");
    let scout = app.session.as_ref().unwrap().sim.next_id_peek();
    app.pending.extend(reveal(scout));
    app.tick_session();
    assert_eq!(app.cursor_kind(size), Kind::Select);
    click(&mut app);
    assert_eq!(app.selected, [host].into());
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    capture(&app, "contest-inspect");
    assert!(present(&mut app));
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(scratch.0.join("audio-cues.tsv")).unwrap();
    let tick = app.session.as_ref().unwrap().sim.tick();
    assert_eq!(
        cues.lines().skip(1).collect::<Vec<_>>(),
        [format!("{tick}\tEffect\tFixtureShot\tshot")]
    );
    app.effects.active.clear();
    click(&mut app);
    press_key(&mut app, KeyCode::KeyD);
    assert!(app.pending.is_empty());
    let s = app.session.as_ref().unwrap();
    for mode in [sidebar::ServiceMode::Repair, sidebar::ServiceMode::Sell] {
        assert!(mode.command(s, (19, 18)).is_none());
    }
    app.selected = [scout].into();
    point_at(&mut app, host, size);
    assert_eq!(app.cursor_kind(size), Kind::Attack);
    capture(&app, "contest-target");
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::Attack {
            id: scout,
            target: host
        }]
    );
}

#[test]
fn retail_garrison_all_three_sides_enter_and_evacuate_on_the_alamo() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let map = "XMP29U2.MAP";
    for (country, infantry, office) in [
        (Country::America, "E1", false),
        (Country::Russia, "E2", false),
        (Country::Yuri, "INIT", false),
        (Country::America, "E1", true),
    ] {
        let mut config = MatchConfig::default();
        config.players[0].country = country;
        // Match the blue player and the office beside the oil derrick in
        // the offline recording. The map contains three identical offices.
        if office {
            config.players[0].color = 2;
            config.players[0].start = Some(1);
            config.players[1].start = Some(0);
        }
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
            .filter(|b| {
                !office || (b.cell == (70, 37) && s.kinds[usize::from(b.kind)] == "CATEXS07")
            })
            .filter(|b| sim.can_enter(infantry_unit, b))
            .min_by_key(|b| {
                let (x, y) = b.centre();
                x.raw().abs_diff(infantry_unit.x.raw()) + y.raw().abs_diff(infantry_unit.y.raw())
            })
            .unwrap()
            .clone();
        let (x, y) = host.centre();
        if !s.sight().cell(x.to_int_floor(), y.to_int_floor()) {
            s.step(&[Command::Move { id, x, y }]);
            for _ in 0..600 {
                if s.sight().cell(x.to_int_floor(), y.to_int_floor()) {
                    break;
                }
                s.step(&[]);
            }
        }
        let private = std::env::var_os("OPENYR_GARRISON_PRIVATE")
            .map(PathBuf::from)
            .map(|p| if office { p.join("office") } else { p });
        let appearance = |session: &Session| {
            let sim = &session.sim;
            let b = sim.buildings().iter().find(|b| b.id == host.id).unwrap();
            assert_eq!(b.owner, OWNER_NEUTRAL);
            let sampled = yr_app::animation::BuildingAnimations::new(sim).get(b);
            assert_eq!(
                sampled.garrison_owner,
                yr_app::animation::building_animation(sim, b).garrison_owner
            );
            sampled.garrison_owner
        };
        assert_eq!(appearance(&s), None);
        let keep = |session: &Session, stage: &str| {
            if let Some(path) = &private {
                std::fs::create_dir_all(path).unwrap();
                snapshot::save(session, &path.join(format!("{infantry}-{stage}.oyrsave"))).unwrap();
            }
        };
        let start = s.sim.tick();
        let second = s.match_config.speed.ticks_per_second();
        keep(&s, "approach");
        let mut app = new_app(dir.to_str().unwrap().to_owned(), map.into(), 1);
        let size = app.frame_size;
        app.map = Some(yr_render::render_map_background(&app.gamedir, map, 1).unwrap());
        // Only the private recording path may include graphics or sounds from the install.
        let capture = private
            .as_ref()
            .filter(|_| country == Country::America)
            .map(|p| p.join("play"));
        if let Some(folder) = &capture {
            std::fs::create_dir_all(folder).unwrap();
            app.sprites = load_sprites(&app.gamedir, map);
            app.boundary_masks = yr_render::load_boundary_masks(&app.gamedir);
        }
        let temp = PreferenceDirectory::new();
        let audio_dir = capture.as_ref().unwrap_or(&temp.0);
        app.audio = Some(
            yr_app::audio::AudioScene::capture(&app.gamedir, map, &s, audio_dir.to_str().unwrap())
                .unwrap(),
        );
        app.selected.insert(id);
        app.session = Some(s);
        point_at(&mut app, host.id, size);
        assert_eq!(
            app.cursor_kind(size),
            Kind::Enter,
            "{country:?} at {:?}",
            host.cell
        );
        let advance = |app: &mut App| {
            if let Some(folder) = &capture {
                let (w, h) = size;
                let mut frame = vec![0; (w * h * 4) as usize];
                app.compose(&mut frame, w, h);
                let tick = app.session.as_ref().unwrap().sim.tick();
                std::fs::write(
                    folder.join(format!("tick-{tick:05}.png")),
                    yr_render::png::encode_rgba(w, h, &frame),
                )
                .unwrap();
            }
            app.tick_session();
        };
        click(&mut app);
        assert_eq!(
            app.pending,
            [Command::EnterBuilding {
                id,
                building: host.id
            }]
        );
        for step in 0..500 {
            advance(&mut app);
            if step == 0 {
                keep(app.session.as_ref().unwrap(), "walking");
            }
            if !app
                .session
                .as_ref()
                .unwrap()
                .sim
                .occupants(host.id)
                .is_empty()
            {
                break;
            }
        }
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.sim.occupants(host.id).first().map(|u| u.id), Some(id));
        assert!(app.selected.is_empty());
        assert_eq!(appearance(s), Some(OWNER_PLAYER));
        let inside = s.sim.tick();
        let file = temp.0.join("inside.oyrsave");
        snapshot::save(s, &file).unwrap();
        let loaded = snapshot::load(dir.to_str().unwrap(), map, &file).unwrap();
        assert_eq!(
            snapshot::encode(&loaded).unwrap(),
            snapshot::encode(s).unwrap()
        );
        assert_eq!(appearance(&loaded), Some(OWNER_PLAYER));
        keep(&loaded, "inside");
        app.session = Some(loaded);
        app.order_feedback.clear();
        assert_eq!(app.cursor_kind(size), Kind::Select);
        for _ in 0..second / 2 {
            advance(&mut app);
        }
        click(&mut app);
        assert!(app.pending.is_empty());
        assert_eq!(app.selected, [host.id].into());
        for _ in second / 2..second {
            advance(&mut app);
        }
        assert_eq!(app.cursor_kind(size), Kind::Evacuate);
        click(&mut app);
        assert_eq!(app.pending, [Command::Evacuate { building: host.id }]);
        advance(&mut app);
        let s = app.session.as_ref().unwrap();
        assert!(s.sim.units().iter().any(|u| u.id == id));
        assert!(s.sim.occupants(host.id).is_empty());
        assert!(app.selected.is_empty());
        assert_eq!(appearance(s), None);
        keep(s, "outside");
        let building = &s.kinds[usize::from(host.kind)];
        let exit = s.sim.tick();
        println!(
            "{country:?} {infantry} unit {id} entered {building}. Order {start}, inside {inside}, restored and outside {exit}."
        );
        if capture.is_some() {
            for _ in 0..second {
                advance(&mut app);
            }
        }
        app.audio.take().unwrap().finish().unwrap();
        let log = std::fs::read_to_string(audio_dir.join("audio-cues.tsv")).unwrap();
        let cues: Vec<_> = log
            .lines()
            .filter(|line| line.contains("Garrisoned") || line.contains("StructureAbandoned"))
            .collect();
        use yr_app::match_config::Side;
        let voice = match country.side() {
            Side::Allied => "ceva",
            Side::Soviet => "csof",
            Side::Yuri => "cyur",
        };
        assert_eq!(
            cues,
            [
                format!("{inside}\tEffect\tBuildingGarrisoned\tugarris"),
                format!("{inside}\tEva\tEVA_StructureGarrisoned\t{voice}107"),
                format!("{exit}\tEva\tEVA_StructureAbandoned\t{voice}108"),
            ]
        );
    }
}

#[test]
fn garrison_attack_cursor_and_stop_follow_the_occupied_site_permission() {
    let make = |flag| {
        session_with_rules(
            "[Structures]\n0=Neutral,GAPOWR,256,19,18,0,None,1,0,1,0,0,None,None,None,0,0\n",
            &format!(
                "[E1]\nOccupier=yes\nSight=1\nOccupyWeapon=Inside\n\
        [GAPOWR]\nTechLevel=-1\nSight=6\nCanBeOccupied=yes\nMaxNumberOccupants=2\nCanOccupyFire={flag}\n\
        [CombatDamage]\nOccupyROFMultiplier=1.2\n[Inside]\nDamage=10\nROF=15\nRange=5\nWarhead=Test\n\
        [Test]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n"
            ),
        )
    };
    for (flag, cursor) in [("no", Kind::Select), ("yes", Kind::Attack)] {
        let mut s = make(flag);
        s.sim.set_ai(None);
        let host = 1;
        let target = s.sim.next_id_peek();
        s.sim.step(&[Command::PlaceBuilding {
            kind: s.sim.buildings()[0].kind,
            x: 22,
            y: 18,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            owner: yr_sim::OWNER_ENEMY,
            role: yr_sim::Role::Combat,
        }]);
        let id = spawn(&mut s, "E1", 18, 18, Loco::Foot);
        s.sim.step(&[Command::EnterBuilding { id, building: host }]);
        assert_eq!(s.sim.occupants(host).len(), 1);
        let size = (800, 600);
        let (mut app, _, _) = scene(size);
        app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
        app.sprites = Some(std::cell::RefCell::new(house_bank()));
        app.session = Some(s);
        app.selected.clear();
        point_at(&mut app, host, size);
        click(&mut app);
        assert_eq!(app.selected, [host].into());
        point_at(&mut app, target, size);
        assert_eq!(app.cursor_kind(size), cursor);
        assert_eq!(
            app.hover_target(size).unwrap().color,
            if flag == "yes" { ENEMY_COL } else { PLAYER_COL }
        );
        capture(&app, &format!("response-{flag}"));
        click(&mut app);
        if flag == "no" {
            assert_eq!(app.selected, [target].into());
            assert!(app.pending.is_empty());
            continue;
        }
        assert_eq!(app.pending, [Command::Attack { id: host, target }]);
        app.tick_session();
        let health = |app: &App| {
            app.session
                .as_ref()
                .unwrap()
                .sim
                .buildings()
                .iter()
                .find(|b| b.id == target)
                .unwrap()
                .hp
        };
        assert_eq!(health(&app), 90);
        app.pointer_moved((420., 340.));
        assert_eq!(app.current_attack_targets(), [target].into());
        assert!(app.effects.active.iter().any(|fx| fx.name == "SPARK"));
        app.order_feedback.clear();
        capture(&app, "response-hit");
        let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        assert!(snapshot::restore(&mut make("no"), &bytes)
            .unwrap_err()
            .contains("garrison fire"));
        let mut resumed = make("yes");
        snapshot::restore(&mut resumed, &bytes).unwrap();
        assert_eq!(snapshot::encode(&resumed).unwrap(), bytes);
        let picture = |app: &App| {
            let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut pixels, size.0, size.1);
            pixels
        };
        let live = picture(&app);
        app.effects = Default::default();
        let cleared = picture(&app);
        capture(&app, "response-cleared");
        assert!(live != cleared);
        app.install_session(resumed);
        capture(&app, "response-resumed");
        assert!(live == picture(&app), "window flash missing after reload");
        assert_eq!(app.effects.active.len(), 1);
        assert!(app.session.as_ref().unwrap().sim.events().is_empty());
        assert_eq!(
            snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            bytes
        );
        press_key(&mut app, KeyCode::KeyS);
        assert_eq!(app.pending, [Command::Stop { id: host }]);
        let born = app.effects.active[0].born;
        app.tick_session();
        let checkpoint = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let mut loaded = make("yes");
        snapshot::restore(&mut loaded, &checkpoint).unwrap();
        let (mut menu, _, _) = scene(size);
        let (job, sender, _) = crate::menu_flow::LoadJob::channel(Page::Skirmish);
        menu.open_menu(Page::Loading);
        menu.load_job = Some(job);
        let map = menu.map.take().unwrap();
        sender
            .send(Ok(crate::menu_flow::Prepared::Match {
                map,
                session: Box::new(loaded),
                map_name: "TEST.MAP".into(),
                save_path: Some("test.oyrsave".into()),
                boundary_masks: None,
                sprites: Some(Box::new(std::cell::RefCell::new(house_bank()))),
                audio: Ok(None),
            }))
            .ok()
            .unwrap();
        menu.poll_menu_load();
        assert!(!menu.menu.visible());
        assert_eq!(menu.effects.active[0].born, born);
        assert!(menu.pending.is_empty());
        for age in 1..=18 {
            if age > 1 {
                app.tick_session();
                menu.tick_session();
            }
            assert_eq!(menu.effects.active.len(), usize::from(age < 4));
            assert_eq!(menu.effects.active.len(), app.effects.active.len());
            assert_eq!(
                menu.session.as_ref().unwrap().sim.state_hash(),
                app.session.as_ref().unwrap().sim.state_hash()
            );
            capture(&app, &format!("response-age-{age}"));
        }
        assert_eq!(health(&app), 90);
        assert_eq!(app.session.as_ref().unwrap().sim.occupants(host)[0].id, id);
        assert!(app.current_attack_targets().is_empty());
        capture(&app, "response-stop");

        // Replay the same first shot with the order intact. The target
        // should lose health on the same tick as each new window flash.
        let mut firing = make("yes");
        snapshot::restore(&mut firing, &bytes).unwrap();
        app.install_session(firing);
        app.order_feedback.clear();
        for age in 0..=54 {
            if age > 0 {
                app.tick_session();
            }
            assert_eq!(health(&app), 90 - 10 * (age / 13));
            assert_eq!(
                app.effects
                    .active
                    .iter()
                    .any(|fx| fx.born == born + age as u64),
                age % 13 == 0
            );
            capture(&app, &format!("volley-{age:02}"));
        }
    }
}

#[test]
fn retail_garrison_computer_claims_the_scouted_office_on_the_alamo() {
    use yr_sim::OWNER_ENEMY;
    let Some(dir) = retail_directory() else {
        return;
    };
    let map = "XMP29U2.MAP";
    let mut config = MatchConfig::default();
    config.players[0].country = Country::America;
    config.players[1].country = Country::America;
    config.players[0].start = Some(1);
    config.players[1].start = Some(0);
    let gamedir = dir.to_str().unwrap();
    let mut s =
        yr_app::session::load_with_config(gamedir, map, 42, Default::default(), config).unwrap();
    let b = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.cell == (70, 37))
        .unwrap()
        .clone();
    assert_eq!(s.kinds[usize::from(b.kind)], "CATEXS07");
    // Stage two local observers and an idle rival. Only the computer issues entry.
    let soldier = s
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_ENEMY && s.sim.can_occupy(u))
        .unwrap()
        .clone();
    let scout = s.sim.next_id_peek();
    let rival = scout + 1;
    let mut setup = Vec::new();
    for (id, owner, x, y) in [
        (scout, OWNER_PLAYER, 72, 35),
        (rival, OWNER_ENEMY, 75, 39),
        (rival + 1, OWNER_PLAYER, 68, 39),
    ] {
        assert!(s.sim.terrain().unwrap().passable(Loco::Foot, x, y));
        let centre = |v| Fix::from_int(i32::from(v)) + Fix::from_raw(128);
        setup.extend([
            Command::Spawn {
                kind: soldier.kind,
                x: centre(x),
                y: centre(y),
                loco: soldier.loco,
                speed: soldier.speed,
                hp: soldier.hp,
                armor: soldier.armor,
                weapon: soldier.weapon,
            },
            Command::AssignOwner { id, owner },
        ]);
    }
    s.step(&setup);
    let proof = std::env::var_os("OPENYR_GARRISON_PRIVATE")
        .map(PathBuf::from)
        .map(|p| p.join("contest"));
    let mut app = new_app(gamedir.to_owned(), map.into(), 1);
    let size = app.frame_size;
    app.map = Some(yr_render::render_map_background(gamedir, map, 1).unwrap());
    app.sprites = load_sprites(gamedir, map);
    let temp = PreferenceDirectory::new();
    let audio_dir = proof.as_ref().unwrap_or(&temp.0);
    std::fs::create_dir_all(audio_dir).unwrap();
    app.audio = Some(
        yr_app::audio::AudioScene::capture(gamedir, map, &s, audio_dir.to_str().unwrap()).unwrap(),
    );
    if let Some(out) = &proof {
        app.boundary_masks = yr_render::load_boundary_masks(gamedir);
        snapshot::save(&s, &out.join("start.oyrsave")).unwrap();
    }
    app.session = Some(s);
    app.selected.insert(scout);
    point_at(&mut app, b.id, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    let mut arrival = None;
    let mut previous = 0;
    let mut shot_ticks = Vec::new();
    for _ in 0..120 {
        if arrival.is_some() {
            app.pointer_moved((380., 290.));
        }
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        if let Some(out) = &proof {
            let (w, h) = size;
            let mut pixels = vec![0; (w * h * 4) as usize];
            app.compose(&mut pixels, w, h);
            std::fs::write(
                out.join(format!("tick-{tick:05}.png")),
                yr_render::png::encode_rgba(w, h, &pixels),
            )
            .unwrap();
        }
        if let Some(u) = s.sim.occupants(b.id).first() {
            assert_eq!(u.id, rival);
            if u.shots > previous {
                shot_ticks.push(tick);
                previous = u.shots;
                assert!(app
                    .effects
                    .active
                    .iter()
                    .any(|e| e.name == "UCFLASH" && e.window == Some((45, 26))));
            }

            if let Some(start) = arrival {
                if tick >= start + 15 {
                    break;
                }
            } else {
                assert_eq!(app.cursor_kind(size), Kind::Attack);
                arrival = Some(tick);
                if let Some(out) = &proof {
                    snapshot::save(s, &out.join("held.oyrsave")).unwrap();
                }
                eprintln!(
                    "Computer took the office on tick {tick} at {} ticks per second",
                    s.match_config.speed.ticks_per_second()
                );
            }
        }
        app.tick_session();
    }
    let arrival = arrival.unwrap();
    assert_eq!(shot_ticks, [arrival, arrival + 13]);
    // The 3x3 canvas origin sits 45 pixels above the footprint centre.
    // Check the composited window at age two with the tooltip clear.
    assert_eq!(b.size, (3, 3));
    let (w, h) = size;
    let mut lit = vec![0; (w * h * 4) as usize];
    app.compose(&mut lit, w, h);
    let effects = std::mem::take(&mut app.effects.active);
    app.effects.active = effects
        .iter()
        .filter(|e| e.window.is_none())
        .cloned()
        .collect();
    let mut dim = vec![0; lit.len()];
    app.compose(&mut dim, w, h);
    app.effects.active = effects;
    let bright = lit
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dim.as_chunks::<4>().0)
        .enumerate()
        .filter(|(i, (on, off))| {
            let x = *i % w as usize;
            let y = *i / w as usize;
            (594..609).contains(&x)
                && (374..389).contains(&y)
                && on != off
                && on[0] > 220
                && on[1] > 190
        })
        .count();
    assert!(
        bright >= 10,
        "only {bright} bright pixels on the right window"
    );
    app.audio.take().unwrap().finish().unwrap();
    let cues = std::fs::read_to_string(audio_dir.join("audio-cues.tsv")).unwrap();
    assert!(!cues.contains("BuildingGarrisoned"), "{cues}");
    assert!(!cues.contains("EVA_StructureGarrisoned"), "{cues}");
    for tick in shot_ticks {
        assert!(
            cues.contains(&format!("{tick}\tEffect\tAlliedOccupiedAttack\t")),
            "{cues}"
        );
    }
    point_at(&mut app, b.id, size);
    assert_eq!(app.cursor_kind(size), Kind::Attack);
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::Attack {
            id: scout,
            target: b.id
        }]
    );
    rubble::check_office(&mut app, &b, proof.as_deref());
}

#[test]
fn retail_occupied_sight_follows_the_office_through_entry_and_evacuation() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    // Neutral art is registered from the map. Give the simulation and
    // the renderer the same office, including its starting ownership.
    let scratch = PreferenceDirectory::new();
    let private = std::env::var_os("OPENYR_SITE_PRIVATE").map(PathBuf::from);
    let folder = private.as_ref().unwrap_or(&scratch.0);
    std::fs::create_dir_all(folder).unwrap();
    let path = folder.join("office.map");
    let fs = AssetFs::open(&dir).unwrap();
    let data = fs.read_map("XMP29U2.MAP").unwrap();
    let mut text = String::from_utf8_lossy(&data).replacen(
        "[Structures]",
        "[Structures]\n900000=Neutral,CATEXS07,256,64,29,0,None,0,0,1,0,0,None,None,None,0,0",
        1,
    );
    text.push_str("\n[GACNST]\nSight=7\n");
    std::fs::write(&path, &text).unwrap();
    let map = path.to_str().unwrap();
    let bank = yr_render::sprites::SpriteBank::open(root, map).unwrap();
    assert!(bank.map_structure_color("CATEXS07", (64, 29)).is_some());
    // Choose seeds covering each observed front cell. All three orders
    // come from the production queue and use the installed walking speed.
    for (seed, x, lane) in [(4, 62, "left"), (3, 63, "middle"), (42, 64, "right")] {
        let start =
            || super::mobile_opening::match_on_map_with_seed(root, map, Country::America, 0, seed);
        check_office_entry(start, x, private.as_ref().map(|folder| folder.join(lane)));
    }

    let custom = scratch.0.join("slow.map");
    text.push_str("\n[Rough]\nFoot=50%\n");
    std::fs::write(&custom, text).unwrap();
    let slower =
        super::mobile_opening::match_on_map(root, custom.to_str().unwrap(), Country::America, 0);
    assert_eq!(
        slower
            .sim
            .terrain()
            .unwrap()
            .speed_factor(Loco::Foot, 62, 26),
        Some(Fix::from_raw(128))
    );
}

fn check_office_entry(
    start: impl Fn() -> Session,
    exit_x: i32,
    private: Option<std::path::PathBuf>,
) {
    use yr_sim::CellKnowledge::{Explored, Unexplored, Visible};
    let mut s = start();
    let kind = |name: &str| s.kinds.iter().position(|id| id == name).unwrap() as u16;
    let (office, barracks, soldier) = (kind("CATEXS07"), kind("GAPILE"), kind("E1"));
    let sight = s.sim.exploration_sight().unwrap();
    assert_eq!(
        [office, barracks, soldier, kind("GACNST")].map(|k| sight[usize::from(k)]),
        [6, 5, 5, 7]
    );

    let mcv = s
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER)
        .unwrap()
        .id;
    let deploy = s.deploy(mcv).unwrap();
    super::mobile_opening::deploy_yard(&mut s, deploy);
    let host = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.kind == office && b.cell == (64, 29))
        .unwrap();
    assert_eq!(host.owner, OWNER_NEUTRAL);
    let host = host.id;
    s.sim.step(&[Command::PlaceBuilding {
        kind: barracks,
        x: 62,
        y: 23,
        w: 3,
        h: 2,
        hp: 500,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: yr_sim::Role::Barracks,
    }]);
    let order = s
        .produce(usize::from(soldier))
        .expect("the barracks trains infantry");
    let id = s.sim.next_id_peek();
    s.step(&[order]);
    for _ in 0..512 {
        if s.sim.units().iter().any(|u| u.id == id) {
            break;
        }
        s.step(&[]);
    }
    let recruit = s.sim.units().iter().find(|u| u.id == id).unwrap();
    assert_eq!((recruit.kind, recruit.owner), (soldier, OWNER_PLAYER));
    let position = |u: &yr_sim::Unit| (u.x.to_int_floor(), u.y.to_int_floor());
    assert_eq!(position(recruit), (63, 24));
    assert!(recruit.leaving_barracks());
    assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 67, 27), Some(Visible));
    s.sim.drain_events();
    let save = |session: &Session, stage: &str| {
        if let Some(folder) = &private {
            std::fs::create_dir_all(folder).unwrap();
            snapshot::save(session, &folder.join(format!("{stage}.oyrsave"))).unwrap();
        }
    };
    let produced = s.sim.tick();
    save(&s, "door");
    for elapsed in 0..32 {
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        println!(
            "Exit {exit_x} tick {} at {},{}",
            s.sim.tick(),
            u.x.raw(),
            u.y.raw()
        );
        if !u.leaving_barracks() {
            break;
        }
        if elapsed == 5 {
            assert!(s.animations.get(id).moving);
            save(&s, "mid");
            let bytes = snapshot::encode(&s).unwrap();
            s = start();
            snapshot::restore(&mut s, &bytes).unwrap();
            assert_eq!(snapshot::encode(&s).unwrap(), bytes);
            assert!(s.animations.get(id).moving);
        }
        s.step(&[]);
        s.sim.drain_events();
    }
    let recruit = s.sim.units().iter().find(|u| u.id == id).unwrap();
    assert!(!recruit.leaving_barracks());
    assert_eq!(s.sim.tick() - produced, if exit_x == 63 { 10 } else { 15 });
    let exit = position(recruit);
    assert_eq!(exit, (exit_x, 25));
    assert_eq!(
        s.sim.terrain().unwrap().speed_factor(Loco::Foot, 62, 26),
        Some(Fix::ONE)
    );
    if exit_x == 62 {
        assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 67, 27), Some(Explored));
    }
    println!("Landed on tick {} at {exit:?}", s.sim.tick());
    save(&s, "recruited");
    let view = |session: &Session| session.sim.cell_knowledge(OWNER_PLAYER, 70, 28).unwrap();
    // The front exit keeps the eastern cell in the walker's sight.
    // The opposite side is visible only from inside the office.
    let west = |s: &Session| s.sim.cell_knowledge(OWNER_PLAYER, 58, 30).unwrap();
    assert_eq!(west(&s), Unexplored);
    let action = yr_app::interaction::at(
        &s,
        &[id].into(),
        (64, 29),
        false,
        false,
        sidebar::ServiceMode::None,
    );
    assert_eq!(action.cursor, Kind::Enter);
    assert_eq!(
        action.commands,
        [Command::EnterBuilding { id, building: host }]
    );
    assert_eq!(view(&s), Unexplored);
    s.step(&action.commands);
    s.sim.drain_events();
    assert_eq!(view(&s), Unexplored);
    save(&s, "walking");
    let mut continuing = start();
    snapshot::restore(&mut continuing, &snapshot::encode(&s).unwrap()).unwrap();
    let mut cells = vec![exit];
    for _ in 0..120 {
        if let Some(u) = s.sim.units().iter().find(|u| u.id == id) {
            let cell = position(u);
            if cells.last() != Some(&cell) {
                cells.push(cell);
                println!(
                    "Walking on tick {} at {cell:?} with raw position {},{}",
                    s.sim.tick(),
                    u.x.raw(),
                    u.y.raw()
                );
                if cells.len() == 4 {
                    save(&s, "perimeter");
                    assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 65, 34), Some(Unexplored));
                } else {
                    save(&s, &format!("step-{}", cells.len() - 1));
                }
            }
        }
        if !s.sim.occupants(host).is_empty() {
            break;
        }
        for session in [&mut s, &mut continuing] {
            session.step(&[]);
            session.sim.drain_events();
        }
    }
    assert_eq!(
        snapshot::encode(&s).unwrap(),
        snapshot::encode(&continuing).unwrap()
    );
    let guest = &s.sim.occupants(host)[0];
    assert_eq!(guest.id, id);
    let expected = match exit_x {
        62 | 63 => [exit, (63, 26), (63, 27), (64, 28)],
        _ => [exit, (65, 26), (65, 27), (65, 28)],
    };
    assert_eq!(cells, expected);
    assert_eq!(position(guest), expected[3]);
    if exit_x == 62 {
        assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 57, 27), Some(Unexplored));
    }
    assert_eq!(view(&s), Visible);
    assert_eq!(west(&s), Visible);
    assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 65, 36), Some(Unexplored));
    println!("Admitted on tick {}", s.sim.tick());
    save(&s, "inside");
    let mut restored = start();
    snapshot::restore(&mut restored, &snapshot::encode(&s).unwrap()).unwrap();
    assert_eq!(view(&restored), Visible);
    assert_eq!(west(&restored), Visible);
    for session in [&mut s, &mut restored] {
        session.step(&[Command::Evacuate { building: host }]);
        session.sim.drain_events();
        assert!(session.sim.occupants(host).is_empty());
        let walker = session.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(position(walker), (67, 32));
        assert_eq!(view(session), Visible);
        assert_eq!(west(session), Explored);
    }
    assert_eq!(
        snapshot::encode(&restored).unwrap(),
        snapshot::encode(&s).unwrap()
    );
    save(&s, "outside");
}
