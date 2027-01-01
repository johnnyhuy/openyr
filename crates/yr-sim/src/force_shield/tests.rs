use super::*;
use crate::{terrain::Loco, Command, Role, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER};
use yr_formats::IniFile;
use yr_rules::Decimal;

const LAB: u16 = 0;
const HOUSE: u16 = 1;
const PLANT: u16 = 2;
const BARREL: u16 = 3;
const KINDS: [&str; 4] = ["Lab", "House", "Plant", "Barrel"];

const RULES: &str = "[BuildingTypes]
0=Lab
1=House
2=Plant
3=Barrel
[Lab]
SuperWeapon=Shield
[House]
Capturable=yes
Strength=200
[Plant]
Power=100
[Barrel]
Explodes=yes
DeathWeapon=Burst
Strength=5
[Shield]
Type=ForceShield
RechargeTime=1
IsPowered=true
[Burst]
Damage=80
Warhead=Boom
[Boom]
CellSpread=2
PercentAtMax=.5
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[General]
ForceShieldRadius=2
ForceShieldDuration=3
ForceShieldBlackoutDuration=4
";

fn rules() -> Rules {
    Rules::load(&IniFile::parse(RULES), &IniFile::default())
}

fn setup(armed: bool) -> Sim {
    let mut sim = Sim::new(7);
    sim.set_terrain(crate::TerrainGrid::new(0, 0, 20, 12));
    if armed {
        sim.configure_force_shield(&KINDS.map(String::from), &rules());
        sim.configure_explosions(&KINDS.map(String::from), &rules());
        sim.configure_blasts(&KINDS.map(String::from), &rules());
        assert!(sim.force_shield_enabled());
    }
    sim
}

fn place(kind: u16, cell: (u16, u16), size: (u16, u16), hp: i64, power: i64, owner: u8) -> Command {
    Command::PlaceBuilding {
        kind,
        x: cell.0,
        y: cell.1,
        w: size.0,
        h: size.1,
        hp,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    }
}

fn lab(x: u16, y: u16, owner: u8) -> Command {
    place(LAB, (x, y), (1, 1), 400, -50, owner)
}

fn house(x: u16, y: u16, owner: u8) -> Command {
    place(HOUSE, (x, y), (1, 1), 200, 0, owner)
}

fn plant(owner: u8) -> Command {
    place(PLANT, (1, 1), (1, 1), 200, 200, owner)
}

fn fire(owner: u8, x: u16, y: u16) -> Command {
    Command::FireForceShield { owner, x, y }
}

fn hp(sim: &Sim, id: u32) -> Option<i64> {
    sim.buildings().iter().find(|b| b.id == id).map(|b| b.hp)
}

fn charge_ready(sim: &mut Sim, owner: u8) {
    for _ in 0..900 {
        if sim.force_shield_ready(owner) {
            return;
        }
        sim.step(&[]);
    }
    panic!("force shield did not charge");
}

fn ready_base() -> (Sim, u32, u32) {
    let mut sim = setup(true);
    sim.step(&[
        plant(OWNER_PLAYER),
        lab(4, 4, OWNER_PLAYER),
        house(6, 4, OWNER_PLAYER),
    ]);
    let lab_id = sim.buildings()[1].id;
    let house_id = sim.buildings()[2].id;
    charge_ready(&mut sim, OWNER_PLAYER);
    (sim, lab_id, house_id)
}

#[test]
fn a_lab_charges_one_shield_and_a_second_lab_does_not_add_another() {
    let mut sim = setup(true);
    sim.step(&[
        plant(OWNER_PLAYER),
        lab(4, 4, OWNER_PLAYER),
        lab(5, 4, OWNER_PLAYER),
    ]);
    assert_eq!(sim.force_shield_charge(OWNER_PLAYER), (1, 900));
    charge_ready(&mut sim, OWNER_PLAYER);
    assert!(sim.force_shield_ready(OWNER_PLAYER));
    sim.step(&[fire(OWNER_PLAYER, 4, 4)]);
    assert!(!sim.force_shield_ready(OWNER_PLAYER));
    assert_eq!(sim.force_shield_charge(OWNER_PLAYER).0, 0);
}

#[test]
fn low_power_pauses_the_charge_without_losing_progress() {
    let mut sim = setup(true);
    sim.step(&[plant(OWNER_PLAYER), lab(4, 4, OWNER_PLAYER)]);
    sim.step(&[]);
    sim.step(&[]);
    let paused = sim.force_shield_charge(OWNER_PLAYER).0;
    assert!(paused > 0);
    sim.step(&[place(HOUSE, (8, 8), (1, 1), 200, -400, OWNER_PLAYER)]);
    let held = sim.force_shield_charge(OWNER_PLAYER).0;
    sim.step(&[]);
    sim.step(&[]);
    assert_eq!(sim.force_shield_charge(OWNER_PLAYER).0, held);
    sim.step(&[Command::Sell {
        id: sim.buildings().last().unwrap().id,
        cost: 100,
        percent: Decimal::ONE,
    }]);
    sim.step(&[]);
    assert!(sim.force_shield_charge(OWNER_PLAYER).0 > held);
}

#[test]
fn a_refused_fire_leaves_the_match_as_it_was() {
    let refused = |sim: &Sim, order: Command| {
        let (mut fired, mut idle) = (sim.clone(), sim.clone());
        fired.step(&[order]);
        idle.step(&[]);
        assert_eq!(fired.save_bytes().unwrap(), idle.save_bytes().unwrap());
        fired
    };
    let (mut sim, lab_id, _) = ready_base();
    sim.step(&[house(8, 4, OWNER_ENEMY), house(9, 4, OWNER_NEUTRAL)]);
    // Off the map, bare ground beside the house, and other owners' buildings.
    for x in [40, 7, 8, 9] {
        let kept = refused(&sim, fire(OWNER_PLAYER, x, 4));
        assert!(kept.force_shield_ready(OWNER_PLAYER), "{x}");
    }
    for owner in [OWNER_ENEMY, 9, OWNER_NEUTRAL] {
        let kept = refused(&sim, fire(owner, 4, 4));
        assert!(kept.force_shield_ready(OWNER_PLAYER));
    }
    // The lab is gone and the shield has not charged.
    sim.step(&[Command::Destroy { id: lab_id }]);
    refused(&sim, fire(OWNER_PLAYER, 4, 4));
    sim.step(&[lab(4, 4, OWNER_PLAYER)]);
    refused(&sim, fire(OWNER_PLAYER, 4, 4));
}

#[test]
fn any_cell_of_a_building_in_the_radius_covers_all_of_it() {
    let (mut sim, _, _) = ready_base();
    sim.step(&[
        place(HOUSE, (8, 4), (2, 2), 200, 0, OWNER_PLAYER),
        house(8, 7, OWNER_PLAYER),
        place(HOUSE, (13, 2), (2, 2), 200, 0, OWNER_PLAYER),
        place(HOUSE, (10, 5), (2, 1), 200, 0, OWNER_PLAYER),
    ]);
    let [wide, near, corner] = [3, 4, 5].map(|i| sim.buildings()[i].id);
    // Aim at the far cell of the last house. Only the right column of the
    // wide house is within two cells of it.
    sim.step(&[fire(OWNER_PLAYER, 11, 5)]);
    assert_eq!(sim.building_shield_ticks(wide), 3);
    assert_eq!(sim.building_shield_ticks(near), 0);
    assert_eq!(sim.building_shield_ticks(corner), 3);
}

#[test]
fn a_shielded_building_that_leaves_takes_its_shield_with_it() {
    for (name, sell, same_tick) in [
        ("sold", true, false),
        ("destroyed", false, false),
        ("sold as it fires", true, true),
        ("destroyed as it fires", false, true),
    ] {
        let (mut sim, _, id) = ready_base();
        let leave = if sell {
            Command::Sell {
                id,
                cost: 100,
                percent: Decimal::ONE,
            }
        } else {
            Command::Destroy { id }
        };
        if same_tick {
            sim.step(&[fire(OWNER_PLAYER, 6, 4), leave]);
        } else {
            sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
            assert!(sim.building_shield_ticks(id) > 0);
            sim.step(&[leave]);
        }
        assert!(hp(&sim, id).is_none(), "{name}");
        assert_eq!(sim.building_shield_ticks(id), 0, "{name}");
        let bytes = sim.save_bytes().expect(name);
        assert_eq!(
            Sim::from_save_bytes(&bytes).unwrap().save_bytes().unwrap(),
            bytes
        );
    }
}

#[test]
fn every_field_changes_the_state_hash() {
    let (mut sim, _, house_id) = ready_base();
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    let hash = sim.state_hash();
    let edits: [fn(&mut ForceShield, u32); 9] = [
        |t, _| {
            t.labs.insert(HOUSE);
        },
        |t, _| t.recharge += 1,
        |t, _| t.powered = false,
        |t, _| t.radius += 1,
        |t, _| t.duration += 1,
        |t, _| t.blackout += 1,
        |t, _| t.owners.get_mut(&OWNER_PLAYER).unwrap().charged += 1,
        |t, _| t.owners.get_mut(&OWNER_PLAYER).unwrap().blackout -= 1,
        |t, id| *t.shielded.get_mut(&id).unwrap() -= 1,
    ];
    for (n, edit) in edits.into_iter().enumerate() {
        let mut changed = sim.clone();
        edit(&mut changed.force_shield, house_id);
        assert_ne!(changed.state_hash(), hash, "field {n}");
    }
}

#[test]
fn firing_covers_own_buildings_in_radius_and_skips_units_and_other_owners() {
    let mut sim = setup(true);
    sim.step(&[
        plant(OWNER_PLAYER),
        lab(4, 4, OWNER_PLAYER),
        house(6, 4, OWNER_PLAYER),
        place(HOUSE, (8, 4), (2, 2), 200, 0, OWNER_PLAYER),
        house(12, 4, OWNER_PLAYER),
        house(6, 6, OWNER_ENEMY),
        plant(OWNER_ENEMY),
        lab(15, 8, OWNER_ENEMY),
    ]);
    let own = sim.buildings()[2].id;
    let half = sim.buildings()[3].id;
    let far = sim.buildings()[4].id;
    let enemy = sim.buildings()[5].id;
    charge_ready(&mut sim, OWNER_PLAYER);
    sim.step(&[Command::Spawn {
        kind: 0,
        x: crate::Fix::from_int(6),
        y: crate::Fix::from_int(4),
        loco: Loco::Foot,
        speed: crate::Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    }]);
    let unit = sim.units()[0].id;
    sim.step(&[Command::AssignOwner {
        id: unit,
        owner: OWNER_PLAYER,
    }]);
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    assert!(sim.building_shield_ticks(own) > 0);
    assert!(sim.building_shield_ticks(half) > 0);
    assert_eq!(sim.building_shield_ticks(far), 0);
    assert_eq!(sim.building_shield_ticks(enemy), 0);
    sim.apply_impact(own, 40, None, None);
    sim.apply_impact(half, 40, None, None);
    sim.apply_impact(far, 40, None, None);
    sim.apply_impact(enemy, 40, None, None);
    sim.apply_impact(unit, 40, None, None);
    assert_eq!(hp(&sim, own), Some(200));
    assert_eq!(hp(&sim, half), Some(200));
    assert_eq!(hp(&sim, far), Some(160));
    assert_eq!(hp(&sim, enemy), Some(160));
    assert_eq!(sim.units()[0].hp, 60);
}

#[test]
fn hits_on_the_first_and_last_shielded_tick_fail_and_the_next_tick_lands() {
    let (mut sim, _, house_id) = ready_base();
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.apply_impact(house_id, 25, None, None);
    assert_eq!(hp(&sim, house_id), Some(200));
    sim.step(&[]);
    sim.apply_impact(house_id, 25, None, None);
    assert_eq!(hp(&sim, house_id), Some(200));
    sim.step(&[]);
    sim.apply_impact(house_id, 25, None, None);
    assert_eq!(hp(&sim, house_id), Some(200));
    sim.step(&[]);
    sim.apply_impact(house_id, 25, None, None);
    assert_eq!(hp(&sim, house_id), Some(175));
}

#[test]
fn area_damage_and_death_explosions_leave_a_shielded_building_alone() {
    let mut sim = setup(true);
    sim.step(&[
        plant(OWNER_PLAYER),
        lab(4, 4, OWNER_PLAYER),
        house(6, 4, OWNER_PLAYER),
        place(BARREL, (7, 4), (1, 1), 5, 0, OWNER_ENEMY),
    ]);
    let house_id = sim.buildings()[2].id;
    let barrel = sim.buildings()[3].id;
    charge_ready(&mut sim, OWNER_PLAYER);
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.step(&[Command::Destroy { id: barrel }]);
    sim.step(&[]);
    assert_eq!(hp(&sim, house_id), Some(200));
}

#[test]
fn sell_capture_repair_and_destroy_still_work_on_a_shielded_building() {
    let (mut sim, _, house_id) = ready_base();
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.buildings
        .iter_mut()
        .find(|b| b.id == house_id)
        .unwrap()
        .hp = 80;
    sim.set_credits(1000);
    sim.step(&[Command::Repair {
        id: house_id,
        spec: Some(crate::RepairSpec {
            step: 8,
            interval: 1,
            cost: 1,
            percent: Decimal::parse("15%").unwrap(),
        }),
    }]);
    assert!(hp(&sim, house_id).unwrap() > 80);
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    assert!(
        sim.force_shield_ready(OWNER_PLAYER) || sim.force_shield_blackout_ticks(OWNER_PLAYER) > 0
    );
    let (mut sim, _, house_id) = ready_base();
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.step(&[Command::Sell {
        id: house_id,
        cost: 100,
        percent: Decimal::ONE,
    }]);
    assert!(hp(&sim, house_id).is_none());
    let (mut sim, _, house_id) = ready_base();
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.step(&[Command::Destroy { id: house_id }]);
    assert!(hp(&sim, house_id).is_none());
}

#[test]
fn an_engineer_captures_a_shielded_building_with_its_shield() {
    let mut names = KINDS.map(String::from).to_vec();
    names.push("Worker".into());
    let text = RULES.replace("ForceShieldDuration=3", "ForceShieldDuration=40");
    let text = format!("{text}[InfantryTypes]\n0=Worker\n[Worker]\nEngineer=yes\n");
    let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
    let mut sim = setup(true);
    sim.configure_force_shield(&names, &rules);
    sim.configure_engineers(&names, &rules);
    sim.step(&[
        plant(OWNER_ENEMY),
        lab(10, 8, OWNER_ENEMY),
        house(6, 4, OWNER_ENEMY),
    ]);
    let house_id = sim.buildings()[2].id;
    charge_ready(&mut sim, OWNER_ENEMY);
    let id = sim.next_id_peek();
    let centre = |v| crate::Fix::from_int(v) + crate::Fix::from_raw(128);
    sim.step(&[
        Command::Spawn {
            kind: 4,
            x: centre(4),
            y: centre(4),
            loco: Loco::Foot,
            speed: crate::Fix::from_raw(128),
            hp: 90,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.step(&[
        fire(OWNER_ENEMY, 6, 4),
        Command::Engineer {
            id,
            building: house_id,
            action: crate::EngineerAction::Capture,
        },
    ]);
    let owner = |sim: &Sim| sim.buildings()[2].owner;
    for left in (1..=40).rev() {
        assert_eq!(sim.building_shield_ticks(house_id), left);
        let bytes = sim.save_bytes().unwrap();
        assert_eq!(
            Sim::from_save_bytes(&bytes).unwrap().save_bytes().unwrap(),
            bytes
        );
        sim.apply_impact(house_id, 30, None, None);
        assert_eq!(hp(&sim, house_id), Some(200));
        sim.step(&[]);
    }
    assert_eq!(owner(&sim), OWNER_PLAYER);
    sim.apply_impact(house_id, 30, None, None);
    assert_eq!(hp(&sim, house_id), Some(170));
}

#[test]
fn blackout_zeros_power_then_recharge_starts_from_zero() {
    let (mut sim, _, _) = ready_base();
    assert!(!sim.low_power());
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    assert!(sim.force_shield_blackout_ticks(OWNER_PLAYER) > 0);
    assert_eq!(sim.power().0, 0);
    assert!(sim.low_power());
    assert_eq!(sim.force_shield_charge(OWNER_PLAYER).0, 0);
    while sim.force_shield_blackout_ticks(OWNER_PLAYER) > 0 {
        sim.step(&[]);
        if sim.force_shield_blackout_ticks(OWNER_PLAYER) > 0 {
            assert_eq!(sim.force_shield_charge(OWNER_PLAYER).0, 0);
        }
    }
    assert_eq!(sim.power().0, 200);
    assert_eq!(sim.force_shield_charge(OWNER_PLAYER).0, 1);
}

#[test]
fn a_new_match_refuses_the_shield_while_its_owner_is_low_on_power() {
    let (mut sim, _, house_id) = ready_base();
    sim.configure_powers(&[], &yr_rules::Rules::default(), true);
    sim.step(&[place(HOUSE, (8, 8), (1, 1), 200, -400, OWNER_PLAYER)]);
    assert!(sim.low_power());
    assert!(!sim.force_shield_ready(OWNER_PLAYER));
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.apply_impact(house_id, 20, None, None);
    assert_eq!(hp(&sim, house_id), Some(180), "no cover went up");
    let (charge, full) = sim.force_shield_charge(OWNER_PLAYER);
    assert_eq!(charge, full, "the charge is kept");
}

#[test]
fn an_older_match_still_fires_while_its_owner_is_low_on_power() {
    let (mut sim, _, house_id) = ready_base();
    sim.step(&[place(HOUSE, (8, 8), (1, 1), 200, -400, OWNER_PLAYER)]);
    assert!(sim.low_power());
    assert!(sim.force_shield_ready(OWNER_PLAYER));
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.apply_impact(house_id, 20, None, None);
    assert_eq!(hp(&sim, house_id), Some(200));
}

#[test]
fn each_step_reports_the_shots_it_accepted() {
    let shot = |owner, x, y| ShieldShot {
        owner,
        cell: (x, y),
    };
    let after = |sim: &Sim, orders: &[Command]| {
        let mut next = sim.clone();
        next.step(orders);
        next.force_shield_shots().to_vec()
    };
    let (sim, _, house_id) = ready_base();
    let sell = Command::Sell {
        id: house_id,
        cost: 100,
        percent: Decimal::ONE,
    };
    let own = |x, y| fire(OWNER_PLAYER, x, y);
    let cases: [(&str, Vec<Command>, Vec<ShieldShot>); 8] = [
        ("none", vec![], vec![]),
        ("bare ground", vec![own(8, 4)], vec![]),
        ("one", vec![own(6, 4)], vec![shot(0, 6, 4)]),
        (
            "ground first",
            vec![own(8, 4), own(4, 4)],
            vec![shot(0, 4, 4)],
        ),
        ("twice", vec![own(6, 4), own(4, 4)], vec![shot(0, 6, 4)]),
        (
            "target sold first",
            vec![sell, own(6, 4), own(4, 4)],
            vec![shot(0, 4, 4)],
        ),
        (
            "target sold after",
            vec![own(6, 4), sell],
            vec![shot(0, 6, 4)],
        ),
        (
            "target built first",
            vec![house(8, 4, OWNER_PLAYER), own(8, 4)],
            vec![shot(0, 8, 4)],
        ),
    ];
    for (name, orders, expected) in cases {
        assert_eq!(after(&sim, &orders), expected, "{name}");
    }

    // The report lasts one step and stays out of saves and hashes.
    let mut fired = sim.clone();
    fired.step(&[own(6, 4)]);
    let loaded = Sim::from_save_bytes(&fired.save_bytes().unwrap()).unwrap();
    assert!(loaded.force_shield_shots().is_empty());
    assert_eq!(loaded.state_hash(), fired.state_hash());
    // Nothing more can be fired during the blackout.
    assert!(after(&fired, &[own(4, 4)]).is_empty());
    assert!(after(&fired, &[]).is_empty());
}

#[test]
fn two_owners_charge_and_fire_their_own_labs() {
    let mut sim = setup(true);
    sim.step(&[
        plant(OWNER_PLAYER),
        lab(4, 4, OWNER_PLAYER),
        house(6, 4, OWNER_PLAYER),
        plant(OWNER_ENEMY),
        lab(14, 8, OWNER_ENEMY),
        house(15, 8, OWNER_ENEMY),
    ]);
    let own = sim.buildings()[2].id;
    let other = sim.buildings()[5].id;
    charge_ready(&mut sim, OWNER_PLAYER);
    charge_ready(&mut sim, OWNER_ENEMY);
    let mut both = sim.clone();
    both.step(&[fire(OWNER_ENEMY, 15, 8), fire(OWNER_PLAYER, 6, 4)]);
    let owners: Vec<_> = both.force_shield_shots().iter().map(|s| s.owner).collect();
    assert_eq!(owners, [OWNER_ENEMY, OWNER_PLAYER]);
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.apply_impact(own, 20, None, None);
    sim.apply_impact(other, 20, None, None);
    assert_eq!(hp(&sim, own), Some(200));
    assert_eq!(hp(&sim, other), Some(180));
    assert!(sim.force_shield_ready(OWNER_ENEMY));
    // Each owner loses only their own power.
    assert_eq!(sim.power_of(OWNER_PLAYER).0, 0);
    assert_eq!(sim.power_of(OWNER_ENEMY).0, 200);
    while sim.force_shield_blackout_ticks(OWNER_PLAYER) > 0 {
        sim.step(&[]);
    }
    sim.step(&[fire(OWNER_ENEMY, 15, 8)]);
    sim.apply_impact(other, 20, None, None);
    assert_eq!(hp(&sim, other), Some(180));
    assert_eq!(sim.power_of(OWNER_PLAYER).0, 200);
    assert_eq!(sim.power_of(OWNER_ENEMY).0, 0);
}

#[test]
fn losing_the_last_lab_drops_the_charge_and_leaves_cover_running() {
    let (mut sim, lab_id, house_id) = ready_base();
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.step(&[Command::Destroy { id: lab_id }]);
    assert_eq!(sim.force_shield_charge(OWNER_PLAYER).0, 0);
    sim.apply_impact(house_id, 20, None, None);
    assert_eq!(hp(&sim, house_id), Some(200));
}

#[test]
fn an_older_save_keeps_unshielded_buildings_and_the_same_bytes() {
    let mut old = setup(false);
    old.step(&[lab(4, 4, OWNER_PLAYER), house(6, 4, OWNER_PLAYER)]);
    let house_id = old.buildings()[1].id;
    let bytes = old.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("force_shield"));
    let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
    assert!(!loaded.force_shield_enabled());
    assert_eq!(loaded.save_bytes().unwrap(), bytes);
    assert_eq!(loaded.state_hash(), old.state_hash());
    old.apply_impact(house_id, 20, None, None);
    loaded.apply_impact(house_id, 20, None, None);
    assert_eq!(hp(&old, house_id), Some(180));
    assert_eq!(loaded.save_bytes().unwrap(), old.save_bytes().unwrap());
}

#[test]
fn saving_and_reloading_every_tick_of_charge_fire_blackout_and_lab_loss() {
    let mut sim = setup(true);
    sim.step(&[
        plant(OWNER_PLAYER),
        lab(4, 4, OWNER_PLAYER),
        house(6, 4, OWNER_PLAYER),
    ]);
    let lab_id = sim.buildings()[1].id;
    let mut fired = false;
    let mut lost = false;
    for tick in 0..920 {
        if sim.force_shield_ready(OWNER_PLAYER) && !fired {
            sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
            fired = true;
        } else if fired && !lost && sim.force_shield_blackout_ticks(OWNER_PLAYER) == 0 {
            sim.step(&[Command::Destroy { id: lab_id }]);
            lost = true;
        } else {
            sim.step(&[]);
        }
        let bytes = sim.save_bytes().unwrap();
        let loaded = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(loaded.state_hash(), sim.state_hash(), "tick {tick}");
        assert_eq!(loaded.save_bytes().unwrap(), bytes, "tick {tick}");
        if lost && tick > 910 {
            break;
        }
    }
    assert!(fired && lost);
}

#[test]
fn a_match_without_a_lab_does_no_force_shield_work() {
    let mut sim = setup(true);
    sim.step(&[plant(OWNER_PLAYER), house(6, 4, OWNER_PLAYER)]);
    assert!(sim.force_shield_enabled());
    assert_eq!(sim.force_shield_charge(OWNER_PLAYER), (0, 900));
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    assert!(!sim.force_shield_ready(OWNER_PLAYER));
}

#[test]
fn the_table_rejects_impossible_saves() {
    let (mut sim, _, house_id) = ready_base();
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.save_bytes().unwrap();
    let mut bad = sim.clone();
    bad.force_shield.duration = 0;
    assert!(bad.save_bytes().is_err());
    let mut missing = sim.clone();
    missing.force_shield.shielded.insert(9999, 1);
    assert!(missing.save_bytes().is_err());
    let mut long = sim.clone();
    long.force_shield.shielded.insert(house_id, 99);
    assert!(long.save_bytes().is_err());
}

#[test]
fn force_shield_proof_table() {
    let mut sim = setup(true);
    sim.step(&[
        plant(OWNER_PLAYER),
        lab(4, 4, OWNER_PLAYER),
        house(6, 4, OWNER_PLAYER),
        house(12, 4, OWNER_PLAYER),
    ]);
    let covered = sim.buildings()[2].id;
    let open = sim.buildings()[3].id;
    charge_ready(&mut sim, OWNER_PLAYER);
    println!("tick covered_hp open_hp produced drained ready shield blackout");
    let row = |sim: &Sim, label: &str| {
        let (produced, drained) = sim.power();
        println!(
            "{label} {} {} {produced} {drained} {} {} {}",
            hp(sim, covered).unwrap(),
            hp(sim, open).unwrap(),
            sim.force_shield_ready(OWNER_PLAYER),
            sim.building_shield_ticks(covered),
            sim.force_shield_blackout_ticks(OWNER_PLAYER)
        );
    };
    row(&sim, "ready");
    sim.step(&[fire(OWNER_PLAYER, 6, 4)]);
    sim.apply_impact(covered, 30, None, None);
    sim.apply_impact(open, 30, None, None);
    row(&sim, "fire");
    sim.step(&[]);
    sim.apply_impact(covered, 30, None, None);
    sim.apply_impact(open, 30, None, None);
    row(&sim, "during");
    sim.step(&[]);
    sim.step(&[]);
    sim.apply_impact(covered, 30, None, None);
    sim.apply_impact(open, 30, None, None);
    row(&sim, "after");
    while sim.force_shield_blackout_ticks(OWNER_PLAYER) > 0 {
        sim.step(&[]);
    }
    row(&sim, "powered");
    assert_eq!(hp(&sim, covered), Some(170));
    assert_eq!(hp(&sim, open), Some(110));
    assert_eq!(sim.power(), (200, 50));
}

#[test]
fn installed_rules_name_the_force_shield_values() {
    let dir = std::env::var_os("OPENYR_GAMEDIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var("HOME").ok().map(|home| {
                std::path::PathBuf::from(home).join("Games/RA2YR/prefix/drive_c/Westwood/RA2")
            })
        });
    let Some(dir) = dir.filter(|d| d.is_dir()) else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| IniFile::parse(&String::from_utf8_lossy(fs.read(n).expect(n)));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    let shield = rules.superweapons.get("ForceShieldSpecial").unwrap();
    assert_eq!(shield.kind.as_deref(), Some("ForceShield"));
    assert_eq!(shield.recharge_time, Some(Decimal::from_int(5)));
    assert_eq!(shield.is_powered, Some(true));
    assert_eq!(
        rules.techno("GATECH").unwrap().super_weapon.as_deref(),
        Some("ForceShieldSpecial")
    );
    assert_eq!(
        rules.techno("NATECH").unwrap().super_weapon.as_deref(),
        Some("ForceShieldSpecial")
    );
    assert_eq!(
        rules.techno("YATECH").unwrap().super_weapon.as_deref(),
        Some("ForceShieldSpecial")
    );
    assert_eq!(rules.globals.force_shield_radius, Some(4));
    assert_eq!(rules.globals.force_shield_duration, Some(500));
    assert_eq!(rules.globals.force_shield_blackout_duration, Some(1000));
    let mut sim = Sim::new(1);
    sim.configure_force_shield(&["GATECH".into(), "NATECH".into(), "YATECH".into()], &rules);
    assert!(sim.force_shield_enabled());
    assert_eq!(sim.force_shield_charge(OWNER_PLAYER).1, 4500);
}
