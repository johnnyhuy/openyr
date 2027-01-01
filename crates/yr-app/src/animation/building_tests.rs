use super::*;
use yr_sim::{BuildingSpec, Command, Factory, Product, Role};

fn fields(a: yr_render::sprites::BuildingAnimation) -> (u64, Option<u64>, Option<u64>, bool, bool) {
    (a.elapsed, a.production, a.unloading, a.damaged, a.powered)
}

fn place(x: u16, owner: u8, role: Role, power: i64) -> Command {
    Command::PlaceBuilding {
        kind: 0,
        x,
        y: 0,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power,
        owner,
        role,
    }
}

fn compare(sim: &Sim) {
    let before = sim.save_bytes().unwrap();
    let sample = BuildingAnimations::new(sim);
    for b in sim.buildings() {
        assert_eq!(
            fields(sample.get(b)),
            fields(building_animation(sim, b)),
            "building {}",
            b.id
        );
    }
    assert_eq!(sim.save_bytes().unwrap(), before);
}

#[test]
fn shared_building_state_matches_independent_queries_through_host_churn() {
    let mut sim = Sim::new(9);
    let roles = [
        Role::Combat,
        Role::Harvester,
        Role::Refinery,
        Role::WarFactory,
        Role::Barracks,
        Role::ConstructionYard,
    ];
    let commands: Vec<_> = [0, 1, 2, 255]
        .into_iter()
        .flat_map(|owner| {
            roles.into_iter().enumerate().flat_map(move |(i, role)| {
                [
                    place(i as u16 * 2, owner, role, 100),
                    place(i as u16 * 2 + 1, owner, role, -125),
                ]
            })
        })
        .collect();
    sim.step(&commands);
    assert_eq!(sim.buildings().len(), 48);
    compare(&sim);
    let product = Product::Building(BuildingSpec {
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 10,
        role: Role::Combat,
        adjacent: 1,
        base_normal: true,
        free_unit: None,
        slaves: None,
    });
    sim.set_credits(50);
    sim.step(&[Command::Produce {
        factory: Factory::Building,
        kind: 1,
        product,
        cost: 100,
        ticks: 4,
    }]);
    for _ in 0..8 {
        compare(&sim);
        sim.step(&[]);
    }
    sim.set_credits(100);
    for _ in 0..8 {
        compare(&sim);
        sim.step(&[]);
    }
    let snapshot = BuildingAnimations::new(&sim);
    let mut damaged = sim.buildings()[0].clone();
    damaged.hp = 50;
    assert!(snapshot.get(&damaged).damaged);
    damaged.hp = 51;
    assert!(!snapshot.get(&damaged).damaged);
    let removed: Vec<_> = sim
        .buildings()
        .iter()
        .step_by(2)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    sim.step(&removed);
    assert_eq!(sim.buildings().len(), 24);
    compare(&sim);
    compare(&Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap());
    let removed: Vec<_> = sim
        .buildings()
        .iter()
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    sim.step(&removed);
    assert!(sim.buildings().is_empty());
    compare(&sim);
}

#[test]
fn shared_building_state_follows_a_force_shield_blackout() {
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[BuildingTypes]\n0=Lab\n[Lab]\nSuperWeapon=Shield\n\
             [Shield]\nType=ForceShield\nRechargeTime=.01\nIsPowered=true\n\
             [General]\nForceShieldRadius=2\nForceShieldDuration=3\nForceShieldBlackoutDuration=4\n",
        ),
        &yr_formats::IniFile::default(),
    );
    let mut sim = Sim::new(5);
    sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 8, 8));
    sim.configure_force_shield(&["Lab".into()], &rules);
    let owner = yr_sim::OWNER_PLAYER;
    sim.step(&[place(1, owner, Role::Combat, 100)]);
    while !sim.force_shield_ready(owner) {
        sim.step(&[]);
    }
    let powered = |sim: &Sim| {
        compare(sim);
        BuildingAnimations::new(sim)
            .get(&sim.buildings()[0])
            .powered
    };
    // A base with no drain keeps its power at zero produced, so add some.
    sim.step(&[place(3, owner, Role::Combat, -50)]);
    assert!(powered(&sim));
    sim.step(&[Command::FireForceShield { owner, x: 1, y: 0 }]);
    assert!(!powered(&sim));
    while sim.force_shield_blackout_ticks(owner) > 0 {
        assert!(!powered(&sim));
        sim.step(&[]);
    }
    assert!(powered(&sim));
}

#[test]
fn shared_building_state_tracks_unloading_at_a_second_refinery() {
    let mut sim = Sim::new(11);
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 16, 10);
    grid.set_resource(10, 4, yr_sim::terrain::Overlay::Ore, 40);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.step(&[
        Command::PlaceBuilding {
            kind: 0,
            x: 1,
            y: 3,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: yr_sim::OWNER_PLAYER,
            role: Role::Refinery,
        },
        Command::PlaceBuilding {
            kind: 0,
            x: 11,
            y: 3,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: yr_sim::OWNER_PLAYER,
            role: Role::Refinery,
        },
    ]);
    let second = sim.buildings()[1].id;
    let id = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(10) + Fix::from_raw(128),
            y: Fix::from_int(4) + Fix::from_raw(128),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: yr_sim::OWNER_PLAYER,
        },
        Command::AssignRole {
            id,
            role: Role::Harvester,
        },
        Command::Harvest { id },
    ]);
    let mut saw_unloading = false;
    for _ in 0..600 {
        sim.step(&[]);
        compare(&sim);
        if sim.refinery_unloading(second).is_some() {
            saw_unloading = true;
            let sample = BuildingAnimations::new(&sim);
            assert_eq!(sample.get(&sim.buildings()[0]).unloading, None);
            assert!(sample.get(&sim.buildings()[1]).unloading.is_some());
            break;
        }
    }
    assert!(saw_unloading, "harvester {id} unloaded at second refinery");
}

#[test]
#[ignore = "manual presentation sampling probe; no CI timing threshold"]
fn building_animation_scaling_probe() {
    use std::{hint::black_box, time::Instant};
    for count in [512, 2048, 8192] {
        let mut sim = Sim::new(7);
        sim.step(
            &(0..count)
                .map(|x| place(x, 0, Role::Combat, 1))
                .collect::<Vec<_>>(),
        );
        let start = Instant::now();
        for _ in 0..8 {
            for b in sim.buildings() {
                black_box(building_animation(black_box(&sim), b));
            }
        }
        let old = start.elapsed();
        let start = Instant::now();
        for _ in 0..8 {
            let state = BuildingAnimations::new(black_box(&sim));
            for b in sim.buildings() {
                black_box(state.get(b));
            }
        }
        println!(
            "{count} buildings: independent {:.1} us/frame, shared {:.1} us/frame (8 redraws)",
            old.as_secs_f64() * 1e6 / 8.0,
            start.elapsed().as_secs_f64() * 1e6 / 8.0
        );
    }
}

/// A gun at (9, 9) that turns 8 units a tick, or at once without `turns`.
fn gun_session(turns: bool) -> crate::session::Session {
    gun_session_at(if turns { 10 } else { 0 }, yr_sim::OWNER_PLAYER)
}

fn gun_session_at(rot: u8, owner: u8) -> crate::session::Session {
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(&format!(
            "[BuildingTypes]\n0=GUN\n[GUN]\nPrimary=Round\nROT={rot}\n\
             [Round]\nDamage=1\nROF=12\nRange=10\nProjectile=Shot\nWarhead=Hit\n\
             [Shot]\nInviso=yes\n[Hit]\nBullets=yes\n",
        )),
        &Default::default(),
    );
    let mut s = crate::session::save_tests::fresh("GUN", 200, None);
    s.kinds = ["GUN", "Target"].map(str::to_owned).to_vec();
    let kinds = s.kinds.clone();
    s.sim.configure_target_rules(&kinds, &rules);
    s.sim.configure_defences(&kinds, &rules);
    if rot != 0 {
        s.sim.configure_defence_turns(&kinds, &rules);
    }
    s.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 8,
        y: 8,
        w: 2,
        h: 2,
        hp: 100,
        armor: 0,
        power: 0,
        owner,
        role: Role::Combat,
    }]);
    s
}

fn gun_target(s: &crate::session::Session, x: i32, y: i32) -> [Command; 2] {
    [
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 100_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: s.sim.next_id_peek(),
            owner: yr_sim::OWNER_ENEMY,
        },
    ]
}

/// The drawn heading of the gun at quarters of the tick just stepped.
fn drawn(s: &mut crate::session::Session) -> [u8; 5] {
    [0., 0.25, 0.5, 0.75, 1.].map(|fraction| {
        s.present_motion(fraction);
        let b = &s.sim.buildings()[0];
        BuildingAnimations::for_session(s).get(b).turret_facing
    })
}

#[test]
fn a_structures_gun_sweeps_between_ticks_and_meets_its_shot() {
    // West is 64 units back across zero, 8 ticks of 8 units.
    let mut s = gun_session(true);
    let target = gun_target(&s, 5, 9);
    for tick in 1..=8u8 {
        s.step(if tick == 1 { &target } else { &[] });
        let from = 0u8.wrapping_sub(8 * (tick - 1));
        // Headless frames use the exact heading of the simulation.
        let b = &s.sim.buildings()[0];
        let exact = BuildingAnimations::for_session(&s).get(b).turret_facing;
        assert_eq!(exact, from.wrapping_sub(8));
        let expected = if tick < 8 {
            // Halfway between two of the 64 headings rounds up.
            [0, 0, 4, 4, 8].map(|n| from.wrapping_sub(n))
        } else {
            // The shot leaves on this tick, so the barrel is already there.
            [192; 5]
        };
        assert_eq!(s.present_motion(0.3), tick < 8, "redraw on tick {tick}");
        assert_eq!(drawn(&mut s), expected, "tick {tick}");
    }
    // The opposite side is a tie, which goes clockwise.
    let mut next = gun_target(&s, 13, 9).to_vec();
    next.push(Command::Destroy { id: 2 });
    s.step(&next);
    assert_eq!(drawn(&mut s), [192, 196, 196, 200, 200]);
}

#[test]
fn a_shot_from_one_gun_does_not_hurry_another() {
    // The second gun has less of a turn to make, so it fires first.
    let run = |neighbour: bool| {
        let mut s = gun_session(true);
        if neighbour {
            s.step(&[Command::PlaceBuilding {
                kind: 0,
                x: 8,
                y: 14,
                w: 2,
                h: 2,
                hp: 100,
                armor: 0,
                power: 0,
                owner: yr_sim::OWNER_PLAYER,
                role: Role::Combat,
            }]);
        }
        let target = gun_target(&s, 5, 9);
        (1..=8)
            .map(|tick| {
                s.step(if tick == 1 { &target } else { &[] });
                let other = (s.sim.events().iter())
                    .any(|e| matches!(e, yr_sim::Event::Fired { shooter: 2, .. }));
                (drawn(&mut s), other)
            })
            .collect::<Vec<_>>()
    };
    let (alone, beside) = (run(false), run(true));
    assert!(beside[..7].iter().any(|(_, fired)| *fired));
    for (tick, (one, two)) in alone.iter().zip(&beside).enumerate() {
        assert_eq!(one.0, two.0, "tick {}", tick + 1);
    }
}

#[test]
fn a_gun_at_rest_is_drawn_at_its_exact_heading() {
    let mut s = gun_session(true);
    let mut commands = gun_target(&s, 13, 8).to_vec();
    // Something else that moves keeps the redraws going.
    let id = s.sim.next_id_peek() + 1;
    let Command::Spawn { kind, loco, .. } = commands[0] else {
        unreachable!()
    };
    commands.push(Command::Spawn {
        kind,
        x: Fix::from_int(2),
        y: Fix::from_int(2),
        loco,
        speed: Fix::from_raw(64),
        hp: 100,
        armor: 0,
        weapon: None,
    });
    commands.push(Command::AssignOwner {
        id,
        owner: yr_sim::OWNER_PLAYER,
    });
    s.step(&commands);
    s.step(&[Command::Move {
        id,
        x: Fix::from_int(30),
        y: Fix::from_int(2),
    }]);
    for _ in 0..9 {
        s.step(&[]);
    }
    let heading = s.sim.defence_facing(1).unwrap();
    assert_ne!(heading % 4, 0);
    assert!(s.present_motion(0.3));
    assert_eq!(drawn(&mut s), [heading; 5]);
}

#[test]
fn a_gun_without_a_rate_still_jumps() {
    let mut s = gun_session(false);
    let target = gun_target(&s, 5, 9);
    s.step(&target);
    assert_eq!(drawn(&mut s), [192; 5]);
    assert!(!s.present_motion(0.3));
}

#[test]
fn a_loaded_gun_starts_from_its_saved_heading() {
    let mut s = gun_session(true);
    let target = gun_target(&s, 9, 13);
    s.step(&target);
    s.step(&[]);
    let saved = crate::snapshot::encode(&s).unwrap();
    let mut copy = crate::session::save_tests::fresh("GUN", 200, None);
    copy.kinds = s.kinds.clone();
    crate::snapshot::restore(&mut copy, &saved).unwrap();
    assert_eq!(drawn(&mut copy), [16; 5]);
    copy.step(&[]);
    assert_eq!(drawn(&mut copy), [16, 20, 20, 24, 24]);
}

#[test]
fn a_gun_does_not_sweep_across_a_gap_in_the_ticks() {
    let mut s = gun_session(true);
    let target = gun_target(&s, 5, 9);
    let mut animations = UnitAnimations::default();
    let mut drawn = Vec::new();
    // The animations do not see the third tick.
    for tick in 1..=5 {
        s.sim.step(if tick == 1 { &target } else { &[] });
        if tick != 3 {
            animations.update(&s.sim);
            animations.present(0.5);
            let aim = s.sim.defence_facing(1).unwrap();
            drawn.push((aim, animations.gun_pose(1, aim)));
        }
    }
    assert_eq!(drawn, [(248, 248), (240, 244), (224, 224), (216, 220)]);
}

#[test]
fn a_gun_that_is_gone_is_forgotten() {
    let mut s = gun_session(true);
    let target = gun_target(&s, 5, 9);
    s.step(&target);
    assert_eq!(s.animations.guns.len(), 1);
    s.step(&[Command::Destroy { id: 1 }]);
    assert!(s.sim.buildings().is_empty());
    assert!(s.animations.guns.is_empty());
}

#[test]
fn a_gun_that_comes_out_of_the_fog_does_not_sweep_from_where_it_was_seen() {
    let mut s = gun_session_at(10, yr_sim::OWNER_ENEMY);
    let mut commands = gun_target(&s, 5, 9).to_vec();
    commands.push(Command::AssignOwner {
        id: 2,
        owner: yr_sim::OWNER_PLAYER,
    });
    s.step(&commands);
    let look = |sim: &Sim, animations: &mut UnitAnimations, hidden: bool| {
        let mut sim = sim.clone();
        sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
        // The unit of the player sees the gun, or nothing but its own cell.
        sim.enable_exploration(vec![if hidden { 0 } else { 9 }; 2]);
        let sight = crate::visibility::Sight::new(&sim, false);
        assert_eq!(sight.building(&sim.buildings()[0]), !hidden);
        animations.update_with_sight(sight);
        animations.present(0.5);
        animations.gun_pose(1, sim.defence_facing(1).unwrap())
    };
    let mut animations = UnitAnimations::default();
    let shown: Vec<_> = [false, false, true, true, false, false]
        .map(|hidden| {
            s.sim.step(&[]);
            look(&s.sim, &mut animations, hidden)
        })
        .to_vec();
    let exact = s.sim.defence_facing(1).unwrap();
    // It turns 8 a tick. Only the second and the last look saw two ticks.
    let back = |n: u8| exact.wrapping_add(8 * n);
    assert_eq!(
        shown,
        [back(5), back(4) + 4, back(3), back(2), back(1), exact + 4]
    );
}

#[test]
fn a_save_whose_guns_turn_at_another_rate_is_refused() {
    let saved = crate::snapshot::encode(&gun_session_at(10, yr_sim::OWNER_PLAYER)).unwrap();
    for (rot, fits) in [(10, true), (8, false), (0, true)] {
        let mut setup = gun_session_at(rot, yr_sim::OWNER_PLAYER);
        let result = crate::snapshot::restore(&mut setup, &saved);
        assert_eq!(result.is_ok(), fits, "ROT {rot}: {result:?}");
    }
    // An older save has no rates and fits every setup.
    let older = crate::snapshot::encode(&gun_session_at(0, yr_sim::OWNER_PLAYER)).unwrap();
    crate::snapshot::restore(&mut gun_session_at(10, yr_sim::OWNER_PLAYER), &older).unwrap();
}
