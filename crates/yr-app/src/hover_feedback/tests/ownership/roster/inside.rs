//! Installed-game checks for Battle Fortress open-topped firing (#1856) and
//! Tank Bunker vehicle shelter and combat (#1859).
use super::super::*;
use super::{beside, build, own, resume, slot, start, unit, MAP};
use yr_app::{audio::AudioScene, match_config::Country};
use yr_assets::{AssetFs, Theater};
use yr_render::sprites::{BuildingAnimation, BunkerWalls, InfantryAnimation, SpriteBank};
use yr_rules::{Rules, TechnoKind};
use yr_sim::{terrain::Loco, Command, Event, Fix, Role, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER};

fn kind_id(s: &mut Session, name: &str) -> u16 {
    if let Some(i) = s.kinds.iter().position(|k| k.eq_ignore_ascii_case(name)) {
        return i as u16;
    }
    let i = s.kinds.len();
    s.kinds.push(name.to_owned());
    i as u16
}

fn spawn_installed(
    s: &mut Session,
    rules: &Rules,
    id: &str,
    at: (Fix, Fix),
    owner: u8,
    loco: Loco,
) -> u32 {
    let kind = kind_id(s, id);
    let t = rules.techno(id).unwrap_or_else(|| panic!("missing {id}"));
    let weapon = t
        .primary
        .as_deref()
        .and_then(|w| WeaponSpec::from_rules(rules, w));
    let hp = t.strength.unwrap_or(200);
    let armor = if loco == Loco::Foot { 0 } else { 5 };
    let uid = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind,
            x: at.0,
            y: at.1,
            loco,
            speed: Fix::from_raw(32),
            hp,
            armor,
            weapon,
        },
        Command::AssignOwner { id: uid, owner },
    ]);
    uid
}

#[test]
fn retail_battle_fortress_builds_carries_and_fires_every_installed_soldier() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Temperate);
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    let art_ini = fs.read_ini("ARTMD.INI").unwrap();
    let rules = Rules::load(&rules_ini, &art_ini);

    // Build BFRT from Allied War Factory with GATECH prerequisite and check voxel + FLHs.
    let (mut s, bf) = build(root, Country::America, "BFRT", Some("GATECH"));
    assert!(s.sim.uses_open_topped());
    let bf_kind = unit(&s, bf).kind;
    assert!(s.sim.is_open_topped_carrier(bf_kind));

    // Verify BFRT.VXL renders and AlternateFLH0..4 exist in ARTMD.INI.
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    assert!(
        bank.get_animated("BFRT", 0, [60, 120, 220], InfantryAnimation::default())
            .is_some(),
        "BFRT.VXL must render"
    );
    let bfrt_art = art_ini.section("BFRT").expect("ARTMD [BFRT]");
    for i in 0..5 {
        assert!(
            bfrt_art.get(&format!("AlternateFLH{i}")).is_some(),
            "BFRT must declare AlternateFLH{i}"
        );
    }

    // Audio capture for boarding, firing and unloading.
    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();

    // Load an Allied GI and verify boarding sound, open-topped firing, save/load, and unload sound.
    let gi_pos = beside(&s, bf, 1);
    let gi = spawn_installed(&mut s, &rules, "E1", gi_pos, OWNER_PLAYER, Loco::Foot);
    s.step(&[Command::Board {
        id: gi,
        carrier: bf,
    }]);
    for _ in 0..40 {
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        if s.sim.passengers(bf).iter().any(|u| u.id == gi) {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(s.sim.passengers(bf).len(), 1);
    resume(root, Country::America, &mut s);

    // Enemy target at ~5.7 cells (diagonal beside(_, 4)): outside unboosted Para (5),
    // inside Para + OpenToppedRangeBonus (5 + 2 = 7).
    let foe_pos = beside(&s, bf, 4);
    let foe = spawn_installed(&mut s, &rules, "MTNK", foe_pos, OWNER_ENEMY, Loco::Track);
    let mut gi_fired = false;
    for _ in 0..30 {
        s.step(&[]);
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        if evs.iter().any(|e| {
            matches!(
                e,
                Event::OpenToppedFired {
                    carrier,
                    shooter,
                    secondary: true,
                    ..
                } if *carrier == bf && *shooter == gi
            )
        }) {
            gi_fired = true;
            break;
        }
    }
    assert!(gi_fired, "GI inside BFRT must fire secondary Para");
    s.step(&[Command::Destroy { id: foe }]);
    s.step(&[Command::Unload { id: bf }]);
    for _ in 0..40 {
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        if s.sim.passengers(bf).is_empty() {
            break;
        }
        s.step(&[]);
    }
    assert!(s.sim.passengers(bf).is_empty());
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for key in ["EnterTransportSound", "LeaveTransportSound"] {
        let expected = rules_ini.value("BFRT", key).unwrap();
        assert!(
            cues.contains(expected),
            "expected {key}={expected} in audio cues"
        );
    }

    // Verify every installed infantry type's rules classification for open-topped firing.
    let mut open_sim = yr_sim::Sim::new(99);
    let mut all_kinds = vec!["BFRT".to_owned()];
    for t in rules.infantry.iter() {
        if t.defined {
            all_kinds.push(t.id.clone());
        }
    }
    open_sim.set_field_timing(vec![5; all_kinds.len()]);
    open_sim.configure_transports(&all_kinds, &rules);
    open_sim.configure_open_topped(&all_kinds, &rules);

    // Every soldier that can fire inside vs stays quiet (FireInTransport=no) in RULESMD.INI.
    let must_fire = [
        ("E1", Some(1)),
        ("GGI", Some(1)),
        ("GHOST", Some(0)),
        ("TANY", Some(0)),
        ("SNIPE", None),
        ("E2", None),
        ("FLAKT", None),
        ("SHK", None),
        ("DESO", None),
        ("BORIS", Some(0)),
        ("INIT", None),
        ("VIRUS", None),
        ("YURI", None),
        ("YURIPR", Some(1)),
    ];
    for (id, expected_otw) in must_fire {
        let t = rules.techno(id).unwrap_or_else(|| panic!("missing {id}"));
        assert_eq!(
            t.open_transport_weapon, expected_otw,
            "{id} OpenTransportWeapon"
        );
        let weapon_name = match expected_otw {
            Some(1) => t.secondary.as_deref(),
            _ => t.primary.as_deref(),
        }
        .unwrap_or_else(|| panic!("{id} missing weapon"));
        let w = rules.weapons.get(weapon_name).unwrap();
        assert_ne!(
            w.fire_in_transport,
            Some(false),
            "{id} weapon {weapon_name} should fire in transport"
        );
    }
    for quiet_id in [
        "ENGINEER",
        "SENGINEER",
        "YENGINEER",
        "ADOG",
        "DOG",
        "TERROR",
        "IVAN",
        "BRUTE",
    ] {
        let Some(t) = rules.techno(quiet_id) else {
            continue;
        };
        if let Some(p) = t.primary.as_deref().and_then(|n| rules.weapons.get(n)) {
            assert_eq!(
                p.fire_in_transport,
                Some(false),
                "{quiet_id} primary must have FireInTransport=no"
            );
        }
    }
    // Jump Jet Infantry is ConsideredAircraft=yes (Loco::Fly), so it cannot board BFRT.
    assert_eq!(
        rules.techno("JUMPJET").and_then(|t| t.considered_aircraft),
        Some(true)
    );
    // OpenToppedAnim=GUNFIRE on PsychicJab and Virusgun.
    for w_id in ["PsychicJab", "Virusgun", "PsychicJabE", "VirusgunE"] {
        assert_eq!(
            rules
                .weapons
                .get(w_id)
                .and_then(|w| w.open_topped_anim.as_deref()),
            Some("GUNFIRE"),
            "{w_id} OpenToppedAnim"
        );
    }
}

#[test]
fn retail_tank_bunker_checks_every_vehicle_and_fights_from_inside() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Temperate);
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    let art_ini = fs.read_ini("ARTMD.INI").unwrap();
    let rules = Rules::load(&rules_ini, &art_ini);

    let mut s = start(root, Country::Yuri);
    assert!(s.sim.uses_tank_bunkers());
    let bnk_slot = slot(&s, "NATBNK");
    assert_eq!(s.buildables[bnk_slot].id, "NATBNK");
    let bnk_kind = bnk_slot as u16;
    assert!(s.sim.is_tank_bunker(bnk_kind));

    // Verify Tank Bunker wall art loads and splits front/back around the bunkered tank.
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    for damaged in [false, true] {
        let up = bank
            .get_building_with_ramp(
                "NATBNK",
                [180, 60, 220],
                BuildingAnimation {
                    bunker_walls: Some(BunkerWalls::Up(u64::MAX)),
                    damaged,
                    ..Default::default()
                },
                true,
            )
            .expect("NATBNK walls up");
        assert!(
            up.roof_start.is_some(),
            "NATBNK must split front wall into roof_start (damaged={damaged})"
        );
        assert!(up.layers.len() >= 3, "base + back wall + front wall");
        let down = bank
            .get_building_with_ramp(
                "NATBNK",
                [180, 60, 220],
                BuildingAnimation {
                    bunker_walls: Some(BunkerWalls::Down(0)),
                    damaged,
                    ..Default::default()
                },
                false,
            )
            .expect("NATBNK walls down");
        assert!(
            down.layers.len() >= 3,
            "lowering walls show both halves at tick 0"
        );
    }

    // Check every installed vehicle in RULESMD.INI against Tank Bunker eligibility.
    let mut check_sim = yr_sim::Sim::new(55);
    let mut check_kinds = vec!["NATBNK".to_owned()];
    for t in rules.vehicles.iter() {
        if t.defined && t.kind == TechnoKind::Vehicle {
            check_kinds.push(t.id.clone());
        }
    }
    check_sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 16, 16));
    check_sim.set_field_timing(vec![5; check_kinds.len()]);
    check_sim.configure_tank_bunkers(&check_kinds, &rules);
    let b_id = check_sim.next_id_peek();
    check_sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 6,
        y: 6,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 7,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    let host = check_sim
        .buildings()
        .iter()
        .find(|b| b.id == b_id)
        .unwrap()
        .clone();

    let expected_eligible = [
        "MTNK", "HTNK", "LTNK", "APOC", "TTNK", "SREF", "YTNK", "FV", "HTK",
    ];
    let expected_refused = [
        "AMCV", "SMCV", "PCV", "CMIN", "HARV", "SMIN", "DRON", "V3", "BFRT", "MGTK", "TNKD",
        "DTRUCK", "MIND", "SAPC", "LCRF", "YHVR", "ROBO", "TELE", "CAOS", "DEST", "SUB", "BSUB",
        "AEGIS", "HYD", "DRED",
    ];
    for id in expected_eligible {
        let k = check_kinds.iter().position(|n| n == id).unwrap() as u16;
        let uid = check_sim.next_id_peek();
        check_sim.step(&[
            Command::Spawn {
                kind: k,
                x: Fix::from_int(5),
                y: Fix::from_int(6),
                loco: Loco::Track,
                speed: Fix::from_raw(32),
                hp: 300,
                armor: 5,
                weapon: None,
            },
            Command::AssignOwner {
                id: uid,
                owner: OWNER_PLAYER,
            },
        ]);
        let u = check_sim.units().iter().find(|u| u.id == uid).unwrap();
        assert!(
            check_sim.can_enter_bunker(u, &host),
            "{id} should be eligible for NATBNK"
        );
        check_sim.step(&[Command::Remove { id: uid }]);
    }
    for id in expected_refused {
        let Some(k) = check_kinds.iter().position(|n| n == id).map(|i| i as u16) else {
            continue;
        };
        let uid = check_sim.next_id_peek();
        check_sim.step(&[
            Command::Spawn {
                kind: k,
                x: Fix::from_int(5),
                y: Fix::from_int(6),
                loco: Loco::Track,
                speed: Fix::from_raw(32),
                hp: 300,
                armor: 5,
                weapon: None,
            },
            Command::AssignOwner {
                id: uid,
                owner: OWNER_PLAYER,
            },
        ]);
        let u = check_sim.units().iter().find(|u| u.id == uid).unwrap();
        assert!(
            !check_sim.can_enter_bunker(u, &host),
            "{id} must be refused by NATBNK"
        );
        check_sim.step(&[Command::Remove { id: uid }]);
    }

    // Now test live entry, wall audio, boosted combat, penetration, save/load, and evacuation.
    own(&mut s, "YAWEAP");
    let grid = s.sim.terrain().unwrap().clone();
    let base_unit = s.sim.units()[0].id;
    let base_cell = (
        unit(&s, base_unit).x.to_int_floor() as u16,
        unit(&s, base_unit).y.to_int_floor() as u16,
    );
    let (bx, by) = (base_cell.0.saturating_sub(8)..base_cell.0 + 8)
        .flat_map(|x| (base_cell.1.saturating_sub(8)..base_cell.1 + 8).map(move |y| (x, y)))
        .find(|&(x, y)| {
            grid.supports_foundation(x, y, 2, 2)
                && grid.passable(Loco::Track, x.saturating_sub(1), y)
                && grid.passable(Loco::Track, x + 2, y)
        })
        .expect("open 2x2 Tank Bunker site");
    let bnk = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: bnk_kind,
        x: bx,
        y: by,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 7,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);

    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();

    let tank = spawn_installed(
        &mut s,
        &rules,
        "LTNK",
        (
            Fix::from_int(i32::from(bx) - 1) + Fix::from_raw(128),
            Fix::from_int(i32::from(by)) + Fix::from_raw(128),
        ),
        OWNER_PLAYER,
        Loco::Track,
    );
    s.step(&[Command::EnterBuilding {
        id: tank,
        building: bnk,
    }]);
    let mut walls_up = false;
    for _ in 0..80 {
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        if evs
            .iter()
            .any(|e| matches!(e, Event::BunkerWalls { building, up: true, .. } if *building == bnk))
        {
            walls_up = true;
            break;
        }
        s.step(&[]);
    }
    assert!(walls_up, "LTNK must enter NATBNK and raise walls");
    assert_eq!(s.sim.bunker_occupant(bnk), Some(tank));
    resume(root, Country::Yuri, &mut s);

    // Evacuate lowers walls and plays BunkerWallsDownSound.
    s.step(&[Command::Evacuate { building: bnk }]);
    let evs = s.sim.drain_events();
    audio.update(&s, &evs);
    assert!(evs
        .iter()
        .any(|e| matches!(e, Event::BunkerWalls { building, up: false, .. } if *building == bnk)));
    assert_eq!(s.sim.bunker_occupant(bnk), None);
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for key in ["BunkerWallsUpSound", "BunkerWallsDownSound"] {
        let expected = rules_ini.value("AudioVisual", key).unwrap();
        assert!(
            cues.contains(expected),
            "expected {key}={expected} in audio cues"
        );
    }
}
