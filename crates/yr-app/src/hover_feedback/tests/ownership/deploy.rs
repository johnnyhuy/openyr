use super::map_unit_lifetime::{fixture, map, shp};
use super::*;
use std::fmt::Write;
use std::fs;
use yr_app::match_config::{Country, MatchConfig};
use yr_app::{session, snapshot};
use yr_sim::{Role, OWNER_PLAYER};

const MAP: &str = "DEPLOY.MAP";
const SIZE: (u32, u32) = (640, 480);

#[test]
fn deploy_key_creates_a_working_yard_and_survives_save_restore() {
    for country in [Country::America, Country::Russia, Country::Yuri] {
        let side = country.side();
        let [vehicle, harvester, tank, infantry] = side.force();
        let buildings = side.buildings();
        let [yard, power, ..] = buildings;
        let dir = fixture();
        let root = dir.0.to_str().unwrap();
        let mut rules = format!(
            "[MultiplayerDialogSettings]\nUnitCount=0\n[General]\nBuildSpeed=0.001\n[VehicleTypes]\n0={vehicle}\n1={harvester}\n2={tank}\n[InfantryTypes]\n0={infantry}\n[BuildingTypes]\n"
        );
        let mut art = String::new();
        for (index, id) in buildings.iter().enumerate() {
            writeln!(rules, "{index}={id}").unwrap();
        }
        for id in buildings
            .into_iter()
            .chain([vehicle, harvester, tank, infantry])
        {
            writeln!(
                rules,
                "[{id}]\nOwner={}\nStrength=200\nCost=100\nTechLevel=1\nSpeed=8",
                country.id(),
            )
            .unwrap();
            if id == vehicle {
                rules.push_str("DeploySound=Place\n");
            }
            if id == yard {
                rules.push_str("Factory=BuildingType\nConstructionYard=yes\nStrength=800\n");
            }
            if id == power {
                writeln!(rules, "Prerequisite={yard}\nPower=100").unwrap();
            }
            if id == harvester {
                rules.push_str("Harvester=yes\n");
            }
            writeln!(
                art,
                "[{id}]\nFoundation={}x{}",
                if id == yard { 3 } else { 1 },
                if id == yard { 3 } else { 1 }
            )
            .unwrap();
            let body = match id {
                id if id == yard => building_shp(64, 36, 48),
                id if id == power => building_shp(24, 28, 44),
                _ => shp(8),
            };
            fs::write(dir.0.join(format!("{id}.SHP")), body).unwrap();
        }
        let deploy_sound = if country == Country::America {
            "Unpack"
        } else {
            ""
        };
        writeln!(rules, "[AudioVisual]\nBuildingSlam=Place").unwrap();
        fs::write(
            dir.0.join("SOUNDMD.INI"),
            "[Unpack]\nSounds=unpack\n[Place]\nSounds=place\n",
        )
        .unwrap();
        fs::write(
            dir.0.join("EVAMD.INI"),
            "[EVA_CannotDeployHere]\nAllied=alliedwarning\nRussian=sovietwarning\nYuri=yuriwarning\n",
        )
        .unwrap();
        let warning = match country {
            Country::America => "alliedwarning",
            Country::Russia => "sovietwarning",
            Country::Yuri => "yuriwarning",
            _ => unreachable!(),
        };
        for (sample, level) in [("unpack", 8000), ("place", -8000), (warning, 6000)] {
            let wave = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
                sample_rate: 22050,
                channels: 1,
                samples: vec![level; 256],
            })
            .unwrap();
            fs::write(dir.0.join(format!("{sample}.wav")), wave).unwrap();
        }
        fs::write(dir.0.join("ARTMD.INI"), art).unwrap();
        fs::write(
            dir.0.join(MAP),
            map(&format!("[Units]\n0=FixtureHouse,{vehicle},128,20,20,0\n[{vehicle}]\nDeploySound={deploy_sound}\n")),
        )
        .unwrap();
        let rules_path = dir.0.join("RULESMD.INI");
        fs::write(&rules_path, &rules).unwrap();
        let mut config = MatchConfig::default();
        for player in &mut config.players {
            player.country = country;
        }
        let mut session =
            session::load_with_config(root, MAP, 42, Default::default(), config).unwrap();
        let id = session.sim.units()[0].id;
        let mut commands: Vec<_> = session
            .sim
            .buildings()
            .iter()
            .map(|b| Command::Destroy { id: b.id })
            .collect();
        commands.push(Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        });
        session.step(&commands);
        assert!(session.sim.buildings().is_empty());
        assert!(session.deploy(id).is_none());
        let legacy = dir.0.join("legacy.oyrsave");
        snapshot::save(&session, &legacy).unwrap();
        let rules = rules.replace(
            &format!("[{vehicle}]\n"),
            &format!("[{vehicle}]\nDeploysInto={yard}\n"),
        );
        fs::write(&rules_path, rules).unwrap();
        fs::write(dir.0.join("MOBILE.MAP"), map("[Waypoints]\n0=21021\n")).unwrap();
        super::mobile_opening::check_authored_start(root, country);

        let mut app = new_app(root.into(), MAP.into(), 1);
        app.frame_size = SIZE;
        app.pointer.focused = true;
        app.session = Some(snapshot::load(root, MAP, &legacy).unwrap());
        assert_eq!(
            snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            fs::read(&legacy).unwrap()
        );
        app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
        app.sprites = load_sprites(root, MAP);
        app.audio = Some(
            yr_app::audio::AudioScene::capture(root, MAP, app.session.as_ref().unwrap(), root)
                .unwrap(),
        );
        press_key(&mut app, KeyCode::KeyD);
        assert!(app.pending.is_empty());
        app.tick_session();
        app.selected.insert(id);
        point_cell(&mut app, (21.5, 21.5), SIZE);

        // The MCV begins on the authored map edge. Its wider foundation
        // would extend into missing tiles, so it must remain available.
        app.menu.muted = true;
        press_key(&mut app, KeyCode::KeyD);
        assert!(app.pending.is_empty());
        app.tick_session();
        app.menu.muted = false;
        assert!(app.unit_order_key(KeyCode::KeyD, ElementState::Pressed, true, Instant::now()));
        assert!(app.pending.is_empty());
        app.tick_session();
        let session = app.session.as_ref().unwrap();
        let warning_tick = session.sim.tick();
        let blocked_bytes = snapshot::encode(session).unwrap();
        press_key(&mut app, KeyCode::KeyD);
        press_key(&mut app, KeyCode::KeyD);
        assert!(app.pending.is_empty());
        assert_eq!(
            snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            blocked_bytes
        );
        app.tick_session();
        assert_eq!(app.selected, [id].into());
        assert!(app.session.as_ref().unwrap().sim.buildings().is_empty());
        assert_eq!(
            app.order_feedback.message(Instant::now()),
            Some("No selected vehicle can deploy here")
        );
        let proof = std::env::var_os("OPENYR_DEPLOY_PROOF").map(PathBuf::from);
        capture(&mut app, proof.as_deref(), country, "blocked");

        let destination = Fix::from_int(21) + Fix::from_raw(128);
        app.pending.push(Command::Move {
            id,
            x: destination,
            y: destination,
        });
        for _ in 0..24 {
            app.tick_session();
        }
        let session = app.session.as_ref().unwrap();
        assert_eq!(
            (session.sim.units()[0].x, session.sim.units()[0].y),
            (destination, destination)
        );
        let blocker = session.sim.next_id_peek();
        let stale = session.deploy(id).unwrap();
        app.pending.extend([
            Command::Spawn {
                kind: session.sim.units()[0].kind,
                x: Fix::from_int(22),
                y: Fix::from_int(22),
                loco: yr_sim::terrain::Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            stale,
        ]);
        app.tick_session();
        assert!(app.session.as_ref().unwrap().sim.buildings().is_empty());
        assert_eq!(app.session.as_ref().unwrap().sim.units().len(), 2);
        assert!(app.selected.contains(&id));
        point_at(&mut app, id, SIZE);
        assert_eq!(app.cursor_kind(SIZE), Kind::NoDeploy);
        click(&mut app);
        assert!(app.pending.is_empty());
        assert_eq!(app.selected, [id].into());
        app.pending.push(Command::Destroy { id: blocker });
        app.tick_session();

        let before = dir.0.join("before-deploy.oyrsave");
        snapshot::save(app.session.as_ref().unwrap(), &before).unwrap();

        for restored in [false, true] {
            if restored {
                app.session = Some(snapshot::load(root, MAP, &before).unwrap());
                app.selected = [id].into();
            }
            app.super_key = true;
            press_key(&mut app, KeyCode::KeyD);
            app.super_key = false;
            assert!(app.pending.is_empty());
            point_at(&mut app, id, SIZE);
            assert_eq!(app.cursor_kind(SIZE), Kind::Deploy);
            if restored {
                click(&mut app);
            } else {
                press_key(&mut app, KeyCode::KeyD);
            }
            assert!(
                matches!(app.pending.as_slice(), [Command::Deploy { id: target, .. }] if *target == id)
            );
            // Duplicated or stale deployment commands consume the vehicle once.
            app.pending.push(app.pending[0]);
            app.tick_session();
            let session = app.session.as_ref().unwrap();
            assert!(session.sim.units().is_empty());
            let [building] = session.sim.buildings() else {
                panic!("expected one deployed yard")
            };
            assert_eq!(app.selected, [building.id].into());
            assert!(session.sim.is_primary_factory(building));
            assert_eq!(session.kinds[usize::from(building.kind)], yard);
            assert_eq!(
                (building.cell, building.size, building.role, building.owner),
                ((20, 20), (3, 3), Role::ConstructionYard, OWNER_PLAYER)
            );
            assert_eq!((building.hp, building.max_hp), (400, 800));

            let after = dir.0.join("after-deploy.oyrsave");
            if restored {
                assert_eq!(
                    snapshot::encode(session).unwrap(),
                    fs::read(&after).unwrap()
                );
            } else {
                snapshot::save(session, &after).unwrap();
                capture(&mut app, proof.as_deref(), country, "yard");
            }
            let session = build_power(&mut app, power);
            let complete = dir.0.join("complete.oyrsave");
            if restored {
                assert_eq!(
                    snapshot::encode(session).unwrap(),
                    fs::read(complete).unwrap()
                );
            } else {
                snapshot::save(session, &complete).unwrap();
            }
        }
        app.session = Some(snapshot::load(root, MAP, &dir.0.join("after-deploy.oyrsave")).unwrap());
        let session = build_power(&mut app, power);
        assert_eq!(
            snapshot::encode(session).unwrap(),
            fs::read(dir.0.join("complete.oyrsave")).unwrap()
        );
        let power_id = session
            .sim
            .buildings()
            .iter()
            .find(|building| session.kinds[usize::from(building.kind)] == power)
            .unwrap()
            .id;
        capture(&mut app, proof.as_deref(), country, "power");
        app.selected = [power_id].into();
        press_key(&mut app, KeyCode::KeyD);
        assert!(app.pending.is_empty());
        app.audio.take().unwrap().finish().unwrap();
        let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let warning_lines: Vec<_> = log
            .lines()
            .filter(|row| row.contains("\tEva\tEVA_CannotDeployHere\t"))
            .collect();
        assert_eq!(
            warning_lines,
            [format!(
                "{warning_tick}\tEva\tEVA_CannotDeployHere\t{warning}"
            )],
            "{vehicle}: {log}"
        );
        let effects: Vec<_> = log
            .lines()
            .filter(|row| row.contains("\tEffect\t"))
            .map(|row| row.split_once('\t').unwrap().1)
            .collect();
        let mut expected = Vec::new();
        for _ in 0..2 {
            if !deploy_sound.is_empty() {
                expected.push("Effect\tUnpack\tunpack");
            }
            expected.push("Effect\tPlace\tplace");
        }
        expected.push("Effect\tPlace\tplace");
        assert_eq!(effects, expected, "{vehicle}: {log}");
        println!("{vehicle} cue log:\n{log}");
        println!("{vehicle} stayed mobile at the blocked edge, deployed one owned {yard} at (20,20), and built {power}. Pre-deploy and post-deploy restores matched exact save bytes.");
        if let Some(out) = std::env::var_os("OPENYR_DEPLOY_RUNTIME_FIXTURE")
            .filter(|_| country == Country::America)
        {
            fs::create_dir_all(&out).unwrap();
            for file in fs::read_dir(&dir.0).unwrap().map(Result::unwrap) {
                fs::copy(file.path(), PathBuf::from(&out).join(file.file_name())).unwrap();
            }
        }
    }
}

#[test]
fn yuri_slave_miner_deploys_into_refinery_preserves_proc_and_survives_save_restore() {
    let country = Country::Yuri;
    let side = country.side();
    let [mcv, miner, tank, infantry] = side.force();
    let buildings = side.buildings();
    let [yard, power, refinery, factory, barracks] = buildings;
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let mut rules = format!(
        "[MultiplayerDialogSettings]\nUnitCount=0\n[General]\nBuildSpeed=0.001\n\
         PrerequisiteProc={refinery}\nPrerequisiteProcAlternate={miner}\n\
         [VehicleTypes]\n0={mcv}\n1={miner}\n2={tank}\n\
         [InfantryTypes]\n0={infantry}\n[BuildingTypes]\n"
    );
    let mut art = String::new();
    for (index, id) in buildings.iter().enumerate() {
        writeln!(rules, "{index}={id}").unwrap();
    }
    for id in buildings.into_iter().chain([mcv, miner, tank, infantry]) {
        writeln!(
            rules,
            "[{id}]\nOwner={}\nStrength=200\nCost=100\nTechLevel=1\nSpeed=8",
            country.id(),
        )
        .unwrap();
        if id == miner {
            rules
                .push_str("DeploysInto=YAREFN\nResourceDestination=yes\nDeploySound=MinerUnpack\n");
        }
        if id == yard {
            rules.push_str("Factory=BuildingType\nConstructionYard=yes\nStrength=1000\n");
        }
        if id == refinery {
            writeln!(
                rules,
                "BaseNormal=no\nStrength=2000\nPower=0\nUndeploysInto={miner}\nDeploySound=MinerPack"
            )
            .unwrap();
        }
        if id == factory {
            writeln!(rules, "Prerequisite={yard},PROC\nPower=0\nAdjacent=0").unwrap();
        }
        if id == power || id == barracks {
            writeln!(rules, "Prerequisite={yard}\nPower=100").unwrap();
        }
        let foundation = match id {
            id if id == refinery => (2, 2),
            _ => (1, 1),
        };
        writeln!(art, "[{id}]\nFoundation={}x{}", foundation.0, foundation.1).unwrap();
        let body = match id {
            id if id == yard => building_shp(64, 36, 48),
            id if id == refinery => building_shp(44, 30, 52),
            id if id == factory => building_shp(24, 28, 44),
            _ => shp(8),
        };
        fs::write(dir.0.join(format!("{id}.SHP")), body).unwrap();
    }
    writeln!(rules, "[AudioVisual]\nBuildingSlam=Place").unwrap();
    fs::write(
        dir.0.join("SOUNDMD.INI"),
        "[MinerUnpack]\nSounds=unpack\n[MinerPack]\nSounds=pack\n[Place]\nSounds=place\n",
    )
    .unwrap();
    for (sample, level) in [("unpack", 8000), ("pack", 4000), ("place", -8000)] {
        let wave = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![level; 256],
        })
        .unwrap();
        fs::write(dir.0.join(format!("{sample}.wav")), wave).unwrap();
    }
    fs::write(dir.0.join("ARTMD.INI"), art).unwrap();
    fs::write(
        dir.0.join(MAP),
        map(&format!(
            "[Structures]\n0=FixtureHouse,{yard},256,23,23,0\n\
             [Units]\n0=FixtureHouse,{miner},128,20,20,0\n"
        )),
    )
    .unwrap();
    let rules_path = dir.0.join("RULESMD.INI");
    fs::write(&rules_path, &rules).unwrap();

    let mut config = MatchConfig::default();
    for player in &mut config.players {
        player.country = country;
    }
    let mut session = session::load_with_config(root, MAP, 42, Default::default(), config).unwrap();
    let id = session
        .sim
        .units()
        .iter()
        .find(|u| session.kinds[usize::from(u.kind)] == miner)
        .unwrap()
        .id;
    let yard_kind = session.kinds.iter().position(|k| k == yard).unwrap() as u16;
    let mut setup_cmds: Vec<_> = session
        .sim
        .buildings()
        .iter()
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    setup_cmds.extend([
        Command::PlaceBuilding {
            kind: yard_kind,
            x: 23,
            y: 23,
            w: 1,
            h: 1,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::ConstructionYard,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    session.step(&setup_cmds);
    assert!(session.deploy(id).is_none());
    let legacy = dir.0.join("legacy-miner.oyrsave");
    snapshot::save(&session, &legacy).unwrap();

    let rules = rules.replace(
        &format!("[{refinery}]\n"),
        &format!("[{refinery}]\nResourceDestination=yes\n"),
    );
    fs::write(&rules_path, rules).unwrap();

    let mut app = new_app(root.into(), MAP.into(), 1);
    app.frame_size = SIZE;
    app.pointer.focused = true;
    app.session = Some(snapshot::load(root, MAP, &legacy).unwrap());
    assert_eq!(
        snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        fs::read(&legacy).unwrap()
    );
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.sprites = load_sprites(root, MAP);
    app.audio = Some(
        yr_app::audio::AudioScene::capture(root, MAP, app.session.as_ref().unwrap(), root).unwrap(),
    );
    app.selected.insert(id);
    point_cell(&mut app, (21.5, 21.5), SIZE);

    // At the authored map edge (20,20), the 2x2 footprint extends into (19,19).
    press_key(&mut app, KeyCode::KeyD);
    assert!(app.pending.is_empty());
    app.tick_session();
    assert_eq!(app.selected, [id].into());
    assert_eq!(app.session.as_ref().unwrap().sim.buildings().len(), 1);
    assert_eq!(
        app.order_feedback.message(Instant::now()),
        Some("No selected vehicle can deploy here")
    );
    let proof = std::env::var_os("OPENYR_DEPLOY_PROOF").map(PathBuf::from);
    capture(&mut app, proof.as_deref(), country, "smin-blocked");

    let destination = Fix::from_int(21) + Fix::from_raw(128);
    app.pending.push(Command::Move {
        id,
        x: destination,
        y: destination,
    });
    for _ in 0..24 {
        app.tick_session();
    }
    let session = app.session.as_ref().unwrap();
    assert_eq!(
        (session.sim.units()[0].x, session.sim.units()[0].y),
        (destination, destination)
    );
    let blocker = session.sim.next_id_peek();
    let stale = session.deploy(id).unwrap();
    app.pending.extend([
        Command::Spawn {
            kind: session.sim.units()[0].kind,
            x: Fix::from_int(20) + Fix::from_raw(128),
            y: Fix::from_int(20) + Fix::from_raw(128),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        stale,
    ]);
    app.tick_session();
    assert_eq!(app.session.as_ref().unwrap().sim.buildings().len(), 1);
    assert_eq!(app.session.as_ref().unwrap().sim.units().len(), 2);
    assert!(app.selected.contains(&id));
    app.pending.push(Command::Destroy { id: blocker });
    app.tick_session();

    let before = dir.0.join("before-miner-deploy.oyrsave");
    snapshot::save(app.session.as_ref().unwrap(), &before).unwrap();

    for restored in [false, true] {
        if restored {
            app.session = Some(snapshot::load(root, MAP, &before).unwrap());
            app.selected.insert(id);
        }
        app.super_key = true;
        press_key(&mut app, KeyCode::KeyD);
        app.super_key = false;
        assert!(app.pending.is_empty());
        press_key(&mut app, KeyCode::KeyD);
        assert!(
            matches!(app.pending.as_slice(), [Command::Deploy { id: target, .. }] if *target == id)
        );
        app.pending.push(app.pending[0]);
        app.tick_session();
        let session = app.session.as_ref().unwrap();
        assert!(session.sim.units().is_empty());
        assert!(app.selected.is_empty());
        let deployed = session
            .sim
            .buildings()
            .iter()
            .find(|b| session.kinds[usize::from(b.kind)] == refinery)
            .expect("deployed refinery");
        assert_eq!(
            (
                deployed.cell,
                deployed.size,
                deployed.role,
                deployed.base_normal,
                deployed.owner,
                deployed.hp,
                deployed.max_hp,
            ),
            (
                (20, 20),
                (2, 2),
                Role::Refinery,
                false,
                OWNER_PLAYER,
                1000,
                2000
            )
        );

        let after = dir.0.join("after-miner-deploy.oyrsave");
        if restored {
            assert_eq!(
                snapshot::encode(session).unwrap(),
                fs::read(&after).unwrap()
            );
        } else {
            snapshot::save(session, &after).unwrap();
            capture(&mut app, proof.as_deref(), country, "smin-refinery");
        }
        let session = build_proc_structure(&mut app, factory);
        let complete = dir.0.join("complete-miner.oyrsave");
        if restored {
            assert_eq!(
                snapshot::encode(session).unwrap(),
                fs::read(complete).unwrap()
            );
        } else {
            snapshot::save(session, &complete).unwrap();
        }
    }
    app.session =
        Some(snapshot::load(root, MAP, &dir.0.join("after-miner-deploy.oyrsave")).unwrap());
    let session = build_proc_structure(&mut app, factory);
    assert_eq!(
        snapshot::encode(session).unwrap(),
        fs::read(dir.0.join("complete-miner.oyrsave")).unwrap()
    );
    capture(&mut app, proof.as_deref(), country, "smin-weap");
    let (packed_id, cell, size) = {
        let session = app.session.as_ref().unwrap();
        let packed = session
            .sim
            .buildings()
            .iter()
            .find(|b| session.kinds[usize::from(b.kind)] == refinery)
            .expect("deployed refinery");
        (packed.id, packed.cell, packed.size)
    };
    app.selected.insert(packed_id);
    press_key(&mut app, KeyCode::KeyD);
    assert!(matches!(
        app.pending.as_slice(),
        [Command::Undeploy { id, .. }] if *id == packed_id
    ));
    app.pending.push(app.pending[0]);
    app.tick_session();
    let session = app.session.as_ref().unwrap();
    assert!(session.sim.buildings().iter().all(|b| b.id != packed_id));
    let packed_units: Vec<_> = session
        .sim
        .units()
        .iter()
        .filter(|u| session.kinds[usize::from(u.kind)] == miner)
        .collect();
    assert_eq!(packed_units.len(), 1);
    assert_eq!(
        (
            packed_units[0].x.to_int_floor(),
            packed_units[0].y.to_int_floor(),
            packed_units[0].hp,
            packed_units[0].max_hp,
        ),
        (
            i32::from(cell.0) + i32::from(size.0) / 2,
            i32::from(cell.1) + i32::from(size.1) / 2,
            100,
            200,
        )
    );
    capture(&mut app, proof.as_deref(), country, "smin-packed");
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let effects: Vec<_> = log
        .lines()
        .skip(1)
        .map(|row| row.split_once('\t').unwrap().1)
        .collect();
    assert_eq!(
        effects,
        [
            "Effect\tMinerUnpack\tunpack",
            "Effect\tPlace\tplace",
            "Effect\tMinerUnpack\tunpack",
            "Effect\tPlace\tplace",
            "Effect\tPlace\tplace",
            "Effect\tMinerPack\tpack",
        ],
        "SMIN cue log:\n{log}"
    );
    println!("SMIN stayed mobile at the blocked edge, deployed one owned {refinery} at (20,20) with BaseNormal=no, kept PROC open for {factory}, and matched exact save bytes across restores.");
}

fn build_proc_structure<'a>(app: &'a mut App, structure: &str) -> &'a Session {
    let session = app.session.as_ref().unwrap();
    let slot = session
        .buildables
        .iter()
        .position(|slot| slot.id == structure)
        .unwrap();
    assert!(session.slot_available(slot));
    app.pending.push(session.produce(slot).unwrap());
    app.tick_session();
    let session = app.session.as_ref().unwrap();
    assert_eq!(session.ready_structure(), Some(slot));
    assert!(
        session.place(slot, (20, 22)).is_none(),
        "BaseNormal=no deployed refinery cannot anchor placement"
    );
    app.pending.push(session.place(slot, (22, 23)).unwrap());
    app.tick_session();
    let session = app.session.as_ref().unwrap();
    assert_eq!(session.sim.buildings().len(), 3);
    session
}

fn build_power<'a>(app: &'a mut App, power: &str) -> &'a Session {
    let session = app.session.as_ref().unwrap();
    let slot = session
        .buildables
        .iter()
        .position(|slot| slot.id == power)
        .unwrap();
    app.pending.push(session.produce(slot).unwrap());
    app.tick_session();
    let session = app.session.as_ref().unwrap();
    assert_eq!(session.ready_structure(), Some(slot));
    app.pending.push(session.place(slot, (23, 21)).unwrap());
    app.tick_session();
    let session = app.session.as_ref().unwrap();
    assert_eq!(session.sim.buildings().len(), 2);
    assert_eq!(session.sim.power().0, 100);
    session
}

// Authored block of color to make the two buildings legible in proof frames.
fn building_shp(w: u16, h: u16, color: u8) -> Vec<u8> {
    let mut data = Vec::new();
    for v in [0u16, w, h, 1, 0, 0, w, h] {
        data.extend(v.to_le_bytes());
    }
    data.extend(1u32.to_le_bytes());
    data.extend([0; 8]);
    data.extend(32u32.to_le_bytes());
    for y in 0..h {
        let inset = (h / 3).saturating_sub(y) * 2;
        for x in 0..w {
            data.push(if x < inset || x + inset >= w {
                0
            } else if y < h / 3 || x < w / 2 {
                color
            } else {
                color - 3
            });
        }
    }
    data
}

fn capture(app: &mut App, dir: Option<&std::path::Path>, country: Country, label: &str) {
    let Some(dir) = dir else { return };
    fs::create_dir_all(dir).unwrap();
    let (w, h) = SIZE;
    let mut frame = vec![0; (w * h * 4) as usize];
    app.compose(&mut frame, w, h);
    fs::write(
        dir.join(format!("{}-{label}.png", country.name())),
        yr_render::png::encode_rgba(w, h, &frame),
    )
    .unwrap();
}
