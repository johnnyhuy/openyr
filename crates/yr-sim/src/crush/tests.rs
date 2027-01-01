use super::*;
use crate::{
    movement::INFANTRY_OFFSETS, Command, FiringStance, Fix, TerrainGrid, WeaponSpec, OWNER_ENEMY,
    OWNER_PLAYER,
};
use yr_formats::IniFile;

const TANK: u16 = 0;
const JEEP: u16 = 1;
const RIFLE: u16 = 2;
const HEAVY: u16 = 3;
const GUARD: u16 = 4;
const KINDS: [&str; 5] = ["Tank", "Jeep", "Rifle", "Heavy", "Guard"];
const ROAD: u16 = 5;

const RULES: &str = "[VehicleTypes]
0=Tank
1=Jeep
[InfantryTypes]
0=Rifle
1=Heavy
2=Guard
3=Missing
[Tank]
Crusher=yes
[Jeep]
Crusher=no
[Rifle]
Primary=Gun
[Heavy]
Crushable=no
[Guard]
Crushable=yes
DeployedCrushable=no
Deployer=yes
DeployFire=yes
Primary=Gun
Secondary=Gun
[Gun]
Damage=1
ROF=4
Range=3
Warhead=Hit
[Hit]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";
const ART: &str = "[Guard]
Sequence=Post
[Post]
Deploy=0,3,0
Deployed=3,1,1
DeployedFire=11,1,1
Undeploy=19,2,0";

fn rules() -> Rules {
    Rules::load(&IniFile::parse(RULES), &IniFile::parse(ART))
}

fn centre(cell: u16) -> Fix {
    Fix::from_int(i32::from(cell)) + Fix::from_raw(128)
}

struct Placed {
    kind: u16,
    owner: u8,
    at: (Fix, Fix),
    loco: Loco,
    weapon: Option<WeaponSpec>,
}

fn at(kind: u16, owner: u8, x: u16, y: u16) -> Placed {
    Placed {
        kind,
        owner,
        at: (centre(x), centre(y)),
        loco: if kind <= JEEP {
            Loco::Track
        } else {
            Loco::Foot
        },
        weapon: None,
    }
}

/// The first unit starts at the west end of the road and faces along it.
fn setup(crushing: bool, units: &[Placed]) -> Sim {
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 12));
    sim.set_field_timing(vec![5, 5, 0, 0, 0]);
    if crushing {
        sim.configure_crushing(&KINDS.map(String::from), &rules());
        assert!(sim.crushes_infantry());
    }
    let mut commands = Vec::new();
    for (i, p) in units.iter().enumerate() {
        let id = i as u32 + 1;
        commands.extend([
            Command::Spawn {
                kind: p.kind,
                x: p.at.0,
                y: p.at.1,
                loco: p.loco,
                speed: Fix::from_raw(if p.loco == Loco::Track { 179 } else { 102 }),
                hp: 100,
                armor: 0,
                weapon: p.weapon,
            },
            Command::AssignOwner { id, owner: p.owner },
            Command::SetMapUnitFacing { id, facing: 64 },
        ]);
    }
    sim.step(&commands);
    sim.drain_events();
    sim
}

fn go(id: u32, x: u16, y: u16) -> Command {
    Command::Move {
        id,
        x: centre(x),
        y: centre(y),
    }
}

fn unit(sim: &Sim, id: u32) -> Option<&Unit> {
    sim.units().iter().find(|u| u.id == id)
}

fn pose(sim: &Sim, id: u32) -> (u8, Fix, Fix) {
    let u = unit(sim, id).unwrap();
    (u.facing, u.x, u.y)
}

fn crushed(events: &[Event]) -> Vec<(u32, u32)> {
    events
        .iter()
        .filter_map(|e| match *e {
            Event::Crushed { id, by, .. } => Some((id, by)),
            _ => None,
        })
        .collect()
}

/// Run beside a copy of the same drive with nobody in the way.
fn assert_never_slows(others: &[Placed], goal: (u16, u16), order: Command) -> Vec<Event> {
    let tank = || at(TANK, OWNER_PLAYER, 1, ROAD);
    let mut clear = setup(true, &[tank()]);
    let mut units = vec![tank()];
    units.extend(others.iter().map(|p| Placed { ..*p }));
    let mut sim = setup(true, &units);
    let mut events = Vec::new();
    for tick in 0..200 {
        let orders = [order];
        let commands = if tick == 0 { &orders[..] } else { &[] };
        clear.step(commands);
        sim.step(commands);
        assert_eq!(pose(&sim, 1), pose(&clear, 1), "tick {tick}");
        assert_eq!(unit(&sim, 1).unwrap().blocked, 0, "tick {tick}");
        events.extend(sim.drain_events());
    }
    assert_eq!(pose(&sim, 1).1, centre(goal.0));
    assert_eq!(pose(&sim, 1).2, centre(goal.1));
    events
}

#[test]
fn a_crusher_keeps_its_pace_through_enemy_infantry() {
    let enemy = |x, y| at(RIFLE, OWNER_ENEMY, x, y);
    // One soldier, then a queue including the destination tile.
    for cells in [&[6][..], &[4, 5, 6, 9, 12][..]] {
        for attack_move in [false, true] {
            let order = if attack_move {
                Command::AttackMove {
                    id: 1,
                    x: centre(12),
                    y: centre(ROAD),
                }
            } else {
                go(1, 12, ROAD)
            };
            let line: Vec<_> = cells.iter().map(|&x| enemy(x, ROAD)).collect();
            let events = assert_never_slows(&line, (12, ROAD), order);
            let expected: Vec<_> = (0..cells.len() as u32).map(|i| (i + 2, 1)).collect();
            assert_eq!(crushed(&events), expected);
            // Contact is not a shot and every death follows its cause.
            let ids = expected.iter().flat_map(|&(id, _)| [id, id]);
            assert_eq!(events.len(), expected.len() * 2);
            for (pair, id) in events.iter().zip(ids) {
                assert!(
                    matches!(pair, Event::Crushed { id: i, .. } | Event::Died { id: i } if *i == id)
                );
            }
        }
    }
    // All three places in one tile, and a bend across a diagonal.
    let trio: Vec<_> = INFANTRY_OFFSETS
        .iter()
        .map(|&(dx, dy)| Placed {
            at: (
                centre(6) + Fix::from_raw(dx),
                centre(ROAD) + Fix::from_raw(dy),
            ),
            ..enemy(6, ROAD)
        })
        .collect();
    let events = assert_never_slows(&trio, (12, ROAD), go(1, 12, ROAD));
    assert_eq!(crushed(&events), [(2, 1), (3, 1), (4, 1)]);
    let slope = [enemy(3, 7), enemy(4, 8)];
    let events = assert_never_slows(&slope, (4, 8), go(1, 4, 8));
    assert_eq!(crushed(&events), [(2, 1), (3, 1)]);
}

#[test]
fn contact_is_the_tick_the_hull_centre_enters_the_tile() {
    let mut sim = setup(
        true,
        &[
            at(TANK, OWNER_PLAYER, 1, ROAD),
            at(RIFLE, OWNER_ENEMY, 4, ROAD),
        ],
    );
    sim.step(&[go(1, 12, ROAD)]);
    let mut before = pose(&sim, 1).1;
    while unit(&sim, 2).is_some() {
        before = pose(&sim, 1).1;
        assert!(before < Fix::from_int(4));
        sim.drain_events();
        sim.step(&[]);
    }
    let after = pose(&sim, 1).1;
    println!("Contact between {} and {}", before.raw(), after.raw());
    assert!(before < Fix::from_int(4) && after >= Fix::from_int(4));
    assert_eq!(
        sim.drain_events(),
        [
            Event::Crushed {
                id: 2,
                by: 1,
                vehicle_crusher: None,
                kind: RIFLE,
                x: centre(4),
                y: centre(ROAD),
            },
            Event::Died { id: 2 },
        ]
    );
}

#[test]
fn a_fast_hull_crushes_every_tile_it_crosses_in_one_tick() {
    let mut units = vec![at(TANK, OWNER_PLAYER, 1, ROAD)];
    units.extend((2..=9).map(|x| at(RIFLE, OWNER_ENEMY, x, ROAD)));
    let mut sim = setup(true, &units);
    // Three tiles a tick.
    sim.units[0].speed = Fix::from_raw(768 * 25 / 4);
    sim.step(&[go(1, 12, ROAD)]);
    assert_eq!(pose(&sim, 1).1, centre(4));
    assert_eq!(crushed(&sim.drain_events()), [(2, 1), (3, 1), (4, 1)]);
    sim.step(&[]);
    assert_eq!(crushed(&sim.drain_events()), [(5, 1), (6, 1), (7, 1)]);
}

/// Everything here holds the tile exactly as it does without crushing.
fn assert_blocks_as_before(name: &str, units: &[Placed], prepare: impl Fn(&mut Sim)) {
    let mut before = setup(false, units);
    let mut current = setup(true, units);
    let mut clear = setup(true, &units[..1]);
    prepare(&mut before);
    prepare(&mut current);
    let mut delayed = false;
    for tick in 0..120 {
        let orders = [go(1, 12, ROAD)];
        let commands = if tick == 0 { &orders[..] } else { &[] };
        for sim in [&mut before, &mut current, &mut clear] {
            sim.step(commands);
        }
        assert_eq!(current.units, before.units, "{name}, tick {tick}");
        assert_eq!(current.drain_events(), before.drain_events(), "{name}");
        delayed |= pose(&current, 1) != pose(&clear, 1);
    }
    assert!(delayed, "{name} did not hold the tile");
    assert_eq!(current.units.len(), units.len(), "{name}");
}

#[test]
fn other_units_still_hold_the_tile() {
    let tank = || at(TANK, OWNER_PLAYER, 1, ROAD);
    for (name, first, other) in [
        ("own infantry", tank(), at(RIFLE, OWNER_PLAYER, 6, ROAD)),
        ("neutral", tank(), at(RIFLE, OWNER_NEUTRAL, 6, ROAD)),
        ("uncrushable", tank(), at(HEAVY, OWNER_ENEMY, 6, ROAD)),
        ("enemy vehicle", tank(), at(JEEP, OWNER_ENEMY, 6, ROAD)),
        (
            "light vehicle",
            at(JEEP, OWNER_PLAYER, 1, ROAD),
            at(RIFLE, OWNER_ENEMY, 6, ROAD),
        ),
        (
            "neutral vehicle",
            at(TANK, OWNER_NEUTRAL, 1, ROAD),
            at(RIFLE, OWNER_ENEMY, 6, ROAD),
        ),
    ] {
        assert_blocks_as_before(name, &[first, other], |_| {});
    }
    // One friend in the tile protects the enemy sharing it.
    assert_blocks_as_before(
        "mixed tile",
        &[
            tank(),
            at(RIFLE, OWNER_ENEMY, 6, ROAD),
            at(RIFLE, OWNER_PLAYER, 6, ROAD),
        ],
        |_| {},
    );
}

#[test]
fn a_completed_firing_position_blocks_until_it_packs() {
    let spec = FiringStance::from_rules(&rules(), "Guard", GUARD).unwrap();
    let mut guard = at(GUARD, OWNER_PLAYER, 6, ROAD);
    guard.weapon = WeaponSpec::from_rules(&rules(), "Gun");
    let units = [at(TANK, OWNER_ENEMY, 1, ROAD), guard];
    let deploy = |sim: &mut Sim| {
        sim.step(&[Command::SetStance {
            id: 2,
            stance: Some(spec),
        }]);
        for _ in 0..3 {
            sim.step(&[]);
        }
        assert_eq!(
            unit(sim, 2).unwrap().infantry_phase(),
            Some(InfantryPhase::Deployed)
        );
        sim.drain_events();
    };
    assert_blocks_as_before("deployed guard", &units, deploy);

    // The tank waits on the edge of the tile, then drives on after packing.
    let mut sim = setup(true, &units);
    deploy(&mut sim);
    sim.units[0].x = centre(5);
    sim.step(&[go(1, 12, ROAD)]);
    assert_eq!(unit(&sim, 1).unwrap().blocked, 1);
    sim.step(&[Command::SetStance {
        id: 2,
        stance: None,
    }]);
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert_eq!(crushed(&sim.drain_events()), [(2, 1)]);
    // Setting up is not yet a firing position.
    let mut sim = setup(true, &units);
    sim.units[0].x = Fix::from_int(6) - Fix::from_raw(1);
    sim.step(&[
        Command::SetStance {
            id: 2,
            stance: Some(spec),
        },
        go(1, 12, ROAD),
    ]);
    assert_eq!(crushed(&sim.drain_events()), [(2, 1)]);
}

#[test]
fn infantry_leaving_a_host_and_aircraft_are_not_crushed() {
    let tank = || at(TANK, OWNER_PLAYER, 1, ROAD);
    let enemy = || at(RIFLE, OWNER_ENEMY, 6, ROAD);
    // A recruit holds the tile outside the door while it steps out.
    let mut sim = setup(true, &[tank(), enemy()]);
    let door = (centre(6), centre(ROAD - 1));
    (sim.units[1].x, sim.units[1].y) = door;
    sim.units[1].landing = Some((6, ROAD));
    sim.units[1].speed = Fix::ZERO;
    sim.units[0].x = centre(5);
    for tick in 0..9 {
        let orders = [go(1, 12, ROAD)];
        sim.step(if tick == 0 { &orders } else { &[] });
        assert_eq!(pose(&sim, 1).1, centre(5));
        assert_eq!(sim.units.len(), 2);
    }
    // Once outside it is an ordinary soldier.
    sim.units[1].landing = None;
    (sim.units[1].x, sim.units[1].y) = (centre(6), centre(ROAD));
    for _ in 0..6 {
        sim.step(&[]);
    }
    assert_eq!(crushed(&sim.drain_events()), [(2, 1)]);

    let flyer = Placed {
        loco: Loco::Fly,
        ..enemy()
    };
    let events = assert_never_slows(&[flyer], (12, ROAD), go(1, 12, ROAD));
    assert_eq!(events, []);
}

#[test]
fn two_vehicles_reaching_one_victim_leave_a_single_death() {
    let mut sim = setup(
        true,
        &[
            at(TANK, OWNER_PLAYER, 5, ROAD),
            at(TANK, OWNER_PLAYER, 7, ROAD),
            at(RIFLE, OWNER_ENEMY, 6, ROAD),
            // A second lane where contact falls on the same tick.
            at(TANK, OWNER_PLAYER, 5, 9),
            at(RIFLE, OWNER_ENEMY, 6, 9),
        ],
    );
    sim.units[1].facing = 192;
    // One lepton short of the shared tile on both sides.
    let edge = Fix::from_int(6) - Fix::from_raw(1);
    (sim.units[0].x, sim.units[3].x) = (edge, edge);
    sim.units[1].x = Fix::from_int(7);
    // Either vehicle would make contact on this tick by itself.
    let mut alone = sim.clone();
    alone.step(&[go(2, 6, ROAD), go(4, 6, 9)]);
    assert_eq!(crushed(&alone.drain_events()), [(3, 2), (5, 4)]);
    sim.step(&[go(1, 6, ROAD), go(2, 6, ROAD), go(4, 6, 9)]);
    let events = sim.drain_events();
    assert_eq!(crushed(&events), [(3, 1), (5, 4)]);
    for id in [3, 5] {
        let died = events.iter().filter(|e| **e == Event::Died { id }).count();
        assert_eq!(died, 1);
    }
    // The second vehicle finds the tile taken by the first.
    assert!(unit(&sim, 2).unwrap().x >= Fix::from_int(7));
}

#[test]
fn a_moving_or_firing_victim_stops_acting_on_contact() {
    // A shot every tick would include the tick of contact.
    let mut gun = WeaponSpec::from_rules(&rules(), "Gun").unwrap();
    gun.rof_ticks = 1;
    for (name, order) in [
        ("towards", go(2, 1, ROAD)),
        ("away", go(2, 18, ROAD)),
        ("across", go(2, 6, 9)),
        ("firing", Command::Attack { id: 2, target: 1 }),
    ] {
        let mut soldier = at(RIFLE, OWNER_ENEMY, 6, ROAD);
        soldier.weapon = Some(gun);
        let mut sim = setup(true, &[at(TANK, OWNER_PLAYER, 1, ROAD), soldier]);
        sim.units[0].hp = 1000;
        sim.units[0].max_hp = 1000;
        sim.step(&[go(1, 18, ROAD), order]);
        let mut contact = None;
        let mut shots = 0;
        for tick in 0..260 {
            let events = sim.drain_events();
            if !crushed(&events).is_empty() {
                assert_eq!(contact, None, "{name}");
                contact = Some(tick);
                assert!(unit(&sim, 2).is_none());
            }
            let fired = events
                .iter()
                .filter(|e| matches!(e, Event::Fired { shooter: 2, .. }))
                .count();
            shots += fired;
            assert!(contact.is_none() || fired == 0, "{name}, tick {tick}");
            sim.step(&[]);
        }
        println!("{name}: contact {contact:?}, hull at {:?}", pose(&sim, 1));
        assert!(shots > 0 || name != "firing");
        // Walking off the road is an escape. The other cases are caught.
        assert_eq!(contact.is_none(), name == "across", "{name}");
        assert_eq!(pose(&sim, 1).1, centre(18), "{name}");
    }
}

#[test]
fn orders_against_the_victim_are_dropped_with_it() {
    let mut hunter = at(TANK, OWNER_PLAYER, 14, 9);
    hunter.weapon = WeaponSpec::from_rules(&rules(), "Gun");
    let mut sim = setup(
        true,
        &[
            at(TANK, OWNER_PLAYER, 5, ROAD),
            at(RIFLE, OWNER_ENEMY, 6, ROAD),
            hunter,
        ],
    );
    sim.step(&[go(1, 12, ROAD), Command::Attack { id: 3, target: 2 }]);
    assert_eq!(unit(&sim, 3).unwrap().attack, Some(2));
    while unit(&sim, 2).is_some() {
        sim.step(&[]);
    }
    let hunter = unit(&sim, 3).unwrap();
    assert_eq!((hunter.attack, hunter.target), (None, None));
    assert_eq!(
        unit(&sim, 1).unwrap().target,
        Some((centre(12), centre(ROAD)))
    );
    assert!(sim.target_pos(2).is_none());
}

#[test]
fn replanning_ignores_only_the_infantry_it_can_crush() {
    let sim = setup(
        true,
        &[
            at(TANK, OWNER_PLAYER, 1, ROAD),
            at(RIFLE, OWNER_ENEMY, 6, ROAD),
            at(HEAVY, OWNER_ENEMY, 7, ROAD),
            at(RIFLE, OWNER_PLAYER, 8, ROAD),
            at(JEEP, OWNER_ENEMY, 9, ROAD),
        ],
    );
    assert_eq!(
        sim.occupied_cells_except(0),
        [(7, ROAD), (8, ROAD), (9, ROAD)]
    );
    assert_eq!(sim.occupied_cells_except(4).len(), 4);
}

#[test]
fn a_mixed_group_sends_its_crusher_onto_the_same_tile_as_on_open_ground() {
    // The jeep and the rifle cannot crush, so the soldier moves only them.
    for (lead, kept) in [(TANK, true), (JEEP, false)] {
        let group = [
            at(lead, OWNER_PLAYER, 1, ROAD),
            at(RIFLE, OWNER_PLAYER, 1, ROAD),
        ];
        let orders = [go(1, 9, ROAD), go(2, 9, ROAD)];
        let mut clear = setup(true, &group);
        clear.step(&orders);
        let stop = |sim: &Sim| unit(sim, 1).unwrap().target;
        assert_eq!(stop(&clear), Some((centre(9), centre(ROAD))));
        let units: Vec<_> = group
            .into_iter()
            .chain([at(RIFLE, OWNER_ENEMY, 9, ROAD)])
            .collect();
        let mut sim = setup(true, &units);
        sim.step(&orders);
        assert_eq!(stop(&sim) == stop(&clear), kept);
        for _ in 0..200 {
            sim.step(&[]);
        }
        assert_eq!(unit(&sim, 3).is_none(), kept);
        // The friendly rifle keeps clear of the vehicle either way.
        let tile = |id| garrison::cell(unit(&sim, id).unwrap());
        assert_ne!(tile(1), tile(2));
    }
}

#[test]
fn a_victim_leaves_at_once_when_the_hull_has_not_moved() {
    let mut sim = setup(
        true,
        &[
            at(TANK, OWNER_PLAYER, 5, ROAD),
            at(JEEP, OWNER_PLAYER, 6, ROAD),
            at(RIFLE, OWNER_ENEMY, 5, ROAD),
        ],
    );
    let before = pose(&sim, 1);
    // The first waypoint is the tile the tank already stands on.
    sim.units[0].target = Some((centre(6), centre(ROAD)));
    sim.units[0].path = [(5, ROAD), (6, ROAD)].into();
    let terrain = sim.terrain().cloned();
    sim.movement_phase(terrain.as_ref(), u32::MAX, false);
    assert_eq!(pose(&sim, 1), before);
    assert_eq!(crushed(&sim.drain_events()), [(3, 1)]);
    assert!(unit(&sim, 3).is_none());
}

#[test]
fn reloading_at_any_tick_reaches_the_same_state() {
    let mut sim = setup(
        true,
        &[
            at(TANK, OWNER_PLAYER, 3, ROAD),
            at(RIFLE, OWNER_ENEMY, 5, ROAD),
            at(RIFLE, OWNER_ENEMY, 6, ROAD),
        ],
    );
    let mut copies: Vec<Sim> = Vec::new();
    for tick in 0..60 {
        let orders = [go(1, 8, ROAD)];
        let commands = if tick == 0 { &orders[..] } else { &[] };
        sim.step(commands);
        for copy in &mut copies {
            copy.step(commands);
        }
        // Keep the undrained death events in the snapshot.
        let bytes = sim.save_bytes().unwrap();
        for copy in &copies {
            assert_eq!(copy.state_hash(), sim.state_hash(), "tick {tick}");
            assert_eq!(copy.save_bytes().unwrap(), bytes, "tick {tick}");
        }
        copies.push(Sim::from_save_bytes(&bytes).unwrap());
    }
    assert_eq!(crushed(sim.events()), [(2, 1), (3, 1)]);
}

#[test]
fn an_older_save_keeps_waiting_and_encodes_the_same_bytes() {
    let units = [
        at(TANK, OWNER_PLAYER, 3, ROAD),
        at(RIFLE, OWNER_ENEMY, 6, ROAD),
    ];
    let mut old = setup(false, &units);
    old.step(&[go(1, 12, ROAD)]);
    let bytes = old.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("crush"));
    let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
    assert!(!loaded.crushes_infantry());
    assert_eq!(loaded.save_bytes().unwrap(), bytes);
    assert_eq!(loaded.state_hash(), old.state_hash());
    let mut current = old.clone();
    current.configure_crushing(&KINDS.map(String::from), &rules());
    assert_ne!(current.state_hash(), old.state_hash());
    let mut waited = 0;
    for _ in 0..200 {
        for sim in [&mut old, &mut loaded, &mut current] {
            sim.step(&[]);
        }
        waited = waited.max(unit(&loaded, 1).unwrap().blocked);
        assert_eq!(loaded.save_bytes().unwrap(), old.save_bytes().unwrap());
    }
    assert_eq!(waited, crate::BLOCKED_REPLAN_TICKS - 1);
    assert_eq!((loaded.units.len(), current.units.len()), (2, 1));
}

#[test]
fn the_table_follows_the_rules_and_rejects_impossible_saves() {
    let mut sim = Sim::new(1);
    let names = [
        "Tank", "Jeep", "Rifle", "Heavy", "Guard", "Missing", "Absent",
    ];
    sim.configure_crushing(&names.map(String::from), &rules());
    assert_eq!(
        sim.crushing,
        Crushing {
            crushers: [TANK].into(),
            standing: [RIFLE, GUARD].into(),
            deployed: [RIFLE].into(),
            omni: None,
        }
    );
    let hash = sim.state_hash();
    let edits: [fn(&mut Crushing); 3] = [
        |t| t.crushers = [9].into(),
        |t| t.standing = [9].into(),
        |t| t.deployed = [9].into(),
    ];
    for edit in edits {
        let mut changed = sim.clone();
        edit(&mut changed.crushing);
        assert_ne!(changed.state_hash(), hash);
        assert!(changed.save_bytes().is_ok());
    }
    let invalid: [fn(&mut Crushing); 3] = [
        |t| t.crushers.clear(),
        |t| {
            t.standing.clear();
            t.deployed.clear();
        },
        |t| {
            t.standing.insert(TANK);
        },
    ];
    for edit in invalid {
        let mut changed = sim.clone();
        edit(&mut changed.crushing);
        assert!(changed.save_bytes().is_err());
    }
    let omni = |crushers: &[u16], targets: &[u16]| {
        let mut changed = sim.clone();
        changed.crushing.omni = Some(OmniCrushing {
            crushers: crushers.iter().copied().collect(),
            targets: targets.iter().copied().collect(),
        });
        changed.save_bytes()
    };
    assert!(omni(&[TANK], &[TANK, JEEP, RIFLE]).is_ok());
    for (crushers, targets) in [(&[][..], &[JEEP][..]), (&[TANK], &[]), (&[RIFLE], &[JEEP])] {
        assert!(omni(crushers, targets).is_err());
    }
    // Rules without a crusher leave nothing behind.
    sim.configure_crushing(&["Jeep".into(), "Rifle".into()], &rules());
    assert!(!sim.crushes_infantry());
}

#[test]
fn an_omni_crusher_crosses_occupied_tiles_without_slowing() {
    let rules = Rules::load(
        &IniFile::parse(
            "[VehicleTypes]\n0=Tank\n1=Jeep\n[InfantryTypes]\n0=Heavy\n\
                         [Tank]\nOmniCrusher=yes\n[Jeep]\nCost=100\n\
                         [Heavy]\nCrushable=no\n",
        ),
        &IniFile::default(),
    );
    let tank = || at(TANK, OWNER_PLAYER, 1, ROAD);
    let mut clear = setup(false, &[tank()]);
    let mut sim = setup(
        false,
        &[
            tank(),
            at(JEEP, OWNER_ENEMY, 4, ROAD),
            at(HEAVY, OWNER_ENEMY, 6, ROAD),
        ],
    );
    sim.configure_omni_crushing(&KINDS.map(String::from), &rules);
    let mut contacts = Vec::new();
    for tick in 0..100 {
        let order = [go(1, 8, ROAD)];
        let commands = if tick == 0 { &order[..] } else { &[] };
        clear.step(commands);
        sim.step(commands);
        assert_eq!(pose(&sim, 1), pose(&clear, 1), "tick {tick}");
        let events = sim.drain_events();
        for event in events {
            if let Event::Crushed {
                id,
                by: 1,
                vehicle_crusher,
                ..
            } = event
            {
                println!("tick {tick}: unit {id} crushed, crusher kind for vehicle cue {vehicle_crusher:?}");
                contacts.push((id, vehicle_crusher));
            }
        }
        let bytes = sim.save_bytes().unwrap();
        let restored = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(restored.state_hash(), sim.state_hash(), "tick {tick}");
        assert_eq!(restored.save_bytes().unwrap(), bytes, "tick {tick}");
        sim = restored;
    }
    assert_eq!(contacts, [(2, Some(TANK)), (3, None)]);
    assert_eq!(pose(&sim, 1), (64, centre(8), centre(ROAD)));
}

#[test]
fn omni_resistance_and_ownership_still_hold_the_tile() {
    let rules = Rules::load(
        &IniFile::parse(
            "[VehicleTypes]\n0=Tank\n1=Jeep\n[InfantryTypes]\n0=Heavy\n\
                         [Tank]\nCrusher=yes\nOmniCrusher=yes\n\
                         [Jeep]\nCost=100\n\
                         [Heavy]\nCrushable=yes\nOmniCrushResistant=yes\n",
        ),
        &IniFile::default(),
    );
    let names = KINDS.map(String::from);
    for (kind, owner) in [
        (HEAVY, OWNER_ENEMY),
        (JEEP, OWNER_PLAYER),
        (JEEP, OWNER_NEUTRAL),
    ] {
        let mut sim = setup(
            false,
            &[at(TANK, OWNER_PLAYER, 1, ROAD), at(kind, owner, 4, ROAD)],
        );
        sim.configure_crushing(&names, &rules);
        let previous = sim.save_bytes().unwrap();
        let restored = Sim::from_save_bytes(&previous).unwrap();
        assert!(!restored.crushes_with_omni_crushers());
        assert_eq!(restored.save_bytes().unwrap(), previous);
        sim.configure_omni_crushing(&names, &rules);
        assert_ne!(restored.state_hash(), sim.state_hash());

        sim.step(&[go(1, 8, ROAD)]);
        for _ in 0..100 {
            sim.step(&[]);
        }
        assert!(crushed(sim.events()).is_empty());
        assert!(unit(&sim, 2).is_some());
    }
}

#[test]
fn a_crushed_transport_uses_the_terrain_to_release_its_passenger() {
    let rules = Rules::load(
        &IniFile::parse("[VehicleTypes]\n0=Tank\n1=Jeep\n[InfantryTypes]\n0=Rifle\n\
                         [Tank]\nOmniCrusher=yes\n\
                         [Jeep]\nPassengers=2\nSizeLimit=2\nLocomotor={4A582741-9839-11d1-B709-00A024DDAFD1}\n\
                         [Rifle]\nSize=1\n"),
        &IniFile::default(),
    );
    let mut sim = setup(
        false,
        &[
            at(TANK, OWNER_ENEMY, 1, ROAD),
            at(JEEP, OWNER_PLAYER, 4, ROAD),
            at(RIFLE, OWNER_PLAYER, 4, ROAD + 1),
        ],
    );
    let names = KINDS.map(String::from);
    sim.configure_transports(&names, &rules);
    sim.configure_omni_crushing(&names, &rules);
    sim.step(&[Command::Board { id: 3, carrier: 2 }]);
    assert_eq!(sim.passengers(2)[0].id, 3);

    sim.step(&[go(1, 8, ROAD)]);
    for _ in 0..60 {
        if !crushed(sim.events()).is_empty() {
            break;
        }
        sim.step(&[]);
    }
    assert_eq!(crushed(sim.events()), [(2, 1)]);
    assert!(unit(&sim, 2).is_none());
    assert!(!sim.events().contains(&Event::Died { id: 3 }));
    let passenger = unit(&sim, 3).unwrap();
    let (x, y) = garrison::cell(passenger);
    assert!(sim.terrain().unwrap().passable(Loco::Foot, x, y));
    assert_ne!((x, y), (4, ROAD));
    let bytes = sim.save_bytes().unwrap();
    assert_eq!(
        Sim::from_save_bytes(&bytes).unwrap().save_bytes().unwrap(),
        bytes
    );
}
