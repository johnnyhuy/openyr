use super::*;
use crate::path::{find_path_until, Grid, INITIALISED_CELLS, SEARCHES};
use crate::terrain::{Flattens, Ground, Mover, Overlay, RELABELS};
use crate::{BuildingSpec, Role, WeaponSpec, OWNER_ENEMY};

fn split_water_grid() -> TerrainGrid {
    let mut grid = TerrainGrid::new(0, 0, 32, 32);
    for y in 0..32 {
        grid.cell_mut(16, y).unwrap().ground = Ground::Water;
    }
    grid
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn bound(&mut self, limit: usize) -> usize {
        ((self.next() >> 32) as usize) % limit
    }
}

fn oracle_reachable(
    grid: &TerrainGrid,
    mover: Mover,
    ignore_buildings: bool,
    from: (u16, u16),
    to: (u16, u16),
) -> bool {
    let view = if ignore_buildings {
        Grid::ground(grid)
    } else {
        grid.into()
    };
    find_path_until(view, mover, from, to, &[], |p| p == to).is_some()
}

#[test]
fn unreachable_orders_do_not_search_every_tick() {
    let mut sim = Sim::new(42);
    let mut grid = split_water_grid();
    grid.set_resource(24, 16, Overlay::Ore, 20);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);

    let weapon = Some(WeaponSpec {
        source: None,
        damage: 10,
        rof_ticks: 10,
        range: Fix::from_int(3),
        projectile_speed: Fix::from_int(1),
        verses: [yr_rules::Decimal::ONE; 11],
    });
    let (gx, gy) = centre((24, 10));
    let (sx, sy) = centre((6, 10));
    let (hx, hy) = centre((6, 16));
    let (ex, ey) = centre((24, 20));
    sim.step(&[
        Command::Spawn {
            kind: 0,
            loco: Loco::Track,
            x: sx,
            y: sy,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon,
        },
        Command::Spawn {
            kind: 0,
            loco: Loco::Track,
            x: hx,
            y: hy,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::Spawn {
            kind: 0,
            loco: Loco::Track,
            x: ex,
            y: ey,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_ENEMY,
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        Command::AssignRole {
            id: 2,
            role: Role::Harvester,
        },
        Command::AssignOwner {
            id: 3,
            owner: OWNER_PLAYER,
        },
        Command::AttackMove {
            id: 1,
            x: gx,
            y: gy,
        },
        Command::Harvest { id: 2 },
        Command::Attack { id: 3, target: 1 },
    ]);

    let before_searches = SEARCHES.get();
    let before_cells = INITIALISED_CELLS.get();
    for _ in 0..20 {
        sim.step(&[]);
    }
    let searches = SEARCHES.get() - before_searches;
    let cells = INITIALISED_CELLS.get() - before_cells;
    assert_eq!(
        searches, 0,
        "unreachable orders repeated {searches} full-map searches ({cells} cells)"
    );
    assert_eq!(cells, 0, "unreachable orders initialised {cells} cells");
}

#[test]
fn connectivity_labels_match_full_search_across_3200_mutated_maps() {
    let mut rng = Lcg(0x1828_5eed_cafe_babe);
    let locos = [Loco::Foot, Loco::Track, Loco::Ship, Loco::Fly];
    let grounds = [
        Ground::Clear,
        Ground::Water,
        Ground::Beach,
        Ground::Paved,
        Ground::Road,
        Ground::Rough,
        Ground::Cliff,
        Ground::Absent,
    ];

    for map_index in 0..3_200usize {
        let ox = (rng.bound(9)) as i32;
        let oy = (rng.bound(9)) as i32;
        let w = 6 + rng.bound(7);
        let h = 6 + rng.bound(7);
        let mut tiles = Vec::new();
        for ly in 0..h {
            for lx in 0..w {
                if rng.bound(100) < 8 {
                    continue;
                }
                let raw = match rng.bound(100) {
                    0..=24 => 9,
                    25..=33 => 10,
                    34..=41 => 11,
                    42..=49 => 12,
                    50..=72 => 13,
                    73..=87 => 14,
                    _ => 15,
                };
                let level = rng.bound(5) as u8;
                let ramp = u8::from(rng.bound(100) < 15);
                tiles.push((
                    (ox + lx as i32) as u16,
                    (oy + ly as i32) as u16,
                    level,
                    raw,
                    ramp,
                ));
            }
        }
        let mut grid = TerrainGrid::from_tiles(ox, oy, w, h, tiles.into_iter());
        for ly in 0..h {
            for lx in 0..w {
                let (x, y) = grid.cell_at_local(lx, ly);
                if grid.cell(x, y).is_none() {
                    continue;
                }
                let roll = rng.bound(100);
                if roll < 12 {
                    let fence = (x + y) % 3 == 0;
                    grid.set_overlay(x, y, if fence { Overlay::Fence } else { Overlay::Wall });
                } else if roll < 22 {
                    grid.set_resource(x, y, Overlay::Ore, 3);
                }
                if rng.bound(100) < 16 {
                    grid.set_building(x, y, 1, 1, true);
                }
            }
        }

        // Exercise default, infantry-rough, and asymmetric Foot vs Track land rules.
        match map_index % 4 {
            1 => {
                let mut rules = yr_rules::LandRules::default();
                rules.rough.track = Some(yr_rules::Decimal::ZERO);
                rules.rough.foot = Some(yr_rules::Decimal::HALF);
                grid.configure_land(&rules);
            }
            2 => {
                let mut rules = yr_rules::LandRules::default();
                rules.clear.foot = Some(yr_rules::Decimal::ZERO);
                rules.clear.track = Some(yr_rules::Decimal::ONE);
                grid.configure_land(&rules);
            }
            3 => {
                grid.set_rough_foot(Fix::ZERO);
            }
            _ => {}
        }

        let check_pairs = |g: &TerrainGrid, r: &mut Lcg, phase: &str| {
            let mut blocked_cell = None;
            for ly in 0..h {
                for lx in 0..w {
                    let (x, y) = g.cell_at_local(lx, ly);
                    if g.cell(x, y)
                        .is_some_and(|c| c.building || c.overlay == Overlay::Wall)
                    {
                        blocked_cell = Some((x, y));
                        break;
                    }
                }
                if blocked_cell.is_some() {
                    break;
                }
            }
            let crushers = [Flattens::Fences, Flattens::Walls].map(|flattens| Mover {
                loco: Loco::Track,
                flattens,
            });
            for mover in locos.iter().map(|&loco| loco.into()).chain(crushers) {
                for ignore_buildings in [false, true] {
                    for attempt in 0..4 {
                        let start = if attempt == 0 {
                            blocked_cell.unwrap_or_else(|| g.cell_at_local(r.bound(w), r.bound(h)))
                        } else {
                            g.cell_at_local(r.bound(w), r.bound(h))
                        };
                        let goal = g.cell_at_local(r.bound(w), r.bound(h));
                        let got = g.can_reach(mover, ignore_buildings, start, goal);
                        let expected = oracle_reachable(g, mover, ignore_buildings, start, goal);
                        assert_eq!(
                            got, expected,
                            "map {map_index} ({phase}) {mover:?} ignore_buildings={ignore_buildings} {start:?} -> {goal:?}"
                        );
                    }
                }
            }
        };

        check_pairs(&grid, &mut rng, "initial");

        // Mutate the map in place using every path and re-verify so any stale label fails.
        let (mx, my) = grid.cell_at_local(rng.bound(w), rng.bound(h));
        match map_index % 8 {
            0 => grid.set_building(mx, my, 1, 1, false),
            1 => grid.set_building(mx, my, 1, 1, true),
            2 => grid.set_overlay(mx, my, Overlay::Wall),
            3 => grid.set_overlay(mx, my, Overlay::None),
            4 => {
                if let Some(c) = grid.cell_mut(mx, my) {
                    c.ground = grounds[rng.bound(grounds.len())];
                    c.height = rng.bound(5) as u8;
                    c.ramp = u8::from(rng.bound(2) == 1);
                }
            }
            5 => {
                let mut rules = yr_rules::LandRules::default();
                rules.road.foot = Some(yr_rules::Decimal::ZERO);
                grid.configure_land(&rules);
            }
            6 => grid.set_rough_foot(Fix::ONE),
            _ => grid.reset_movement(),
        }

        check_pairs(&grid, &mut rng, "mutated");
    }
}

#[test]
fn crushers_learn_at_once_what_fills_or_frees_the_only_gap() {
    // A cliff from top to bottom with one gap in it.
    let mut grid = TerrainGrid::new(0, 0, 20, 12);
    for y in 0..12 {
        if y != 6 {
            grid.cell_mut(10, y).unwrap().ground = Ground::Cliff;
        }
    }
    let plain = Mover::from(Loco::Track);
    let tank = Mover {
        flattens: Flattens::Fences,
        ..plain
    };
    let fortress = Mover {
        flattens: Flattens::Walls,
        ..plain
    };
    let through = |grid: &TerrainGrid| {
        [plain, tank, fortress].map(|mover| {
            let can = |ignore| grid.can_reach(mover, ignore, (4, 6), (16, 6));
            (can(false), can(true))
        })
    };
    let (open, shut, built) = ((true, true), (false, false), (false, true));
    // Every line also fills the cached labels that the next one must drop.
    assert_eq!(through(&grid), [open, open, open]);
    grid.set_overlay(10, 6, Overlay::Wall);
    assert_eq!(through(&grid), [shut, shut, open], "a wall goes up");
    grid.set_overlay(10, 6, Overlay::Fence);
    assert_eq!(through(&grid), [shut, open, open], "a fence instead");
    grid.set_overlay(10, 6, Overlay::None);
    assert_eq!(through(&grid), [open, open, open], "nothing left");

    // The same gap while fences and walls elsewhere keep their labels in use.
    grid.set_overlay(2, 2, Overlay::Fence);
    grid.set_overlay(3, 3, Overlay::Wall);
    assert_eq!(through(&grid), [open, open, open]);
    grid.set_building(10, 6, 1, 1, true);
    assert_eq!(through(&grid), [built, built, built], "a building");
    grid.set_building(10, 6, 1, 1, false);
    assert_eq!(through(&grid), [open, open, open], "the building falls");
}

#[test]
fn unit_waiting_behind_wall_or_building_sets_off_on_destruction_tick() {
    for obstacle in ["wall", "building"] {
        let mut sim = Sim::new(99);
        let mut grid = TerrainGrid::new(0, 0, 20, 12);
        if obstacle == "wall" {
            for y in 0..12 {
                grid.set_overlay(10, y, Overlay::Wall);
            }
        } else {
            for y in 0..12 {
                if y != 6 {
                    grid.cell_mut(10, y).unwrap().ground = Ground::Cliff;
                }
            }
        }
        sim.set_terrain(grid);
        sim.set_field_timing(vec![5]);

        let (sx, sy) = centre((4, 6));
        let (gx, gy) = centre((16, 6));
        let mut init = vec![
            Command::Spawn {
                kind: 0,
                loco: Loco::Track,
                x: sx,
                y: sy,
                speed: Fix::from_raw(180),
                hp: 200,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: 1,
                owner: OWNER_ENEMY,
            },
            Command::AttackMove {
                id: 1,
                x: gx,
                y: gy,
            },
        ];
        if obstacle == "building" {
            init.push(Command::PlaceMapBuilding {
                kind: 1,
                x: 10,
                y: 6,
                spec: BuildingSpec {
                    w: 1,
                    h: 1,
                    hp: 50,
                    armor: 0,
                    power: 0,
                    role: Role::Combat,
                    adjacent: 0,
                    base_normal: true,
                    free_unit: None,
                    slaves: None,
                    water_bound: false,
                },
                health: 256,
                owner: OWNER_PLAYER,
            });
        }
        sim.step(&init);

        let before = SEARCHES.get();
        for _ in 0..12 {
            sim.step(&[]);
        }
        assert_eq!(
            SEARCHES.get() - before,
            0,
            "{obstacle}: waiting unit searched while blocked"
        );
        assert_eq!(cell(&sim.units()[0]), (4, 6));

        // Compare against a freshly reloaded snapshot right when the obstacle clears.
        let saved = sim.save_bytes().unwrap();
        let mut fresh = Sim::from_save_bytes(&saved).unwrap();
        if obstacle == "wall" {
            sim.terrain
                .as_mut()
                .unwrap()
                .set_overlay(10, 6, Overlay::None);
            fresh
                .terrain
                .as_mut()
                .unwrap()
                .set_overlay(10, 6, Overlay::None);
            sim.step(&[]);
            fresh.step(&[]);
        } else {
            let b_id = sim.buildings()[0].id;
            let sell = [Command::Sell {
                id: b_id,
                cost: 100,
                percent: yr_rules::Decimal::HALF,
            }];
            sim.step(&sell);
            fresh.step(&sell);
        }
        assert!(
            !sim.units()[0].path.is_empty(),
            "{obstacle}: unit did not set off on the tick the gap opened"
        );
        assert!(sim.units()[0].path.contains(&(10, 6)));
        assert_eq!(sim.state_hash(), fresh.state_hash());
        assert_eq!(sim.save_bytes().unwrap(), fresh.save_bytes().unwrap());
    }
}

#[test]
fn invalidation_relabels_only_what_changed_and_skips_bails() {
    let mut grid = TerrainGrid::new(0, 0, 16, 16);
    grid.set_resource(5, 5, Overlay::Ore, 4);
    grid.set_building(8, 0, 1, 16, true);

    let before = RELABELS.get();
    assert!(!grid.can_reach(Loco::Track, false, (2, 5), (12, 5)));
    assert_eq!(RELABELS.get() - before, 1, "first query builds layer");
    // Foot shares the same passability profile as Track on default terrain.
    assert!(!grid.can_reach(Loco::Foot, false, (2, 5), (12, 5)));
    assert_eq!(RELABELS.get() - before, 1, "Foot reuses Track layer");

    // Taking bails (including draining the last bail) must not relabel.
    for _ in 0..4 {
        assert_eq!(grid.take_bail(5, 5), Some(Overlay::Ore));
        assert!(!grid.can_reach(Loco::Track, false, (2, 5), (12, 5)));
    }
    assert_eq!(RELABELS.get() - before, 1, "take_bail must not relabel");

    // Placing/clearing non-wall overlays must not relabel.
    grid.set_overlay(5, 5, Overlay::Gem);
    grid.set_resource(5, 5, Overlay::Ore, 2);
    assert!(!grid.can_reach(Loco::Track, false, (2, 5), (12, 5)));
    assert_eq!(RELABELS.get() - before, 1, "ore overlay must not relabel");

    // Ground layer (ignore_buildings) builds once and survives set_building.
    assert!(grid.can_reach(Loco::Track, true, (2, 5), (12, 5)));
    assert_eq!(RELABELS.get() - before, 2);

    // A no-op set_building does not relabel either layer.
    grid.set_building(8, 5, 1, 1, true);
    assert!(!grid.can_reach(Loco::Track, false, (2, 5), (12, 5)));
    assert_eq!(RELABELS.get() - before, 2, "no-op set_building skipped");

    // Opening a building invalidates only the building-respecting layer.
    grid.set_building(8, 5, 1, 1, false);
    assert!(grid.can_reach(Loco::Track, true, (2, 5), (12, 5)));
    assert_eq!(
        RELABELS.get() - before,
        2,
        "set_building must not relabel ground layer"
    );
    assert!(grid.can_reach(Loco::Track, false, (2, 5), (12, 5)));
    assert_eq!(RELABELS.get() - before, 3, "building layer rebuilt");

    // Wall overlay invalidates both layers.
    for y in 0..16 {
        grid.set_overlay(8, y, Overlay::Wall);
    }
    assert!(!grid.can_reach(Loco::Track, true, (2, 5), (12, 5)));
    assert!(!grid.can_reach(Loco::Track, false, (2, 5), (12, 5)));
    assert_eq!(RELABELS.get() - before, 5);

    // Replacing a wall via set_resource also invalidates.
    grid.set_resource(8, 5, Overlay::Ore, 1);
    assert!(grid.can_reach(Loco::Track, true, (2, 5), (12, 5)));
    assert!(grid.can_reach(Loco::Track, false, (2, 5), (12, 5)));

    // Asymmetric LandRules separate Foot and Track layers cleanly.
    for y in 0..16 {
        grid.cell_mut(6, y).unwrap().ground = Ground::Rough;
    }
    let mut rules = yr_rules::LandRules::default();
    rules.rough.track = Some(yr_rules::Decimal::ZERO);
    rules.rough.foot = Some(yr_rules::Decimal::HALF);
    grid.configure_land(&rules);
    assert!(grid.can_reach(Loco::Foot, false, (2, 5), (12, 5)));
    assert!(!grid.can_reach(Loco::Track, false, (2, 5), (12, 5)));

    // Clones start with fresh caches and preserve identical hashes.
    let hash_before = grid.hash();
    let cloned = grid.clone();
    assert_eq!(cloned.hash(), hash_before);
    let before_clone = RELABELS.get();
    assert!(cloned.can_reach(Loco::Foot, false, (2, 5), (12, 5)));
    assert_eq!(RELABELS.get() - before_clone, 1, "clone rebuilds labels");
}

#[test]
fn player_approach_obstruction_computer_and_legacy_keep_exact_behaviour() {
    // Player unit moves up to a sealed building wall on non-legacy; computer
    // and legacy matches stay put without repeated searches.
    for (owner, legacy, expect_approach) in [
        (OWNER_PLAYER, false, true),
        (OWNER_ENEMY, false, false),
        (OWNER_PLAYER, true, false),
    ] {
        let mut grid = TerrainGrid::new(0, 0, 16, 10);
        grid.set_building(8, 0, 1, 10, true);
        let mut sim = if legacy {
            Sim::new_with_legacy_kernels(42)
        } else {
            Sim::new(42)
        };
        sim.set_terrain(grid);
        if !legacy {
            sim.set_field_timing(vec![5]);
        }
        let (sx, sy) = centre((3, 5));
        let (gx, gy) = centre((12, 5));
        sim.step(&[
            Command::Spawn {
                kind: 0,
                loco: Loco::Track,
                x: sx,
                y: sy,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner { id: 1, owner },
            Command::Move {
                id: 1,
                x: gx,
                y: gy,
            },
        ]);
        if expect_approach {
            assert_eq!(
                sim.units()[0].path.back(),
                Some(&(7, 5)),
                "player should approach the building wall"
            );
        } else {
            assert!(
                sim.units()[0].path.is_empty() && sim.units()[0].target.is_none(),
                "owner={owner} legacy={legacy} should clear target without approaching"
            );
        }
    }
}

#[test]
fn cut_off_refinery_skips_full_map_searches() {
    let mut sim = Sim::new(42);
    let mut grid = split_water_grid();
    grid.set_resource(6, 10, Overlay::Ore, 10);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();

    let (hx, hy) = centre((6, 10));
    sim.step(&[
        Command::PlaceMapBuilding {
            kind: 1,
            x: 22,
            y: 10,
            spec: BuildingSpec {
                w: 2,
                h: 2,
                hp: 400,
                armor: 0,
                power: 0,
                role: Role::Refinery,
                adjacent: 0,
                base_normal: true,
                free_unit: None,
                slaves: None,
                water_bound: false,
            },
            health: 256,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 0,
            loco: Loco::Track,
            x: hx,
            y: hy,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        Command::AssignRole {
            id: 2,
            role: Role::Harvester,
        },
        Command::Harvest { id: 2 },
    ]);
    let before = SEARCHES.get();
    for _ in 0..80 {
        sim.step(&[]);
    }
    assert_eq!(
        SEARCHES.get() - before,
        0,
        "harvester with cut-off refinery should not run full-map searches"
    );
}

#[test]
fn blocked_start_corners_ramps_and_absent_cells_match_full_search() {
    // 1) Diagonal exit from a blocked start must respect both orthogonal corners.
    let mut grid = TerrainGrid::new(0, 0, 5, 5);
    grid.set_building(1, 1, 1, 1, true);
    grid.set_building(2, 1, 1, 1, true);
    grid.set_building(1, 2, 1, 1, true);
    // (1, 1) cannot cut diagonally into (2, 2) because both corners (2, 1) and (1, 2) are blocked.
    // Put a wall ring separating (0, 0)/(1, 0)/(0, 1) from (2, 2) so diagonal would be the only bridge.
    for (x, y) in [(3, 0), (3, 1), (3, 2), (0, 3), (1, 3), (2, 3), (3, 3)] {
        grid.set_overlay(x, y, Overlay::Wall);
    }
    grid.set_overlay(2, 0, Overlay::Wall);
    grid.set_overlay(0, 2, Overlay::Wall);
    assert!(!grid.can_reach(Loco::Track, false, (1, 1), (2, 2)));
    assert_eq!(
        grid.can_reach(Loco::Track, false, (1, 1), (2, 2)),
        oracle_reachable(&grid, Loco::Track.into(), false, (1, 1), (2, 2))
    );
    // Opening one corner still leaves the other corner blocked.
    grid.set_building(2, 1, 1, 1, false);
    // Now (1,1) -> (2,1) -> (2,2) is an orthogonal path!
    assert!(grid.can_reach(Loco::Track, false, (1, 1), (2, 2)));
    assert_eq!(
        grid.can_reach(Loco::Track, false, (1, 1), (2, 2)),
        oracle_reachable(&grid, Loco::Track.into(), false, (1, 1), (2, 2))
    );

    // 2) Height step > 1 blocks ground units until a ramp is placed, while ships/flyers ignore height.
    let mut cliff = TerrainGrid::new(0, 0, 5, 3);
    for y in 0..3 {
        for x in 2..5 {
            cliff.cell_mut(x, y).unwrap().height = 3;
        }
    }
    assert!(!cliff.can_reach(Loco::Foot, false, (0, 1), (4, 1)));
    assert!(!cliff.can_reach(Loco::Track, false, (0, 1), (4, 1)));
    assert!(cliff.can_reach(Loco::Fly, false, (0, 1), (4, 1)));
    cliff.cell_mut(2, 1).unwrap().ramp = 1;
    assert!(cliff.can_reach(Loco::Foot, false, (0, 1), (4, 1)));
    assert!(cliff.can_reach(Loco::Track, false, (0, 1), (4, 1)));

    // 3) Diagonal step across height-cliff corners: (0,0) and (1,1) at height 0,
    // (1,0) and (0,1) at height 3 (still passable). Diagonal (0,0)->(1,1) is legal!
    let mut diag = TerrainGrid::new(0, 0, 2, 2);
    diag.cell_mut(1, 0).unwrap().height = 3;
    diag.cell_mut(0, 1).unwrap().height = 3;
    assert!(diag.can_reach(Loco::Foot, false, (0, 0), (1, 1)));
    assert!(diag.can_reach(Loco::Foot, false, (1, 0), (0, 1)));
    assert!(!diag.can_reach(Loco::Foot, false, (0, 0), (1, 0)));

    // 4) Absent gap separates even Fly units.
    let sparse = TerrainGrid::from_tiles(
        0,
        0,
        5,
        3,
        (0..3u16).flat_map(|y| [0u16, 1, 3, 4].into_iter().map(move |x| (x, y, 0, 13, 0))),
    );
    assert!(!sparse.can_reach(Loco::Fly, false, (0, 1), (4, 1)));
    assert!(sparse.can_reach(Loco::Fly, false, (0, 1), (1, 2)));
}

#[test]
fn a_new_movement_profile_relabels_the_whole_map() {
    // Rough ground across the middle lets infantry through only for as long
    // as their profile gives it a speed.
    let mut grid = TerrainGrid::new(0, 0, 16, 16);
    for y in 0..16 {
        grid.cell_mut(8, y).unwrap().ground = Ground::Rough;
    }
    let crosses = |grid: &TerrainGrid| {
        [false, true].map(|bare| grid.can_reach(Loco::Foot, bare, (2, 5), (12, 5)))
    };
    assert_eq!(crosses(&grid), [true; 2]);
    grid.set_rough_foot(Fix::ZERO);
    assert_eq!(crosses(&grid), [false; 2]);
    grid.set_rough_foot(Fix::ONE);
    assert_eq!(crosses(&grid), [true; 2]);
    grid.set_rough_foot(Fix::ZERO);
    assert_eq!(crosses(&grid), [false; 2]);
    grid.reset_movement();
    assert_eq!(crosses(&grid), [true; 2]);
}

#[test]
fn unreachable_boarding_and_garrison_skip_full_map_searches() {
    let (water, open) = (split_water_grid(), TerrainGrid::new(0, 0, 32, 32));
    assert_eq!(boarding_and_garrison_searches(water), (0, [false; 2]));
    // The same two orders are good ones once nothing is in the way.
    let (searches, taken) = boarding_and_garrison_searches(open);
    assert_eq!(taken, [true; 2]);
    assert!(searches > 0);
}

/// Searches made by an order to board and an order to enter a house, and
/// whether the soldier sets off for each.
fn boarding_and_garrison_searches(grid: TerrainGrid) -> (usize, [bool; 2]) {
    use crate::GarrisonType;
    let mut sim = Sim::new(42);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5, 5, 5]);
    let ini = yr_formats::IniFile::parse(
        "[InfantryTypes]\n0=GI\n[VehicleTypes]\n0=FV\n[GI]\nSize=1\n[FV]\nPassengers=5\nSizeLimit=5\nSpeed=6\n",
    );
    let rules = yr_rules::Rules::load(&ini, &yr_formats::IniFile::default());
    sim.configure_transports(&["GI".into(), "FV".into(), "HOUSE".into()], &rules);
    sim.configure_garrisons(vec![
        GarrisonType::Infantry,
        GarrisonType::Ineligible,
        GarrisonType::Building(4),
    ]);

    let (fx, fy) = centre((4, 10));
    let (cx, cy) = centre((24, 10));
    sim.step(&[
        Command::Spawn {
            kind: 0,
            loco: Loco::Foot,
            x: fx,
            y: fy,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 1,
            loco: Loco::Track,
            x: cx,
            y: cy,
            speed: Fix::ONE,
            hp: 200,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        Command::PlaceMapBuilding {
            kind: 2,
            x: 24,
            y: 16,
            spec: BuildingSpec {
                w: 2,
                h: 2,
                hp: 400,
                armor: 0,
                power: 0,
                role: Role::Combat,
                adjacent: 0,
                base_normal: true,
                free_unit: None,
                slaves: None,
                water_bound: false,
            },
            health: 256,
            owner: crate::OWNER_NEUTRAL,
        },
    ]);

    let before = SEARCHES.get();
    let taken = [
        Command::Board { id: 1, carrier: 2 },
        Command::EnterBuilding { id: 1, building: 3 },
    ]
    .map(|order| {
        sim.step(&[order]);
        sim.units()[0].target.is_some()
    });
    (SEARCHES.get() - before, taken)
}
