//! Build, drive, aim, fire, detonate and check art/audio for the V3 Launcher,
//! Terrorist and Demolition Truck that roster 3 adds (#1814).
use super::super::*;
use super::{beside, own, resume, slot, start, unit, MAP};
use yr_app::{audio::AudioScene, effects::EffectScene, match_config::Country, session, snapshot};
use yr_assets::AssetFs;
use yr_render::sprites::{SpriteBank, UnitAppearance};
use yr_sim::{terrain::Loco, Command, Event, Fix, Rank, OWNER_ENEMY, OWNER_PLAYER};

fn load_bank(root: &str) -> SpriteBank {
    SpriteBank::open(root, MAP).unwrap()
}

fn build_unit(
    root: &str,
    country: Country,
    id: &str,
    needs: &str,
) -> (Session, u32, AudioScene, crate::menu_flow::Scratch) {
    let mut s = start(root, country);
    let idx = slot(&s, id);
    assert!(s.produce(idx).is_none(), "{id} must wait for {needs}");
    own(&mut s, needs);
    assert!(s.slot_available(idx), "{id} should open with {needs}");

    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();

    let ticks = u64::from(s.buildables[idx].ticks);
    let order = s.produce(idx).unwrap();
    audio.commands(&s, std::slice::from_ref(&order));
    s.step(&[order]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    let known: Vec<u32> = s.sim.units().iter().map(|u| u.id).collect();
    let ordered = s.sim.tick();
    let born = |s: &Session| {
        s.sim
            .units()
            .iter()
            .find(|u| usize::from(u.kind) == idx && !known.contains(&u.id))
            .map(|u| u.id)
    };
    while s.sim.tick() < ordered + ticks / 2 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    resume(root, country, &mut s);
    while born(&s).is_none() {
        assert!(s.sim.tick() <= ordered + ticks * 2, "{id} never came out");
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let unit_id = born(&s).unwrap();
    for _ in 0..200 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        let u = unit(&s, unit_id);
        if u.rolling_out_of().is_none() && !u.leaving_barracks() && u.target.is_none() {
            return (s, unit_id, audio, capture);
        }
    }
    panic!("{id} never finished leaving its factory");
}

fn spawn_dummy(
    s: &mut Session,
    kind_name: &str,
    owner: u8,
    pos: (Fix, Fix),
    loco: Loco,
    hp: i64,
    armor: u8,
) -> u32 {
    let id = s.sim.next_id_peek();
    let kind = s
        .kinds
        .iter()
        .position(|k| k == kind_name)
        .unwrap_or_else(|| panic!("no kind {kind_name}")) as u16;
    s.step(&[
        Command::Spawn {
            kind,
            x: pos.0,
            y: pos.1,
            loco,
            speed: Fix::ZERO,
            hp,
            armor,
            weapon: None,
        },
        Command::AssignOwner { id, owner },
    ]);
    s.sim.drain_events();
    id
}

fn open_cell_at(origin: (i32, i32), dx: i32, dy: i32) -> (Fix, Fix) {
    let half = Fix::from_raw(128);
    (
        Fix::from_int(origin.0 + dx) + half,
        Fix::from_int(origin.1 + dy) + half,
    )
}

#[test]
fn retail_v3_launcher_full_shot_lifecycle_voices_and_empty_rack() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let rules = fs.read_ini("RULESMD.INI").unwrap();
    let mut bank = load_bank(root);

    let (mut s, v3, mut audio, capture) = build_unit(root, Country::Russia, "V3", "NARADR");
    assert_eq!(s.buildables[slot(&s, "V3")].name, "V3 Launcher");
    audio.select(&s, [v3]);

    // Drive to open ground.
    let (mx, my) = beside(&s, v3, 4);
    let move_cmd = Command::Move {
        id: v3,
        x: mx,
        y: my,
    };
    audio.commands(&s, std::slice::from_ref(&move_cmd));
    s.step(&[move_cmd]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    for _ in 0..250 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        if unit(&s, v3).target.is_none() {
            break;
        }
    }
    assert!(!s.sim.has_turret(unit(&s, v3)));
    assert!(!s.sim.missile_rack_empty(unit(&s, v3)));

    // Compare loaded V3.VXL vs empty V3WO.VXL sprite pixels directly.
    let loaded_px = bank
        .get_unit_in_cell(
            UnitAppearance {
                kind: "V3",
                tilt: [0, 0],
                shadow_tilt: [0, 0],
                turret: None,
                passenger: None,
                charge: None,
                empty_rack: false,
            },
            64,
            [220, 30, 30],
            Default::default(),
            0,
            None,
        )
        .expect("V3.VXL")
        .rgba
        .clone();
    let empty_px = bank
        .get_unit_in_cell(
            UnitAppearance {
                kind: "V3",
                tilt: [0, 0],
                shadow_tilt: [0, 0],
                turret: None,
                passenger: None,
                charge: None,
                empty_rack: true,
            },
            64,
            [220, 30, 30],
            Default::default(),
            0,
            None,
        )
        .expect("V3WO.VXL")
        .rgba
        .clone();
    assert_ne!(loaded_px, empty_px, "V3WO must differ from loaded V3");

    // Minimum range: an enemy 3 cells away (< 5) is rejected.
    let close_pos = beside(&s, v3, 3);
    let close_enemy = spawn_dummy(&mut s, "HTNK", OWNER_ENEMY, close_pos, Loco::Track, 5000, 5);
    assert!(
        !s.sim.can_attack_target(unit(&s, v3), close_enemy),
        "V3 must reject targets inside MinimumRange=5"
    );
    s.step(&[Command::Attack {
        id: v3,
        target: close_enemy,
    }]);
    assert_eq!(unit(&s, v3).attack, None);

    // Passive acquire: an enemy 10 cells away (inside 5..=18) is NOT acquired automatically.
    let far_pos = beside(&s, v3, 10);
    let target = spawn_dummy(&mut s, "HTNK", OWNER_ENEMY, far_pos, Loco::Track, 5000, 5);
    let splash_pos = open_cell_at((far_pos.0.to_int_floor(), far_pos.1.to_int_floor()), 1, 0);
    let splash_victim = spawn_dummy(
        &mut s,
        "HTNK",
        OWNER_ENEMY,
        splash_pos,
        Loco::Track,
        5000,
        5,
    );
    for _ in 0..20 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    assert!(
        s.sim.projectiles().is_empty(),
        "V3 has CanPassiveAquire=no and must not fire alone"
    );

    // Order attack at 10 cells -> turn, launch, 60-tick tilt, accelerate, hit, reload 400 ticks.
    let mut effects = EffectScene::default();
    effects.remember(&s);
    let attack = Command::Attack { id: v3, target };
    audio.commands(&s, std::slice::from_ref(&attack));
    s.step(&[attack]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    effects.update(&s, &events, &mut bank);

    let mut fired_tick = None;
    for _ in 0..40 {
        if !s.sim.projectiles().is_empty() {
            fired_tick = Some(s.sim.tick());
            break;
        }
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        effects.update(&s, &events, &mut bank);
    }
    let fired_tick = fired_tick.expect("V3 never launched its rocket");
    assert!(s.sim.missile_rack_empty(unit(&s, v3)));
    let p0 = s.sim.projectiles()[0];
    let launch0 = p0.launch.expect("V3 rocket must carry Launch state");
    assert_eq!(
        launch0.remaining, 59,
        "V3RocketTiltFrames=60 ticks down to 59 on fire tick"
    );
    assert_eq!((p0.x, p0.y), launch0.start);
    // V3ROCKET is a Projectile, not a targetable Unit (cannot be shot down by AA today).
    assert!(
        s.sim
            .units()
            .iter()
            .all(|u| s.kinds[usize::from(u.kind)] != "V3ROCKET"),
        "V3ROCKET is represented as a Projectile, not a targetable aircraft Unit"
    );

    // Save/load mid-tilt: projectile stays at start for all 60 tilt ticks.
    for _ in 0..30 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        effects.update(&s, &events, &mut bank);
    }
    let saved = snapshot::encode(&s).unwrap();
    let mut copy = start(root, Country::Russia);
    snapshot::restore(&mut copy, &saved).unwrap();
    assert_eq!(snapshot::encode(&copy).unwrap(), saved);
    assert_eq!(s.sim.projectiles()[0].x, launch0.start.0);
    assert_eq!(s.sim.projectiles()[0].y, launch0.start.1);
    assert!(s.sim.projectiles()[0].launch.unwrap().remaining > 0);

    // Step through lift-off, flight, and impact.
    let mut moved = false;
    let mut hit_effect = None;
    for _ in 0..200 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
        let events = s.sim.drain_events();
        copy.sim.drain_events();
        audio.update(&s, &events);
        effects.update(&s, &events, &mut bank);
        if let Some(p) = s.sim.projectiles().first() {
            if (p.x, p.y) != launch0.start {
                moved = true;
            }
        }
        // It is on its way to the cell, so no unit is named (#1900).
        if (events.iter()).any(|e| matches!(e, Event::Impact { target: 0, .. })) {
            hit_effect = effects.active.last().map(|e| e.name.clone());
            break;
        }
    }
    assert!(moved, "V3 rocket must fly after tilt completes");
    assert_eq!(hit_effect.as_deref(), Some("TWLT070"));
    // V3RocketDamage=200, V3WH vs heavy (70%) = 140; splash at 1 cell = 25% of 140 = 35.
    assert_eq!(unit(&s, target).hp, 5000 - 140);
    assert_eq!(unit(&s, splash_victim).hp, 5000 - 35);

    // Rack stays empty until SpawnRegenRate=400 ticks after fire, then reloads and fires again.
    s.step(&[Command::Stop { id: v3 }]);
    s.sim.drain_events();
    while s.sim.tick() < fired_tick + 399 {
        assert!(s.sim.missile_rack_empty(unit(&s, v3)));
        s.step(&[]);
        s.sim.drain_events();
    }
    s.step(&[]);
    s.sim.drain_events();
    assert!(
        !s.sim.missile_rack_empty(unit(&s, v3)),
        "rack must reload after SpawnRegenRate=400 ticks"
    );

    // Fire a second rocket, then destroy the V3 while the rocket is still tilting up:
    // the rocket finishes tilting, flies, and hits!
    let hp_before = unit(&s, target).hp;
    s.step(&[Command::Attack { id: v3, target }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    for _ in 0..40 {
        if !s.sim.projectiles().is_empty() {
            break;
        }
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    assert_eq!(s.sim.projectiles().len(), 1);
    assert!(s.sim.projectiles()[0].launch.unwrap().remaining > 0);
    s.step(&[Command::Destroy { id: v3 }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert!(s.sim.units().iter().all(|u| u.id != v3));
    assert_eq!(
        s.sim.projectiles().len(),
        1,
        "rocket survives launcher death"
    );
    for _ in 0..200 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        if s.sim.projectiles().is_empty() {
            break;
        }
    }
    assert_eq!(unit(&s, target).hp, hp_before - 140);

    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for expected in [
        rules.value("V3", "VoiceSelect").unwrap(),
        rules.value("V3", "VoiceMove").unwrap(),
        rules.value("V3", "VoiceAttack").unwrap(),
        rules.value("V3", "MoveSound").unwrap(),
        rules.value("V3", "DieSound").unwrap(),
        rules.value("V3ROCKET", "AuxSound1").unwrap(),
        "Explosion09",
    ] {
        assert!(cues.contains(expected), "missing V3 cue {expected}\n{cues}");
    }
}

#[test]
fn retail_terrorist_suicide_death_explosion_voices_and_ifv() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    let art_ini = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
    assert_eq!(
        rules.weapons.get("TerrorBomb").unwrap().fire_in_transport,
        Some(false)
    );
    let mut bank = load_bank(root);

    let (mut s, terror, mut audio, capture) = build_unit(root, Country::Cuba, "TERROR", "NARADR");
    assert_eq!(s.buildables[slot(&s, "TERROR")].name, "Terrorist");
    audio.select(&s, [terror]);

    // Walk to open ground.
    let (mx, my) = beside(&s, terror, 3);
    let move_cmd = Command::Move {
        id: terror,
        x: mx,
        y: my,
    };
    audio.commands(&s, std::slice::from_ref(&move_cmd));
    s.step(&[move_cmd]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    for _ in 0..200 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        if unit(&s, terror).target.is_none() {
            break;
        }
    }

    // Idle passive acquire check: Terrorist stands next to enemy without attacking.
    let base_cell = (
        unit(&s, terror).x.to_int_floor(),
        unit(&s, terror).y.to_int_floor(),
    );
    let enemy_pos = open_cell_at(base_cell, 1, 0);
    let friend_pos = open_cell_at(base_cell, 1, 1);
    let enemy = spawn_dummy(&mut s, "HTNK", OWNER_ENEMY, enemy_pos, Loco::Track, 5000, 5);
    let friend = spawn_dummy(
        &mut s,
        "HTNK",
        OWNER_PLAYER,
        friend_pos,
        Loco::Track,
        5000,
        5,
    );
    for _ in 0..15 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    assert!(s.sim.units().iter().any(|u| u.id == terror));
    assert_eq!(unit(&s, enemy).hp, 5000);
    assert_eq!(unit(&s, friend).hp, 5000);

    // Suicide attack on enemy unit: deals TerrorBomb (225 * 50% heavy = 112) ONCE,
    // splashes friend (1 cell = 75% of 112 = 84) ONCE, plays RING1 + MININUKE + ExplosionBarrel.
    let mut effects = EffectScene::default();
    effects.remember(&s);
    let attack = Command::Attack {
        id: terror,
        target: enemy,
    };
    audio.commands(&s, std::slice::from_ref(&attack));
    s.step(&[attack]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    effects.update(&s, &events, &mut bank);

    assert!(s.sim.units().iter().all(|u| u.id != terror));
    assert_eq!(unit(&s, enemy).hp, 5000 - 112);
    assert_eq!(unit(&s, friend).hp, 5000 - 84);
    assert!(
        effects.active.iter().any(|e| e.name == "MININUKE"),
        "TerrorBombWH must draw MININUKE"
    );
    assert!(
        effects.active.iter().any(|e| e.name == "RING1"),
        "TerrorBomb must draw RING1"
    );
    // Next tick must not double-detonate via DeathWeapon.
    s.step(&[]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert_eq!(unit(&s, enemy).hp, 5000 - 112);
    assert_eq!(unit(&s, friend).hp, 5000 - 84);

    // Second Terrorist: ground attack next to a building and unit, plus shot-down DeathWeapon test.
    let terror_kind = slot(&s, "TERROR") as u16;
    let t_spec = s.buildables[slot(&s, "TERROR")].cost;
    assert_eq!(t_spec, 200);
    let t_weapon = yr_sim::WeaponSpec::trigger(&rules, "TerrorBomb");
    let t2 = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: terror_kind,
            x: open_cell_at(base_cell, 0, 0).0,
            y: open_cell_at(base_cell, 0, 0).1,
            loco: Loco::Foot,
            speed: Fix::from_raw(6 * 256 / 10),
            hp: 75,
            armor: 1,
            weapon: t_weapon,
        },
        Command::AssignOwner {
            id: t2,
            owner: OWNER_PLAYER,
        },
    ]);
    s.sim.drain_events();
    assert_eq!(s.sim.rank(unit(&s, t2)), Rank::Rookie);
    // AttackGround on the cell between enemy and friend.
    let ground_pt = open_cell_at(base_cell, 0, 1);
    let hp_e_before = unit(&s, enemy).hp;
    let hp_f_before = unit(&s, friend).hp;
    s.step(&[Command::AttackGround {
        id: t2,
        x: ground_pt.0,
        y: ground_pt.1,
    }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    effects.update(&s, &events, &mut bank);
    assert!(s.sim.units().iter().all(|u| u.id != t2));
    assert!(unit(&s, enemy).hp < hp_e_before);
    assert!(unit(&s, friend).hp < hp_f_before);

    // Third Terrorist: shot down by an enemy tank -> explodes via DeathWeapon (MININUKE + damage).
    let t3 = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: terror_kind,
            x: open_cell_at(base_cell, 0, 0).0,
            y: open_cell_at(base_cell, 0, 0).1,
            loco: Loco::Foot,
            speed: Fix::from_raw(6 * 256 / 10),
            hp: 75,
            armor: 1,
            weapon: t_weapon,
        },
        Command::AssignOwner {
            id: t3,
            owner: OWNER_PLAYER,
        },
    ]);
    s.sim.drain_events();
    effects.active.clear();
    effects.remember(&s);
    let hp_e_before = unit(&s, enemy).hp;
    s.step(&[Command::Destroy { id: t3 }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    effects.update(&s, &events, &mut bank);
    assert!(
        unit(&s, enemy).hp < hp_e_before,
        "destroyed Terrorist must explode via DeathWeapon"
    );
    assert!(
        effects.active.iter().any(|e| e.name == "MININUKE"),
        "destroyed Terrorist must draw MININUKE"
    );

    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for expected in [
        rules_ini.value("TERROR", "VoiceSelect").unwrap(),
        rules_ini.value("TERROR", "VoiceMove").unwrap(),
        rules_ini.value("TERROR", "VoiceAttack").unwrap(),
        rules_ini.value("TERROR", "DieSound").unwrap(),
        "ExplosionBarrel",
    ] {
        assert!(
            cues.contains(expected),
            "missing TERROR cue {expected}\n{cues}"
        );
    }

    // Allied IFV carrying a Terrorist (America vs Cuba so both FV and TERROR are
    // in the match's kind table): IFVMode=11 -> Weapon12=CRTerrorBomb (250, Suicide=yes),
    // turret index 3 (FVTUR3), passive while loaded, kills both IFV and Terrorist on detonation.
    let mut cfg = yr_app::match_config::MatchConfig::default();
    cfg.players[0].country = Country::America;
    cfg.players[0].start = Some(1);
    cfg.players[1].country = Country::Cuba;
    cfg.players[1].start = Some(0);
    let mut allied = session::load_with_config(
        root,
        MAP,
        42,
        session::StartOptions {
            units: Some(0),
            ..Default::default()
        },
        cfg,
    )
    .unwrap();
    allied.sim.set_ai(None);
    let terror_in_allied = allied
        .kinds
        .iter()
        .position(|k| k == "TERROR")
        .expect("Cuba puts TERROR in match kinds") as u16;
    let fv_kind = slot(&allied, "FV") as u16;
    let grid = allied.sim.terrain().unwrap();
    let (fx, fy) = (10..150u16)
        .flat_map(|y| (10..150u16).map(move |x| (x, y)))
        .find(|&(x, y)| {
            (-2..=2).all(|dy| {
                (-2..=2).all(|dx| {
                    grid.passable(Loco::Track, (x as i32 + dx) as u16, (y as i32 + dy) as u16)
                })
            })
        })
        .unwrap();
    let cell_pt = |cx: u16, cy: u16| {
        (
            Fix::from_int(i32::from(cx)) + Fix::from_raw(128),
            Fix::from_int(i32::from(cy)) + Fix::from_raw(128),
        )
    };
    let fv_id = allied.sim.next_id_peek();
    let fv_w = yr_sim::WeaponSpec::trigger(&rules, "HoverMissile");
    allied.step(&[
        Command::Spawn {
            kind: fv_kind,
            x: cell_pt(fx, fy).0,
            y: cell_pt(fx, fy).1,
            loco: Loco::Track,
            speed: Fix::from_raw(10 * 256 / 10),
            hp: 200,
            armor: 3,
            weapon: fv_w,
        },
        Command::AssignOwner {
            id: fv_id,
            owner: OWNER_PLAYER,
        },
    ]);
    let tr_id = allied.sim.next_id_peek();
    allied.step(&[
        Command::Spawn {
            kind: terror_in_allied,
            x: cell_pt(fx - 1, fy).0,
            y: cell_pt(fx - 1, fy).1,
            loco: Loco::Foot,
            speed: Fix::from_raw(6 * 256 / 10),
            hp: 75,
            armor: 1,
            weapon: t_weapon,
        },
        Command::AssignOwner {
            id: tr_id,
            owner: OWNER_PLAYER,
        },
    ]);
    let enemy_id = spawn_dummy(
        &mut allied,
        "MTNK",
        OWNER_ENEMY,
        cell_pt(fx + 1, fy),
        Loco::Track,
        5000,
        5,
    );
    allied.step(&[Command::Board {
        id: tr_id,
        carrier: fv_id,
    }]);
    for _ in 0..20 {
        allied.step(&[]);
        if !allied.sim.passengers(fv_id).is_empty() {
            break;
        }
    }
    assert_eq!(allied.sim.passengers(fv_id).len(), 1);
    let armed = allied.sim.unit_weapon(unit(&allied, fv_id)).unwrap();
    assert_eq!(armed.damage, 250, "IFVMode=11 selects CRTerrorBomb (250)");
    assert_eq!(armed.rof_ticks, 10);
    // Loaded IFV uses TerroristExplodeTurretIndex=3 (FVTUR3).
    assert_eq!(
        rules_ini.value("FV", "TerroristExplodeTurretIndex"),
        Some("3")
    );
    // Detonate IFV on enemy -> deals 250 * 50% = 125 once, kills both IFV and Terrorist.
    let hp_before = unit(&allied, enemy_id).hp;
    allied.step(&[Command::Attack {
        id: fv_id,
        target: enemy_id,
    }]);
    for _ in 0..25 {
        if allied.sim.units().iter().all(|u| u.id != fv_id) {
            break;
        }
        allied.step(&[]);
    }
    assert!(allied.sim.units().iter().all(|u| u.id != fv_id));
    assert!(
        allied.sim.units().iter().all(|u| u.id != tr_id),
        "Terrorist must die with the IFV"
    );
    assert_eq!(unit(&allied, enemy_id).hp, hp_before - 125);
}

#[test]
fn retail_demo_truck_suicide_death_explosion_voices_and_rad_gap() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    let art_ini = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
    // RadLevel=100 is read from Demobomb; radiation fields are verified in roster::radiation.
    assert_eq!(rules.weapons.get("Demobomb").unwrap().rad_level, Some(100));
    let mut bank = load_bank(root);

    let (mut s, truck, mut audio, capture) = build_unit(root, Country::Libya, "DTRUCK", "NARADR");
    assert_eq!(s.buildables[slot(&s, "DTRUCK")].name, "Demolition Truck");
    audio.select(&s, [truck]);

    // Drive to open ground.
    let (mx, my) = beside(&s, truck, 4);
    let move_cmd = Command::Move {
        id: truck,
        x: mx,
        y: my,
    };
    audio.commands(&s, std::slice::from_ref(&move_cmd));
    s.step(&[move_cmd]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    for _ in 0..250 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        if unit(&s, truck).target.is_none() {
            break;
        }
    }
    assert!(!s.sim.has_turret(unit(&s, truck)));

    // Passive acquire check: idle Demo Truck next to enemy does not attack.
    let base_cell = (
        unit(&s, truck).x.to_int_floor(),
        unit(&s, truck).y.to_int_floor(),
    );
    let enemy_pos = open_cell_at(base_cell, 1, 0);
    let friend_pos = open_cell_at(base_cell, 0, 2);
    let enemy = spawn_dummy(&mut s, "HTNK", OWNER_ENEMY, enemy_pos, Loco::Track, 5000, 5);
    let friend = spawn_dummy(
        &mut s,
        "HTNK",
        OWNER_PLAYER,
        friend_pos,
        Loco::Track,
        5000,
        5,
    );
    for _ in 0..15 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    assert!(s.sim.units().iter().any(|u| u.id == truck));
    assert_eq!(unit(&s, enemy).hp, 5000);
    assert_eq!(unit(&s, friend).hp, 5000);

    // Suicide attack on enemy unit: Demobomb (300 * 50% heavy = 150) ONCE,
    // CellSpread=8 hits friend too, plays DEMTEXP and DemoTruckDie.
    let mut effects = EffectScene::default();
    effects.remember(&s);
    let attack = Command::Attack {
        id: truck,
        target: enemy,
    };
    audio.commands(&s, std::slice::from_ref(&attack));
    s.step(&[attack]);
    let mut events = s.sim.drain_events();
    audio.update(&s, &events);
    effects.update(&s, &events, &mut bank);
    for _ in 0..30 {
        if s.sim.units().iter().all(|u| u.id != truck) {
            break;
        }
        s.step(&[]);
        events = s.sim.drain_events();
        audio.update(&s, &events);
        effects.update(&s, &events, &mut bank);
    }
    assert!(s.sim.units().iter().all(|u| u.id != truck));
    assert_eq!(unit(&s, enemy).hp, 5000 - 150);
    assert!(unit(&s, friend).hp < 5000, "CellSpread=8 must hit friend");
    assert!(
        effects.active.iter().any(|e| e.name == "DEMTEXP"),
        "DemobombWH must draw DEMTEXP"
    );
    // Must not double-detonate on next tick.
    let friend_after = unit(&s, friend).hp;
    s.step(&[]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert_eq!(unit(&s, enemy).hp, 5000 - 150);
    assert_eq!(unit(&s, friend).hp, friend_after);

    // Second Demo Truck: shot down -> DeathWeapon explodes with DEMTEXP and splashes.
    let truck_kind = slot(&s, "DTRUCK") as u16;
    let d_weapon = yr_sim::WeaponSpec::trigger(&rules, "Demobomb");
    let t2 = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: truck_kind,
            x: open_cell_at(base_cell, 0, 0).0,
            y: open_cell_at(base_cell, 0, 0).1,
            loco: Loco::Track,
            speed: Fix::from_raw(5 * 256 / 10),
            hp: 150,
            armor: 3,
            weapon: d_weapon,
        },
        Command::AssignOwner {
            id: t2,
            owner: OWNER_PLAYER,
        },
    ]);
    s.sim.drain_events();
    effects.active.clear();
    effects.remember(&s);
    let enemy_before = unit(&s, enemy).hp;
    s.step(&[Command::Destroy { id: t2 }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    effects.update(&s, &events, &mut bank);
    assert!(unit(&s, enemy).hp < enemy_before);
    assert!(
        effects.active.iter().any(|e| e.name == "DEMTEXP"),
        "destroyed Demo Truck must draw DEMTEXP"
    );

    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for expected in [
        rules_ini.value("DTRUCK", "CreateSound").unwrap(),
        rules_ini.value("DTRUCK", "VoiceSelect").unwrap(),
        rules_ini.value("DTRUCK", "VoiceMove").unwrap(),
        rules_ini.value("DTRUCK", "VoiceAttack").unwrap(),
        rules_ini.value("DTRUCK", "MoveSound").unwrap(),
        rules_ini.value("DTRUCK", "DieSound").unwrap(),
    ] {
        assert!(
            cues.contains(expected),
            "missing DTRUCK cue {expected}\n{cues}"
        );
    }
}
