//! Planes together with ground fire and with what climbs into them.
use super::*;
use crate::garrison::centre;

const DRONE: u16 = 8;

/// One tick of the match and of a copy loaded from its save.
fn step(sim: &mut Sim, commands: &[Command]) -> Vec<Event> {
    let mut copy = roundtrip(sim);
    copy.step(commands);
    sim.step(commands);
    assert_eq!(copy.state_hash(), sim.state_hash());
    sim.drain_events()
}

fn plane(sim: &Sim, id: u32) -> &Unit {
    sim.ground_unit(id).expect("the plane is gone")
}

fn phase(sim: &Sim, id: u32) -> FlightPhase {
    plane(sim, id).flight().unwrap().phase
}

fn ammo(sim: &Sim, id: u32) -> u16 {
    plane(sim, id).flight().unwrap().ammo
}

fn to(id: u32, cell: (u16, u16)) -> Command {
    let (x, y) = centre(cell);
    Command::Move { id, x, y }
}

#[test]
fn a_harrier_bombs_bare_ground_and_comes_home() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let point = centre((26, 10));
    let order = Command::AttackGround {
        id: orca,
        x: point.0,
        y: point.1,
    };
    // Matches from before ground fire keep it on its pad.
    sim.step(&[order]);
    assert_eq!(plane(&sim, orca).attack_ground, None);
    sim.enable_ground_fire();
    let witness = sim.spawn_owned(
        TANK,
        &UnitSpec {
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 4,
            weapon: None,
            role: Role::Combat,
        },
        (26, 11),
        OWNER_ENEMY,
    );

    let mut events = step(&mut sim, &[order]);
    let (mut flew, mut landed) = (false, false);
    for _ in 0..400 {
        events.extend(step(&mut sim, &[]));
        flew |= plane(&sim, orca).is_airborne();
        landed = flew && plane(&sim, orca).is_docked();
        if landed {
            break;
        }
        if ammo(&sim, orca) == 0 {
            assert!(!sim.can_attack_ground(plane(&sim, orca), point));
        }
    }
    assert!(landed, "it must come home, but is {:?}", phase(&sim, orca));
    let shots = (events.iter())
        .filter(|e| matches!(e, Event::Fired { shooter, target: 0, .. } if *shooter == orca));
    assert_eq!(shots.count(), 1, "one missile, one shot");
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Impact { target: 0, x, y, .. } if (*x, *y) == point
    )));
    assert!(plane(&sim, witness).hp < 1000, "the blast reached the tank");

    // With nothing to fire it stays, and once it has reloaded it goes again.
    step(&mut sim, &[order]);
    assert_eq!(plane(&sim, orca).attack_ground, None);
    while ammo(&sim, orca) == 0 {
        sim.step(&[]);
    }
    step(&mut sim, &[order]);
    assert_eq!(plane(&sim, orca).attack_ground, Some(point));
    // Stopped on the way, it circles and takes the same order again.
    for _ in 0..30 {
        step(&mut sim, &[]);
    }
    step(&mut sim, &[Command::Stop { id: orca }]);
    assert!(matches!(phase(&sim, orca), FlightPhase::Circling { .. }));
    step(&mut sim, &[order]);
    assert!(matches!(phase(&sim, orca), FlightPhase::Airborne));
    for _ in 0..100 {
        step(&mut sim, &[]);
    }
    assert_eq!(ammo(&sim, orca), 0, "it dropped the second one too");
}

fn with_drones() -> (Sim, Rules) {
    let rules = air_rules(
        "[VehicleTypes]\n2=DRON\n\
         [DRON]\nStrength=100\nArmor=special_1\nSpeed=10\nPrimary=Jump\nParasiteable=no\n\
         [Jump]\nDamage=30\nROF=20\nRange=1.83\nProjectile=Hop\nSpeed=30\nWarhead=Worm\n\
         LimboLaunch=yes\n\
         [Hop]\nAA=no\nAG=yes\n\
         [Worm]\nParasite=yes\nVerses=100%,100%,100%,100%,100%,100%,0%,0%,0%,0%,0%\n",
        "",
    );
    let mut sim = flat_sim(&rules);
    let mut kinds = kinds();
    kinds.push("DRON".into());
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_parasites(&kinds, &rules);
    (sim, rules)
}

fn drone(sim: &mut Sim, rules: &Rules, cell: (u16, u16)) -> u32 {
    sim.spawn_owned(
        DRONE,
        &UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 9,
            weapon: WeaponSpec::from_rules(rules, "Jump"),
            role: Role::Combat,
        },
        cell,
        OWNER_ENEMY,
    )
}

#[test]
fn a_drone_climbs_into_a_parked_plane_and_goes_down_with_it() {
    let (mut sim, rules) = with_drones();
    place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let bot = drone(&mut sim, &rules, (7, 7));
    let prey = Command::Attack {
        id: bot,
        target: orca,
    };
    step(&mut sim, &[prey]);
    for _ in 0..60 {
        if sim.parasite_in(orca) == Some(bot) {
            break;
        }
        step(&mut sim, &[]);
    }
    assert_eq!(sim.parasite_in(orca), Some(bot), "a parked plane is prey");
    step(&mut sim, &[to(orca, (30, 10))]);
    let mut events = Vec::new();
    let mut bitten_in_the_air = false;
    for _ in 0..300 {
        let before = plane(&sim, orca).hp;
        events.extend(step(&mut sim, &[]));
        let Some(u) = sim.ground_unit(orca) else {
            break;
        };
        bitten_in_the_air |= u.is_airborne() && u.hp < before;
        if u.is_falling() {
            assert_eq!(sim.parasite_in(orca), None);
        }
    }
    assert!(bitten_in_the_air, "it bites on during the flight");
    assert!(sim.ground_unit(orca).is_none(), "the plane came down");
    for id in [orca, bot] {
        let deaths = (events.iter()).filter(|e| matches!(e, Event::Died { id: d } if *d == id));
        assert_eq!(deaths.count(), 1, "unit {id} dies once");
    }
    assert_eq!(sim.parasite_units().count(), 0);
}

#[test]
fn a_drone_gives_up_on_a_plane_that_takes_off() {
    let (mut sim, rules) = with_drones();
    place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let bot = drone(&mut sim, &rules, (20, 20));
    let prey = Command::Attack {
        id: bot,
        target: orca,
    };
    step(&mut sim, &[prey]);
    assert_eq!(sim.ground_unit(bot).unwrap().attack, Some(orca));
    step(&mut sim, &[to(orca, (30, 10))]);
    for _ in 0..3 {
        step(&mut sim, &[]);
    }
    assert!(plane(&sim, orca).is_airborne());
    assert_eq!(sim.ground_unit(bot).unwrap().attack, None);
    assert!(!sim.can_attack_target(sim.ground_unit(bot).unwrap(), orca));
}

#[test]
fn lost_airfield_crashes_idle_armed_plane_at_once() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    step(&mut sim, &[to(orca, (26, 10))]);
    for _ in 0..300 {
        step(&mut sim, &[]);
        if matches!(phase(&sim, orca), FlightPhase::Circling { .. }) {
            break;
        }
    }
    assert!(matches!(phase(&sim, orca), FlightPhase::Circling { .. }));
    assert_eq!(ammo(&sim, orca), 1);
    step(&mut sim, &[Command::Destroy { id: pad }]);
    assert!(
        plane(&sim, orca).is_falling(),
        "armed idle plane without an airfield must crash at once"
    );
    for _ in 0..60 {
        step(&mut sim, &[]);
        if sim.ground_unit(orca).is_none() {
            return;
        }
    }
    panic!(
        "armed idle plane without an airfield stayed {:?}",
        phase(&sim, orca)
    );
}

#[test]
fn move_order_finishes_then_crashes_without_airfield() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let goal = centre((34, 34));
    step(&mut sim, &[to(orca, (34, 34))]);
    for _ in 0..30 {
        step(&mut sim, &[]);
    }
    assert!(plane(&sim, orca).is_airborne());
    step(&mut sim, &[Command::Destroy { id: pad }]);
    assert!(
        !plane(&sim, orca).is_falling(),
        "plane with an active move order must finish it before crashing"
    );
    let mut fell_near_goal = false;
    for _ in 0..400 {
        step(&mut sim, &[]);
        if let Some(u) = sim.ground_unit(orca) {
            if u.is_falling() && !fell_near_goal {
                let dx = (u.x - goal.0).raw().abs();
                let dy = (u.y - goal.1).raw().abs();
                assert!(
                    dx.max(dy) <= 256,
                    "plane must finish move near goal before falling; dx={dx}, dy={dy}"
                );
                fell_near_goal = true;
            }
        } else {
            assert!(fell_near_goal, "must enter falling after reaching goal");
            return;
        }
    }
    panic!(
        "plane whose move order ended without an airfield stayed {:?}",
        phase(&sim, orca)
    );
}

#[test]
fn full_airfield_crashes_homeless_planes_and_awards_last_pad_to_lower_id() {
    let rules = air_rules("", "");

    // 1. Selling an airfield when the only surviving airfield is full destroys
    // both armed and empty evicted planes instead of letting them circle forever.
    for empty_evicted in [false, true] {
        let mut sim = flat_sim(&rules);
        let keep = place_airfield(&mut sim, 20, 10, OWNER_PLAYER);
        let sold = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
        let mut planes = Vec::new();
        for _ in 0..5 {
            planes.push(build_aircraft(&mut sim, &rules, ORCA, "ORCA"));
        }
        let evicted = planes[4];
        assert_eq!(
            phase(&sim, evicted),
            FlightPhase::Docked { pad: sold, slot: 0 }
        );
        if empty_evicted {
            sim.units
                .iter_mut()
                .find(|u| u.id == evicted)
                .unwrap()
                .flight
                .as_deref_mut()
                .unwrap()
                .ammo = 0;
        }
        // Keep one plane on `keep` airborne to confirm a full airfield never
        // crashes a plane that already holds its own reserved pad.
        let keep_flyer = planes[0];
        step(&mut sim, &[to(keep_flyer, (28, 18))]);
        for _ in 0..40 {
            step(&mut sim, &[]);
        }
        step(
            &mut sim,
            &[Command::Sell {
                id: sold,
                cost: 1000,
                percent: Decimal::HALF,
            }],
        );
        assert!(
            sim.ground_unit(evicted).is_none(),
            "evicted plane (empty={empty_evicted}) with no free dock must not survive"
        );
        // The plane that already owned a dock on the full airfield keeps its pad and lands safely.
        assert!(
            !plane(&sim, keep_flyer).is_falling(),
            "plane with its own reserved dock on a full airfield must not crash"
        );
        step(
            &mut sim,
            &[Command::EnterBuilding {
                id: keep_flyer,
                building: keep,
            }],
        );
        let mut landed = false;
        for _ in 0..250 {
            step(&mut sim, &[]);
            if phase(&sim, keep_flyer) == (FlightPhase::Docked { pad: keep, slot: 0 }) {
                landed = true;
                break;
            }
        }
        assert!(
            landed,
            "plane must land on its own reserved slot even when all 4 docks are full"
        );
    }

    // 2. Two airborne planes lose their airfield when only one free dock remains
    // on another airfield: the plane with the lower id claims it, and the higher id crashes.
    let mut sim = flat_sim(&rules);
    let keep = place_airfield(&mut sim, 20, 10, OWNER_PLAYER);
    let doomed = place_airfield(&mut sim, 8, 10, OWNER_PLAYER);
    // Fill 3 of 4 slots on `keep`, leaving slot 3 free.
    for _ in 0..3 {
        let p = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
        assert_eq!(plane(&sim, p).docked_pad(), Some(keep));
    }
    // Build 2 planes directly on `doomed` so low_id < high_id.
    let low_id = sim
        .spawn_docked(OWNER_PLAYER, ORCA, &orca_spec(&rules, "ORCA"), doomed)
        .unwrap();
    let high_id = sim
        .spawn_docked(OWNER_PLAYER, ORCA, &orca_spec(&rules, "ORCA"), doomed)
        .unwrap();
    assert!(low_id < high_id);
    step(&mut sim, &[to(low_id, (26, 20)), to(high_id, (28, 22))]);
    for _ in 0..30 {
        step(&mut sim, &[]);
    }
    assert!(plane(&sim, low_id).is_airborne() && plane(&sim, high_id).is_airborne());
    step(&mut sim, &[Command::Destroy { id: doomed }]);
    assert_eq!(
        plane(&sim, low_id).flight().unwrap().home,
        Some((keep, 3)),
        "lower id plane must claim the single remaining free pad"
    );
    assert_eq!(
        plane(&sim, high_id).flight().unwrap().home,
        None,
        "higher id plane has no free pad left"
    );
    // Let both finish their move orders: low_id survives and returns; high_id crashes.
    let mut high_gone = false;
    for _ in 0..400 {
        step(&mut sim, &[]);
        if sim.ground_unit(high_id).is_none() {
            high_gone = true;
            break;
        }
    }
    assert!(high_gone, "higher id plane without a free pad must crash");
    assert!(
        sim.ground_unit(low_id).is_some() && !plane(&sim, low_id).is_falling(),
        "lower id plane that claimed the last free pad must survive"
    );
    step(
        &mut sim,
        &[Command::EnterBuilding {
            id: low_id,
            building: keep,
        }],
    );
    for _ in 0..250 {
        step(&mut sim, &[]);
        if phase(&sim, low_id) == (FlightPhase::Docked { pad: keep, slot: 3 }) {
            return;
        }
    }
    panic!("lower id plane never landed on its claimed slot");
}

#[test]
fn returning_plane_lands_near_every_map_edge() {
    let rules = air_rules("", "");
    let mut failures = Vec::new();
    for &pad_at in &[(0u16, 0u16), (0, 37), (37, 0), (37, 37)] {
        for &(ox, oy, facing) in &[
            (0, 300, 128u8),
            (0, 300, 136),
            (0, -300, 0),
            (0, -300, 8),
            (300, 0, 64),
            (300, 0, 72),
            (-300, 0, 192),
            (-300, 0, 200),
            (300, 300, 128),
            (300, 300, 136),
            (-300, 300, 128),
            (300, -300, 0),
        ] {
            let mut sim = flat_sim(&rules);
            let pad = place_airfield(&mut sim, pad_at.0, pad_at.1, OWNER_PLAYER);
            let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
            let b = sim.buildings.iter().find(|b| b.id == pad).unwrap().clone();
            let spec = sim.air.pads.get(&b.kind).unwrap();
            let dock = pad_point(&b, spec, 0);
            let x = dock.0 + Fix::from_raw(ox);
            let y = dock.1 + Fix::from_raw(oy);
            if x.raw() < 0 || y.raw() < 0 || x.raw() >= 40 * 256 || y.raw() >= 40 * 256 {
                continue;
            }
            {
                let u = sim.units.iter_mut().find(|u| u.id == orca).unwrap();
                u.x = x;
                u.y = y;
                u.facing = facing;
                let f = u.flight.as_deref_mut().unwrap();
                f.altitude = 1500;
                f.phase = FlightPhase::Airborne;
            }
            sim.step(&[Command::EnterBuilding {
                id: orca,
                building: pad,
            }]);
            let mut landed = false;
            for _ in 0..900 {
                sim.step(&[]);
                if matches!(phase(&sim, orca), FlightPhase::Docked { .. }) {
                    landed = true;
                    break;
                }
            }
            if !landed {
                failures.push((pad_at, ox, oy, facing, phase(&sim, orca)));
            }
        }
    }
    assert!(failures.is_empty(), "failed to land: {failures:?}");
}

#[test]
fn save_roundtrip_every_tick_when_airfield_lost_during_attack() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let tank = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(36) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 5000,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_ENEMY,
        },
    ]);
    step(
        &mut sim,
        &[Command::Attack {
            id: orca,
            target: tank,
        }],
    );
    for _ in 0..30 {
        step(&mut sim, &[]);
    }
    assert!(plane(&sim, orca).is_airborne());
    step(&mut sim, &[Command::Destroy { id: pad }]);
    let mut gone = false;
    for _ in 0..400 {
        step(&mut sim, &[]);
        if sim.ground_unit(orca).is_none() {
            gone = true;
            break;
        }
    }
    assert!(
        gone,
        "attack plane must crash after unloading, still {:?}",
        phase(&sim, orca)
    );
}

#[test]
fn save_roundtrip_every_tick_when_airfield_lost_while_returning() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    step(&mut sim, &[to(orca, (22, 14))]);
    for _ in 0..25 {
        step(&mut sim, &[]);
    }
    step(
        &mut sim,
        &[Command::EnterBuilding {
            id: orca,
            building: pad,
        }],
    );
    step(&mut sim, &[]);
    step(&mut sim, &[Command::Destroy { id: pad }]);
    assert!(plane(&sim, orca).is_falling());
    for _ in 0..60 {
        step(&mut sim, &[]);
        if sim.ground_unit(orca).is_none() {
            return;
        }
    }
    panic!("returning plane never crashed");
}

#[test]
fn save_roundtrip_every_tick_when_dock_captured_during_return() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let enemy_pad1 = place_airfield(&mut sim, 10, 10, OWNER_ENEMY);
    let enemy_pad2 = place_airfield(&mut sim, 20, 10, OWNER_ENEMY);
    let plane_id = sim
        .spawn_docked(OWNER_ENEMY, ORCA, &orca_spec(&rules, "ORCA"), enemy_pad1)
        .unwrap();
    step(&mut sim, &[to(plane_id, (15, 18))]);
    for _ in 0..20 {
        step(&mut sim, &[]);
    }
    assert!(plane(&sim, plane_id).is_airborne());
    step(
        &mut sim,
        &[Command::EnterBuilding {
            id: plane_id,
            building: enemy_pad1,
        }],
    );
    step(&mut sim, &[]);
    let engi = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: ENGI,
            x: Fix::from_int(9) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 75,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: engi,
            owner: OWNER_PLAYER,
        },
    ]);
    step(
        &mut sim,
        &[Command::Engineer {
            id: engi,
            building: enemy_pad1,
            action: crate::EngineerAction::Capture,
        }],
    );
    for _ in 0..60 {
        step(&mut sim, &[]);
        if sim
            .buildings()
            .iter()
            .find(|b| b.id == enemy_pad1)
            .unwrap()
            .owner
            == OWNER_PLAYER
        {
            break;
        }
    }
    assert_eq!(
        sim.buildings()
            .iter()
            .find(|b| b.id == enemy_pad1)
            .unwrap()
            .owner,
        OWNER_PLAYER
    );
    assert_eq!(plane(&sim, plane_id).owner, OWNER_ENEMY);
    assert_eq!(
        plane(&sim, plane_id).flight().unwrap().home,
        Some((enemy_pad2, 0))
    );
    for _ in 0..200 {
        step(&mut sim, &[]);
        if matches!(phase(&sim, plane_id), FlightPhase::Docked { .. }) {
            break;
        }
    }
    assert_eq!(
        phase(&sim, plane_id),
        FlightPhase::Docked {
            pad: enemy_pad2,
            slot: 0
        }
    );
}

#[test]
fn save_roundtrip_every_tick_producing_plane_while_another_is_away() {
    let rules = air_rules("[GAAIRC]\nNumberOfDocks=1\n", "");
    let mut sim = flat_sim(&rules);
    let pad1 = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let pad2 = place_airfield(&mut sim, 16, 10, OWNER_PLAYER);
    let away = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    step(&mut sim, &[to(away, (30, 20))]);
    for _ in 0..20 {
        step(&mut sim, &[]);
    }
    assert!(plane(&sim, away).is_airborne());
    let before = sim.units().len();
    sim.step(&[Command::Produce {
        factory: Factory::Aircraft,
        kind: ORCA,
        product: Product::Unit(orca_spec(&rules, "ORCA")),
        cost: 100,
        ticks: 2,
    }]);
    let mut built = None;
    for _ in 0..20 {
        step(&mut sim, &[]);
        if sim.units().len() > before {
            built = Some(sim.units().last().unwrap().id);
            break;
        }
    }
    let built = built.expect("second plane must build on the other pad while the first is away");
    assert_eq!(
        phase(&sim, built),
        FlightPhase::Docked { pad: pad2, slot: 0 }
    );
    assert_eq!(plane(&sim, built).flight().unwrap().home, Some((pad2, 0)));
    let _ = pad1;
}

#[test]
fn parked_plane_killed_by_cannon_or_pad_sale_does_not_fire_crash_weapon() {
    let rules = air_rules("", "");
    // Death on its dock by ground cannon damage.
    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let pos = {
        let u = plane(&sim, orca);
        (u.x, u.y)
    };
    let victim = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: pos.0,
            y: pos.1,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: victim,
            owner: OWNER_ENEMY,
        },
    ]);
    let cannon = WeaponSpec::from_rules(&rules, "Cannon");
    let killer = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(15) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: cannon,
        },
        Command::AssignOwner {
            id: killer,
            owner: OWNER_ENEMY,
        },
    ]);
    step(
        &mut sim,
        &[Command::Attack {
            id: killer,
            target: orca,
        }],
    );
    for _ in 0..120 {
        step(&mut sim, &[]);
        if sim.ground_unit(orca).is_none() {
            break;
        }
    }
    assert!(
        sim.ground_unit(orca).is_none(),
        "cannon must kill parked plane"
    );
    assert_eq!(
        sim.ground_unit(victim).unwrap().hp,
        300,
        "docked plane killed by damage must not fire its Maverick blast"
    );

    // Death with the last airfield sold.
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let pos = {
        let u = plane(&sim, orca);
        (u.x, u.y)
    };
    let victim = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: pos.0,
            y: pos.1,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: victim,
            owner: OWNER_ENEMY,
        },
    ]);
    step(
        &mut sim,
        &[Command::Sell {
            id: pad,
            cost: 1000,
            percent: Decimal::HALF,
        }],
    );
    assert!(
        sim.ground_unit(orca).is_none(),
        "sold last pad kills parked plane"
    );
    assert_eq!(
        sim.ground_unit(victim).unwrap().hp,
        300,
        "sold last airfield must not fire the parked plane's Maverick blast"
    );
}

#[test]
fn shots_in_flight_hit_falling_plane_across_saves_while_new_shots_refuse() {
    let extra = "\
[VehicleTypes]
2=SAM
3=SHELLAA
[SAM]
Strength=250
Armor=light
Speed=4
Primary=SamHoming
[SHELLAA]
Strength=250
Armor=light
Speed=4
Primary=AaShellGun
[FlakGun]
Damage=25
ROF=25
Range=12
Speed=20
Projectile=FlakProj
Warhead=FlakWH
[FlakProj]
AA=yes
AG=no
Airburst=yes
[FlakWH]
CellSpread=1
PercentAtMax=1
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[SamHoming]
Damage=25
ROF=25
Range=12
Speed=20
Projectile=SamMissile
Warhead=FlakWH
[SamMissile]
AA=yes
AG=no
ROT=10
CourseLockDuration=0
[AaShellGun]
Damage=25
ROF=25
Range=12
Speed=20
Projectile=AaShellProj
Warhead=FlakWH
[AaShellProj]
AA=yes
AG=no
";
    let rules = air_rules(extra, "");
    let mut k = kinds();
    let sam_kind = k.len() as u16;
    k.push("SAM".into());
    let shell_kind = k.len() as u16;
    k.push("SHELLAA".into());

    for (label, shooter_kind, weapon_name) in [
        ("flak", FLAK, "FlakGun"),
        ("homing_missile", sam_kind, "SamHoming"),
        ("aa_shell", shell_kind, "AaShellGun"),
    ] {
        let mut sim = Sim::new(51);
        sim.set_terrain(flat_grid(40, 40));
        sim.configure_target_rules(&k, &rules);
        sim.configure_naval(&k, &rules);
        sim.configure_blasts(&k, &rules);
        sim.configure_suicides(&k, &rules);
        sim.configure_veterancy(&k, &rules);
        sim.configure_mind_control(&k, &rules);
        sim.configure_support(&k, &rules);
        sim.configure_engineers(&k, &rules);
        sim.configure_air(&k, &rules);
        sim.set_credits(50_000);

        let pad = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
        let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
        step(&mut sim, &[to(orca, (32, 10))]);
        for _ in 0..80 {
            step(&mut sim, &[]);
            if matches!(phase(&sim, orca), FlightPhase::Circling { .. }) {
                break;
            }
        }
        step(
            &mut sim,
            &[Command::EnterBuilding {
                id: orca,
                building: pad,
            }],
        );
        assert!(matches!(phase(&sim, orca), FlightPhase::Returning { .. }));

        let gun = WeaponSpec::from_rules(&rules, weapon_name);
        let shooter = sim.next_id_peek();
        let bystander = shooter + 1;
        sim.step(&[
            Command::Spawn {
                kind: shooter_kind,
                x: Fix::from_int(28) + Fix::from_raw(128),
                y: Fix::from_int(10) + Fix::from_raw(128),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 250,
                armor: 3,
                weapon: gun,
            },
            Command::AssignOwner {
                id: shooter,
                owner: OWNER_ENEMY,
            },
            Command::Spawn {
                kind: shooter_kind,
                x: Fix::from_int(24) + Fix::from_raw(128),
                y: Fix::from_int(10) + Fix::from_raw(128),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 250,
                armor: 3,
                weapon: gun,
            },
            Command::AssignOwner {
                id: bystander,
                owner: OWNER_ENEMY,
            },
            Command::Attack {
                id: shooter,
                target: orca,
            },
        ]);
        let mut shot_in_flight = false;
        for _ in 0..40 {
            step(&mut sim, &[]);
            if sim.projectiles().iter().any(|p| p.target_id() == orca) {
                shot_in_flight = true;
                break;
            }
        }
        assert!(
            shot_in_flight,
            "{label}: round must be in flight before the plane starts falling"
        );
        step(&mut sim, &[Command::Destroy { id: pad }]);
        assert!(plane(&sim, orca).is_falling(), "{label}: plane is falling");
        assert!(
            sim.projectiles().iter().any(|p| p.target_id() == orca),
            "{label}: in-flight shot must survive the tick its target starts falling"
        );
        assert!(
            sim.projectile_motion(
                sim.projectiles()
                    .iter()
                    .find(|p| p.target_id() == orca)
                    .unwrap()
            )
            .is_some(),
            "{label}: projectile_motion must keep tracking the falling plane"
        );

        // Nobody may start a new shot at a falling plane.
        let bystander_ref = sim.ground_unit(bystander).unwrap();
        assert!(
            !sim.can_attack_target(bystander_ref, orca),
            "{label}: cannot target a falling plane"
        );
        step(
            &mut sim,
            &[Command::Attack {
                id: bystander,
                target: orca,
            }],
        );
        assert_eq!(
            sim.ground_unit(bystander).unwrap().attack,
            None,
            "{label}: attack order on falling plane must be refused"
        );

        // Save on every tick in between until the in-flight shot detonates on the falling plane.
        let mut impacted_falling = false;
        let mut new_shot_fired = false;
        for _ in 0..30 {
            let still_falling = sim.ground_unit(orca).is_some_and(Unit::is_falling);
            let plane_pos = sim.ground_unit(orca).map(|u| (u.x, u.y));
            let evs = step(&mut sim, &[]);
            if evs
                .iter()
                .any(|e| matches!(e, Event::Fired { target, .. } if *target == orca))
            {
                new_shot_fired = true;
            }
            if still_falling
                && evs
                    .iter()
                    .any(|e| matches!(e, Event::Impact { target, .. } if *target == orca))
            {
                impacted_falling = true;
                let _ = plane_pos;
                break;
            }
            if sim.ground_unit(orca).is_none() {
                break;
            }
        }
        assert!(
            !new_shot_fired,
            "{label}: nobody may start a new shot at a falling plane"
        );
        assert!(
            impacted_falling,
            "{label}: in-flight shot must reach and detonate on the falling plane"
        );
    }
}

#[test]
fn docked_plane_changing_sides_flies_to_new_pad_or_crashes_when_full() {
    let rules = air_rules("", "");

    // 1. New side has a free pad: parked plane takes off, flies over and docks there.
    let mut sim = flat_sim(&rules);
    let _own = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let other = place_airfield(&mut sim, 20, 10, OWNER_ENEMY);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    step(
        &mut sim,
        &[Command::AssignOwner {
            id: orca,
            owner: OWNER_ENEMY,
        }],
    );
    assert_eq!(
        phase(&sim, orca),
        FlightPhase::Returning {
            pad: other,
            slot: 0
        },
        "docked plane assigned to new side with a free pad must fly straight there"
    );
    for _ in 0..400 {
        step(&mut sim, &[]);
        if sim.ground_unit(orca).is_none()
            || matches!(phase(&sim, orca), FlightPhase::Docked { .. })
        {
            break;
        }
    }
    assert_eq!(
        phase(&sim, orca),
        FlightPhase::Docked {
            pad: other,
            slot: 0
        },
        "docked plane assigned to another side must land at that side's pad"
    );

    // 2. New side's only airfield is full: rule 2 counts, so the reassigned plane does not survive.
    let mut sim = flat_sim(&rules);
    let _own = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let full_enemy = place_airfield(&mut sim, 20, 10, OWNER_ENEMY);
    for _ in 0..4 {
        sim.spawn_docked(OWNER_ENEMY, ORCA, &orca_spec(&rules, "ORCA"), full_enemy)
            .unwrap();
    }
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    step(
        &mut sim,
        &[Command::AssignOwner {
            id: orca,
            owner: OWNER_ENEMY,
        }],
    );
    assert!(
        sim.ground_unit(orca).is_none(),
        "docked plane assigned to a side with only full airfields must die/crash immediately"
    );
    assert_eq!(sim.free_aircraft_docks(OWNER_ENEMY, ORCA), 0);
}

#[test]
fn ivan_bomb_on_flying_plane_emits_air_altitude_and_ground_emits_zero() {
    let extra = "\
[BuildingTypes]
2=STONE
[STONE]
Wall=yes
Strength=300
Armor=concrete
[CombatDamage]
IvanTimedDelay=25
IvanDamage=60
IvanWarhead=IvanWH
[Warheads]
0=ORCAAP
1=AP
2=FlakWH
3=MindWH
4=IvanSetWH
5=IvanWH
[InfantryTypes]
2=IVAN
[IVAN]
Strength=100
Armor=none
Speed=4
Primary=IvanBomb
[IvanBomb]
Damage=1
ROF=10
Range=4
Projectile=IvanP
Warhead=IvanSetWH
[IvanP]
Inviso=yes
AA=no
AG=yes
[IvanSetWH]
IvanBomb=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[IvanWH]
Wall=yes
CellSpread=2
PercentAtMax=1
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";
    let rules = air_rules(extra, "[STONE]\nToOverlay=STONE\nDamageLevels=3\n");
    let mut k = kinds();
    let ivan_kind = k.len() as u16;
    k.push("IVAN".into());
    let stone = k.len() as u16;
    k.push("STONE".into());

    // The altitude of the explosion, and whether it hurt a wall below.
    let run_case = |take_off: bool| -> (i32, bool) {
        let mut sim = Sim::new(88);
        sim.set_terrain(flat_grid(40, 40));
        sim.configure_target_rules(&k, &rules);
        sim.configure_naval(&k, &rules);
        sim.configure_blasts(&k, &rules);
        sim.configure_suicides(&k, &rules);
        sim.configure_veterancy(&k, &rules);
        sim.configure_mind_control(&k, &rules);
        sim.configure_support(&k, &rules);
        sim.configure_engineers(&k, &rules);
        sim.configure_demolitions(&k, &rules);
        sim.configure_walls(&k, &rules);
        sim.configure_air(&k, &rules);
        sim.set_credits(50_000);

        place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
        let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
        let ivan = sim.next_id_peek();
        sim.step(&[
            Command::Spawn {
                kind: ivan_kind,
                x: Fix::from_int(13) + Fix::from_raw(128),
                y: Fix::from_int(10) + Fix::from_raw(128),
                loco: Loco::Foot,
                speed: Fix::from_raw(128),
                hp: 100,
                armor: 0,
                weapon: WeaponSpec::from_rules(&rules, "IvanBomb"),
            },
            Command::AssignOwner {
                id: ivan,
                owner: OWNER_ENEMY,
            },
            Command::Attack {
                id: ivan,
                target: orca,
            },
        ]);
        for _ in 0..10 {
            step(&mut sim, &[]);
            if sim.bomb_on(orca).is_some() {
                break;
            }
        }
        assert!(sim.bomb_on(orca).is_some());
        // Along the way, two cells off.
        let walls = (10..32).map(|x| (x, 12));
        for (x, y) in walls.clone() {
            sim.place_map_wall(x, y, stone, 0);
        }
        let health = |sim: &Sim| -> Vec<_> {
            walls
                .clone()
                .map(|c| sim.wall_at(c).map(|w| w.hp))
                .collect()
        };
        let whole = health(&sim);
        if take_off {
            step(&mut sim, &[to(orca, (28, 10))]);
        }
        for _ in 0..40 {
            let evs = step(&mut sim, &[]);
            if let Some(alt) = evs.iter().find_map(|e| match *e {
                Event::BombExploded { altitude, .. } => Some(altitude),
                _ => None,
            }) {
                return (alt, health(&sim) != whole);
            }
        }
        panic!("bomb never exploded (take_off={take_off})");
    };

    assert_eq!(
        run_case(true),
        (1500, false),
        "bomb on flying plane must emit flight altitude"
    );
    assert_eq!(
        run_case(false),
        (0, true),
        "bomb on parked plane on the ground must emit altitude 0"
    );
}

#[test]
fn a_plane_hurts_the_wall_it_fires_at_and_the_one_it_falls_on() {
    let rules = air_rules(
        "[BuildingTypes]\n2=STONE\n[STONE]\nWall=yes\nStrength=300\nArmor=concrete\n\
         [ORCAAP]\nWall=yes\n",
        "[STONE]\nToOverlay=STONE\nDamageLevels=3\n",
    );
    let mut kinds = kinds();
    let stone = kinds.len() as u16;
    kinds.push("STONE".into());
    let hp = |sim: &Sim, cell| sim.wall_at(cell).unwrap().hp;
    for (experience, lost) in [(0, 150), (2401, 300)] {
        let mut sim = flat_sim(&rules);
        sim.configure_elite_weapons(&kinds, &rules);
        sim.configure_walls(&kinds, &rules);
        sim.enable_ground_fire();
        let pad = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
        let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
        let index = |sim: &Sim| sim.units.iter().position(|u| u.id == orca).unwrap();
        let i = index(&sim);
        sim.units[i].experience = experience;
        let target = (26, 10);
        sim.place_map_wall(target.0, target.1, stone, 0);
        let (x, y) = centre(target);
        step(&mut sim, &[Command::AttackGround { id: orca, x, y }]);
        while hp(&sim, target) == 900 {
            assert!(sim.tick() < 800, "the missile never came down");
            step(&mut sim, &[]);
        }
        assert_eq!(hp(&sim, target), 900 - lost);

        // It hangs over a second wall on its way home when its airfield goes.
        while !matches!(phase(&sim, orca), FlightPhase::Returning { .. }) {
            assert!(sim.tick() < 800, "it never turned back");
            step(&mut sim, &[]);
        }
        for _ in 0..30 {
            step(&mut sim, &[]);
        }
        let i = index(&sim);
        sim.units[i].speed = Fix::ZERO;
        let under = plane(&sim, orca);
        let under = (under.x.to_int_floor() as u16, under.y.to_int_floor() as u16);
        assert_ne!(under, target);
        sim.place_map_wall(under.0, under.1, stone, 0);
        step(&mut sim, &[Command::Destroy { id: pad }]);
        while sim.ground_unit(orca).is_some() {
            assert!(sim.tick() < 900, "the plane never came down");
            step(&mut sim, &[]);
        }
        assert_eq!(hp(&sim, under), 900 - lost);
    }
}

/// Bring a plane down at `at` leptons into the cell (26, 10), on a wall.
/// Returns what the wall lost.
fn crash_on_a_wall(at: i32, spread: &str) -> i64 {
    let rules = air_rules(
        &format!(
            "[BuildingTypes]\n2=STONE\n[STONE]\nWall=yes\nStrength=300\nArmor=concrete\n\
             [ORCAAP]\nWall=yes\nCellSpread={spread}\n"
        ),
        "[STONE]\nToOverlay=STONE\nDamageLevels=3\n",
    );
    let mut kinds = kinds();
    let stone = kinds.len() as u16;
    kinds.push("STONE".into());
    let mut sim = flat_sim(&rules);
    sim.configure_walls(&kinds, &rules);
    let pad = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    step(&mut sim, &[to(orca, (26, 10))]);
    for _ in 0..100 {
        step(&mut sim, &[]);
    }
    let home = Command::EnterBuilding {
        id: orca,
        building: pad,
    };
    step(&mut sim, &[home]);
    while !matches!(phase(&sim, orca), FlightPhase::Returning { .. }) {
        step(&mut sim, &[]);
    }
    // Without speed it falls straight down.
    let u = sim.units.iter_mut().find(|u| u.id == orca).unwrap();
    (u.x, u.y) = (
        Fix::from_int(26) + Fix::from_raw(at),
        Fix::from_int(10) + Fix::from_raw(at),
    );
    u.speed = Fix::ZERO;
    sim.place_map_wall(26, 10, stone, 0);
    let before = sim.wall_at((26, 10)).unwrap().hp;
    step(&mut sim, &[Command::Destroy { id: pad }]);
    for _ in 0..100 {
        step(&mut sim, &[]);
    }
    assert!(sim.ground_unit(orca).is_none());
    before - sim.wall_at((26, 10)).unwrap().hp
}

#[test]
fn a_plane_hurts_the_wall_it_falls_on_wherever_in_the_cell() {
    let middle = crash_on_a_wall(128, ".4");
    assert!(middle > 0);
    assert_eq!(crash_on_a_wall(8, ".4"), middle);
    // A weapon that does not spread hits what is under it.
    assert_eq!(crash_on_a_wall(8, "0"), middle);
}

#[test]
fn a_plane_given_to_its_own_side_stays_on_its_dock() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let planes: Vec<_> = (0..4)
        .map(|_| build_aircraft(&mut sim, &rules, ORCA, "ORCA"))
        .collect();
    assert_eq!(sim.free_aircraft_docks(OWNER_PLAYER, ORCA), 0);
    let same = Command::AssignOwner {
        id: planes[1],
        owner: OWNER_PLAYER,
    };
    step(&mut sim, &[same]);
    assert_eq!(phase(&sim, planes[1]), FlightPhase::Docked { pad, slot: 1 });
}

#[test]
fn a_computer_leaves_its_planes_out_of_its_attacks() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_ENEMY);
    let orca = sim
        .spawn_docked(OWNER_ENEMY, ORCA, &orca_spec(&rules, "ORCA"), pad)
        .unwrap();
    let tank = |weapon: Option<WeaponSpec>, speed| UnitSpec {
        loco: Loco::Track,
        speed: Fix::from_raw(speed),
        hp: 300,
        armor: 3,
        weapon,
        role: Role::Combat,
    };
    let cannon = WeaponSpec::from_rules(&rules, "Cannon");
    for x in [15, 16, 17, 18] {
        sim.spawn_owned(TANK, &tank(cannon, 128), (x, 10), OWNER_ENEMY);
    }
    sim.spawn_owned(TANK, &tank(None, 0), (30, 30), OWNER_PLAYER);
    sim.set_ai(Some(crate::ai::SkirmishAi::new(
        OWNER_ENEMY,
        OWNER_PLAYER,
        Vec::new(),
    )));
    while sim.ai().unwrap().groups_sent() == 0 {
        assert!(sim.tick() < 3000, "no attack");
        sim.step(&[]);
    }
    for _ in 0..30 {
        step(&mut sim, &[]);
    }
    assert!(matches!(phase(&sim, orca), FlightPhase::Docked { .. }));
}

#[test]
fn a_plane_the_map_put_in_the_air_takes_no_dock_when_it_changes_sides() {
    let rules = air_rules("", "");
    let mut sim = Sim::new(31);
    sim.set_terrain(flat_grid(40, 40));
    let (x, y) = centre((12, 12));
    sim.step(&[
        Command::Spawn {
            kind: ORCA,
            x,
            y,
            loco: Loco::Fly,
            speed: Fix::from_raw(358),
            hp: 150,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.configure_air(&kinds(), &rules);
    assert!(!plane(&sim, 1).flight().unwrap().pad_bound);
    place_airfield(&mut sim, 20, 10, OWNER_ENEMY);
    let change = Command::AssignOwner {
        id: 1,
        owner: OWNER_ENEMY,
    };
    step(&mut sim, &[change]);
    for _ in 0..50 {
        step(&mut sim, &[]);
    }
    assert!(matches!(phase(&sim, 1), FlightPhase::Circling { .. }));
    assert_eq!(sim.free_aircraft_docks(OWNER_ENEMY, ORCA), 4);
}

#[test]
fn initial_ammo_is_one_less_than_what_a_new_plane_carries() {
    for (initial, carried) in [
        ("-1", 3),
        ("0", 1),
        ("1", 2),
        ("9", 3),
        ("-2", 0),
        ("-9", 0),
    ] {
        let rules = air_rules(&format!("[ORCA]\nAmmo=3\nInitialAmmo={initial}\n"), "");
        let mut sim = flat_sim(&rules);
        place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
        let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
        assert_eq!(ammo(&sim, orca), carried, "InitialAmmo={initial}");
    }
}

#[test]
fn a_shell_sent_at_a_parked_plane_that_takes_off_saves_on_every_tick() {
    let rules = air_rules(
        "[BuildingTypes]\n2=STONE\n[STONE]\nWall=yes\nStrength=300\nArmor=concrete\n\
         [Cannon]\nSpeed=10\n[Shell]\nSubjectToWalls=yes\n",
        "[STONE]\nToOverlay=STONE\nDamageLevels=3\n",
    );
    let mut kinds = kinds();
    let stone = kinds.len() as u16;
    kinds.push("STONE".into());
    let mut sim = flat_sim(&rules);
    sim.configure_walls(&kinds, &rules);
    sim.configure_wall_shots(&rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let tank = sim.spawn_owned(
        TANK,
        &UnitSpec {
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: WeaponSpec::from_rules(&rules, "Cannon"),
            role: Role::Combat,
        },
        (15, 10),
        OWNER_ENEMY,
    );
    let attack = Command::Attack {
        id: tank,
        target: orca,
    };

    // The wall covers a plane that stands on its dock.
    for y in 6..=14 {
        sim.place_map_wall(14, y, stone, 0);
    }
    step(&mut sim, &[attack]);
    for _ in 0..40 {
        step(&mut sim, &[]);
    }
    assert_eq!(plane(&sim, tank).shots, 0);

    for y in 6..=14 {
        sim.damage_wall_cell((14, y), crate::walls::WallHit::Absolute, 1);
    }
    step(&mut sim, &[attack]);
    while sim.projectiles().is_empty() {
        assert!(sim.tick() < 300, "the tank never fired");
        step(&mut sim, &[]);
    }
    step(&mut sim, &[to(orca, (28, 10))]);
    while !plane(&sim, orca).is_airborne() {
        step(&mut sim, &[]);
    }
    assert!(!sim.projectiles().is_empty(), "the shell landed too early");
    for _ in 0..60 {
        step(&mut sim, &[]);
    }
}
