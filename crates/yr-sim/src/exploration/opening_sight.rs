use super::*;
use crate::{terrain::Loco, Command, Fix, Role};
use CellKnowledge::{Explored, Unexplored, Visible};
use SightGeometry::{Circular, Octagonal};

fn start(radius: u8, geometry: SightGeometry) -> Sim {
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 33, 33));
    sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(16),
            y: Fix::from_int(16),
            loco: Loco::Track,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.enable_exploration_with_geometry(vec![radius, 8], geometry);
    sim
}

fn record(sim: &Sim, label: &str) {
    for y in 0..33 {
        let row: String = (0..33)
            .map(|x| match sim.cell_knowledge(OWNER_PLAYER, x, y).unwrap() {
                Visible => 'V',
                Explored => '.',
                Unexplored => '#',
            })
            .collect();
        println!("sight {label} {} {y} {row}", sim.tick());
    }
}

#[test]
fn measured_rows_cover_four_edges_without_growing_a_circle() {
    // Exposed widths from the middle row outwards, including both ends.
    let samples: &[(u8, &[i32])] = &[
        (0, &[1]),
        (1, &[3, 3]),
        (2, &[5, 5, 3]),
        (3, &[7, 7, 5, 3]),
        (5, &[11, 11, 9, 9, 7, 3]),
        (6, &[13, 13, 11, 11, 9, 7, 3]),
        (7, &[15, 15, 13, 13, 11, 11, 7, 3]),
        (8, &[17, 17, 15, 15, 13, 13, 11, 7, 3]),
        (10, &[21, 21, 19, 19, 17, 17, 15, 15, 11, 7, 3]),
    ];
    for &(radius, widths) in samples {
        let sim = start(radius, Octagonal);
        for y in 0..33u16 {
            let width = widths
                .get(usize::from(y.abs_diff(16)))
                .copied()
                .unwrap_or(0);
            for x in 0..33u16 {
                let expected = if 2 * i32::from(x.abs_diff(16)) < width {
                    Visible
                } else {
                    Unexplored
                };
                assert_eq!(
                    sim.cell_knowledge(OWNER_PLAYER, x, y),
                    Some(expected),
                    "radius {radius}, ({x},{y})"
                );
                assert_eq!(sim.cell_knowledge(OWNER_ENEMY, x, y), Some(Unexplored));
            }
        }
        if matches!(radius, 6 | 10) {
            record(&start(radius, Circular), &format!("circle{radius}"));
            record(&sim, &format!("octagon{radius}"));
        }
    }
}

#[test]
fn a_scout_leaves_memory_and_continues_the_same_route_after_loading() {
    let mut sim = start(6, Octagonal);
    sim.step(&[Command::Move {
        id: 1,
        x: Fix::from_int(28),
        y: Fix::from_int(16),
    }]);
    let bytes = sim.save_bytes().unwrap();
    let mut other = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(other.save_bytes().unwrap(), bytes);
    for _ in 0..24 {
        other.step(&[]);
        sim.step(&[]);
        assert_eq!(other.state_hash(), sim.state_hash());
    }
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 10, 15), Some(Explored));
    assert!(!PlayerSight::Current.cell(&sim, 10, 15));
    assert!(PlayerSight::Explored.cell(&sim, 10, 15));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 27, 10), Some(Visible));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 26, 9), Some(Unexplored));
    assert_eq!(other.save_bytes().unwrap(), sim.save_bytes().unwrap());
}

#[test]
fn a_yard_keeps_its_foundation_but_only_projects_sight_from_the_origin() {
    let mut sim = start(6, Octagonal);
    sim.step(&[
        Command::Remove { id: 1 },
        Command::PlaceBuilding {
            kind: 1,
            x: 15,
            y: 15,
            w: 4,
            h: 4,
            hp: 100,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::ConstructionYard,
        },
    ]);
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 14, 7), Some(Visible));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 23, 16), Some(Visible));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 24, 16), Some(Unexplored));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 23, 17), Some(Unexplored));
    let saved = sim.save_bytes().unwrap();
    let mut legacy = sim.clone();
    legacy.enable_exploration(vec![6, 8]);
    assert_eq!(legacy.cell_knowledge(OWNER_PLAYER, 24, 16), Some(Visible));
    record(&legacy, "footprint");
    record(&sim, "origin");
    let mut restored = Sim::from_save_bytes(&saved).unwrap();
    restored.set_terrain(TerrainGrid::new(0, 0, 33, 33));
    assert_eq!(
        restored.cell_knowledge(OWNER_PLAYER, 24, 16),
        Some(Unexplored)
    );
    restored.enable_exploration_with_geometry(vec![0, 0], Octagonal);
    for y in 15..19 {
        for x in 15..19 {
            assert_eq!(restored.cell_knowledge(OWNER_PLAYER, x, y), Some(Visible));
        }
    }
    assert_eq!(
        restored.cell_knowledge(OWNER_PLAYER, 19, 18),
        Some(Unexplored)
    );
}

#[test]
fn geometry_is_hashed_before_two_matching_views_diverge() {
    let old = start(0, Circular);
    let new = start(0, Octagonal);
    let buildings = start(0, SightGeometry::BuildingOrigin);
    assert_ne!(new.state_hash(), buildings.state_hash());
    assert_ne!(old.state_hash(), new.state_hash());
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        new.setup_fingerprint_bytes().unwrap()
    );
    for (mut sim, shape) in [
        (old, Circular),
        (new, Octagonal),
        (buildings, SightGeometry::BuildingOrigin),
    ] {
        let bytes = sim.save_bytes().unwrap();
        sim = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(sim.exploration.as_ref().unwrap().geometry, shape);
        assert_eq!(sim.save_bytes().unwrap(), bytes);
    }
}

#[test]
fn occupied_sight_uses_the_first_barracks_cell_and_preserves_its_foundation() {
    for (geometry, far_edge) in [
        (Octagonal, Visible),
        (SightGeometry::BuildingOrigin, Unexplored),
    ] {
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 33, 33));
        sim.enable_exploration_with_geometry(vec![7], geometry);
        sim.step(&[Command::PlaceBuilding {
            kind: 0,
            x: 16,
            y: 16,
            w: 3,
            h: 2,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Barracks,
        }]);
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 23, 17), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 24, 17), Some(far_edge));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 23, 17), Some(Unexplored));
        let saved = sim.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(restored.save_bytes().unwrap(), saved);
        restored.step(&[Command::Destroy { id: 1 }]);
        assert_eq!(
            restored.cell_knowledge(OWNER_PLAYER, 23, 17),
            Some(Explored)
        );
        sim.enable_exploration_with_geometry(vec![0], geometry);
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 18, 17), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 19, 17), Some(Unexplored));
    }
}
