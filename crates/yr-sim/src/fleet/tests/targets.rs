//! Which targets the three ships take, with authored stand-ins that carry
//! the same targeting keys.
use super::*;

const TARGETS: &str = "
[General]
FlightLevel=1500
ReloadRate=.3
PadAircraft=PLANE
ArrowType=ARROW
ArrowDamage=100
[BuildingTypes]
0=PAD
1=HOUSE
[AircraftTypes]
0=PLANE
1=ARROW
[VehicleTypes]
0=CRUISER
1=FLAKBOAT
2=BOMBARD
3=TANK
4=SHIP
5=DIVER
[InfantryTypes]
0=MAN
[CRUISER]
Primary=Skyward
Naval=yes
NavalTargeting=6
LandTargeting=1
SpeedType=Float
[FLAKBOAT]
Primary=Surface
Secondary=Flak
Naval=yes
SpeedType=Float
[BOMBARD]
Primary=Lobber
Naval=yes
CanPassiveAquire=no
Spawns=ARROW
SpawnsNumber=2
SpawnRegenRate=80
SpeedType=Float
[SHIP]
Naval=yes
SpeedType=Float
[DIVER]
Naval=yes
Underwater=yes
SpeedType=Float
[TANK]
[MAN]
[HOUSE]
[PAD]
Factory=AircraftType
Helipad=yes
UnitReload=yes
NumberOfDocks=4
[PLANE]
Dock=PAD
AirportBound=yes
Fighter=yes
Landable=yes
Ammo=1
Speed=14
[ARROW]
MissileSpawn=yes
Speed=18
[Skyward]
Damage=10
ROF=15
Range=12
Speed=100
Projectile=Up
Warhead=WH
[Surface]
Damage=10
ROF=15
Range=5
Speed=100
Projectile=Down
Warhead=WH
[Flak]
Damage=10
ROF=15
Range=12
Speed=100
Projectile=Up
Warhead=WH
[Lobber]
Damage=50
ROF=50
Burst=2
Range=25
MinimumRange=8
Spawner=yes
Projectile=Down
Speed=15
Warhead=WH
[Up]
AA=yes
AG=no
[Down]
AA=no
AG=yes
[WH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

const NAMES: [&str; 11] = [
    "CRUISER", "FLAKBOAT", "BOMBARD", "TANK", "SHIP", "DIVER", "MAN", "HOUSE", "PAD", "PLANE",
    "ARROW",
];

fn kind(name: &str) -> u16 {
    NAMES.iter().position(|&n| n == name).unwrap() as u16
}

struct Sea {
    sim: Sim,
    rules: Rules,
}

impl Sea {
    /// Land west of column 12, water east of it.
    fn new() -> Self {
        let art = IniFile::parse("[PAD]\nFoundation=3x2\n");
        let rules = Rules::load(&IniFile::parse(TARGETS), &art);
        let mut sim = Sim::new(7);
        let mut grid = TerrainGrid::new(0, 0, 40, 14);
        for y in 0..14 {
            for x in 12..40 {
                grid.cell_mut(x, y).unwrap().ground = Ground::Water;
            }
        }
        sim.set_terrain(grid);
        Self { sim, rules }
    }

    fn unit(&mut self, name: &str, at: (i32, i32), loco: Loco) -> u32 {
        let (x, y) = cell(at);
        let id = self.sim.next_id_peek();
        let primary = self.rules.techno(name).and_then(|t| t.primary.clone());
        self.sim.step(&[Command::Spawn {
            kind: kind(name),
            x,
            y,
            loco,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: primary.and_then(|w| WeaponSpec::trigger(&self.rules, &w)),
        }]);
        id
    }

    fn building(&mut self, name: &str, x: u16, y: u16, role: Role) -> u32 {
        let id = self.sim.next_id_peek();
        self.sim.step(&[Command::PlaceBuilding {
            kind: kind(name),
            x,
            y,
            w: 3,
            h: 2,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role,
        }]);
        id
    }

    fn takes(&self, ship: u32, target: u32) -> bool {
        self.sim.can_attack_target(unit(&self.sim, ship), target)
    }
}

#[test]
fn each_ship_takes_its_own_targets_and_refuses_the_others() {
    let mut sea = Sea::new();
    let cruiser = sea.unit("CRUISER", (24, 2), Loco::Ship);
    let flakboat = sea.unit("FLAKBOAT", (24, 5), Loco::Ship);
    let bombard = sea.unit("BOMBARD", (24, 8), Loco::Ship);
    sea.building("PAD", 4, 9, Role::Airfield);
    let parked = sea.unit("PLANE", (5, 9), Loco::Fly);
    sea.sim.step(&[Command::AssignOwner {
        id: parked,
        owner: OWNER_ENEMY,
    }]);
    let kinds = NAMES.map(String::from);
    let rules = &sea.rules;
    sea.sim.configure_target_rules(&kinds, rules);
    sea.sim.configure_minimum_ranges(&kinds, rules);
    sea.sim.configure_launchers(&kinds, rules);
    sea.sim.configure_suicides(&kinds, rules);
    sea.sim.configure_naval(&kinds, rules);
    sea.sim.configure_air(&kinds, rules);
    sea.sim.configure_fleet(&kinds, rules);
    let targets = [
        ("infantry", sea.unit("MAN", (8, 2), Loco::Foot)),
        ("tank", sea.unit("TANK", (8, 5), Loco::Track)),
        ("building", sea.building("HOUSE", 2, 2, Role::Combat)),
        ("ship", sea.unit("SHIP", (14, 2), Loco::Ship)),
        ("submarine", sea.unit("DIVER", (14, 5), Loco::Ship)),
        ("flying plane", sea.unit("PLANE", (14, 8), Loco::Fly)),
        ("parked plane", parked),
    ];
    assert!(!unit(&sea.sim, parked).is_airborne());
    for (ship, name, takes) in [
        (
            cruiser,
            "cruiser",
            [false, false, false, false, false, true, false],
        ),
        (
            flakboat,
            "flak boat",
            [true, true, true, true, true, true, true],
        ),
        (
            bombard,
            "bombard",
            [true, true, true, true, true, false, true],
        ),
    ] {
        let found: Vec<_> = (targets.iter())
            .filter(|&&(_, target)| sea.takes(ship, target))
            .map(|&(target, _)| target)
            .collect();
        let expected: Vec<_> = (targets.iter().zip(takes))
            .filter(|&(_, takes)| takes)
            .map(|(&(target, _), _)| target)
            .collect();
        assert_eq!(found, expected, "{name}");
    }
    // The missile ship has a blind circle and picks nothing itself.
    let near = sea.unit("TANK", (8, 8), Loco::Track);
    let close = sea.unit("SHIP", (22, 8), Loco::Ship);
    assert!(sea.takes(bombard, near));
    assert!(!sea.takes(bombard, close));
}
