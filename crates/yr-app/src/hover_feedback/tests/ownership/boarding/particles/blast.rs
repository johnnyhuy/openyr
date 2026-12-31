use super::*;

#[test]
fn vehicles_at_the_radius_rock_on_impact_or_destruction() {
    let mut peaks = Vec::new();
    for (name, lethal) in [("hit", false), ("loss", true)] {
        let mut rules = ROCKET.replace("CellSpread=1.5", "CellSpread=2\nPercentAtMax=.5");
        if lethal {
            rules = rules.replace("Rocker=yes", "Rocker=no").replace(
                "Primary=Rocket",
                "Primary=Rocket\nExplodes=yes\nDeathWeapon=Pulse\nDeathWeaponDamageModifier=.5",
            );
            rules.push_str("[Pulse]\nDamage=160\nWarhead=Shock\n[Shock]\nRocker=yes\nCellSpread=2\nPercentAtMax=50%\n");
        }
        let scene = || rocket_with_art(false, "", &rules);
        let mut app = scene();
        let target = fire(&mut app, &rules);
        if lethal {
            app.pending.push(Command::SetMapUnitHealth {
                id: target,
                health: 40,
            });
        }
        let id = target + 1;
        let positions = [(16, 16), (20, 16), (18, 19)];
        for (i, (x, y)) in positions.into_iter().enumerate() {
            spot(&mut app, x, y);
            let id = id + i as u32;
            app.pending.extend([
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
                Command::SetMapUnitFacing { id, facing: 32 },
            ]);
        }
        let mut masks = Vec::new();
        let mut loaded = scene();
        let mut arrival = None;
        let proof = std::env::var_os("OPENYR_BLAST_PROOF");
        let mut peak = 0;
        for step in 0..48 {
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            let hp = s.sim.units().iter().find(|u| u.id == target).map(|u| u.hp);
            if hp == if lethal { None } else { Some(320) } {
                arrival.get_or_insert(step);
            }
            for (i, (x, y)) in positions.into_iter().enumerate() {
                let u = s
                    .sim
                    .units()
                    .iter()
                    .find(|u| u.id == id + i as u32)
                    .unwrap();
                let expected = if arrival.is_some() && i < 2 {
                    if lethal {
                        220
                    } else {
                        260
                    }
                } else {
                    300
                };
                assert_eq!(
                    (u.x, u.y, u.hp),
                    (Fix::from_int(x), Fix::from_int(y), expected)
                );
            }
            let age = arrival.map(|t| step - t);
            if age == Some(2) {
                let mut copy = loaded.session.take().unwrap();
                snapshot::restore(&mut copy, &snapshot::encode(s).unwrap()).unwrap();
                loaded.install_session(copy);
            } else if age.is_some_and(|a| a > 2) {
                loaded.tick_session();
            }
            let hash = s.sim.state_hash();
            for n in 0..2 {
                let phase = n as f32 / 2.;
                let s = app.session.as_mut().unwrap();
                s.present_motion(phase);
                let [x, y] = s.vehicle_tilt(id);
                let other = s.vehicle_tilt(id + 1);
                assert_eq!(y, 0);
                assert_eq!(other, [-x, 0]);
                assert_eq!(s.vehicle_tilt(id + 2), [0, 0]);
                if age.is_none_or(|a| a >= 18) {
                    assert_eq!(x, 0);
                }
                peak = peak.max(-x);
                if age.is_some_and(|a| a >= 2) {
                    loaded.session.as_mut().unwrap().present_motion(phase);
                    assert_eq!(loaded.session.as_ref().unwrap().sim.state_hash(), hash);
                    assert!(
                        appearance::paint(&app) == appearance::paint(&loaded),
                        "{name} reload {step} {n}"
                    );
                }
                if n == 1 && (step == 0 || matches!(age, Some(2 | 18))) {
                    appearance::paint(&app);
                    let hits = app.object_hits.borrow();
                    let mut mask = [Vec::new(), Vec::new(), Vec::new()];
                    for py in 165..430 {
                        for px in 195..615 {
                            if let Some(who) = hits.at(&app, (px as f64, py as f64)) {
                                if (id..id + 3).contains(&who) {
                                    mask[(who - id) as usize].push((px, py));
                                }
                            }
                        }
                    }
                    assert!(
                        mask.iter().all(|m| !m.is_empty()),
                        "missing bystander {name}"
                    );
                    masks.push(mask);
                }
                if let Some(dir) = &proof {
                    let seq = step * 2 + n;
                    eprintln!(
                        "BLAST {name} {seq} {x} {} {} {hash}",
                        other[0],
                        hp.unwrap_or(0)
                    );
                    let frame = appearance::paint(&app);
                    let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
                    std::fs::write(PathBuf::from(dir).join(format!("{name}-{seq:02}.png")), png)
                        .unwrap();
                }
            }
            if age == Some(18) {
                break;
            }
        }
        eprintln!("PEAK {name} arrival={arrival:?} peak={peak}");
        assert_eq!(arrival, Some(15), "{name}");
        assert!(masks[0] == masks[2]);
        assert!(masks[0][2] == masks[1][2]);
        peaks.push((peak, masks[0][0] != masks[1][0], masks[0][1] != masks[1][1]));
    }
    assert_eq!(peaks, [(19, true, true); 2]);
}

#[test]
fn travelling_blast_damages_each_neighbour_once_and_survives_save() {
    let mut outcomes = Vec::new();
    for (name, source) in [("rocket", ROCKET), ("missile", SPAWNED)] {
        let rules = source.replace("CellSpread=1.5", "CellSpread=2\nPercentAtMax=25%");
        let scene = || {
            let mut app = rocket_with_art(true, "", &rules);
            app.center_world_at((17.75, 16.25), (SIZE.0 - SIDEBAR_W, SIZE.1));
            app
        };
        let mut app = scene();
        let target = fire(&mut app, &rules);
        for (i, x) in [19, 20, 21].into_iter().enumerate() {
            spot(&mut app, x, 16);
            app.pending.push(Command::AssignOwner {
                id: target + 1 + i as u32,
                owner: OWNER_PLAYER,
            });
        }
        let mut copy = scene();
        let mut landed = None;
        let proof = std::env::var_os("OPENYR_SPLASH_PROOF");
        for step in 0..55 {
            app.tick_session();
            app.selected.extend(target..=target + 3);
            let s = app.session.as_ref().unwrap();
            if step == 0 {
                app.pending.push(Command::Destroy { id: target - 1 });
            }
            if step == 3 {
                let mut restored = copy.session.take().unwrap();
                snapshot::restore(&mut restored, &snapshot::encode(s).unwrap()).unwrap();
                copy.install_session(restored);
            } else if step > 3 {
                copy.tick_session();
                assert_eq!(
                    copy.session.as_ref().unwrap().sim.state_hash(),
                    s.sim.state_hash()
                );
            }
            let hp = [0, 1, 2, 3].map(|n| {
                s.sim
                    .units()
                    .iter()
                    .find(|u| u.id == target + n)
                    .unwrap()
                    .hp
            });
            if hp[0] == 320 {
                landed.get_or_insert(step);
            }
            if landed.is_none() {
                assert_eq!(hp, [400, 300, 300, 300]);
            }
            if let Some(dir) = &proof {
                eprintln!(
                    "SPLASH {name} {step} {} {} {} {}",
                    hp[0], hp[1], hp[2], hp[3]
                );
                let frame = appearance::paint(&app);
                let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
                std::fs::write(
                    PathBuf::from(dir).join(format!("{name}-{step:02}.png")),
                    png,
                )
                .unwrap();
            }
            if landed.is_some_and(|t| step == t + 6) {
                outcomes.push((name, hp));
                break;
            }
        }
    }
    assert_eq!(
        outcomes,
        [
            ("rocket", [320, 250, 280, 300]),
            ("missile", [320, 250, 280, 300]),
        ]
    );
}
