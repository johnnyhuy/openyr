use crate::terrain::{Loco, Overlay};
use crate::*;

fn match_with_factory(seed: u64) -> Sim {
    let mut sim = Sim::new(seed);
    let mut grid = TerrainGrid::new(0, 0, 30, 26);
    grid.configure_land(&yr_rules::LandRules::default());
    sim.set_terrain(grid);
    sim.set_field_timing(vec![0, 5]);
    sim.set_credits(2000);
    sim.step(&[factory(8)]);
    sim
}

fn factory(x: u16) -> Command {
    Command::PlaceBuilding {
        kind: 0,
        x,
        y: 10,
        w: 5,
        h: 3,
        hp: 300,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::WarFactory,
    }
}
fn tank() -> Command {
    Command::Produce {
        factory: Factory::Vehicle,
        kind: 1,
        product: Product::Unit(UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(179),
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        }),
        cost: 100,
        ticks: 1,
    }
}
fn centre(x: u16, y: u16) -> (Fix, Fix) {
    garrison::centre((x, y))
}
fn block(s: &mut Sim, x: u16, y: u16) {
    s.terrain.as_mut().unwrap().cell_mut(x, y).unwrap().overlay = Overlay::Wall;
}

#[test]
fn factory_rollout_uses_each_free_lane_and_resumes_under_the_roof() {
    for y in 10..=12 {
        let mut s = match_with_factory(7);
        for other in 10..=12 {
            if other != y {
                block(&mut s, 13, other);
            }
        }
        let rng = s.rng.clone();
        s.step(&[tank()]);
        assert_eq!(s.rng, rng);
        let u = &s.units[0];
        assert_eq!(u.rolling_out_of(), Some(1));
        assert!(!u.leaving_barracks() && !u.disembarking());
        assert_eq!((u.x, u.y), centre(10, 11));
        assert_eq!(u.facing, 64);
        assert_eq!(u.landing, Some((13, y)));
        assert_eq!(s.standable_exit(Loco::Track, 13, i32::from(y)), None);
        let mut turn = false;
        for i in 0..80 {
            let bytes = s.save_bytes().unwrap();
            let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(loaded.state_hash(), s.state_hash());
            let orders = match i {
                0 => vec![Command::Destroy { id: 1 }],
                2 => vec![Command::Stop { id: 2 }],
                _ => vec![],
            };
            s.step(&orders);
            loaded.step(&orders);
            assert_eq!(s.save_bytes().unwrap(), loaded.save_bytes().unwrap());
            let u = &s.units[0];
            let (x0, y0) = centre(12, 11);
            if u.x <= x0 {
                assert_eq!(u.y, y0);
            }
            if u.x == x0 && u.facing != 64 {
                turn = true;
            }
            if u.rolling_out_of().is_none() {
                break;
            }
        }
        let u = &s.units[0];
        assert_eq!(u.landing, None);
        assert_eq!((u.x, u.y), centre(13, y));
        assert_eq!(turn, y != 11);
    }
}

#[test]
fn factory_rollout_waits_for_safe_ground_and_serialises_short_queues() {
    let mut s = match_with_factory(9);
    for y in 10..=12 {
        block(&mut s, 13, y);
    }
    s.step(&[tank(), tank()]);
    for _ in 0..10 {
        s.step(&[]);
    }
    assert!(s.units.is_empty() && s.production()[0].done());
    let credits = s.credits();
    s.terrain
        .as_mut()
        .unwrap()
        .cell_mut(13, 11)
        .unwrap()
        .overlay = Overlay::None;
    s.step(&[]);
    assert_eq!(s.credits(), credits);
    assert_eq!(s.units.len(), 1);
    let mut finished = false;
    for _ in 0..120 {
        s.step(&[]);
        if s.units.len() == 2 {
            assert!(finished);
            break;
        }
        finished |= s.units[0].rolling_out_of().is_none();
    }
    assert_eq!(s.units.len(), 2);
    assert_eq!(s.units[1].rolling_out_of(), Some(1));
    assert_eq!(s.credits(), 1800);
    assert!(s.production().is_empty());
    for _ in 0..75 {
        s.step(&[]);
    }
    assert_eq!((s.units[0].x, s.units[0].y), centre(14, 11));
    assert_eq!((s.units[1].x, s.units[1].y), centre(13, 11));
}

#[test]
fn factory_rollout_uses_primary_and_rejects_bad_reservations() {
    let mut s = match_with_factory(4);
    s.step(&[factory(17), Command::SetPrimary { id: 2 }, tank()]);
    assert_eq!(s.units[0].rolling_out_of(), Some(2));
    assert_eq!((s.units[0].x, s.units[0].y), centre(19, 11));
    let mut old = match_with_factory(4);
    let mut raw = serde_json::to_value(old.terrain().unwrap()).unwrap();
    raw["land"].as_object_mut().unwrap().remove("roll_out");
    old.terrain = Some(serde_json::from_value(raw).unwrap());
    let fresh = match_with_factory(4);
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        fresh.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(old.state_hash(), fresh.state_hash());
    let mut legacy = Sim::from_save_bytes(&old.save_bytes().unwrap()).unwrap();
    legacy.step(&[tank()]);
    assert_eq!((legacy.units[0].x, legacy.units[0].y), centre(10, 13));
    assert_eq!(legacy.units[0].rolling_out_of(), None);
    let original = s.units[0].clone();
    for landing in [None, Some((22, 13)), Some((23, 11)), Some((u16::MAX, 0))] {
        s.units[0].landing = landing;
        assert!(s.save_bytes().is_err());
    }
    s.units[0] = original;
    s.units[0].rollout.as_mut().unwrap().factory = 1;
    assert!(s.save_bytes().is_err());
}

#[test]
fn factory_rollout_keeps_a_move_order_and_leaves_enemy_blockers_alone() {
    let mut s = match_with_factory(12);
    block(&mut s, 13, 10);
    block(&mut s, 13, 12);
    s.step(&[tank()]);
    let (x, y) = centre(16, 11);
    let mut blocked = s.clone();
    s.step(&[Command::Move { id: 2, x, y }, tank()]);
    for _ in 0..100 {
        s.step(&[]);
        blocked.step(&[]);
    }
    assert_eq!(s.units.len(), 2);
    assert_eq!((s.units[0].x, s.units[0].y), (x, y));
    assert_eq!((s.units[1].x, s.units[1].y), centre(13, 11));

    blocked.units[0].owner = OWNER_ENEMY;
    blocked.step(&[tank()]);
    for _ in 0..50 {
        blocked.step(&[]);
    }
    assert_eq!(blocked.units.len(), 1);
    assert_eq!((blocked.units[0].x, blocked.units[0].y), centre(13, 11));
    assert!(blocked.production()[0].done());
}

#[test]
fn rally_keeps_the_ramp_and_leaves_harvesters_on_their_own_orders() {
    let mut s = match_with_factory(12);
    let cell = (19, 14);
    s.step(&[Command::SetRally { id: 1, cell }]);
    let mut miner = s.clone();
    let mut order = tank();
    let Command::Produce {
        product: Product::Unit(ref mut spec),
        ..
    } = order
    else {
        unreachable!()
    };
    spec.role = Role::Harvester;
    miner.step(&[order]);
    assert_eq!(miner.units[0].target, None);
    s.step(&[tank()]);
    assert_eq!(s.units[0].rolling_out_of(), Some(1));
    assert_eq!(s.units[0].target, Some(garrison::centre(cell)));
    s.step(&[Command::Destroy { id: 1 }]);
    for _ in 0..180 {
        s.step(&[]);
    }
    assert_eq!(
        (s.units[0].x, s.units[0].y),
        garrison::centre(cell),
        "{:?}",
        s.units[0]
    );
}
