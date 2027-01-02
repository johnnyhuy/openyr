use super::*;

const SIZE: (u32, u32) = (256, 128);

fn authored() -> Indicator {
    Indicator {
        width: 18,
        benefit: None,
        rise: 23.0,
        outline: [12; 4],
        pips: [1, 2, 3, 4].map(|v| [[v; 4]; 4]),
    }
}

fn at(frame: &[u8], x: usize, y: usize) -> &[u8] {
    let start = (y * SIZE.0 as usize + x) * 4;
    &frame[start..start + 4]
}

#[test]
fn pip_thresholds_and_empty_slots_preserve_the_source_colours() {
    let art = authored();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    for (hp, tint, filled) in [
        (1.0, 1, 8),
        (0.51, 1, 4),
        (0.5, 2, 4),
        (0.25, 3, 2),
        (0.001, 3, 1),
        (0.0, 3, 0),
    ] {
        frame.fill(0);
        art.draw(&mut frame, SIZE, (40.0, 80.0), 1.0, hp, false);
        for x in 0..16 {
            for y in 54..56 {
                assert_eq!(
                    at(&frame, 33 + x, y),
                    [if x < filled * 2 { tint } else { 0 }; 4]
                );
            }
        }
        assert_eq!(at(&frame, 48, 87), [0; 4], "hover must not select");
    }
}

#[test]
fn zoom_lifts_the_bar_while_clipping_the_selection_to_the_world() {
    let art = authored();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    for (zoom, y) in [(0.5, 104), (1.0, 93), (2.0, 70), (4.0, 24)] {
        frame.fill(0);
        art.draw(&mut frame, SIZE, (40.0, 120.0), zoom, 1.0, true);
        assert_eq!(at(&frame, 32, y), [12; 4]);
        assert_eq!(at(&frame, 48, 127), [0; 4]);
        assert_eq!(at(&frame, 40, y + 4), [0; 4]);
    }
    frame.fill(0);
    art.draw(&mut frame, SIZE, (87.0, 80.0), 1.0, 1.0, true);
    assert_eq!(at(&frame, 87, 54), [1; 4]);
    for row in frame.as_chunks::<{ SIZE.0 as usize * 4 }>().0 {
        assert!(row[88 * 4..].iter().all(|&v| v == 0));
    }
    frame.fill(0);
    for x in [f32::NAN, f32::MAX, f32::NEG_INFINITY] {
        art.draw(&mut frame, SIZE, (x, 80.0), 1.0, 1.0, true);
    }
    art.draw(&mut frame[4..], SIZE, (40.0, 80.0), 1.0, 1.0, true);
    assert!(frame.iter().all(|&v| v == 0));
}

#[test]
fn each_rank_draws_its_own_marker_with_and_without_the_installed_one() {
    let art = [vec![(1, -2, [7; 4])], vec![(1, -2, [9; 4])]];
    let paint = |art, rank, centre, scale| {
        let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        draw_rank(art, &mut frame, SIZE, rank, true, centre, scale);
        frame
    };
    let near = (20.0, 60.0);
    let painted = |f: &[u8]| {
        f.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p != [0; 4])
            .count()
    };
    for (rank, colour, drawn) in [(Rank::Veteran, 7, 14), (Rank::Elite, 9, 42)] {
        let installed = paint(Some(&art), rank, near, 1.0);
        assert_eq!(at(&installed, 27, 61), [colour; 4]);
        assert_eq!(painted(&installed), 1);
        let gold = paint(None, rank, near, 1.0);
        let gold = gold.as_chunks::<4>().0.iter();
        assert_eq!(gold.filter(|p| p[..3] == [255, 222, 83]).count(), drawn);
    }
    assert_eq!(painted(&paint(Some(&art), Rank::Rookie, near, 1.0)), 0);
    for (centre, scale) in [
        ((f32::NAN, 60.0), 1.0),
        ((f32::MAX, 60.0), 1.0),
        ((20.0, f32::NEG_INFINITY), 1.0),
        (near, f32::NAN),
        (near, 0.0),
    ] {
        assert_eq!(painted(&paint(None, Rank::Elite, centre, scale)), 0);
    }
}

#[test]
fn missing_or_truncated_art_requests_native_fallback() {
    assert!(SelectionArt::load(&AssetFs::from_files(vec![])).is_none());
    let fs = AssetFs::from_files(vec![
        ("PALETTE.PAL".into(), vec![0; 768]),
        ("SELECT.SHP".into(), vec![0, 0, 75, 0, 64, 0, 255, 255]),
        ("PIPS.SHP".into(), vec![0; 8]),
    ]);
    assert!(SelectionArt::load(&fs).is_none());
}

#[test]
fn retail_selection_uses_the_upper_outline_and_every_health_pixel() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    let art = SelectionArt::load(&fs).unwrap();
    let palette = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
    let pips = ShpFile::parse(fs.read("PIPS.SHP").unwrap()).unwrap();
    let select = ShpFile::parse(fs.read("SELECT.SHP").unwrap()).unwrap();
    for (class, i, width, y) in [
        (TechnoKind::Infantry, 2, 18, 53),
        (TechnoKind::Vehicle, 3, 36, 48),
        (TechnoKind::Aircraft, 3, 36, 48),
    ] {
        let indicator = art.for_class(class).unwrap();
        assert_eq!(indicator.width, width);
        let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        for (health, n) in [(1.0, 16), (0.5, 17), (0.25, 18)] {
            indicator.draw(&mut frame, SIZE, (40.0, 80.0), 1.0, health, true);
            let left = 40 + usize::from(width == 18) - width as usize / 2;
            let canvas = select.decode_frame_canvas(i).unwrap();
            for (off, _) in canvas.iter().enumerate().filter(|(_, v)| **v != 0) {
                let x = left + off % 75 - usize::from(select.frames[i].x);
                let row = off / 75;
                if row < 32 {
                    let py = y + row - usize::from(select.frames[i].y);
                    assert_eq!(at(&frame, x, py), palette.rgba(15));
                } else {
                    assert_eq!(at(&frame, x, 80 + row - 32), [0; 4]);
                }
            }
            let pip = pips.decode_frame_canvas(n).unwrap();
            for dy in 0..2 {
                for dx in 0..2 {
                    assert_eq!(
                        at(&frame, left + 1 + dx, y + 1 + dy),
                        palette.rgba(pip[(dy + 6) * 16 + 7 + dx])
                    );
                }
            }
        }
    }
    assert!(art.for_class(TechnoKind::Building).is_none());
}

#[test]
fn retail_mobile_status_tracks_hover_selection_and_health_on_the_field() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    let art = SelectionArt::load(&fs).unwrap();
    let palette = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
    let sheet = ShpFile::parse(fs.read("PIPS.SHP").unwrap()).unwrap();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    for (class, x, y, count, levels) in [
        (TechnoKind::Infantry, 32, 53, 8, [1, 1, 3, 4, 7, 8]),
        (TechnoKind::Vehicle, 22, 48, 17, [1, 3, 7, 10, 15, 17]),
    ] {
        let bar = art.for_class(class).unwrap();
        for (hp, filled) in [3, 48, 108, 156, 239, 256].into_iter().zip(levels) {
            let tint = if hp <= 64 {
                18
            } else if hp <= 128 {
                17
            } else {
                16
            };
            let pip = sheet.decode_frame(tint).unwrap();
            for selected in [true, false] {
                frame.fill(11);
                bar.draw(&mut frame, SIZE, (40., 80.), 1., hp as f32 / 256., selected);
                for dy in 0..4 {
                    for dx in 0..2 * count + 2 {
                        let edge = dy == 0 || dy == 3 || dx == 0 || dx == 2 * count + 1;
                        let expected = if edge {
                            if selected {
                                palette.rgba(15)
                            } else {
                                [11; 4]
                            }
                        } else if dx <= 2 * filled {
                            palette.rgba(pip[2 * (dy - 1) + (dx - 1) % 2])
                        } else if !selected {
                            [11; 4]
                        } else if (dx % 2 == 0) == (count == 8) {
                            palette.rgba(141)
                        } else {
                            palette.rgba(12)
                        };
                        assert_eq!(
                            at(&frame, x + dx, y + dy),
                            expected,
                            "{class:?} at {dx},{dy} with {hp}, selected {selected}"
                        );
                    }
                }
                let drawn = frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[3] != 11)
                    .count();
                assert_eq!(
                    drawn,
                    if selected {
                        4 * (2 * count + 2)
                    } else {
                        4 * filled
                    }
                );
            }
        }
    }
}

#[test]
fn passenger_strips_anchor_to_the_wide_bar_and_leave_free_slots_clear() {
    let mut frame = vec![11; (SIZE.0 * SIZE.1 * 4) as usize];
    let tint = [1, 2, 3, 4].map(|v| [v; 4]);
    for (places, filled) in [
        (1, 0),
        (1, 1),
        (5, 0),
        (5, 3),
        (5, 5),
        (10, 10),
        (12, 0),
        (12, 6),
        (12, 12),
    ] {
        frame.fill(11);
        passenger_strip(&mut frame, SIZE, (40.0, 80.0), places, filled, tint);
        for y in 0..SIZE.1 as usize {
            for x in 0..SIZE.0 as usize {
                let expected = if (21..57).contains(&x) && (83..91).contains(&y) {
                    let col = x - 21;
                    let row = y - 83;
                    let i = row / 4 * 9 + col / 4;
                    match (i, col % 4, row % 4) {
                        (i, _, _) if i >= places => [11; 4],
                        (_, 0 | 3, _) | (_, _, 0 | 3) => [0, 0, 0, 255],
                        (i, dx, dy) if i < filled => tint[2 * (dy - 1) + dx - 1],
                        _ => [11; 4],
                    }
                } else {
                    [11; 4]
                };
                assert_eq!(at(&frame, x, y), expected, "x {x}, y {y}, places {places}");
            }
        }
    }
}

#[test]
fn passenger_strips_clip_at_the_world_edge_and_ignore_invalid_buffers() {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let tint = [[1; 4]; 4];
    passenger_strip(&mut frame, SIZE, (100., 123.), 5, 3, tint);
    assert_eq!(at(&frame, 86, 127), [1; 4]);
    for row in frame.as_chunks::<{ SIZE.0 as usize * 4 }>().0 {
        assert!(row[88 * 4..].iter().all(|v| *v == 0));
    }
    frame.fill(0);
    passenger_strip(&mut frame[4..], SIZE, (50., 45.), 5, 3, tint);
    for x in [f32::NAN, f32::MAX, f32::NEG_INFINITY] {
        passenger_strip(&mut frame, SIZE, (x, 45.), 5, 3, tint);
    }
    assert!(frame.iter().all(|v| *v == 0));
}

#[test]
fn passenger_bevel_shades_the_active_colour_without_tinting_alpha() {
    let light = [241, 128, 83, 255];
    let mid = [170, 85, 34, 255];
    assert_eq!(
        seat_tint(light, [200, 100, 40, 255]),
        [light, mid, mid, [140, 70, 28, 255]]
    );
}

#[test]
fn retail_benefit_icons_follow_the_rounded_bar_at_all_zooms() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    let art = SelectionArt::load(&fs).unwrap();
    let sheet = ShpFile::parse(fs.read("PIPS.SHP").unwrap()).unwrap();
    let palette = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
    for (indicator, index, dx, pixels) in [(&art.infantry, 13, 18, 48), (&art.vehicle, 20, 32, 60)]
    {
        let data = sheet.decode_frame(index).unwrap();
        let width = sheet.frames[index].width as i64;
        for scale in [0.5, 1., 2.] {
            for selected in [false, true] {
                let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                let bar = indicator
                    .draw(&mut frame, SIZE, (40.6, 82.4), scale, 1., selected)
                    .unwrap();
                let mut drawn = Vec::new();
                assert!(indicator.draw_benefit(bar, |x, y, c| drawn.push((x, y, c))));
                let expected: Vec<_> = data
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| **i != 0)
                    .map(|(j, &i)| {
                        (
                            bar.0 + dx + j as i64 % width,
                            bar.1 - 2 + j as i64 / width,
                            palette.rgba(i),
                        )
                    })
                    .collect();
                assert_eq!(drawn.len(), pixels);
                assert_eq!(drawn, expected);
            }
        }
    }
}

#[test]
fn retail_rank_frames_are_one_and_three_gold_chevrons() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    let pips = ShpFile::parse(fs.read("PIPS.SHP").unwrap()).unwrap();
    assert_eq!(pips.frames.len(), 21);
    // Other yellow frames share some of the four gold palette entries. Only
    // these two are painted with nothing else, apart from a dot of four pixels.
    let gold = |i| {
        let canvas = pips.decode_frame_canvas(i).unwrap();
        let used: Vec<_> = canvas.into_iter().filter(|&v| v != 0).collect();
        let n = used.iter().filter(|v| (156..160).contains(*v)).count();
        (n, used.len())
    };
    for i in 0..pips.frames.len() {
        let (n, all) = gold(i);
        let marker = n == all && all > 4;
        assert_eq!(marker, [14, 15].contains(&i), "frame {i}: {n} of {all}");
    }
    let boxes = [14, 15].map(|i| {
        let f = &pips.frames[i];
        (f.x, f.y, f.width, f.height)
    });
    assert_eq!(boxes, [(4, 8, 8, 5), (4, 1, 8, 13)]);
    // The elite frame repeats the veteran outline every four rows. A bright
    // point in the middle of the feet belongs to the chevron underneath.
    let solid = |i, row: usize| {
        let canvas = pips.decode_frame_canvas(i).unwrap();
        let ink = |x: usize| canvas[row * 16 + 4 + x] != 0;
        std::array::from_fn::<_, 8, _>(ink)
    };
    for (n, top) in [1, 5, 9].into_iter().enumerate() {
        for row in usize::from(n > 0)..4 {
            assert_eq!(solid(15, top + row), solid(14, 8 + row));
        }
    }

    let art = SelectionArt::load(&fs).unwrap();
    let palette = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
    for (icon, i) in art.ranks.unwrap().iter().zip([14, 15]) {
        let canvas = pips.decode_frame_canvas(i).unwrap();
        assert_eq!(icon.len(), gold(i).1);
        for &(x, y, colour) in icon {
            let at = ((y + 14) * 16 + x + 4) as usize;
            assert_eq!(colour, palette.rgba(canvas[at]));
        }
    }
}

#[test]
fn ammo_pips_draw_one_mark_per_round_above_five_and_none_when_empty() {
    use yr_rules::Rules;
    use yr_sim::{terrain::Loco, Command, Fix, Role, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER};

    let rules = Rules::load(
        &yr_formats::IniFile::parse(
            "[General]\nFlightLevel=1500\nReloadRate=.3\n\
             [BuildingTypes]\n0=Pad\n\
             [AircraftTypes]\n0=Bomber\n\
             [VehicleTypes]\n0=Tank\n\
             [Pad]\nHelipad=yes\nNumberOfDocks=1\nUnitReload=yes\n\
             [Bomber]\nAirportBound=yes\nDock=Pad\nAmmo=7\nInitialAmmo=-1\nPipScale=Ammo\n\
             Landable=yes\nFighter=yes\nROT=3\nSpeed=14\nPrimary=Rack\n\
             [Tank]\nStrength=5000\nArmor=heavy\nSpeed=0\n\
             [Rack]\nDamage=10\nROF=1\nRange=10\nSpeed=100\nProjectile=Drop\nWarhead=WH\n\
             [Drop]\nInviso=yes\nAA=no\nAG=yes\n\
             [WH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
        ),
        &Default::default(),
    );
    let mut session = crate::session::save_tests::fresh("Bomber", 150, None);
    session.kinds = vec!["Bomber".into(), "Pad".into(), "Tank".into()];
    session.sim.set_field_timing(vec![3, 0, 5]);
    session
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 30, 30));
    session.sim.configure_air(&session.kinds, &rules);
    session.sim.set_credits(50_000);
    let pad = session.sim.next_id_peek();
    session.step(&[Command::PlaceBuilding {
        kind: 1,
        x: 5,
        y: 5,
        w: 2,
        h: 2,
        hp: 500,
        armor: 6,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Airfield,
    }]);
    let _ = pad;
    let spec = yr_sim::UnitSpec {
        loco: Loco::Fly,
        speed: Fix::from_raw(358),
        hp: 150,
        armor: 3,
        weapon: WeaponSpec::from_rules(&rules, "Rack"),
        role: Role::Combat,
    };
    session.step(&[Command::Produce {
        factory: yr_sim::Factory::Aircraft,
        kind: 0,
        product: yr_sim::Product::Unit(spec),
        cost: 100,
        ticks: 1,
    }]);
    session.step(&[]);
    let bomber = session.sim.units().last().unwrap().id;
    assert_eq!(
        session.sim.unit_ammo(session.sim.units().last().unwrap()),
        Some((7, 7))
    );

    let count_pixels = |s: &crate::session::Session| {
        let mut frame = vec![0u8; (SIZE.0 * SIZE.1 * 4) as usize];
        s.draw_ammo(&mut frame, SIZE, bomber, (40.0, 60.0));
        frame
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p != [0, 0, 0, 0])
            .count()
    };
    // ModEnc PipScale: Red Alert 2 draws one 4x4 mark per round with PipWrap=0 (7 rounds -> 7 marks).
    assert_eq!(count_pixels(&session), 7 * 16);

    // Fire one round at a nearby enemy tank -> 6 rounds left -> 6 marks.
    let target = session.sim.next_id_peek();
    session.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(10),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 5000,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: bomber, target },
    ]);
    let mut saw_six = false;
    let mut saw_zero = false;
    for _ in 0..80 {
        session.step(&[]);
        let u = session.sim.units().iter().find(|u| u.id == bomber).unwrap();
        match session.sim.unit_ammo(u) {
            Some((6, 7)) => {
                assert_eq!(count_pixels(&session), 6 * 16);
                saw_six = true;
            }
            Some((0, 7)) => {
                assert_eq!(count_pixels(&session), 0);
                saw_zero = true;
                break;
            }
            _ => {}
        }
    }
    assert!(saw_six && saw_zero, "must observe 6 pips and 0 pips");
}
