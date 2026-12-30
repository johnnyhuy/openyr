use super::*;
use terrain::{Loco, Overlay, TerrainGrid};

fn slave_unit() -> UnitSpec {
    UnitSpec {
        loco: Loco::Foot,
        speed: Fix::from_int(4),
        hp: 125,
        armor: 0,
        weapon: None,
        rot: 0,
        turret: false,
        role: Role::Harvester,
    }
}

fn roster(count: u8, reload: u32, regen: u32) -> SlaveSpec {
    SlaveSpec {
        kind: 7,
        unit: slave_unit(),
        count,
        reload,
        regen,
        capacity: 1,
        gather_ticks: 1,
    }
}

fn field() -> Sim {
    let mut grid = TerrainGrid::new(0, 0, 16, 12);
    grid.set_resource(8, 6, Overlay::Ore, 4);
    let mut sim = Sim::new(3);
    sim.set_terrain(grid);
    sim.step(&[
        Command::PlaceBuilding {
            kind: 1,
            x: 0,
            y: 0,
            w: 2,
            h: 2,
            hp: 800,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Refinery,
        },
        Command::PlaceBuilding {
            kind: 2,
            x: 4,
            y: 4,
            w: 2,
            h: 2,
            hp: 2000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Refinery,
        },
    ]);
    let miner = sim
        .buildings()
        .iter()
        .find(|b| b.cell == (4, 4))
        .unwrap()
        .id;
    sim.step(&[Command::ArmSlaves {
        id: miner,
        slaves: roster(2, 5, 8),
    }]);
    sim
}

fn slave_count(sim: &Sim, miner: u32) -> usize {
    sim.units()
        .iter()
        .filter(|u| u.hp > 0 && u.master() == Some(miner))
        .count()
}

#[test]
fn slaves_gather_for_their_miner_then_replace_and_pack_away() {
    let mut sim = field();
    let miner = sim
        .buildings()
        .iter()
        .find(|b| b.cell == (4, 4))
        .unwrap()
        .id;
    let decoy = sim
        .buildings()
        .iter()
        .find(|b| b.cell == (0, 0))
        .unwrap()
        .id;
    assert_eq!(
        slave_count(&sim, miner),
        1,
        "first slave leaves immediately"
    );
    for _ in 0..4 {
        sim.step(&[]);
    }
    assert_eq!(slave_count(&sim, miner), 1, "reload holds the second slave");
    sim.step(&[]);
    assert_eq!(slave_count(&sim, miner), 2);

    let mut delivered = false;
    for _ in 0..400 {
        sim.step(&[]);
        if sim
            .drain_events()
            .iter()
            .any(|event| matches!(event, Event::Unloaded { value: 25, .. }))
        {
            delivered = true;
            break;
        }
    }
    assert!(delivered, "a one-bail slave unloaded 25 credits");
    assert!(sim.credits() >= 25 && sim.credits() % 25 == 0);
    let hauler = sim
        .units()
        .iter()
        .find(|u| u.master() == Some(miner))
        .expect("slave still in the field");
    assert!(
        hauler.x.to_int_floor() >= 3,
        "ore returns to the slave miner, not the earlier refinery {decoy}"
    );

    let victim = hauler.id;
    sim.step(&[Command::Destroy { id: victim }]);
    assert_eq!(slave_count(&sim, miner), 1);
    for _ in 0..6 {
        sim.step(&[]);
    }
    assert_eq!(slave_count(&sim, miner), 1, "regen has not finished");
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(slave_count(&sim, miner), 2, "the lost slave is replaced");

    let bytes = sim.save_bytes().unwrap();
    let restored = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(restored.save_bytes().unwrap(), bytes);
    assert_eq!(slave_count(&restored, miner), 2);

    let ids: Vec<u32> = sim
        .units()
        .iter()
        .filter(|u| u.master() == Some(miner))
        .map(|u| u.id)
        .collect();
    sim.step(&[Command::Destroy { id: miner }]);
    let events = sim.drain_events();
    assert!(events
        .iter()
        .any(|event| matches!(event, Event::Died { id } if *id == miner)));
    assert!(ids.iter().all(|id| !events
        .iter()
        .any(|event| { matches!(event, Event::Died { id: died } if died == id) })));
    assert_eq!(slave_count(&sim, miner), 0);
    assert!(sim.units().iter().all(|u| u.master().is_none()));
}

#[test]
fn out_of_range_roster_does_not_arm() {
    let mut sim = field();
    let miner = sim
        .buildings()
        .iter()
        .find(|b| b.cell == (4, 4))
        .unwrap()
        .id;
    sim.buildings.retain(|b| b.id == miner);
    let mut bad = roster(2, 5, 8);
    bad.count = 0;
    sim.step(&[Command::ArmSlaves {
        id: miner,
        slaves: bad,
    }]);
    assert!(
        sim.buildings()[0].slaves.is_some(),
        "the valid roster stays"
    );
    assert_eq!(sim.buildings()[0].slaves.unwrap().spec.count, 2);
}
