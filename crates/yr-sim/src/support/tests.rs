use crate::{terrain::Loco, *};
use yr_formats::IniFile;

pub(crate) fn rules(text: &str) -> yr_rules::Rules {
    let ini = IniFile::parse(text);
    let empty = IniFile::parse("");
    yr_rules::Rules::load(&ini, &empty)
}

pub(crate) const PURIFIER_RULES: &str = "\
[General]\nPurifierBonus=.25\n\
[BuildingTypes]\n0=REFN\n1=PURE\n2=PLANT\n\
[REFN]\nStrength=1000\n\
[PURE]\nStrength=900\nOrePurifier=yes\nPowered=yes\nPower=-200\n\
[PLANT]\nStrength=1000\nPower=1000\n";

pub(crate) fn kinds() -> Vec<String> {
    ["REFN", "PURE", "PLANT"].map(String::from).to_vec()
}

fn building(kind: u16, x: u16, y: u16, power: i64, owner: u8, role: Role) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power,
        owner,
        role,
    }
}

/// Refinery at (1,1), optional purifier and plant, and a loaded harvester
/// already unloading at the dock. Returns (sim, harvester id).
fn delivery(configure: bool, purifier: bool, plant: bool) -> (Sim, u32) {
    let r = rules(PURIFIER_RULES);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
    if configure {
        sim.configure_support(&kinds(), &r);
    }
    let mut cmds = vec![building(0, 1, 1, 0, OWNER_PLAYER, Role::Refinery)];
    if purifier {
        cmds.push(building(1, 5, 1, -200, OWNER_PLAYER, Role::Combat));
    }
    if plant {
        cmds.push(building(2, 9, 1, 1000, OWNER_PLAYER, Role::Combat));
    }
    sim.step(&cmds);
    let id = sim.spawn_owned(
        0,
        &UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Harvester,
        },
        (1, 3),
        OWNER_PLAYER,
    );
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.cargo = 400;
    u.bails = 16;
    u.harvest = Harvest::Unloading(1);
    sim.drain_events();
    (sim, id)
}

fn deliver(sim: &mut Sim) -> i64 {
    for _ in 0..10 {
        sim.step(&[]);
        if let Some(Event::Unloaded { value, .. }) = sim
            .drain_events()
            .into_iter()
            .find(|e| matches!(e, Event::Unloaded { .. }))
        {
            return value;
        }
    }
    panic!("harvester never unloaded");
}

#[test]
fn purifier_adds_a_quarter_to_every_delivery() {
    let (mut sim, _) = delivery(true, true, true);
    assert_eq!(deliver(&mut sim), 500);
    assert_eq!(sim.credits(), 500);
}

#[test]
fn without_configuration_a_purifier_pays_the_plain_value() {
    let (mut sim, _) = delivery(false, true, true);
    assert_eq!(deliver(&mut sim), 400);
}

#[test]
fn an_unpowered_purifier_adds_nothing() {
    // No plant: the purifier drains 200 and nothing produces.
    let (mut sim, _) = delivery(true, true, false);
    assert_eq!(deliver(&mut sim), 400);
}

#[test]
fn two_purifiers_do_not_stack() {
    let (mut sim, _) = delivery(true, true, true);
    sim.step(&[building(1, 13, 1, -200, OWNER_PLAYER, Role::Combat)]);
    assert_eq!(deliver(&mut sim), 500);
}

#[test]
fn an_enemy_purifier_does_not_help_the_player() {
    let (mut sim, _) = delivery(true, false, true);
    sim.step(&[building(1, 5, 1, -200, OWNER_ENEMY, Role::Combat)]);
    // Give the enemy a grid too, so only ownership can explain the result.
    sim.step(&[building(2, 13, 1, 1000, OWNER_ENEMY, Role::Combat)]);
    assert_eq!(deliver(&mut sim), 400);
}

#[test]
fn purifier_state_survives_a_save_reload() {
    let (sim, _) = delivery(true, true, true);
    let bytes = sim.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    assert_eq!(deliver(&mut copy), 500);
}
