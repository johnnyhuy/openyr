use super::*;
use crate::{
    garrison::centre, terrain::Loco, Command, Event, Role, TerrainGrid, UnitSpec, OWNER_ENEMY,
    OWNER_PLAYER,
};
use yr_formats::IniFile;

const KINDS: [&str; 3] = ["V3", "BSUB", "TARGET"];
const RULES: &str = "
[VehicleTypes]
0=V3
1=BSUB
2=TARGET
[AircraftTypes]
0=ROCKET
1=CMISL
[V3]
Primary=V3Launcher
Spawns=ROCKET
SpawnsNumber=1
[BSUB]
Primary=BoomerTorpedo
Secondary=CruiseLauncher
Naval=yes
Underwater=yes
NavalTargeting=7
LandTargeting=2
Spawns=CMISL
SpawnsNumber=2
SpawnRegenRate=80
SpawnReloadRate=0
[ROCKET]
MissileSpawn=yes
Speed=20
[CMISL]
MissileSpawn=yes
Speed=20
[V3Launcher]
Damage=1
ROF=80
Range=20
MinimumRange=4
Projectile=Command
Spawner=yes
Warhead=Trigger
[CruiseLauncher]
Damage=1
ROF=80
Range=20
MinimumRange=8
Projectile=Command
Spawner=yes
Burst=2
Warhead=Trigger
[BoomerTorpedo]
Damage=25
ROF=80
Range=8
Projectile=Torpedo
Speed=20
Warhead=Payload
[Command]
Inviso=yes
[Torpedo]
[Trigger]
[Payload]
CellSpread=1.5
PercentAtMax=.25
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[General]
V3RocketType=ROCKET
V3RocketDamage=100
V3RocketPauseFrames=3
V3RocketTiltFrames=2
CMislType=CMISL
CMislDamage=100
CMislPauseFrames=3
CMislTiltFrames=2
[CombatDamage]
V3Warhead=Payload
CMislWarhead=Payload
";

fn rules() -> Rules {
    Rules::load(&IniFile::parse(RULES), &IniFile::default())
}

fn scene(kind: u16) -> (Sim, u32, u32) {
    let rules = rules();
    let kinds = KINDS.map(String::from);
    let mut sim = Sim::new(42);
    let mut grid = TerrainGrid::new(0, 0, 24, 18);
    if kind == 1 {
        for x in 0..=6 {
            grid.cell_mut(x, 5).unwrap().ground = Ground::Water;
        }
    }
    sim.set_terrain(grid);
    sim.enable_ground_fire();
    sim.configure_launchers(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_naval(&kinds, &rules);
    sim.configure_fleet(&kinds, &rules);
    let weapon = if kind == 0 {
        "V3Launcher"
    } else {
        "BoomerTorpedo"
    };
    let id = sim.spawn_owned(
        kind,
        &UnitSpec {
            loco: if kind == 0 { Loco::Track } else { Loco::Ship },
            speed: Fix::ZERO,
            hp: 500,
            armor: 0,
            weapon: WeaponSpec::trigger(&rules, weapon),
            role: Role::Combat,
        },
        (3, 5),
        OWNER_PLAYER,
    );
    let mark = sim.spawn_owned(
        2,
        &UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp: 500,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        },
        (13, 5),
        OWNER_ENEMY,
    );
    (sim, id, mark)
}

fn fire(sim: &mut Sim, shooter: u32, target: u32, kind: u16) {
    sim.drain_events();
    sim.step(&[Command::Attack {
        id: shooter,
        target,
    }]);
    assert_launch(sim, shooter, kind);
}

fn assert_launch(sim: &mut Sim, shooter: u32, kind: u16) {
    assert_eq!(sim.projectiles().len(), 1);
    assert!(sim.projectiles()[0].launch.is_some());
    assert!(sim.drain_events().into_iter().any(|event| matches!(
        event, Event::Fired { shooter: id, secondary, .. }
            if id == shooter && secondary == (kind == 1)
    )));
}

fn advance_restoring_each_tick(sim: &mut Sim, orders: &[Command]) -> Vec<(Fix, Fix)> {
    let mut impacts = Vec::new();
    for tick in 0..120 {
        let bytes = sim.save_bytes().unwrap();
        let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(loaded.save_bytes().unwrap(), bytes);
        assert_eq!(loaded.state_hash(), sim.state_hash());
        let orders = if tick == 0 { orders } else { &[] };
        sim.step(orders);
        loaded.step(orders);
        assert_eq!(loaded.state_hash(), sim.state_hash());
        let events = sim.drain_events();
        assert_eq!(loaded.drain_events(), events);
        impacts.extend(events.into_iter().filter_map(|event| match event {
            Event::Impact { x, y, .. } => Some((x, y)),
            _ => None,
        }));
        if sim.projectiles().is_empty() {
            return impacts;
        }
    }
    panic!("missile never arrived");
}

#[test]
fn v3_and_boomer_keep_the_cell_the_target_occupied_on_release() {
    let launch_cell = centre((13, 5));
    for kind in [0, 1] {
        for uses_cells in [false, true] {
            let (mut sim, shooter, target) = scene(kind);
            let setup = sim.setup_fingerprint_bytes().unwrap();
            let hash = sim.state_hash();
            if uses_cells {
                sim.configure_rocket_aim(&KINDS.map(String::from), &rules());
                assert_ne!(sim.state_hash(), hash);
                assert_eq!(sim.setup_fingerprint_bytes().unwrap(), setup);
            }
            fire(&mut sim, shooter, target, kind);
            assert_eq!(
                sim.projectiles()[0].ground_target(),
                uses_cells.then_some(launch_cell),
                "{} tick {}",
                KINDS[usize::from(kind)],
                sim.tick()
            );
            let (x, y) = centre((13, 14));
            let hits = advance_restoring_each_tick(
                &mut sim,
                &[
                    Command::Stop { id: shooter },
                    Command::Move { id: target, x, y },
                ],
            );
            let mark = sim.ground_unit(target).unwrap();
            assert_ne!((mark.x, mark.y), launch_cell);
            if uses_cells {
                assert_eq!(hits, [launch_cell]);
                assert_eq!(mark.hp, 500);
            } else {
                assert_eq!(hits.len(), 1);
                assert_ne!(hits[0], launch_cell);
                assert!(mark.hp < 500);
            }
        }
    }
}

#[test]
fn v3_and_boomer_still_burst_when_their_original_target_disappears() {
    for kind in [0, 1] {
        for uses_cells in [false, true] {
            let (mut sim, shooter, target) = scene(kind);
            if uses_cells {
                sim.configure_rocket_aim(&KINDS.map(String::from), &rules());
            }
            fire(&mut sim, shooter, target, kind);
            let hits = advance_restoring_each_tick(
                &mut sim,
                &[
                    Command::Stop { id: shooter },
                    Command::Destroy { id: target },
                ],
            );
            assert!(sim.ground_unit(target).is_none());
            if uses_cells {
                assert_eq!(hits, [centre((13, 5))]);
            } else {
                assert!(hits.is_empty());
            }
        }
    }
}

#[test]
fn v3_and_boomer_missiles_damage_stationary_units_and_outlast_building_sales() {
    for kind in [0, 1] {
        let (mut sim, shooter, target) = scene(kind);
        sim.configure_rocket_aim(&KINDS.map(String::from), &rules());
        fire(&mut sim, shooter, target, kind);
        let hits = advance_restoring_each_tick(&mut sim, &[Command::Stop { id: shooter }]);
        assert_eq!(hits, [centre((13, 5))]);
        assert!(sim.ground_unit(target).unwrap().hp < 500);

        let (mut sim, shooter, target) = scene(kind);
        sim.configure_rocket_aim(&KINDS.map(String::from), &rules());
        let building = sim.next_id_peek();
        sim.step(&[
            Command::Destroy { id: target },
            Command::PlaceBuilding {
                kind: 2,
                x: 13,
                y: 5,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: 0,
                owner: OWNER_PLAYER,
                role: Role::Combat,
            },
        ]);
        sim.drain_events();
        sim.step(&[
            Command::AssignOwner {
                id: shooter,
                owner: OWNER_ENEMY,
            },
            Command::Attack {
                id: shooter,
                target: building,
            },
        ]);
        assert_launch(&mut sim, shooter, kind);
        // A two-by-two footprint uses the cell at (14, 6).
        let hits = advance_restoring_each_tick(
            &mut sim,
            &[
                Command::Stop { id: shooter },
                Command::Sell {
                    id: building,
                    cost: 100,
                    percent: yr_rules::Decimal::ONE,
                },
            ],
        );
        assert!(sim.buildings().iter().all(|b| b.id != building));
        assert_eq!(hits, [centre((14, 6))]);
    }
}

#[test]
fn each_boomer_cruise_missile_uses_its_own_release_cell() {
    let (mut sim, shooter, target) = scene(1);
    sim.configure_rocket_aim(&KINDS.map(String::from), &rules());
    fire(&mut sim, shooter, target, 1);
    let first_cell = centre((13, 5));
    assert_eq!(sim.projectiles()[0].ground_target(), Some(first_cell));

    let (x, y) = centre((13, 14));
    sim.step(&[Command::Move { id: target, x, y }]);
    for _ in 0..60 {
        if sim.drain_events().into_iter().any(|event| {
            matches!(
                event, Event::Fired { shooter: id, secondary: true, follow_up: true, .. }
                    if id == shooter
            )
        }) {
            let mark = sim.ground_unit(target).unwrap();
            let second_cell = centre((mark.x.to_int_floor() as u16, mark.y.to_int_floor() as u16));
            assert_ne!(first_cell, second_cell);
            assert_eq!(
                sim.projectiles().last().unwrap().ground_target(),
                Some(second_cell)
            );
            return;
        }
        sim.step(&[]);
    }
    panic!("Boomer did not release its second cruise missile");
}
