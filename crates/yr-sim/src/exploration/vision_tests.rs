use super::*;
use crate::{terrain::Loco, Command, Fix, GarrisonType, Power, Role};
use CellKnowledge::{Explored, Unexplored, Visible};

fn place(owner: u8, kind: u16, x: u16, y: u16, power: i64) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    }
}

fn scout(s: &mut Sim, owner: u8, x: i32, y: i32) -> u32 {
    let id = s.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(x) + Fix::from_raw(128),
            y: Fix::from_int(y) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id, owner },
    ]);
    id
}

fn vision_rules() -> yr_rules::Rules {
    let ini = yr_formats::IniFile::parse(
        "[General]\n\
         ForceShieldRadius=2\n\
         ForceShieldDuration=10\n\
         ForceShieldBlackoutDuration=15\n\
         [CombatDamage]\n\
         PsychicRevealRadius=4\n\
         [SuperWeaponTypes]\n\
         0=ShieldSW\n\
         1=RevealSW\n\
         [ShieldSW]\n\
         Type=ForceShield\n\
         RechargeTime=0.01\n\
         IsPowered=no\n\
         [RevealSW]\n\
         Type=PsychicReveal\n\
         RechargeTime=0.01\n\
         IsPowered=no\n\
         [BuildingTypes]\n\
         0=PLANT\n\
         1=EYE\n\
         2=GAP\n\
         3=MIND\n\
         4=TOWER\n\
         5=HUGEGAP\n\
         6=LAB\n\
         [PLANT]\n\
         Sight=4\n\
         [EYE]\n\
         SpySat=yes\n\
         Powered=true\n\
         Sight=1\n\
         [GAP]\n\
         GapGenerator=yes\n\
         GapRadiusInCells=5\n\
         Powered=true\n\
         Sight=1\n\
         [MIND]\n\
         PsychicDetectionRadius=6\n\
         Powered=true\n\
         SuperWeapon=RevealSW\n\
         Sight=1\n\
         [TOWER]\n\
         SpySat=yes\n\
         CanBeOccupied=yes\n\
         MaxNumberOccupants=2\n\
         Sight=1\n\
         [HUGEGAP]\n\
         GapGenerator=yes\n\
         GapRadiusInCells=128\n\
         Powered=true\n\
         Sight=1\n\
         [LAB]\n\
         SuperWeapon=ShieldSW\n\
         Sight=1\n\
         [InfantryTypes]\n\
         0=GI\n\
         [GI]\n\
         Occupier=yes\n\
         Sight=4\n",
    );
    yr_rules::Rules::load(&ini, &Default::default())
}

const KINDS: [&str; 7] = ["PLANT", "EYE", "GAP", "MIND", "TOWER", "HUGEGAP", "LAB"];

fn scene_with_hole(side: usize, hole: Option<(u16, u16)>) -> Sim {
    let mut sim = Sim::new(42);
    if let Some(hole) = hole {
        let tiles = (0..side as u16).flat_map(|y| {
            (0..side as u16)
                .filter(move |&x| (x, y) != hole)
                .map(move |x| (x, y, 0, 0, 0))
        });
        sim.set_terrain(TerrainGrid::from_tiles(0, 0, side, side, tiles));
    } else {
        sim.set_terrain(TerrainGrid::new(0, 0, side, side));
    }
    let rules = vision_rules();
    let kinds = KINDS.map(String::from);
    sim.configure_force_shield(&kinds, &rules);
    sim.configure_powers(&kinds, &rules, true);
    sim.enable_exploration_with_geometry(vec![4, 1, 1, 1, 1, 1, 1], SightGeometry::BuildingOrigin);
    sim.configure_vision(&kinds, &rules);
    sim
}

fn scene(side: usize) -> Sim {
    scene_with_hole(side, None)
}

#[test]
fn satellite_reveals_present_cells_stays_up_on_low_power_and_resets_when_lost() {
    let hole = (28, 28);
    let mut s = scene_with_hole(33, Some(hole));
    assert!(s.has_vision());
    // Scout (22, 22) with a temporary building, then remove it so (22, 22) is Explored.
    s.step(&[
        place(OWNER_PLAYER, 0, 1, 1, 8),
        place(OWNER_PLAYER, 0, 22, 22, 0),
        place(OWNER_PLAYER, 6, 3, 1, 0),
    ]);
    s.step(&[Command::Destroy { id: 2 }, place(OWNER_PLAYER, 1, 6, 6, -8)]);
    assert!(s.satellite_online(OWNER_PLAYER));
    assert!(!s.satellite_online(OWNER_ENEMY));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 32, 32), Some(Visible));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, hole.0, hole.1), None);
    assert_eq!(s.cell_knowledge(OWNER_ENEMY, 32, 32), Some(Unexplored));

    // Low power does not disable SpySat (ModEnc: SpySat ignores Powered=yes).
    s.step(&[Command::Destroy { id: 1 }]);
    assert!(s.low_power());
    assert!(s.satellite_online(OWNER_PLAYER));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 32, 32), Some(Visible));

    // Force Shield blackout also does not disable SpySat.
    for _ in 0..20 {
        s.step(&[]);
        if s.force_shield_ready(OWNER_PLAYER) {
            break;
        }
    }
    s.step(&[Command::FireForceShield {
        owner: OWNER_PLAYER,
        x: 6,
        y: 6,
    }]);
    assert!(s.force_shield_blacked_out(OWNER_PLAYER));
    assert!(s.satellite_online(OWNER_PLAYER));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 32, 32), Some(Visible));

    // Losing the last satellite resets even previously scouted ground.
    s.step(&[Command::Destroy { id: 4 }]);
    assert!(!s.satellite_online(OWNER_PLAYER));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 22, 22), Some(Unexplored));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 32, 32), Some(Unexplored));
    // Live local building (LAB at 3, 1) keeps its own sight.
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 3, 1), Some(Visible));
}

#[test]
fn only_the_last_satellite_resets_its_owners_map_and_tech_garrison_counts() {
    let mut s = scene(33);
    s.configure_garrisons(vec![
        GarrisonType::Infantry,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Building(2),
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
    ]);
    // Player has an owned EYE, an owned TOWER, and a neutral garrisonable TOWER.
    s.step(&[
        place(OWNER_PLAYER, 1, 1, 1, -2),
        place(OWNER_PLAYER, 4, 8, 8, 0),
        place(OWNER_NEUTRAL, 4, 15, 15, 0),
    ]);
    assert!(s.satellite_online(OWNER_PLAYER));
    // Destroy one; the second keeps the map revealed.
    s.step(&[Command::Destroy { id: 1 }]);
    assert!(s.satellite_online(OWNER_PLAYER));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 32, 32), Some(Visible));
    // Transfer the remaining owned satellite to the enemy.
    s.buildings[0].owner = OWNER_ENEMY;
    s.step(&[]);
    assert!(!s.satellite_online(OWNER_PLAYER));
    assert!(s.satellite_online(OWNER_ENEMY));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 32, 32), Some(Unexplored));
    assert_eq!(s.cell_knowledge(OWNER_ENEMY, 32, 32), Some(Visible));
    // Enemy loses its satellite -> enemy map resets.
    s.step(&[Command::Destroy { id: 2 }]);
    assert!(!s.satellite_online(OWNER_ENEMY));
    assert_eq!(s.cell_knowledge(OWNER_ENEMY, 32, 32), Some(Unexplored));

    // Garrisoning a neutral tech skyscraper (CACHIG05/CANEWY05) grants SpySat.
    let soldier = scout(&mut s, OWNER_PLAYER, 14, 15);
    s.step(&[Command::EnterBuilding {
        id: soldier,
        building: 3,
    }]);
    for _ in 0..20 {
        s.step(&[]);
        if s.satellite_online(OWNER_PLAYER) {
            break;
        }
    }
    assert!(s.satellite_online(OWNER_PLAYER));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 32, 32), Some(Visible));
    // Evacuating the skyscraper turns off the satellite and resets the map.
    s.step(&[Command::Evacuate { building: 3 }]);
    assert!(!s.satellite_online(OWNER_PLAYER));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 32, 32), Some(Unexplored));
}

#[test]
fn gap_hides_explored_and_satellite_view_for_rivals_and_obeys_power_and_radius_limit() {
    let mut s = scene(33);
    // Player has SpySat; Enemy has an unpowered Gap and a Gap with radius 128 (> 127).
    s.step(&[
        place(OWNER_PLAYER, 1, 1, 1, 0),
        place(OWNER_ENEMY, 2, 15, 15, -5),
        place(OWNER_ENEMY, 5, 25, 25, 0),
    ]);
    // Enemy is low power -> Gap at (15, 15) is inactive.
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Visible));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 25, 25), Some(Visible));

    // Give enemy power, a temporary scout near (18, 19), and a Force Shield lab.
    s.step(&[
        place(OWNER_ENEMY, 0, 1, 30, 10),
        place(OWNER_ENEMY, 6, 3, 30, 0),
    ]);
    let enemy_scout = scout(&mut s, OWNER_ENEMY, 18, 19);
    s.step(&[Command::Destroy { id: enemy_scout }]);
    // Radius 5 circular gap at (15, 15): (18, 19) is distance 5 (3^2 + 4^2 = 25 <= 25).
    // (19, 19) is distance sqrt(32) > 5.
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Unexplored));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 18, 19), Some(Unexplored));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 19, 19), Some(Visible));
    // Own gap does not hide ground from its own controller, even beyond its own sight.
    assert_eq!(s.cell_knowledge(OWNER_ENEMY, 15, 15), Some(Visible));
    assert_eq!(s.cell_knowledge(OWNER_ENEMY, 18, 19), Some(Explored));
    // Radius 128 (> 127 per ModEnc) generates no shroud even when powered.
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 25, 25), Some(Visible));

    // Force Shield blackout on enemy drops the gap; player's SpySat recovers immediately.
    for _ in 0..20 {
        s.step(&[]);
        if s.force_shield_ready(OWNER_ENEMY) {
            break;
        }
    }
    s.step(&[Command::FireForceShield {
        owner: OWNER_ENEMY,
        x: 15,
        y: 15,
    }]);
    assert!(s.force_shield_blacked_out(OWNER_ENEMY));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Visible));
}

#[test]
fn scout_inside_gap_sees_locally_and_gap_reshrouds_on_exit_or_death() {
    let mut s = scene(33);
    // Player has SpySat, Psychic Sensor (for Reveal survey), and a power plant.
    // Enemy has powered Gap at (15, 15).
    s.step(&[
        place(OWNER_PLAYER, 1, 1, 1, 0),
        place(OWNER_PLAYER, 3, 2, 1, 0),
        place(OWNER_ENEMY, 2, 15, 15, -1),
        place(OWNER_ENEMY, 0, 1, 30, 5),
    ]);
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Unexplored));

    // A scout inside the gap reveals its local sight, including the gap itself.
    let id = scout(&mut s, OWNER_PLAYER, 14, 15);
    assert!(PlayerSight::Current.building(&s, &s.buildings[2]));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Visible));

    // Save and reload mid-gap, then destroy scout, power plant, and satellite in lockstep.
    let bytes = s.save_bytes().unwrap();
    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(bytes, restored.save_bytes().unwrap());
    assert_eq!(s.state_hash(), restored.state_hash());

    // Wait for Reveal power to charge, then destroy scout -> gap re-shrouds immediately.
    for cmd in [
        Command::Destroy { id },
        Command::Destroy { id: 4 },
        Command::Destroy { id: 1 },
    ] {
        for sim in [&mut s, &mut restored] {
            sim.step(&[cmd]);
        }
        assert_eq!(s.state_hash(), restored.state_hash());
        assert_eq!(s.save_bytes().unwrap(), restored.save_bytes().unwrap());
        let gap = s.buildings.iter().find(|b| b.id == 3).unwrap();
        let seen = PlayerSight::Explored.building(&s, gap);
        assert_eq!(seen, matches!(cmd, Command::Destroy { id: 4 }));
    }

    // Re-power enemy gap and fire Psychic Reveal onto (15, 15): visible on firing tick,
    // then re-shrouded by the gap on the next tick.
    s.step(&[place(OWNER_ENEMY, 0, 2, 30, 5)]);
    for _ in 0..20 {
        s.step(&[]);
        if s.power_ready(OWNER_PLAYER, Power::Reveal) {
            break;
        }
    }
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Unexplored));
    s.step(&[Command::FirePower {
        owner: OWNER_PLAYER,
        power: Power::Reveal,
        x: 15,
        y: 15,
    }]);
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Visible));
    s.step(&[]);
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Unexplored));
}

#[test]
fn psychic_sensor_detects_rival_orders_once_and_obeys_power_and_blackout() {
    let mut s = scene(33);
    s.step(&[
        place(OWNER_PLAYER, 3, 15, 15, -1),
        place(OWNER_PLAYER, 3, 14, 15, 0),
        place(OWNER_PLAYER, 6, 20, 20, 0),
    ]);
    let enemy = scout(&mut s, OWNER_ENEMY, 1, 1);
    let own = scout(&mut s, OWNER_PLAYER, 25, 1);
    let neutral = scout(&mut s, OWNER_NEUTRAL, 26, 1);
    let target_in = crate::garrison::centre((21, 15));
    for id in [enemy, own, neutral] {
        s.units.iter_mut().find(|u| u.id == id).unwrap().target = Some(target_in);
    }
    let count = |sim: &Sim| sim.psychic_orders(OWNER_PLAYER).count();
    // Low power -> sensor inactive.
    assert_eq!(count(&s), 0);

    // Power the base -> rival move order targeting edge (distance 6) detected once across both sensors.
    s.step(&[place(OWNER_PLAYER, 0, 25, 25, 5)]);
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 1, 1), Some(Unexplored));
    let orders: Vec<_> = s
        .psychic_orders(OWNER_PLAYER)
        .map(|(u, p)| (u.id, p))
        .collect();
    assert_eq!(orders, vec![(enemy, target_in)]);

    // Target just outside radius 6 -> not detected.
    s.units[0].target = Some(crate::garrison::centre((21, 16)));
    assert_eq!(count(&s), 0);

    // Direct attack targeting a building inside radius -> detected at building centre.
    s.units[0].attack = Some(1);
    assert_eq!(count(&s), 1);
    // Direct attack targeting a building outside radius -> not detected.
    s.units[0].attack = Some(7);
    assert_eq!(count(&s), 0);

    // Attack-ground inside radius -> detected.
    s.units[0].attack = None;
    s.units[0].attack_ground = Some(crate::garrison::centre((15, 15)));
    assert_eq!(count(&s), 1);

    // Keep an active attack order on building 1 across the blackout window.
    s.units[0].attack_ground = None;
    s.units[0].attack = Some(1);
    assert_eq!(count(&s), 1);

    // Force Shield blackout disables powered sensor.
    for _ in 0..20 {
        s.step(&[]);
        if s.force_shield_ready(OWNER_PLAYER) {
            break;
        }
    }
    s.step(&[Command::FireForceShield {
        owner: OWNER_PLAYER,
        x: 15,
        y: 15,
    }]);
    assert!(s.force_shield_blacked_out(OWNER_PLAYER));
    assert_eq!(count(&s), 0);

    // Wait out blackout -> sensor resumes.
    for _ in 0..400 {
        s.step(&[]);
        if !s.force_shield_blacked_out(OWNER_PLAYER) {
            break;
        }
    }
    assert!(!s.force_shield_blacked_out(OWNER_PLAYER));
    assert_eq!(count(&s), 1);

    // Capture one sensor, destroy the other -> no orders detected for player.
    s.buildings[0].owner = OWNER_ENEMY;
    s.buildings[1].hp = 0;
    assert_eq!(count(&s), 0);
}

#[test]
fn free_for_all_viewpoints_isolate_satellite_gap_and_sensor() {
    const THIRD: u8 = 3;
    let mut s = Sim::new(42);
    s.set_terrain(TerrainGrid::new(0, 0, 33, 33));
    s.set_free_for_all_ai([
        crate::ai::SkirmishAi::new(OWNER_ENEMY, OWNER_PLAYER, Vec::new()),
        crate::ai::SkirmishAi::new(THIRD, OWNER_PLAYER, Vec::new()),
    ])
    .unwrap();
    let rules = vision_rules();
    let kinds = KINDS.map(String::from);
    s.enable_exploration_with_geometry(vec![4, 1, 1, 1, 1, 1, 1], SightGeometry::BuildingOrigin);
    s.configure_vision(&kinds, &rules);
    s.set_ai(None);

    // Computer 1 has SpySat + powered Gap; Human has powered Sensor.
    s.step(&[
        place(OWNER_ENEMY, 1, 1, 1, 0),
        place(OWNER_ENEMY, 2, 15, 15, -1),
        place(OWNER_ENEMY, 0, 2, 1, 5),
        place(OWNER_PLAYER, 3, 25, 25, -1),
        place(OWNER_PLAYER, 0, 26, 25, 5),
        place(THIRD, 1, 30, 1, 0),
    ]);
    assert!(s.satellite_online(OWNER_ENEMY));
    assert!(s.satellite_online(THIRD));
    assert!(!s.satellite_online(OWNER_PLAYER));
    // Computer 1's gap hides (15, 15) from both Human and Computer 2, but not Computer 1.
    assert_eq!(s.cell_knowledge(OWNER_ENEMY, 15, 15), Some(Visible));
    assert_eq!(s.cell_knowledge(OWNER_PLAYER, 15, 15), Some(Unexplored));
    assert_eq!(s.cell_knowledge(THIRD, 15, 15), Some(Unexplored));
    assert_eq!(s.cell_knowledge(THIRD, 5, 30), Some(Visible));

    let e1 = scout(&mut s, OWNER_ENEMY, 5, 5);
    let e2 = scout(&mut s, THIRD, 6, 5);
    for id in [e1, e2] {
        s.units.iter_mut().find(|u| u.id == id).unwrap().target =
            Some(crate::garrison::centre((25, 25)));
    }
    let detected: Vec<u32> = s.psychic_orders(OWNER_PLAYER).map(|(u, _)| u.id).collect();
    assert_eq!(detected, vec![e1, e2]);
}

#[test]
fn ai_garrison_and_controller_visibility_respect_gap() {
    let mut s = scene(33);
    s.configure_garrisons(vec![
        GarrisonType::Infantry,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Building(2),
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
    ]);
    // Player places powered Gap covering a neutral garrisonable TOWER at (15, 15).
    // Enemy has SpySat, which would normally reveal (15, 15), but player's Gap hides it.
    s.step(&[
        place(OWNER_PLAYER, 2, 15, 16, -1),
        place(OWNER_PLAYER, 0, 1, 1, 5),
        place(OWNER_NEUTRAL, 4, 15, 15, 0),
        place(OWNER_ENEMY, 1, 30, 30, 0),
    ]);
    let tower = s.buildings.iter().find(|b| b.id == 3).unwrap();
    assert!(!s.sees_centre(tower, OWNER_ENEMY));

    // Unpower player's Gap -> Enemy's SpySat reveals the tower centre again.
    s.step(&[Command::Destroy { id: 2 }]);
    let tower = s.buildings.iter().find(|b| b.id == 3).unwrap();
    assert!(s.sees_centre(tower, OWNER_ENEMY));
}

#[test]
fn vision_save_validation_and_legacy_compatibility() {
    let mut legacy = Sim::new(42);
    legacy.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    legacy.enable_exploration_with_geometry(vec![4, 1, 1, 1], SightGeometry::BuildingOrigin);
    let legacy_bytes = legacy.save_bytes().unwrap();
    let legacy_hash = legacy.state_hash();
    let legacy_fp = legacy.setup_fingerprint_bytes().unwrap();
    assert!(!legacy.has_vision());

    let mut s = legacy.clone();
    s.configure_vision(
        &["PLANT", "EYE", "GAP", "MIND"].map(String::from),
        &vision_rules(),
    );
    assert!(s.has_vision());
    assert!(s.vision_kinds_fit(4));
    assert!(!s.vision_kinds_fit(3));
    assert_eq!(s.setup_fingerprint_bytes().unwrap(), legacy_fp);
    assert_ne!(s.state_hash(), legacy_hash);
    assert_eq!(
        Sim::from_save_bytes(&legacy_bytes).unwrap().state_hash(),
        legacy_hash
    );

    // Round-trip with active satellite.
    s.step(&[place(OWNER_PLAYER, 1, 2, 2, 0)]);
    let saved = s.save_bytes().unwrap();
    let original: serde_json::Value = serde_json::from_slice(&saved[12..]).unwrap();
    let reject = |mutate: fn(&mut serde_json::Value), needle: &str| {
        let mut json = original.clone();
        mutate(&mut json);
        let mut bytes = saved[..12].to_vec();
        serde_json::to_writer(&mut bytes, &json).unwrap();
        let err = Sim::from_save_bytes(&bytes)
            .expect_err("corrupted vision save must fail")
            .to_string();
        assert!(err.contains(needle), "expected {needle:?}, got {err:?}");
    };
    reject(
        |j| j["exploration"]["vision"]["sources"] = serde_json::json!([]),
        "invalid vision sources",
    );
    reject(
        |j| {
            let first = j["exploration"]["vision"]["sources"][0].clone();
            j["exploration"]["vision"]["sources"][1] = first;
        },
        "invalid vision sources",
    );
    reject(
        |j| j["exploration"]["vision"]["sources"][2]["kind"] = 4.into(),
        "invalid vision sources",
    );
    reject(
        |j| {
            j["exploration"]["vision"]["sources"][0]["satellite"] = false.into();
        },
        "invalid vision sources",
    );
    reject(
        |j| {
            j["exploration"]["vision"]["sources"][0]["powered"] = true.into();
        },
        "invalid vision sources",
    );
    reject(
        |j| {
            j["exploration"]["vision"]["sources"][1]["gap"] = 128.into();
        },
        "invalid vision sources",
    );
    reject(
        |j| {
            j["exploration"]["vision"]["sources"][2]["sensor"] = 128.into();
        },
        "invalid vision sources",
    );
    reject(
        |j| j["exploration"]["vision"]["online"] = 0.into(),
        "invalid satellite viewpoints",
    );
    reject(
        |j| j["exploration"]["vision"]["online"] = 5.into(),
        "invalid satellite viewpoints",
    );
}

#[test]
fn refresh_cost_measurement() {
    let measure = |with_vision: bool| {
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 256, 256));
        sim.enable_exploration_with_geometry(
            vec![4, 1, 1, 1, 1, 1, 1],
            SightGeometry::BuildingOrigin,
        );
        if with_vision {
            sim.configure_vision(&KINDS.map(String::from), &vision_rules());
        }
        let commands: Vec<_> = (0..400u16)
            .map(|i| {
                let kind = match i {
                    0 | 1 => 1,
                    2..=21 => 2,
                    22..=41 => 3,
                    _ => 0,
                };
                place(
                    if i % 2 == 0 {
                        OWNER_PLAYER
                    } else {
                        OWNER_ENEMY
                    },
                    kind,
                    4 + (i % 20) * 12,
                    4 + (i / 20) * 12,
                    if kind == 0 { 10 } else { -5 },
                )
            })
            .collect();
        sim.step(&commands);
        assert_eq!(sim.buildings().len(), 400);
        let mut samples = Vec::new();
        for _ in 0..5 {
            let now = std::time::Instant::now();
            for _ in 0..100 {
                std::hint::black_box(&mut sim).refresh_exploration();
            }
            samples.push(now.elapsed() / 100);
        }
        samples.sort();
        samples[samples.len() / 2]
    };
    let baseline = measure(false);
    let with_vision = measure(true);
    println!("refresh median: baseline={baseline:?}, with_vision={with_vision:?}");
}
