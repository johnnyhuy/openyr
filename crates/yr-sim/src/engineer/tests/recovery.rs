use super::*;

fn match_with_sites(infantry: &str, vehicles: &str) -> Sim {
    let rules = Rules::load(&IniFile::parse(&format!(
        "[General]\nSelfHealInfantryFrames={infantry}\nSelfHealInfantryAmount=20\nSelfHealUnitFrames={vehicles}\nSelfHealUnitAmount=5\n\
        [InfantryTypes]\n0=Worker\n1=Guest\n[Worker]\nEngineer=yes\n[Guest]\nOccupier=yes\n\
        [VehicleTypes]\n0=Van\n[Van]\nStrength=100\n[AircraftTypes]\n0=Jet\n[Jet]\nStrength=100\n\
        [BuildingTypes]\n0=Clinic\n1=Shop\n[Clinic]\nCapturable=yes\nInfantryGainSelfHeal=1\n[Shop]\nCapturable=yes\nUnitsGainSelfHeal=1\n"
    )), &IniFile::parse(""));
    let mut sim = Sim::new(35);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
    sim.configure_engineers(
        &["Clinic", "Worker", "Guest", "Van", "Jet", "Shop"].map(String::from),
        &rules,
    );
    sim.step(&[site(0, 4, OWNER_NEUTRAL), site(5, 10, OWNER_NEUTRAL)]);
    sim
}

fn site(kind: u16, x: u16, owner: u8) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y: 8,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power: 0,
        role: Role::Combat,
        owner,
    }
}

fn patient(sim: &mut Sim, kind: u16, owner: u8) -> u32 {
    let id = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_int(id as i32),
            y: Fix::from_int(2),
            loco: if kind == 2 { Loco::Foot } else { Loco::Track },
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id, owner },
        Command::SetMapUnitHealth { id, health: 128 },
    ]);
    id
}

#[test]
fn site_benefits_start_on_capture_and_end_on_loss() {
    let mut s = match_with_sites("10", "15");
    let clinic = worker(&mut s, 3, 8);
    let shop = worker(&mut s, 9, 8);
    let foot = patient(&mut s, 2, OWNER_PLAYER);
    let car = patient(&mut s, 3, OWNER_PLAYER);
    patient(&mut s, 2, OWNER_ENEMY);
    patient(&mut s, 3, OWNER_NEUTRAL);
    patient(&mut s, 4, OWNER_PLAYER);
    let hp = |s: &Sim| {
        s.units
            .iter()
            .filter(|u| u.id >= foot)
            .map(|u| u.hp)
            .collect::<Vec<_>>()
    };
    while s.tick() < 17 {
        step(&mut s, &[]);
    }
    assert_eq!(hp(&s), [50; 5]);
    step(
        &mut s,
        &[
            capture(clinic),
            Command::Engineer {
                id: shop,
                building: 2,
                action: EngineerAction::Capture,
            },
        ],
    );
    assert_eq!(
        [s.buildings[0].owner, s.buildings[1].owner],
        [OWNER_PLAYER; 2]
    );
    for tick in 19..=60 {
        step(&mut s, &[]);
        let people = (50 + 20 * (tick / 10 - 1)).min(100);
        let vehicles = 50 + 5 * (tick / 15 - 1);
        assert_eq!(hp(&s), [people, vehicles, 50, 50, 50], "tick {tick}");
    }
    assert_eq!(s.units[1].id, car);
    s.buildings[0].owner = OWNER_ENEMY;
    step(
        &mut s,
        &[Command::Sell {
            id: 2,
            cost: 0,
            percent: yr_rules::Decimal::ZERO,
        }],
    );
    for _ in 0..14 {
        step(&mut s, &[]);
    }
    assert_eq!(hp(&s), [100, 65, 70, 50, 50]);
}

#[test]
fn invalid_recovery_periods_do_not_heal() {
    for val in ["0", "-1", "1.5", "4294967296"] {
        let mut s = match_with_sites(val, val);
        s.buildings[0].owner = OWNER_PLAYER;
        s.buildings[1].owner = OWNER_PLAYER;
        patient(&mut s, 2, OWNER_PLAYER);
        patient(&mut s, 3, OWNER_PLAYER);
        for _ in 0..5 {
            step(&mut s, &[]);
        }
        assert!(s.units.iter().all(|u| u.hp == 50));
    }
}

#[test]
fn only_an_absent_recovery_table_can_upgrade() {
    let legacy = match_with_sites("0", "0");
    let expected = match_with_sites("10", "15");
    let changed = match_with_sites("11", "15");
    let mut restored = Sim::from_save_bytes(&legacy.save_bytes().unwrap()).unwrap();
    assert_ne!(legacy.state_hash(), expected.state_hash());
    assert_ne!(changed.state_hash(), expected.state_hash());
    assert!(restored.restore_engineers(expected.engineer_rules()));
    assert_eq!(restored.state_hash(), expected.state_hash());
    assert!(!restored.restore_engineers(changed.engineer_rules()));
}

#[test]
fn two_active_sites_add_their_contributions_and_cap_at_full_health() {
    let mut s = match_with_sites("4", "0");
    s.buildings[0].owner = OWNER_PLAYER;
    patient(&mut s, 2, OWNER_PLAYER);
    step(&mut s, &[site(0, 14, OWNER_PLAYER)]);
    step(&mut s, &[]);
    assert_eq!(s.units[0].hp, 90);
    for _ in 0..4 {
        step(&mut s, &[]);
    }
    assert_eq!(s.units[0].hp, 100);
}
