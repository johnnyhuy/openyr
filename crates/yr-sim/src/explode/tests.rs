use super::*;
use crate::{
    blast::Profile, terrain::Loco, Command, Role, WeaponSpec, OWNER_ENEMY, OWNER_NEUTRAL,
    OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Decimal;

const BARREL: u16 = 0;
const DRUM: u16 = 1;
const HOUSE: u16 = 2;
const TANK: u16 = 3;
const TRUCK: u16 = 4;
const RIFLE: u16 = 5;
const TERROR: u16 = 6;
const WORKER: u16 = 7;
const KINDS: [&str; 8] = [
    "Barrel", "Drum", "House", "Tank", "Truck", "Rifle", "Terror", "Worker",
];

const RULES: &str = "[BuildingTypes]
0=Barrel
1=Drum
2=House
[VehicleTypes]
0=Tank
1=Truck
[InfantryTypes]
0=Rifle
1=Terror
2=Worker
[Barrel]
Explodes=yes
DeathWeapon=Burst
Strength=5
[Drum]
Explodes=yes
DeathWeapon=Burst
DeathWeaponDamageModifier=.5
Strength=5
[House]
Capturable=yes
Strength=200
[Tank]
Crusher=yes
Primary=Shot
[Truck]
Explodes=yes
DeathWeapon=Pulse
[Rifle]
[Terror]
Explodes=yes
DeathWeapon=Burst
[Worker]
Engineer=yes
[Burst]
Damage=80
Warhead=Boom
[Pulse]
Damage=40
Warhead=Boom
[Shot]
Damage=20
ROF=10
Range=6
Warhead=Hit
[Boom]
CellSpread=1
PercentAtMax=.5
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[Hit]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

fn rules() -> Rules {
    Rules::load(&IniFile::parse(RULES), &IniFile::default())
}

fn centre(cell: u16) -> Fix {
    Fix::from_int(i32::from(cell)) + Fix::from_raw(128)
}

fn setup(armed: bool) -> Sim {
    let mut sim = Sim::new(7);
    sim.set_terrain(crate::TerrainGrid::new(0, 0, 20, 12));
    if armed {
        sim.configure_explosions(&KINDS.map(String::from), &rules());
        sim.configure_crushing(&KINDS.map(String::from), &rules());
        assert!(sim.explodes_on_death());
    }
    sim
}

fn barrel(id_x: u16, y: u16) -> Command {
    Command::PlaceBuilding {
        kind: BARREL,
        x: id_x,
        y,
        w: 1,
        h: 1,
        hp: 5,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }
}

fn drum(x: u16, y: u16) -> Command {
    Command::PlaceBuilding {
        kind: DRUM,
        x,
        y,
        w: 1,
        h: 1,
        hp: 5,
        armor: 0,
        power: 0,
        owner: OWNER_NEUTRAL,
        role: Role::Combat,
    }
}

fn house(x: u16, y: u16, owner: u8) -> Command {
    Command::PlaceBuilding {
        kind: HOUSE,
        x,
        y,
        w: 1,
        h: 1,
        hp: 200,
        armor: 0,
        power: 0,
        owner,
        role: Role::Combat,
    }
}

fn spawn(kind: u16, owner: u8, x: u16, y: u16, hp: i64, loco: Loco) -> [Command; 2] {
    [
        Command::Spawn {
            kind,
            x: centre(x),
            y: centre(y),
            loco,
            speed: Fix::from_raw(if loco == Loco::Track { 179 } else { 102 }),
            hp,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id: 0, owner },
    ]
}

fn place_unit(sim: &mut Sim, kind: u16, owner: u8, x: u16, y: u16, hp: i64, loco: Loco) -> u32 {
    let id = sim.next_id_peek();
    let [spawn, _] = spawn(kind, owner, x, y, hp, loco);
    sim.step(&[spawn, Command::AssignOwner { id, owner }]);
    sim.drain_events();
    id
}

fn hp(sim: &Sim, id: u32) -> Option<i64> {
    sim.units()
        .iter()
        .find(|u| u.id == id)
        .map(|u| u.hp)
        .or_else(|| sim.buildings().iter().find(|b| b.id == id).map(|b| b.hp))
}

fn shot() -> WeaponSpec {
    WeaponSpec {
        source: None,
        damage: 20,
        rof_ticks: 10,
        range: Fix::from_int(8),
        projectile_speed: Fix::ZERO,
        verses: [Decimal::ONE; 11],
    }
}

#[test]
fn a_barrel_damages_units_in_range_and_leaves_the_rest_alone() {
    let mut sim = setup(true);
    sim.step(&[barrel(5, 5)]);
    let near = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 6, 5, 200, Loco::Foot);
    let far = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 10, 5, 200, Loco::Foot);
    let barrel_id = sim.buildings()[0].id;
    sim.step(&[Command::Destroy { id: barrel_id }]);
    let profile = Profile::load_death(&rules(), "Burst", Decimal::ONE).unwrap();
    let dealt = profile.damage_at((centre(5), centre(5)), (centre(6), centre(5)), 0);
    assert!(hp(&sim, barrel_id).is_none());
    assert_eq!(hp(&sim, near), Some(200 - dealt));
    assert!(dealt > 0);
    assert_eq!(hp(&sim, far), Some(200));
}

#[test]
fn a_row_of_barrels_goes_off_from_one_shot() {
    let mut sim = setup(true);
    sim.step(&[barrel(5, 5), barrel(6, 5), barrel(7, 5)]);
    let ids: Vec<_> = sim.buildings().iter().map(|b| b.id).collect();
    let watcher = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 8, 5, 400, Loco::Foot);
    let tank = place_unit(&mut sim, TANK, OWNER_PLAYER, 3, 5, 400, Loco::Track);
    sim.units.iter_mut().find(|u| u.id == tank).unwrap().weapon = Some(shot());
    sim.step(&[Command::Attack {
        id: tank,
        target: ids[0],
    }]);
    for _ in 0..6 {
        if sim.buildings().is_empty() && sim.explosions.queued.is_empty() {
            break;
        }
        sim.step(&[]);
    }
    assert!(sim.buildings().is_empty());
    assert!(sim.explosions.queued.is_empty());
    assert!(hp(&sim, watcher).unwrap() < 400);
}

#[test]
fn two_barrels_that_would_set_each_other_off_each_explode_once() {
    let mut sim = setup(true);
    sim.step(&[barrel(5, 5), barrel(6, 5)]);
    let first = sim.buildings()[0].id;
    sim.step(&[Command::Destroy { id: first }]);
    assert!(sim.buildings().is_empty());
    assert_eq!(sim.explosions.queued.len(), 1);
    sim.step(&[]);
    assert!(sim.buildings().is_empty());
    sim.step(&[]);
    assert!(sim.buildings().is_empty());
    assert!(sim.explosions.queued.is_empty());
}

#[test]
fn selling_or_capturing_a_building_does_not_explode() {
    let mut sim = setup(true);
    sim.configure_engineers(
        &KINDS.map(String::from),
        &Rules::load(
            &IniFile::parse(&format!("{RULES}\n[House]\nCapturable=yes\n")),
            &IniFile::default(),
        ),
    );
    sim.set_credits(1000);
    sim.step(&[
        Command::PlaceBuilding {
            kind: BARREL,
            x: 4,
            y: 4,
            w: 1,
            h: 1,
            hp: 5,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        house(8, 4, OWNER_ENEMY),
    ]);
    let sold = sim.buildings()[0].id;
    let captured = sim.buildings()[1].id;
    let near_sale = place_unit(&mut sim, RIFLE, OWNER_PLAYER, 5, 4, 200, Loco::Foot);
    let near_cap = place_unit(&mut sim, RIFLE, OWNER_PLAYER, 9, 4, 200, Loco::Foot);
    let worker = place_unit(&mut sim, WORKER, OWNER_PLAYER, 8, 5, 90, Loco::Foot);
    sim.step(&[Command::Sell {
        id: sold,
        cost: 100,
        percent: Decimal::ONE,
    }]);
    sim.step(&[Command::Engineer {
        id: worker,
        building: captured,
        action: crate::EngineerAction::Capture,
    }]);
    for _ in 0..40 {
        sim.step(&[]);
    }
    assert!(hp(&sim, sold).is_none());
    assert_eq!(
        sim.buildings()
            .iter()
            .find(|b| b.id == captured)
            .map(|b| b.owner),
        Some(OWNER_PLAYER)
    );
    assert_eq!(hp(&sim, near_sale), Some(200));
    assert_eq!(hp(&sim, near_cap), Some(200));
}

#[test]
fn death_damage_falls_off_as_the_warhead_says() {
    let mut sim = setup(true);
    sim.step(&[barrel(5, 5)]);
    let centre_unit = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 5, 5, 200, Loco::Foot);
    let edge = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 6, 5, 200, Loco::Foot);
    let outside = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 7, 5, 200, Loco::Foot);
    let profile = Profile::load_death(&rules(), "Burst", Decimal::ONE).unwrap();
    let origin = (centre(5), centre(5));
    let expect = |x, y| 200 - profile.damage_at(origin, (centre(x), centre(y)), 0);
    let barrel_id = sim.buildings()[0].id;
    sim.step(&[Command::Destroy { id: barrel_id }]);
    assert_eq!(hp(&sim, centre_unit), Some(expect(5, 5)));
    assert_eq!(hp(&sim, edge), Some(expect(6, 5)));
    assert_eq!(hp(&sim, outside), Some(200));
    assert!(expect(5, 5) < expect(7, 5));
}

#[test]
fn the_death_weapon_damage_modifier_is_applied() {
    let mut full = setup(true);
    full.step(&[barrel(5, 5)]);
    let a = place_unit(&mut full, RIFLE, OWNER_ENEMY, 5, 5, 200, Loco::Foot);
    full.step(&[Command::Destroy {
        id: full.buildings()[0].id,
    }]);
    let mut half = setup(true);
    half.step(&[drum(5, 5)]);
    let b = place_unit(&mut half, RIFLE, OWNER_ENEMY, 5, 5, 200, Loco::Foot);
    half.step(&[Command::Destroy {
        id: half.buildings()[0].id,
    }]);
    assert_eq!(hp(&full, a), Some(120));
    assert_eq!(hp(&half, b), Some(160));
}

#[test]
fn a_crushed_explosive_infantry_still_explodes_after_movement() {
    let mut sim = setup(true);
    sim.set_field_timing(vec![5, 5, 0, 0, 0, 0, 0, 0]);
    let tank = place_unit(&mut sim, TANK, OWNER_PLAYER, 3, 5, 400, Loco::Track);
    let terror = place_unit(&mut sim, TERROR, OWNER_ENEMY, 5, 5, 50, Loco::Foot);
    let near = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 6, 5, 200, Loco::Foot);
    sim.step(&[Command::Move {
        id: tank,
        x: centre(8),
        y: centre(5),
    }]);
    let mut crushed_at = None;
    for tick in 1..=80 {
        sim.step(&[]);
        if hp(&sim, terror).is_none() {
            crushed_at = Some(tick);
            break;
        }
    }
    assert!(crushed_at.is_some());
    assert!(hp(&sim, near).unwrap() < 200);
}

#[test]
fn save_and_reload_in_the_middle_of_a_chain() {
    let mut sim = setup(true);
    sim.step(&[barrel(5, 5), barrel(6, 5), barrel(7, 5)]);
    let first = sim.buildings()[0].id;
    sim.step(&[Command::Destroy { id: first }]);
    assert_eq!(sim.buildings().len(), 1);
    assert_eq!(sim.explosions.queued.len(), 1);
    let bytes = sim.save_bytes().unwrap();
    let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(loaded.state_hash(), sim.state_hash());
    for _ in 0..4 {
        sim.step(&[]);
        loaded.step(&[]);
        assert_eq!(loaded.state_hash(), sim.state_hash());
        assert_eq!(loaded.save_bytes().unwrap(), sim.save_bytes().unwrap());
    }
    assert!(sim.buildings().is_empty());
}

#[test]
fn an_older_save_keeps_silent_deaths_and_the_same_bytes() {
    let mut old = setup(false);
    old.step(&[barrel(5, 5)]);
    let near = place_unit(&mut old, RIFLE, OWNER_ENEMY, 6, 5, 200, Loco::Foot);
    let bytes = old.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("explos"));
    let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
    assert!(!loaded.explodes_on_death());
    assert_eq!(loaded.save_bytes().unwrap(), bytes);
    assert_eq!(loaded.state_hash(), old.state_hash());
    let id = old.buildings()[0].id;
    old.step(&[Command::Destroy { id }]);
    loaded.step(&[Command::Destroy { id }]);
    assert_eq!(hp(&old, near), Some(200));
    assert_eq!(hp(&loaded, near), Some(200));
    assert_eq!(loaded.save_bytes().unwrap(), old.save_bytes().unwrap());
}

#[test]
fn packing_boarding_and_map_removal_do_not_explode() {
    let mut sim = setup(true);
    let truck = place_unit(&mut sim, TRUCK, OWNER_PLAYER, 4, 4, 150, Loco::Track);
    let rider = place_unit(&mut sim, TERROR, OWNER_PLAYER, 5, 4, 50, Loco::Foot);
    let near = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 6, 4, 200, Loco::Foot);
    sim.configure_transports(
        &KINDS.map(String::from),
        &Rules::load(
            &IniFile::parse(&format!(
                "{RULES}\n[Truck]\nPassengers=1\nSizeLimit=1\n[Terror]\nSize=1\n"
            )),
            &IniFile::default(),
        ),
    );
    sim.step(&[Command::Board {
        id: rider,
        carrier: truck,
    }]);
    for _ in 0..40 {
        sim.step(&[]);
        if hp(&sim, rider).is_none() {
            break;
        }
    }
    assert!(hp(&sim, rider).is_none());
    assert_eq!(hp(&sim, near), Some(200));
    sim.step(&[Command::Remove { id: truck }]);
    sim.step(&[]);
    assert_eq!(hp(&sim, near), Some(200));
}

#[test]
fn undeploying_or_packing_a_yard_does_not_explode() {
    let mut sim = setup(true);
    sim.set_field_timing(vec![5, 0]);
    sim.enable_yard_turns([]);
    let mcv = place_unit(&mut sim, TANK, OWNER_PLAYER, 8, 8, 1000, Loco::Track);
    sim.step(&[Command::Deploy {
        id: mcv,
        vehicle_kind: TANK,
        building_kind: BARREL,
        building: crate::BuildingSpec {
            w: 3,
            h: 3,
            hp: 2000,
            armor: 3,
            power: 0,
            role: Role::ConstructionYard,
            adjacent: 2,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        },
    }]);
    for _ in 0..40 {
        if !sim.buildings().is_empty() {
            break;
        }
        sim.step(&[]);
    }
    let yard = sim.buildings()[0].id;
    let near = place_unit(&mut sim, RIFLE, OWNER_ENEMY, 12, 8, 200, Loco::Foot);
    sim.step(&[Command::Undeploy {
        id: yard,
        building_kind: BARREL,
        vehicle_kind: TANK,
        vehicle: crate::UnitSpec {
            loco: Loco::Track,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        },
        packing_ticks: 0,
        destination: None,
    }]);
    sim.step(&[]);
    assert!(sim.buildings().is_empty());
    assert_eq!(hp(&sim, near), Some(200));
}

#[test]
fn the_table_rejects_impossible_saves() {
    let mut sim = setup(true);
    sim.step(&[barrel(5, 5), barrel(6, 5), house(12, 8, OWNER_ENEMY)]);
    sim.step(&[Command::Destroy {
        id: sim.buildings()[0].id,
    }]);
    let (hash, living) = (sim.state_hash(), sim.buildings()[0].id);
    let edits: [fn(&mut Queued, u32); 5] = [
        |q, _| q.kind = 99,
        |q, _| q.id = 0,
        |q, _| q.id = 9999,
        |q, _| q.x = Fix::from_raw(i32::MAX),
        |q, living| q.id = living,
    ];
    sim.save_bytes().unwrap();
    for edit in edits {
        let mut bad = sim.clone();
        edit(&mut bad.explosions.queued[0], living);
        assert_ne!(bad.state_hash(), hash);
        assert!(bad.save_bytes().is_err());
    }
    let mut twice = sim.clone();
    twice.explosions.queued.push(sim.explosions.queued[0]);
    assert!(twice.save_bytes().is_err());
}

#[test]
fn an_enormous_death_weapon_still_leaves_a_match_that_can_be_saved() {
    let huge = RULES.replace("Damage=80", &format!("Damage={}", i32::MAX));
    for modifier in ["1", "100000"] {
        let text = huge.replace(".5\nStrength", &format!("{modifier}\nStrength"));
        let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
        let mut sim = Sim::new(7);
        sim.set_terrain(crate::TerrainGrid::new(0, 0, 20, 12));
        sim.configure_explosions(&KINDS.map(String::from), &rules);
        assert!(sim.explodes_on_death());
        sim.save_bytes().unwrap();
    }
}
