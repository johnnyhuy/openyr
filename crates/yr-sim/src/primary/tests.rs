use super::*;
use crate::{terrain::Loco, Command, Fix, Product, TerrainGrid, UnitSpec, OWNER_ENEMY};

fn place(x: u16, role: Role, owner: u8) -> Command {
    Command::PlaceBuilding {
        kind: 0,
        x,
        y: 4,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power: 0,
        owner,
        role,
    }
}

fn pair(role: Role) -> Sim {
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    sim.set_credits(500);
    sim.step(&[
        place(2, role, OWNER_PLAYER),
        place(10, role, OWNER_PLAYER),
        place(15, role, OWNER_ENEMY),
        place(22, Role::Refinery, OWNER_PLAYER),
    ]);
    sim
}

fn restore(s: &Sim) -> Sim {
    let bytes = s.save_bytes().unwrap();
    let resumed = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(resumed.state_hash(), s.state_hash());
    assert_eq!(resumed.save_bytes().unwrap(), bytes);
    resumed
}

#[test]
fn primary_switch_preserves_paid_work_and_changes_the_exit() {
    for (factory, loco) in [
        (Factory::Infantry, Loco::Foot),
        (Factory::Vehicle, Loco::Track),
    ] {
        let mut s = pair(factory.role());
        s.set_field_timing(vec![0, 5]);
        s.step(&[
            Command::SetRally {
                id: 1,
                cell: (2, 10),
            },
            Command::SetRally {
                id: 2,
                cell: (18, 12),
            },
        ]);
        s.step(&[Command::Produce {
            factory,
            kind: 1,
            cost: 120,
            ticks: 3,
            product: Product::Unit(UnitSpec {
                loco,
                speed: Fix::from_raw(50),
                hp: 50,
                armor: 0,
                weapon: None,
                role: Role::Combat,
            }),
        }]);
        assert_eq!(s.production()[0].paid, 40);
        s.step(&[Command::SetPrimary { id: 2 }]);
        assert_eq!(s.production()[0].paid, 80);
        assert!(s.is_primary_factory(&s.buildings()[1]));
        let mut resumed = restore(&s);
        for game in [&mut s, &mut resumed] {
            game.step(&[]);
            let unit = &game.units()[0];
            assert_eq!((unit.x.to_int_floor(), unit.y.to_int_floor()), (11, 6));
            assert_eq!(unit.target, Some(crate::garrison::centre((18, 12))));
            assert_eq!(game.credits(), 380);
            assert!(game.production().is_empty());
        }
        assert_eq!(s.state_hash(), resumed.state_hash());
    }
}

#[test]
fn primary_loss_clears_the_label_and_keeps_a_working_host() {
    let role = Role::ConstructionYard;
    let mut s = pair(role);
    assert!(s.is_primary_factory(&s.buildings()[0]));
    let mut control = s.clone();
    control.step(&[]);
    s.step(&[
        Command::SetPrimary { id: 3 },
        Command::SetPrimary { id: 4 },
        Command::SetPrimary { id: 99 },
        Command::SetPrimary { id: 1 },
    ]);
    assert_eq!(control.state_hash(), s.state_hash());
    assert_eq!(control.save_bytes().unwrap(), s.save_bytes().unwrap());
    s.step(&[Command::SetPrimary { id: 2 }]);
    control.step(&[]);
    assert_ne!(control.state_hash(), s.state_hash());
    assert_eq!(s.production_host(OWNER_PLAYER, role).unwrap().id, 2);
    assert_eq!(s.production_host(OWNER_ENEMY, role).unwrap().id, 3);
    s.step(&[Command::Sell {
        id: 2,
        cost: 100,
        percent: yr_rules::Decimal::ONE,
    }]);
    let mut s = restore(&s);
    assert!(!s.is_primary_factory(&s.buildings()[0]));
    assert_eq!(s.production_host(OWNER_PLAYER, role).unwrap().id, 1);
    s.step(&[Command::SetPrimary { id: 1 }]);
    assert!(s.is_primary_factory(&s.buildings()[0]));
    s.step(&[Command::Destroy { id: 1 }, place(2, role, OWNER_PLAYER)]);
    let s = restore(&s);
    assert!(s.is_primary_factory(s.buildings().last().unwrap()));
}

#[test]
fn primary_save_validation_checks_owner_id_and_physical_factory() {
    let mut s = pair(Role::ConstructionYard);
    for (key, id) in [
        (Factory::Defence, 2),
        (Factory::Building, 3),
        (Factory::Infantry, 2),
        (Factory::Building, 0),
        (Factory::Vehicle, 99),
    ] {
        let e = s.economies.get_mut(&OWNER_PLAYER).unwrap();
        e.primary.clear();
        e.primary.insert(key, Some(id));
        assert!(s.save_bytes().is_err());
    }
}

#[test]
fn rally_rejects_invalid_hosts_and_cells_and_clears_with_the_host() {
    let mut s = pair(Role::Barracks);
    s.terrain.as_mut().unwrap().cell_mut(7, 8).unwrap().ground = crate::terrain::Ground::Water;
    let mut control = s.clone();
    let cell = (7, 9);
    let mut invalid = Vec::new();
    for (id, bad) in [(3, cell), (4, cell), (1, (2, 4)), (1, (7, 8)), (1, (32, 0))] {
        invalid.push(Command::SetRally { id, cell: bad });
        let mut forged = s.clone();
        forged.buildings[id as usize - 1].rally = Some(bad);
        assert!(forged.save_bytes().is_err());
    }
    s.step(&invalid);
    control.step(&[]);
    assert_eq!(s.state_hash(), control.state_hash());
    let set = Command::SetRally { id: 1, cell };
    s.step(&[set]);
    control.step(&[]);
    assert_ne!(s.state_hash(), control.state_hash());
    let mut s = restore(&s);
    assert_eq!(s.buildings[0].rally, Some(cell));
    s.step(&[Command::Stop { id: 1 }]);
    control.step(&[]);
    assert_eq!(s.save_bytes().unwrap(), control.save_bytes().unwrap());
    s.step(&[
        set,
        Command::Destroy { id: 1 },
        place(2, Role::Barracks, OWNER_PLAYER),
    ]);
    assert!(restore(&s).buildings.iter().all(|b| b.rally.is_none()));
}
