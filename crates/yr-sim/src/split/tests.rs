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
fn a_target_that_survives_is_split_onto_again_before_four_others_in_order() {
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
    assert!(n > 0 && n <= 64, "bounded by the per-shot cap, got {n}");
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
    assert!(n <= 64, "bounded by the per-shot cap, got {n}");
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
            splits(&events).len() <= 64,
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
fn new_matches_keep_splitting_after_a_reload() {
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
    assert_eq!(splits(&events).len(), 1024);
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

// --- Review fixes (#1804): each test below failed before its fix. ---

type TypedUnit = (i32, i32, u8, Option<crate::WeaponSpec>, Loco, u16);

fn spawn_typed(sim: &mut Sim, units: &[TypedUnit]) -> (Vec<u32>, Vec<Event>) {
    let mut commands = Vec::new();
    let mut ids = Vec::new();
    for (id, &(x, y, owner, weapon, loco, kind)) in (sim.next_id_peek()..).zip(units) {
        commands.push(Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco,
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

#[test]
fn held_civilian_building_uses_its_controller_not_its_owner() {
    let (mut sim, rules) = configured("");
    sim.configure_garrisons(vec![
        crate::garrison::GarrisonType::Building(2),
        crate::garrison::GarrisonType::Infantry,
        crate::garrison::GarrisonType::Ineligible,
    ]);
    sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 12,
        y: 9,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: crate::OWNER_NEUTRAL,
        role: Role::Combat,
    }]);
    sim.drain_events();
    let building = sim.buildings()[0].id;
    let rifle = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(11),
            y: Fix::from_int(10),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: rifle,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.step(&[Command::EnterBuilding {
        id: rifle,
        building,
    }]);
    for _ in 0..30 {
        if sim.building_controller(&sim.buildings()[0]) == OWNER_PLAYER {
            break;
        }
        sim.step(&[]);
    }
    assert_eq!(
        sim.building_controller(&sim.buildings()[0]),
        OWNER_PLAYER,
        "the rifleman holds the house"
    );
    sim.drain_events();
    let comet = spec(&rules, "Comet");
    let (ids, _) = spawn_typed(&mut sim, &[(10, 10, OWNER_ENEMY, None, Loco::Track, 1)]);
    let (shooter, mut events) = spawn_typed(
        &mut sim,
        &[(5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1)],
    );
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: ids[0],
    }]);
    events.extend(sim.drain_events());
    assert!(
        splits(&events).iter().all(|&(t, _)| t != building),
        "the held house is allied through its controller: {events:?}"
    );
    assert_eq!(sim.buildings()[0].hp, 1000);
}

#[test]
fn aircraft_in_flight_are_not_chosen() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    let (ids, mut events) = spawn_typed(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1),
            (10, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (11, 10, OWNER_ENEMY, None, Loco::Fly, 1),
            (10, 11, OWNER_ENEMY, None, Loco::Track, 1),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    assert!(
        splits(&events).iter().all(|&(t, _)| t != ids[2]),
        "nothing in the air is chosen: {events:?}"
    );
    assert_eq!(hp(&sim, ids[2]), 1000);
    assert_eq!(hp(&sim, ids[3]), 970, "the ground unit is still chosen");
}

#[test]
fn a_unit_on_a_structure_cell_does_not_split() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    sim.step(&[Command::PlaceBuilding {
        kind: 1,
        x: 9,
        y: 9,
        w: 3,
        h: 3,
        hp: 100000,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    sim.drain_events();
    let (ids, mut events) = spawn_typed(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1),
            (10, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (13, 10, OWNER_ENEMY, None, Loco::Track, 1),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Impact { target, .. } if *target == ids[1])),
        "the unit on the footprint was hit: {events:?}"
    );
    assert!(
        splits(&events).is_empty(),
        "the impact point is inside a structure: {events:?}"
    );
}

#[test]
fn a_wall_alone_does_not_split() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    sim.terrain
        .as_mut()
        .unwrap()
        .set_overlay(10, 10, crate::terrain::Overlay::Wall);
    let _ = spawn_typed(&mut sim, &[(11, 10, OWNER_ENEMY, None, Loco::Track, 1)]);
    sim.step(&[Command::Spawn {
        kind: 1,
        x: Fix::from_int(10),
        y: Fix::from_int(10),
        loco: Loco::Fly,
        speed: Fix::ZERO,
        hp: 1000,
        armor: 0,
        weapon: None,
    }]);
    sim.step(&[Command::AssignOwner {
        id: 2,
        owner: OWNER_ENEMY,
    }]);
    sim.drain_events();
    let (shooter, mut events) = spawn_typed(
        &mut sim,
        &[(5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1)],
    );
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: 2,
    }]);
    events.extend(sim.drain_events());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Impact { target: 2, .. })),
        "the aircraft was hit: {events:?}"
    );
    assert!(
        splits(&events).is_empty(),
        "a wall is not a terrain object that splits: {events:?}"
    );
}

#[test]
fn a_missing_count_fires_once_per_object_in_range() {
    let extra = "\
[Dummy]
Secondary=CometNC
[CometNC]
Damage=100
ROF=100
Range=10
Projectile=NoCountP
Warhead=CometWH
IsLaser=true
[NoCountP]
Inviso=yes
ShrapnelWeapon=CometFragment
";
    let (mut sim, rules) = configured(extra);
    let gun = spec(&rules, "CometNC");
    let (ids, mut events) = spawn_typed(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(gun), Loco::Track, 1),
            (10, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (11, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (10, 11, OWNER_ENEMY, None, Loco::Track, 1),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    let hit = splits(&events);
    assert_eq!(hit.len(), 3, "primary plus both neighbours: {hit:?}");
    assert!(
        hit.iter().all(|&(t, _)| t != 0),
        "nothing is left over: {hit:?}"
    );
}

#[test]
fn a_veteran_firers_splits_use_its_rank_damage() {
    let extra = "\
[General]
VeteranCombat=1.1
VeteranRatio=0.05
[SREF]
VeteranAbilities=FIREPOWER
";
    let (mut sim, rules) = configured(extra);
    sim.configure_veterancy(&kinds(), &rules);
    sim.configure_rank_bonuses(&kinds(), &rules);
    let comet = spec(&rules, "Comet");
    let (shooter, _) = spawn_typed(
        &mut sim,
        &[(5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 0)],
    );
    sim.units
        .iter_mut()
        .find(|u| u.id == shooter[0])
        .unwrap()
        .experience = 100;
    // The victims arrive after the rank is set, so the first volley the
    // shooter fires is already a veteran one.
    let (ids, mut events) = spawn_typed(
        &mut sim,
        &[
            (10, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (11, 10, OWNER_ENEMY, None, Loco::Track, 1),
        ],
    );
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: ids[0],
    }]);
    events.extend(sim.drain_events());
    assert!(
        splits(&events).iter().all(|&(_, d)| d == 33),
        "30 at 1.1 firepower: {events:?}"
    );
    assert_eq!(hp(&sim, ids[1]), 967);
}

#[test]
fn split_tables_decide_the_hash_through_block_and_source() {
    const BASE: &str = "\
[SoftWH]
Verses=0%,0%,0%,0%,0%,0%,0%,0%,0%,0%,0%
[CometFragment]
Warhead=SoftWH
[SuperCometFragment]
Warhead=SoftWH
[TeslaFragment]
Warhead=SoftWH
";
    let setup = |extra: &str| {
        let (mut sim, rules) = configured(&format!("{BASE}{extra}"));
        let comet = spec(&rules, "Comet");
        let mut units = vec![
            (5, 10, OWNER_PLAYER, Some(comet)),
            (10, 10, OWNER_ENEMY, None),
        ];
        units.extend(
            [(11, 9), (11, 10), (10, 11), (11, 11)]
                .iter()
                .map(|&(x, y)| (x, y, OWNER_ENEMY, None)),
        );
        let _ = spawn(&mut sim, &units);
        sim.state_hash()
    };
    let plain = setup("");
    let blocked = setup(
        "[BlockedWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\nMindControl=yes\n[Comet]\nWarhead=BlockedWH\n",
    );
    assert_ne!(plain, blocked, "the block flag decides play and the hash");
    // A fragment copy with identical numbers but a different name.
    let renamed = setup(
        "[CometFragment2]\nDamage=30\nROF=100\nRange=3\nProjectile=SmallCometP\nWarhead=SoftWH\nIsLaser=true\n[LargeCometP]\nShrapnelWeapon=CometFragment2\n[Dummy]\nSecondary=CometFragment2\n",
    );
    assert_ne!(plain, renamed, "the split weapon source decides the hash");
}

#[test]
fn saved_tables_the_rules_cannot_make_are_refused() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    let _ = spawn(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(comet)),
            (10, 10, OWNER_ENEMY, None),
        ],
    );
    let bytes = sim.save_bytes().unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    // The elite chain has two generations; three is more than it has.
    let bad_gen = text.replacen("\"generations\":2", "\"generations\":3", 1);
    assert_ne!(bad_gen, text);
    assert!(
        Sim::from_save_bytes(bad_gen.as_bytes()).is_err(),
        "generations past the chain must be refused"
    );
    let bad_count = text.replacen("\"count\":5", "\"count\":1099511627777", 1);
    assert_ne!(bad_count, text);
    assert!(
        Sim::from_save_bytes(bad_count.as_bytes()).is_err(),
        "a count past the loader limit must be refused"
    );
    // A weapon that splits into itself is legal up to the caps.
    let (loopy, _) = configured(
        "[Dummy]\nSecondary=Loop\n[Loop]\nDamage=10\nROF=100\nRange=10\nProjectile=LoopP\nWarhead=CometWH\nIsLaser=true\n[LoopP]\nInviso=yes\nShrapnelWeapon=Loop\nShrapnelCount=4\n",
    );
    let saved = loopy.save_bytes().unwrap();
    assert!(Sim::from_save_bytes(&saved).is_ok());
}

#[test]
fn only_a_shot_that_can_split_carries_its_house() {
    // PlainShell has nothing to split into, and flies beside a shot that has.
    let (mut sim, rules) = configured(&format!(
        "{SLOW}Shell=PlainShell\n[SREF]\nSecondary=Plain\n[Plain]\nDamage=10\nROF=100\nRange=10\nSpeed=40\nProjectile=PlainShell\nWarhead=CometWH\n[PlainShell]\nInviso=no\n"
    ));
    let (slow, plain) = (spec(&rules, "CometSlow"), spec(&rules, "Plain"));
    let (ids, _) = spawn(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(slow)),
            (5, 12, OWNER_PLAYER, Some(plain)),
            (10, 10, OWNER_ENEMY, None),
        ],
    );
    let orders = [ids[0], ids[1]].map(|id| Command::Attack { id, target: ids[2] });
    sim.step(&orders);
    let houses: Vec<_> = sim.projectiles().iter().map(|p| p.house).collect();
    assert_eq!(houses, [Some(OWNER_PLAYER), None]);

    // A save that gives a house to the other shot, or takes it away, is one
    // that no match can write.
    let text = String::from_utf8(sim.save_bytes().unwrap()).unwrap();
    assert!(Sim::from_save_bytes(text.as_bytes()).is_ok());
    let field = format!("\"house\":{OWNER_PLAYER},");
    assert_eq!(text.matches(&field).count(), 1);
    // Another house splits onto other targets, so it is another match.
    let other = text.replace(&field, &format!("\"house\":{OWNER_ENEMY},"));
    let other = Sim::from_save_bytes(other.as_bytes()).unwrap();
    assert_ne!(other.state_hash(), sim.state_hash());
    // So does another weapon that splits.
    let named = |weapon: crate::WeaponSpec| {
        format!(
            "\"origin\":{{\"shooter\":{},\"weapon\":{}",
            ids[0],
            weapon.source.unwrap()
        )
    };
    let other = text.replace(&named(slow), &named(spec(&rules, "Comet")));
    assert_ne!(other, text);
    let other = Sim::from_save_bytes(other.as_bytes()).unwrap();
    assert_ne!(other.state_hash(), sim.state_hash());
    let gone = text.replace(&field, "");
    let owner = format!("\"owner\":{},\"target\"", ids[1]);
    assert_eq!(text.matches(&owner).count(), 1);
    let extra = text.replace(&owner, &format!("\"owner\":{},{field}\"target\"", ids[1]));
    for bad in [gone, extra] {
        assert!(Sim::from_save_bytes(bad.as_bytes()).is_err());
    }
}

#[test]
fn a_gone_firers_own_house_is_still_skipped() {
    let (mut sim, rules) = configured(SLOW);
    let slow = spec(&rules, "CometSlow");
    let (ids, _) = spawn_typed(
        &mut sim,
        &[
            (10, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (11, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (10, 11, OWNER_PLAYER, None, Loco::Track, 1),
        ],
    );
    let (shooter, _) = spawn_typed(
        &mut sim,
        &[(5, 10, OWNER_PLAYER, Some(slow), Loco::Track, 1)],
    );
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: ids[0],
    }]);
    sim.drain_events();
    sim.step(&[Command::Destroy { id: shooter[0] }]);
    sim.drain_events();
    let mut events = Vec::new();
    for _ in 0..20 {
        sim.step(&[]);
        events.extend(sim.drain_events());
        if !splits(&events).is_empty() {
            break;
        }
    }
    assert!(
        !splits(&events).is_empty(),
        "the shot still splits: {events:?}"
    );
    assert!(
        splits(&events).iter().all(|&(t, _)| t != ids[2]),
        "the firer's own house is skipped after its death: {events:?}"
    );
    assert_eq!(hp(&sim, ids[2]), 1000);
}

#[test]
fn the_range_edge_is_inside_and_one_lepton_past_is_outside() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    let (ids, _) = spawn_typed(
        &mut sim,
        &[
            (10, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (13, 10, OWNER_ENEMY, None, Loco::Track, 1),
        ],
    );
    // One lepton past the three cell edge.
    let past = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(13) + Fix::from_raw(1),
            y: Fix::from_int(10),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: past,
            owner: OWNER_ENEMY,
        },
    ]);
    sim.drain_events();
    let (shooter, mut events) = spawn_typed(
        &mut sim,
        &[(5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1)],
    );
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: ids[0],
    }]);
    events.extend(sim.drain_events());
    let hit = splits(&events);
    assert!(
        hit.iter().any(|&(t, _)| t == ids[1]),
        "the edge is inside: {hit:?}"
    );
    assert!(
        hit.iter().all(|&(t, _)| t != past),
        "one lepton past is outside: {hit:?}"
    );
}

#[test]
fn order_inside_a_ring_is_row_then_column_and_low_id_in_a_cell() {
    // (11,9) precedes (9,10) in the same ring because its row is earlier;
    // two units in one cell go by id.
    let others = [
        (11, 10, OWNER_ENEMY),
        (10, 9, OWNER_ENEMY),
        (11, 11, OWNER_ENEMY),
        (11, 11, OWNER_ENEMY),
    ];
    let (_s, _a, primary, ids, events) = volley("", &others);
    let hit: Vec<u32> = splits(&events).into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        hit,
        vec![primary, ids[1], ids[0], ids[2], ids[3]],
        "{hit:?}"
    );
}

#[test]
fn a_structure_is_measured_from_its_nearest_cell_not_its_middle() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    let (ids, _) = spawn_typed(&mut sim, &[(10, 10, OWNER_ENEMY, None, Loco::Track, 1)]);
    sim.step(&[Command::PlaceBuilding {
        kind: 1,
        x: 12,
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
    let (shooter, mut events) = spawn_typed(
        &mut sim,
        &[(5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1)],
    );
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: ids[0],
    }]);
    events.extend(sim.drain_events());
    assert!(
        splits(&events).iter().any(|&(t, _)| t == building),
        "the nearest cell is in range though the middle is not: {events:?}"
    );
    assert_eq!(sim.buildings()[0].hp, 970);
}

#[test]
fn a_killing_hit_splits_onto_five_others_once_each_in_order() {
    let (mut sim, rules) = configured("");
    let comet = spec(&rules, "Comet");
    let (ids, _) = spawn_typed(
        &mut sim,
        &[
            (10, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (11, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (11, 11, OWNER_ENEMY, None, Loco::Track, 1),
            (10, 11, OWNER_ENEMY, None, Loco::Track, 1),
            (12, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (10, 9, OWNER_ENEMY, None, Loco::Track, 1),
            (12, 12, OWNER_ENEMY, None, Loco::Track, 1),
        ],
    );
    sim.step(&[Command::SetMapUnitHealth {
        id: ids[0],
        health: 1,
    }]);
    sim.drain_events();
    let (shooter, mut events) = spawn_typed(
        &mut sim,
        &[(5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1)],
    );
    sim.step(&[Command::Attack {
        id: shooter[0],
        target: ids[0],
    }]);
    events.extend(sim.drain_events());
    // The dead target is not taken again, so five others are hit once each,
    // ring by ring and row by row. The furthest of the six is left alone.
    let order = [ids[5], ids[1], ids[3], ids[2], ids[4]];
    assert_eq!(splits(&events), order.map(|id| (id, 30)), "{events:?}");
    let health: Vec<_> = ids[1..].iter().map(|&id| hp(&sim, id)).collect();
    assert_eq!(health, [970, 970, 970, 970, 970, 1000]);
}

#[test]
fn every_blocking_flag_stops_a_split_and_direct_rocker_only_stops_vehicles() {
    for flag in [
        "MindControl=yes",
        "IvanBomb=yes",
        "BombDisarm=yes",
        "ElectricAssault=yes",
        "DirectRocker=yes",
        "Parasite=yes",
        "Temporal=yes",
        "IsLocomotor=yes",
        "Airstrike=yes",
        "MakesDisguise=yes",
        "NukeMaker=yes",
    ] {
        let extra = format!("[BlockedWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n{flag}\n[Comet]\nWarhead=BlockedWH\n");
        let (_s, _a, _p, _i, events) = volley(&extra, &[(11, 10, OWNER_ENEMY)]);
        assert!(
            splits(&events).is_empty(),
            "{flag} on a vehicle: {events:?}"
        );
    }
    // The same warhead against infantry splits: DirectRocker is vehicles only.
    let extra = "[RockWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\nDirectRocker=yes\n[Comet]\nWarhead=RockWH\n";
    let (mut sim, rules) = configured(extra);
    let comet = spec(&rules, "Comet");
    let (ids, mut events) = spawn_typed(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1),
            (10, 10, OWNER_ENEMY, None, Loco::Foot, 1),
            (11, 10, OWNER_ENEMY, None, Loco::Track, 1),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    assert_eq!(
        splits(&events).len(),
        5,
        "infantry ignores DirectRocker: {events:?}"
    );
}

#[test]
fn negative_count_uses_the_larger_of_the_two_axis_distances() {
    let extra = "[LargeCometP]\nShrapnelCount=-11\n";
    // Firer at (5,6), impact at (10,10): axes 5 and 4, larger 5, so 6
    // shots remain. The smaller distance or the straight line give 5 or 7.
    let (mut sim, rules) = configured(extra);
    let comet = spec(&rules, "Comet");
    let mut units = vec![
        (5, 6, OWNER_PLAYER, Some(comet)),
        (10, 10, OWNER_ENEMY, None),
    ];
    units.extend(
        [(11, 9), (11, 10), (11, 11), (10, 11), (12, 10), (12, 11)]
            .iter()
            .map(|&(x, y)| (x, y, OWNER_ENEMY, None)),
    );
    let (ids, mut events) = spawn(&mut sim, &units);
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    assert_eq!(splits(&events).len(), 6, "{events:?}");
}

#[test]
fn left_over_cells_are_not_always_the_middle_one() {
    let (_s, _a, _p, _i, events) = volley("", &[(11, 10, OWNER_ENEMY)]);
    let mut cells = std::collections::BTreeSet::new();
    for e in &events {
        if let Event::SplitImpact {
            target: 0, x, y, ..
        } = *e
        {
            cells.insert((x.to_int_floor(), y.to_int_floor()));
        }
    }
    assert!(cells.len() > 1, "drawn cells vary: {cells:?}");
}

#[test]
fn the_second_generation_starts_at_the_first_split_target() {
    let (mut sim, rules) = configured("");
    let super_comet = spec(&rules, "SuperComet");
    // Primary at (12,10). One enemy east at (16,10) is a first generation
    // target; one more at (19,10) is three cells from it but seven from
    // the impact, so only the second generation can reach it.
    let (ids, mut events) = spawn_typed(
        &mut sim,
        &[
            (5, 10, OWNER_PLAYER, Some(super_comet), Loco::Track, 1),
            (12, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (16, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (19, 10, OWNER_ENEMY, None, Loco::Track, 1),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    events.extend(sim.drain_events());
    assert_eq!(
        hp(&sim, ids[2]),
        1000 - 50 - 30,
        "first generation, then its own: {events:?}"
    );
    assert_eq!(
        hp(&sim, ids[3]),
        1000 - 30,
        "second generation from (16,10): {events:?}"
    );
}

#[test]
fn alternating_splits_stop_at_the_generation_cap() {
    let extra = "\
[Dummy]
Secondary=Ping
[Ping]
Damage=10
ROF=100
Range=10
Projectile=PingP
Warhead=CometWH
IsLaser=true
[Pong]
Damage=20
ROF=100
Range=10
Projectile=PongP
Warhead=CometWH
IsLaser=true
[PingP]
Inviso=yes
ShrapnelWeapon=Pong
ShrapnelCount=2
[PongP]
Inviso=yes
ShrapnelWeapon=Ping
ShrapnelCount=2
";
    let (mut sim, rules) = configured(extra);
    let ping = spec(&rules, "Ping");
    let mut units = vec![
        (5, 10, OWNER_PLAYER, Some(ping)),
        (10, 10, OWNER_ENEMY, None),
    ];
    for x in 8..=12 {
        for y in 8..=12 {
            if (x, y) != (10, 10) {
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
    // Four generations of two: 2 + 4 + 8 + 16, then the cap stops it.
    assert_eq!(splits(&events).len(), 30, "{events:?}");
}

#[test]
fn both_firing_phases_share_one_tick_cap() {
    let extra =
        format!("{SLOW}[LargeCometP]\nShrapnelCount=100\n[SlowCometP]\nShrapnelCount=100\n");
    let (mut sim, rules) = configured(&extra);
    let slow = spec(&rules, "CometSlow");
    let comet = spec(&rules, "Comet");
    // The slow shot leaves on the spawn tick and needs eight moves; the
    // horde spawns six steps later so it fires on the landing tick.
    let (pair, _) = spawn_typed(
        &mut sim,
        &[
            (30, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (25, 10, OWNER_PLAYER, Some(slow), Loco::Track, 1),
        ],
    );
    let _ = pair;
    for _ in 0..6 {
        sim.step(&[]);
        sim.drain_events();
    }
    assert_eq!(sim.projectiles().len(), 1, "the slow shot is still flying");
    sim.set_terrain(TerrainGrid::new(0, 0, 220, 24));
    let mut units = Vec::new();
    for i in 0..30 {
        units.push((2 + i * 7, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1));
        units.push((5 + i * 7, 10, OWNER_ENEMY, None, Loco::Track, 1));
    }
    let (_ids, events) = spawn_typed(&mut sim, &units);
    assert_eq!(
        splits(&events).len(),
        1024,
        "one cap for the whole tick: {}",
        splits(&events).len()
    );
}

#[test]
fn a_shielded_building_is_chosen_but_not_hurt() {
    let extra = "\
[BuildingTypes]
0=Lab
1=House
2=Plant
[Lab]
SuperWeapon=Shield
[Shield]
Type=ForceShield
RechargeTime=1
IsPowered=true
[General]
ForceShieldRadius=2
ForceShieldDuration=30
ForceShieldBlackoutDuration=4
";
    let (mut sim, rules) = configured(extra);
    let kinds3: Vec<String> = ["Lab", "House", "Plant"]
        .into_iter()
        .map(str::to_string)
        .collect();
    sim.configure_force_shield(&kinds3, &rules);
    let place =
        |kind: u16, x: u16, y: u16, hp: i64, power: i64, owner: u8| Command::PlaceBuilding {
            kind,
            x,
            y,
            w: 1,
            h: 1,
            hp,
            armor: 0,
            power,
            owner,
            role: Role::Combat,
        };
    sim.step(&[
        place(2, 3, 3, 1000, 100, OWNER_ENEMY),
        place(0, 4, 4, 400, -50, OWNER_ENEMY),
        place(1, 12, 10, 1000, 0, OWNER_ENEMY),
    ]);
    sim.drain_events();
    let house = sim.buildings()[2].id;
    for _ in 0..900 {
        if sim.force_shield_ready(OWNER_ENEMY) {
            break;
        }
        sim.step(&[]);
    }
    assert!(sim.force_shield_ready(OWNER_ENEMY));
    sim.step(&[Command::FireForceShield {
        owner: OWNER_ENEMY,
        x: 12,
        y: 10,
    }]);
    sim.drain_events();
    let comet = spec(&rules, "Comet");
    let (ids, mut events) = spawn_typed(
        &mut sim,
        &[
            (14, 10, OWNER_ENEMY, None, Loco::Track, 1),
            (20, 10, OWNER_PLAYER, Some(comet), Loco::Track, 1),
        ],
    );
    sim.step(&[Command::Attack {
        id: ids[1],
        target: ids[0],
    }]);
    events.extend(sim.drain_events());
    assert!(
        splits(&events).iter().any(|&(t, _)| t == house),
        "the shielded house was chosen: {events:?}"
    );
    assert_eq!(sim.buildings()[2].hp, 1000, "the shield took the split");
}
