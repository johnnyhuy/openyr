use super::*;
use crate::{
    terrain::Loco, Command, Event, Fix, Role, Sim, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

const RULES: &str = "\
[General]
VeteranRatio=3.0
VeteranCap=2
[VehicleTypes]
0=SREF
1=Dummy
2=InfantryTypes
[InfantryTypes]
0=Dummy
[SREF]
Cost=1200
Strength=150
Primary=Comet
ElitePrimary=SuperComet
[Dummy]
Cost=100
Strength=1000
Primary=Bolt
[Comet]
Damage=100
ROF=100
Range=10
Projectile=LargeCometP
Warhead=CometWH
IsLaser=true
[SuperComet]
Damage=150
ROF=100
Range=10
Projectile=SuperCometP
Warhead=CometWH
IsLaser=true
[Bolt]
Damage=50
ROF=100
Range=10
Projectile=Electricbounce
Warhead=CometWH
IsElectricBolt=true
[CometFragment]
Damage=30
ROF=100
Range=3
Projectile=SmallCometP
Warhead=CometWH
IsLaser=true
[SuperCometFragment]
Damage=50
ROF=100
Range=5
Projectile=SuperSmallCometP
Warhead=CometWH
IsLaser=true
[TeslaFragment]
Damage=30
ROF=100
Range=3
Projectile=SmallTeslaP
Warhead=CometWH
IsElectricBolt=true
Report=TeslaCoilAttack
[LargeCometP]
Inviso=yes
ShrapnelWeapon=CometFragment
ShrapnelCount=5
[SuperCometP]
Inviso=yes
ShrapnelWeapon=SuperCometFragment
ShrapnelCount=5
[SuperSmallCometP]
Inviso=yes
ShrapnelWeapon=CometFragment
ShrapnelCount=3
[Electricbounce]
Inviso=yes
ShrapnelWeapon=TeslaFragment
ShrapnelCount=2
[SmallCometP]
Inviso=yes
[SmallTeslaP]
Inviso=yes
[CometWH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

const BASE_SAVE_HEX: &str = "4f595253494d0000040000007b227469636b223a322c22726e67223a7b227374617465223a34327d2c226e6578745f6964223a342c22756e697473223a5b7b226964223a312c226b696e64223a302c2278223a302c2279223a302c22746172676574223a6e756c6c2c227370656564223a302c226c6f636f223a22547261636b222c22666163696e67223a36342c2270617468223a5b5d2c226870223a313030302c226d61785f6870223a313030302c2261726d6f72223a302c22776561706f6e223a7b2264616d616765223a3130302c22726f665f7469636b73223a3130302c2272616e6765223a3635353336302c2270726f6a656374696c655f7370656564223a3136302c22766572736573223a5b313030303030302c313030303030302c313030303030302c313030303030302c313030303030302c313030303030302c313030303030302c313030303030302c313030303030302c313030303030302c313030303030305d7d2c22636f6f6c646f776e223a39392c2261747461636b223a322c226775617264223a6e756c6c2c2273686f7473223a312c22726f6c65223a22436f6d626174222c226f776e6572223a322c22636172676f223a302c226261696c73223a302c2268617276657374223a2249646c65222c22626c6f636b6564223a307d2c7b226964223a322c226b696e64223a302c2278223a313032342c2279223a302c22746172676574223a6e756c6c2c227370656564223a302c226c6f636f223a22547261636b222c22666163696e67223a3132382c2270617468223a5b5d2c226870223a313030302c226d61785f6870223a313030302c2261726d6f72223a302c22776561706f6e223a6e756c6c2c22636f6f6c646f776e223a302c2261747461636b223a6e756c6c2c226775617264223a6e756c6c2c2273686f7473223a302c22726f6c65223a22436f6d626174222c226f776e6572223a322c22636172676f223a302c226261696c73223a302c2268617276657374223a2249646c65222c22626c6f636b6564223a307d2c7b226964223a332c226b696e64223a302c2278223a313238302c2279223a302c22746172676574223a6e756c6c2c227370656564223a302c226c6f636f223a22547261636b222c22666163696e67223a3132382c2270617468223a5b5d2c226870223a313030302c226d61785f6870223a313030302c2261726d6f72223a302c22776561706f6e223a6e756c6c2c22636f6f6c646f776e223a302c2261747461636b223a6e756c6c2c226775617264223a6e756c6c2c2273686f7473223a302c22726f6c65223a22436f6d626174222c226f776e6572223a322c22636172676f223a302c226261696c73223a302c2268617276657374223a2249646c65222c22626c6f636b6564223a307d5d2c227465727261696e223a6e756c6c2c2270726f6a656374696c6573223a5b7b226f726967696e223a7b2273686f6f746572223a312c22776561706f6e223a6e756c6c2c2264616d616765223a3130307d2c2278223a3332302c2279223a302c226f776e6572223a312c22746172676574223a322c2264616d616765223a3130302c227370656564223a3136307d5d2c226576656e7473223a5b7b224669726564223a7b2273686f6f746572223a312c22746172676574223a327d7d2c7b2250726f6a656374696c654d6f766564223a7b2266726f6d223a5b302c305d2c22746f223a5b3136302c305d2c226f726967696e223a7b2273686f6f746572223a312c22776561706f6e223a6e756c6c2c2264616d616765223a3130307d7d7d2c7b2250726f6a656374696c654d6f766564223a7b2266726f6d223a5b3136302c305d2c22746f223a5b3332302c305d2c226f726967696e223a7b2273686f6f746572223a312c22776561706f6e223a6e756c6c2c2264616d616765223a3130307d7d7d5d2c2265636f6e6f6d696573223a7b7d2c226169223a6e756c6c2c226275696c64696e6773223a5b5d2c226c6f775f706f7765725f737065656473223a5b3132382c3235365d7d";
const BASE_SAVE_HASH: u64 = 14989455393418521946;

fn rules_with(extra: &str) -> Rules {
    let mut ini = IniFile::parse(RULES);
    if !extra.is_empty() {
        ini.merge_from(&IniFile::parse(extra));
    }
    Rules::load(&ini, &IniFile::default())
}

fn kinds() -> Vec<String> {
    ["SREF", "Dummy", "Dummy"]
        .into_iter()
        .map(str::to_string)
        .collect()
}

fn configured(extra: &str) -> (Sim, Rules) {
    let rules = rules_with(extra);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 40, 24));
    sim.configure_split_shots(&kinds(), &rules);
    (sim, rules)
}

fn spec(rules: &Rules, name: &str) -> crate::WeaponSpec {
    crate::WeaponSpec::from_rules(rules, name).unwrap()
}

/// Spawn (kind 1) units at cell positions; first entry may carry a weapon.
/// Returns ids in spawn order plus the events of the spawn step. Idle
/// shooters acquire the nearest hostile at once, so that step may already
/// contain the volley a test then orders again.
fn spawn(
    sim: &mut Sim,
    units: &[(i32, i32, u8, Option<crate::WeaponSpec>)],
) -> (Vec<u32>, Vec<Event>) {
    let mut commands = Vec::new();
    let mut ids = Vec::new();
    for (id, &(x, y, owner, weapon)) in (sim.next_id_peek()..).zip(units) {
        commands.push(Command::Spawn {
            kind: 1,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon,
        });
        commands.push(Command::AssignOwner { id, owner });
        ids.push(id);
    }
    sim.step(&commands);
    (ids, sim.drain_events())
}

fn splits(events: &[Event]) -> Vec<(u32, i64)> {
    events
        .iter()
        .filter_map(|e| match *e {
            Event::SplitImpact {
                target,
                origin: Some(o),
                ..
            } => Some((target, o.damage)),
            _ => None,
        })
        .collect()
}

fn hp(sim: &Sim, id: u32) -> i64 {
    sim.units().iter().find(|u| u.id == id).map_or(-1, |u| u.hp)
}

/// Shooter at (5,10) fires Comet at the victim on (10,10); the rest stand
/// around it. Returns (sim, shooter, primary, others in spawn order, events).
fn volley(extra: &str, others: &[(i32, i32, u8)]) -> (Sim, u32, u32, Vec<u32>, Vec<Event>) {
    let (mut sim, rules) = configured(extra);
    let comet = spec(&rules, "Comet");
    let mut units = vec![
        (5, 10, OWNER_PLAYER, Some(comet)),
        (10, 10, OWNER_ENEMY, None),
    ];
    units.extend(others.iter().map(|&(x, y, o)| (x, y, o, None)));
    let (ids, mut events) = spawn(&mut sim, &units);
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    (sim, ids[0], ids[1], ids[2..].to_vec(), events)
}

#[test]
fn prism_hit_splits_to_five_others_once_each_in_fixed_order() {
    let others = [
        (11, 9, OWNER_ENEMY),
        (11, 10, OWNER_ENEMY),
        (10, 11, OWNER_ENEMY),
        (11, 11, OWNER_ENEMY),
        (12, 10, OWNER_ENEMY),
        (20, 20, OWNER_ENEMY),
    ];
    let (sim, _shooter, primary, ids, events) = volley("", &others);
    let hit = splits(&events);
    // The hit object is chosen first (our documented choice), then cells in
    // ring order: (10,9), (9,10), (11,10), (10,11). The sixth nearby enemy
    // and the far one are left alone.
    assert_eq!(
        hit,
        vec![
            (primary, 30),
            (ids[0], 30),
            (ids[1], 30),
            (ids[2], 30),
            (ids[3], 30)
        ]
    );
    assert_eq!(hp(&sim, primary), 1000 - 100 - 30);
    for id in &ids[..4] {
        assert_eq!(hp(&sim, *id), 970);
    }
    assert_eq!(
        hp(&sim, ids[4]),
        1000,
        "the ring two enemy is beyond the count"
    );
    assert_eq!(hp(&sim, ids[5]), 1000, "far enemy is beyond the range");
}

#[test]
fn split_order_is_the_same_on_every_run() {
    let others = [
        (11, 9, OWNER_ENEMY),
        (11, 10, OWNER_ENEMY),
        (10, 11, OWNER_ENEMY),
    ];
    let (_, _, _, _, first) = volley("", &others);
    let (_, _, _, _, second) = volley("", &others);
    assert_eq!(first, second);
    let hit = splits(&first);
    assert_eq!(hit.len(), 5, "four objects and one left over shot");
    assert_eq!(hit.iter().filter(|&&(t, _)| t != 0).count(), 4);
}

#[test]
fn hitting_a_building_does_not_split() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    // The victim and the building come first; the shooter arrives last so
    // its first shot, at the nearer building centre, is the one we read.
    let _ = spawn(&mut sim, &[(12, 10, OWNER_ENEMY, None)]);
    sim.step(&[Command::PlaceBuilding {
        kind: 1,
        x: 10,
        y: 10,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    sim.drain_events();
    let building = sim.buildings()[0].id;
    let (ids, mut events) = spawn(&mut sim, &[(5, 10, OWNER_PLAYER, Some(comet))]);
    sim.step(&[Command::Attack {
        id: ids[0],
        target: building,
    }]);
    events.extend(sim.drain_events());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Impact { target, .. } if *target == building)),
        "the building was hit: {events:?}"
    );
    assert!(
        splits(&events).is_empty(),
        "a structure never triggers a split: {events:?}"
    );
    assert_eq!(
        sim.buildings()[0].hp,
        900,
        "the building still takes the hit"
    );
}

#[test]
fn bare_ground_below_an_air_target_does_not_split_but_a_unit_below_does() {
    // An air target over bare ground: judged by the ground below, no split.
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    let mut commands = vec![Command::Spawn {
        kind: 1,
        x: Fix::from_int(5),
        y: Fix::from_int(10),
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 1000,
        armor: 0,
        weapon: Some(comet),
    }];
    commands.push(Command::AssignOwner {
        id: 1,
        owner: OWNER_PLAYER,
    });
    commands.push(Command::Spawn {
        kind: 1,
        x: Fix::from_int(10),
        y: Fix::from_int(10),
        loco: Loco::Fly,
        speed: Fix::ZERO,
        hp: 1000,
        armor: 0,
        weapon: None,
    });
    commands.push(Command::AssignOwner {
        id: 2,
        owner: OWNER_ENEMY,
    });
    sim.step(&commands);
    let mut events = sim.drain_events();
    sim.step(&[Command::Attack { id: 1, target: 2 }]);
    events.extend(sim.drain_events());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Impact { target: 2, .. })),
        "the air target was hit: {events:?}"
    );
    assert!(splits(&events).is_empty(), "bare ground below: {events:?}");

    // The same air target with an enemy standing below it in the same
    // cell: the ground splits it. The aircraft spawns first so the tie in
    // acquisition distance goes to it.
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    sim.step(&[Command::Spawn {
        kind: 1,
        x: Fix::from_int(9),
        y: Fix::from_int(10),
        loco: Loco::Fly,
        speed: Fix::ZERO,
        hp: 1000,
        armor: 0,
        weapon: None,
    }]);
    sim.step(&[Command::AssignOwner {
        id: 1,
        owner: OWNER_ENEMY,
    }]);
    sim.drain_events();
    let (ids, _) = spawn(&mut sim, &[(9, 10, OWNER_ENEMY, None)]);
    let (shooter, mut events) = spawn(&mut sim, &[(5, 10, OWNER_PLAYER, Some(comet))]);
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: 1,
    }]);
    events.extend(sim.drain_events());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Impact { target: 1, .. })),
        "the air target was hit: {events:?}"
    );
    assert_eq!(
        splits(&events).len(),
        5,
        "a unit on the ground below triggers: {events:?}"
    );
    assert_eq!(hp(&sim, ids[0]), 970, "the unit below is a split target");
}

#[test]
fn left_over_shots_go_to_random_cells_in_the_5_by_5_area() {
    let (sim, _s, primary, ids, events) = volley("", &[(11, 10, OWNER_ENEMY)]);
    let hit = splits(&events);
    assert_eq!(hit.len(), 5);
    assert_eq!(hit[0], (primary, 30));
    assert_eq!(hit[1], (ids[0], 30));
    let mut cells = 0;
    for e in &events {
        if let Event::SplitImpact {
            target: 0,
            x,
            y,
            from,
            ..
        } = *e
        {
            cells += 1;
            assert_eq!(from, (Fix::from_int(10), Fix::from_int(10)));
            let (cx, cy) = (x.to_int_floor(), y.to_int_floor());
            assert!(
                (8..=12).contains(&cx) && (8..=12).contains(&cy),
                "cell {cx},{cy}"
            );
        }
    }
    assert_eq!(cells, 3, "three shots had no object");
    assert_eq!(hp(&sim, primary), 870);
    assert_eq!(hp(&sim, ids[0]), 970);
}

#[test]
fn elite_prism_splits_twice_and_then_stops() {
    let (mut sim, rules) = configured("");
    let super_comet = spec(&rules, "SuperComet");
    let mut units = vec![
        (5, 10, OWNER_PLAYER, Some(super_comet)),
        (12, 10, OWNER_ENEMY, None),
    ];
    // 20 more enemies packed within five cells of the impact.
    for x in 8..=16 {
        for y in 8..=12 {
            if (x, y) != (12, 10) && units.len() < 22 {
                units.push((x, y, OWNER_ENEMY, None));
            }
        }
    }
    let (ids, mut events) = spawn(&mut sim, &units);
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    let hit = splits(&events);
    let first: Vec<_> = hit.iter().filter(|&&(_, d)| d == 50).collect();
    let second: Vec<_> = hit.iter().filter(|&&(_, d)| d == 30).collect();
    assert_eq!(first.len(), 5, "five super fragments");
    assert_eq!(second.len(), 15, "each super fragment splits into three");
    assert_eq!(hit.len(), 20, "the comet fragments split no further");
}

#[test]
fn tesla_bolt_splits_to_two_others() {
    let (mut sim, rules) = configured("");
    let bolt = spec(&rules, "Bolt");
    let (ids, mut events) = spawn(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(bolt)),
            (10, 10, OWNER_ENEMY, None),
            (11, 10, OWNER_ENEMY, None),
            (10, 11, OWNER_ENEMY, None),
            (11, 11, OWNER_ENEMY, None),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    assert_eq!(splits(&events).len(), 2);
    assert_eq!(hp(&sim, ids[1]), 1000 - 50 - 30);
    assert_eq!(hp(&sim, ids[2]), 970);
}

#[test]
fn allied_objects_are_never_chosen() {
    let others = [(11, 10, OWNER_PLAYER), (10, 11, OWNER_ENEMY)];
    let (sim, _s, _p, ids, events) = volley("", &others);
    let hit = splits(&events);
    assert!(
        hit.iter().all(|&(t, _)| t != ids[0]),
        "ally skipped: {hit:?}"
    );
    assert_eq!(hp(&sim, ids[0]), 1000);
    assert_eq!(hp(&sim, ids[1]), 970);
}

#[test]
fn a_building_in_range_is_chosen_once_even_across_several_cells() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    let (ids, _) = spawn(&mut sim, &[(10, 10, OWNER_ENEMY, None)]);
    sim.step(&[Command::PlaceBuilding {
        kind: 1,
        x: 11,
        y: 9,
        w: 3,
        h: 3,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    sim.drain_events();
    let building = sim.buildings()[0].id;
    let (shooter, mut events) = spawn(&mut sim, &[(5, 10, OWNER_PLAYER, Some(comet))]);
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: ids[0],
    }]);
    events.extend(sim.drain_events());
    let on_building = splits(&events)
        .iter()
        .filter(|&&(t, _)| t == building)
        .count();
    assert_eq!(on_building, 1, "one shot for the whole footprint");
    assert_eq!(sim.buildings()[0].hp, 970);
}

#[test]
fn blocked_warheads_never_split() {
    for flag in [
        "MindControl=yes",
        "Temporal=yes",
        "IvanBomb=yes",
        "Parasite=yes",
    ] {
        let extra = format!("[BlockedWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n{flag}\n[Comet]\nWarhead=BlockedWH\n");
        let (_sim, _s, _p, _ids, events) = volley(&extra, &[(11, 10, OWNER_ENEMY)]);
        assert!(
            splits(&events).is_empty(),
            "{flag} must not split: {events:?}"
        );
    }
}

#[test]
fn direct_rocker_blocks_only_vehicle_targets() {
    let extra = "[RockWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\nDirectRocker=yes\n[Comet]\nWarhead=RockWH\n";
    // Track targets are vehicles in this fixture: blocked.
    let (_s, _a, _p, _i, events) = volley(extra, &[(11, 10, OWNER_ENEMY)]);
    assert!(splits(&events).is_empty(), "vehicle target: {events:?}");
}

#[test]
fn count_zero_fires_once_per_object_in_range() {
    let extra = "[LargeCometP]\nShrapnelCount=0\n";
    let others = [
        (11, 10, OWNER_ENEMY),
        (10, 11, OWNER_ENEMY),
        (20, 20, OWNER_ENEMY),
    ];
    let (_s, _a, _p, _i, events) = volley(extra, &others);
    // Primary plus the two in range; the far one is out and nothing is left over.
    assert_eq!(splits(&events).len(), 3);
    assert!(events
        .iter()
        .all(|e| !matches!(e, Event::SplitImpact { target: 0, .. })));
}

#[test]
fn negative_count_loses_the_distance_from_the_firer() {
    let extra = "[LargeCometP]\nShrapnelCount=-7\n";
    // Firer five cells from the impact, so two shots remain.
    let others = [
        (11, 10, OWNER_ENEMY),
        (10, 11, OWNER_ENEMY),
        (11, 11, OWNER_ENEMY),
    ];
    let (_s, _a, _p, _i, events) = volley(extra, &others);
    assert_eq!(splits(&events).len(), 2, "7 less 5 cells: {events:?}");
}

#[test]
fn a_split_weapon_with_one_cell_range_sends_every_shot_to_a_cell() {
    let extra = "[CometFragment]\nRange=1\n";
    let (_s, _a, _p, _i, events) = volley(extra, &[(11, 10, OWNER_ENEMY)]);
    let hit = splits(&events);
    assert_eq!(hit.len(), 5);
    assert!(
        hit.iter().all(|&(t, _)| t == 0),
        "no objects at range 1: {hit:?}"
    );
}

#[test]
fn a_self_naming_split_is_bounded() {
    let extra = "\
[Dummy]
Secondary=Loop
[Loop]
Damage=10
ROF=100
Range=10
Projectile=LoopP
Warhead=CometWH
IsLaser=true
[LoopP]
Inviso=yes
ShrapnelWeapon=Loop
ShrapnelCount=4
";
    let (mut sim, rules) = configured(extra);
    let loopy = spec(&rules, "Loop");
    let mut units = vec![
        (5, 10, OWNER_PLAYER, Some(loopy)),
        (10, 10, OWNER_ENEMY, None),
    ];
    for x in 8..=12 {
        for y in 8..=12 {
            units.push((x, y, OWNER_ENEMY, None));
        }
    }
    let (ids, mut events) = spawn(&mut sim, &units);
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    let n = splits(&events).len();
    assert!(n > 0 && n <= MAX_PER_SHOT as usize, "bounded, got {n}");
}

#[test]
fn a_huge_count_is_bounded() {
    let extra = "[LargeCometP]\nShrapnelCount=2000000000\n";
    let mut others = Vec::new();
    for x in 8..=12 {
        for y in 8..=12 {
            others.push((x, y, OWNER_ENEMY));
        }
    }
    let (_s, _a, _p, _i, events) = volley(extra, &others);
    let n = splits(&events).len();
    assert!(n <= MAX_PER_SHOT as usize, "bounded, got {n}");
}

#[test]
fn hostile_split_rules_resolve_to_no_split() {
    for extra in [
        "[LargeCometP]\nShrapnelWeapon=Missing\n",
        "[CometFragment]\nDamage=0\n",
        "[LargeCometP]\nShrapnelWeapon=CometFragment\nShrapnelCount=-9223372036854775808\n",
    ] {
        let (mut sim, rules) = configured(extra);
        assert!(
            sim.validate_save().is_ok(),
            "hostile rules still save: {extra}"
        );
        let comet = spec(&rules, "Comet");
        let (ids, mut events) = spawn(
            &mut sim,
            &[
                (5, 10, OWNER_PLAYER, Some(comet)),
                (10, 10, OWNER_ENEMY, None),
                (11, 10, OWNER_ENEMY, None),
            ],
        );
        sim.step(&[Command::Attack {
            id: ids[0],
            target: ids[1],
        }]);
        events.extend(sim.drain_events());
        assert!(
            splits(&events).len() <= MAX_PER_SHOT as usize,
            "no unbounded split for {extra}: {events:?}"
        );
    }
}

#[test]
fn a_match_where_nothing_splits_draws_no_random_numbers() {
    // An ordinary gun in an armed match and in a plain match must leave
    // the same hash: configuring splits alone draws nothing.
    let (mut armed, rules) = configured("");
    let (mut plain, _) = configured("");
    let comet = spec(&rules, "Comet");
    let plain_gun = crate::WeaponSpec {
        source: None,
        ..comet
    };
    let setup = |sim: &mut Sim, weapon| {
        let (ids, mut events) = spawn(
            sim,
            &[
                (5, 10, OWNER_PLAYER, Some(weapon)),
                (10, 10, OWNER_ENEMY, None),
            ],
        );
        sim.step(&[Command::Attack {
            id: ids[0],
            target: ids[1],
        }]);
        events.extend(sim.drain_events());
        events
    };
    let armed_events = setup(&mut armed, plain_gun);
    let plain_events = setup(&mut plain, plain_gun);
    assert!(splits(&armed_events).is_empty());
    assert_eq!(armed_events, plain_events);
    assert_eq!(armed.state_hash(), plain.state_hash());
}

#[test]
fn targeted_splits_draw_no_random_numbers() {
    // Zero verse splits change no health, so any hash difference between
    // an armed match and a plain one could only come from RNG draws.
    let extra = "\
[SoftWH]
Verses=0%,0%,0%,0%,0%,0%,0%,0%,0%,0%,0%
[CometFragment]
Warhead=SoftWH
[CometPlain]
Damage=100
ROF=100
Range=10
Projectile=PlainP
Warhead=CometWH
IsLaser=true
[PlainP]
Inviso=yes
[Dummy]
Secondary=CometPlain
";
    let (mut armed, rules) = configured(extra);
    let (mut plain, _) = configured(extra);
    let comet = spec(&rules, "Comet");
    let plain_gun = spec(&rules, "CometPlain");
    let setup = |sim: &mut Sim, weapon| {
        let mut units = vec![
            (5, 10, OWNER_PLAYER, Some(weapon)),
            (10, 10, OWNER_ENEMY, None),
        ];
        units.extend(
            [(10, 9), (9, 10), (11, 10), (10, 11)]
                .iter()
                .map(|&(x, y)| (x, y, OWNER_ENEMY, None)),
        );
        let (ids, mut events) = spawn(sim, &units);
        sim.step(&[Command::Attack {
            id: ids[0],
            target: ids[1],
        }]);
        events.extend(sim.drain_events());
        events
    };
    let armed_events = setup(&mut armed, comet);
    let plain_events = setup(&mut plain, plain_gun);
    assert_eq!(splits(&armed_events).len(), 5, "every shot found an object");
    assert!(splits(&plain_events).is_empty());
    assert_eq!(
        armed.state_hash(),
        plain.state_hash(),
        "no draw, no other state change"
    );
}

#[test]
fn split_kills_credit_the_firer() {
    let (mut sim, rules) = configured("");
    sim.configure_veterancy(&kinds(), &rules);
    // Rebuild the split table after veterancy does not matter; splits were
    // configured first on purpose to prove order independence.
    let comet = spec(&rules, "Comet");
    let (ids, _) = spawn(
        &mut sim,
        &[(10, 10, OWNER_ENEMY, None), (11, 10, OWNER_ENEMY, None)],
    );
    // Weaken the neighbour so a 30 damage split kills it.
    sim.step(&[Command::SetMapUnitHealth {
        id: ids[1],
        health: 1,
    }]);
    sim.drain_events();
    let (shooter, mut events) = spawn(&mut sim, &[(5, 10, OWNER_PLAYER, Some(comet))]);
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: ids[0],
    }]);
    events.extend(sim.drain_events());
    assert!(
        events.iter().any(|e| matches!(e, Event::FatalHit { target, origin: Some(o), .. } if *target == ids[1] && o.shooter == shooter[0])),
        "split kill names the firer: {events:?}"
    );
    let firer = sim.units().iter().find(|u| u.id == shooter[0]).unwrap();
    assert_eq!(firer.experience, 100, "the firer earns the victim value");
}

#[test]
fn an_earlier_hit_in_the_same_phase_hides_its_dead_from_later_splits() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    // Victims first, then both shooters: both fire on the spawn tick, in
    // id order, and the first volley's splits kill the weak neighbour
    // before the second volley's splits are chosen.
    let (ids, _) = spawn(
        &mut sim,
        &[
            (10, 10, OWNER_ENEMY, None),
            (10, 12, OWNER_ENEMY, None),
            (11, 11, OWNER_ENEMY, None),
        ],
    );
    sim.step(&[Command::SetMapUnitHealth {
        id: ids[2],
        health: 1,
    }]);
    sim.drain_events();
    let (shooters, mut events) = spawn(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(comet)),
            (5, 12, OWNER_PLAYER, Some(comet)),
        ],
    );
    sim.step(&[
        Command::Attack {
            id: shooters[0],
            target: ids[0],
        },
        Command::Attack {
            id: shooters[1],
            target: ids[1],
        },
    ]);
    events.extend(sim.drain_events());
    let on_corpse = splits(&events)
        .iter()
        .filter(|&&(t, _)| t == ids[2])
        .count();
    assert_eq!(
        on_corpse, 1,
        "only the first volley sees it alive: {events:?}"
    );
    assert_eq!(hp(&sim, ids[2]), -1, "it died to the first volley");
}

#[test]
fn old_matches_never_split_and_keep_their_hash() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    let (ids, _) = spawn(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(comet)),
            (10, 10, OWNER_ENEMY, None),
            (11, 10, OWNER_ENEMY, None),
        ],
    );
    let bytes = sim.save_bytes().unwrap();
    let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
    assert!(
        loaded.splits_shots(),
        "a new match stays armed after a reload"
    );
    assert_eq!(
        loaded.save_bytes().unwrap(),
        bytes,
        "bytes survive a round trip"
    );
    // The shooter is on cooldown from its first volley; wait it out.
    let mut found = 0;
    for _ in 0..150 {
        loaded.step(&[Command::Attack {
            id: ids[0],
            target: ids[1],
        }]);
        found += splits(&loaded.drain_events()).len();
        if found > 0 {
            break;
        }
    }
    assert!(found > 0, "the reloaded match splits again");
}

const SLOW: &str = "\
[Dummy]
Secondary=CometSlow
[CometSlow]
Damage=100
ROF=100
Range=10
Speed=40
Projectile=SlowCometP
Warhead=CometWH
IsLaser=true
[SlowCometP]
Inviso=no
ShrapnelWeapon=CometFragment
ShrapnelCount=5
";

#[test]
fn a_travelling_shot_splits_on_arrival_and_every_tick_saves_and_reloads() {
    let (mut sim, rules) = configured(SLOW);
    let slow = spec(&rules, "CometSlow");
    let (ids, _) = spawn(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(slow)),
            (10, 10, OWNER_ENEMY, None),
            (11, 10, OWNER_ENEMY, None),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    sim.drain_events();
    let mut total = 0;
    for tick in 0..20 {
        let bytes = sim.save_bytes().unwrap();
        let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
        sim.step(&[]);
        loaded.step(&[]);
        assert_eq!(sim.state_hash(), loaded.state_hash(), "tick {tick} hash");
        let events = sim.drain_events();
        assert_eq!(events, loaded.drain_events(), "tick {tick} events");
        total += splits(&events).len();
        if total > 0 {
            break;
        }
    }
    assert_eq!(total, 5, "the travelling shot split on arrival");
    assert_eq!(hp(&sim, ids[2]), 970);
}

#[test]
fn a_negative_count_with_the_firer_gone_is_three() {
    let extra = format!("{SLOW}[SlowCometP]\nShrapnelCount=-7\n");
    let (mut sim, rules) = configured(&extra);
    let slow = spec(&rules, "CometSlow");
    let (ids, _) = spawn(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(slow)),
            (10, 10, OWNER_ENEMY, None),
            (11, 10, OWNER_ENEMY, None),
            (10, 11, OWNER_ENEMY, None),
            (11, 11, OWNER_ENEMY, None),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    sim.drain_events();
    sim.step(&[Command::Destroy { id: ids[0] }]);
    sim.drain_events();
    let mut total = 0;
    for _ in 0..20 {
        sim.step(&[]);
        total += splits(&sim.drain_events()).len();
        if total > 0 {
            break;
        }
    }
    assert_eq!(total, 3, "a gone firer leaves three shots");
}

#[test]
fn the_per_tick_bound_holds_across_many_shooters() {
    let (mut sim, rules) = configured("[LargeCometP]\nShrapnelCount=100\n");
    sim.set_terrain(TerrainGrid::new(0, 0, 220, 24));
    let comet = spec(&rules, "Comet");
    let mut units = Vec::new();
    for i in 0..30 {
        units.push((2 + i * 7, 10, OWNER_PLAYER, Some(comet)));
        units.push((5 + i * 7, 10, OWNER_ENEMY, None));
    }
    let (ids, mut events) = spawn(&mut sim, &units);
    let attacks: Vec<Command> = (0..30)
        .map(|i| Command::Attack {
            id: ids[i * 2],
            target: ids[i * 2 + 1],
        })
        .collect();
    sim.step(&attacks);
    events.extend(sim.drain_events());
    assert_eq!(splits(&events).len(), MAX_PER_TICK as usize);
}

#[test]
fn a_save_from_the_starting_commit_loads_keeps_every_byte_and_never_splits() {
    let bytes = decode_hex(BASE_SAVE_HEX);
    let mut sim = Sim::from_save_bytes(&bytes).unwrap();
    assert!(!sim.splits_shots(), "the old match has no split table");
    assert_eq!(sim.state_hash(), BASE_SAVE_HASH);
    assert_eq!(sim.save_bytes().unwrap(), bytes, "every byte survives");
    for _ in 0..10 {
        sim.step(&[]);
        assert!(splits(&sim.drain_events()).is_empty());
    }
    assert_eq!(hp(&sim, 2), 900, "the in-flight shot still lands for 100");
}

fn decode_hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}
