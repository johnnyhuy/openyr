//! Tests for amphibious hover transports carrying vehicles and soldiers (#1850).
use crate::{
    garrison::{cell, centre},
    terrain::{Ground, Loco, Overlay, TerrainGrid},
    BuildingSpec, Command, Event, Factory, Fix, Harvest, Product, Role, Sim, UnitSpec, OWNER_ENEMY,
    OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

const RULES_INI: &str = r#"
[General]
HoverBoost=150%
HoverAcceleration=.02
HoverBrake=.03
RepairStep=8
URepairRate=.016
RepairPercent=15%
OverloadCount=3,5,10
OverloadDamage=0,10,20
OverloadFrames=100,60,30

[CombatDamage]
OpenToppedRangeBonus=2
OpenToppedDamageMultiplier=1.2
BunkerDamageMultiplier=1.3
BunkerROFMultiplier=1.3
BunkerWeaponRangeBonus=2
IvanTimedDelay=40
IvanDamage=200
IvanWarhead=IvanWH
C4Delay=.03
C4Warhead=SuperWH

[Unload]
Rate=.016

[Clear]
Foot=100%
Track=100%
Hover=50%
Buildable=yes

[Rough]
Foot=100%
Track=100%
Hover=50%
Buildable=yes

[Road]
Foot=100%
Track=100%
Hover=75%
Buildable=yes

[Water]
Foot=0%
Track=0%
Hover=100%
Buildable=no

[Beach]
Foot=0%
Track=0%
Hover=75%
Buildable=no

[Tiberium]
Foot=90%
Track=70%
Hover=50%
Buildable=no

[Rock]
Foot=0%
Track=0%
Hover=0%
Buildable=no

[Warheads]
0=AllWH
1=IvanAttachWH
2=IvanWH
3=SuperWH
4=MindWH
5=DroneWH

[InfantryTypes]
0=GI
1=IVAN
2=YURI

[VehicleTypes]
0=LCRF
1=MTNK
2=BFRT
3=HTK
4=DRON
5=ROBO
6=CMIN
7=AMCV
8=MIND
9=DEST

[BuildingTypes]
0=GACNST
1=GAYARD
2=GADEPT
3=GAROBO
4=NATBNK
5=GAREFN
6=GAPOWR
7=YAGRND

[GI]
Name=GI
Soylent=100
Strength=125
Armor=none
Speed=4
Size=1
Primary=M60
Deployer=yes
DeployFire=yes
Secondary=Para

[IVAN]
Name=Ivan
Strength=125
Armor=none
Speed=4
Size=1
Ivan=yes
Primary=IvanBomber
AttackCursorOnFriendlies=yes

[YURI]
Name=Yuri
Strength=100
Armor=none
Speed=4
Size=1
Primary=PsiWave

[LCRF]
Name=Landing Craft
Soylent=900
Strength=300
Armor=light
Speed=6
ROT=5
Naval=yes
SpeedType=Hover
Locomotor={4A582742-9839-11d1-B709-00A024DDAFD1}
MovementZone=Amphibious
Passengers=12
SizeLimit=6
Size=16
PipScale=Passengers
DeployTime=.022
TooBigToFitUnderBridge=true
Cost=900

[MTNK]
Name=Grizzly
Strength=300
Armor=heavy
Speed=7
ROT=5
Turret=yes
Crusher=yes
Size=3
Primary=TankGun
Cost=700

[BFRT]
Name=Battle Fortress
Soylent=2000
Strength=600
Armor=heavy
Speed=4
ROT=5
Passengers=5
SizeLimit=2
Size=6
OpenTopped=yes
Primary=FortGun
Cost=2000

[HTK]
Name=Flak Track
Strength=200
Armor=light
Speed=8
ROT=5
Passengers=5
SizeLimit=2
Size=3
Turret=yes
Primary=FortGun
Cost=500

[DRON]
Name=Terror Drone
Strength=100
Armor=light
Speed=10
ROT=5
Size=2
Primary=DroneJump
Cost=500

[ROBO]
Name=Robot Tank
Strength=180
Armor=heavy
Speed=10
ROT=5
Turret=yes
Size=3
SpeedType=Hover
Locomotor={4A582742-9839-11d1-B709-00A024DDAFD1}
MovementZone=AmphibiousDestroyer
PoweredUnit=yes
Accelerates=false
ImmuneToPsionics=yes
Primary=TankGun
Cost=600

[CMIN]
Name=Chrono Miner
Strength=1000
Armor=medium
Speed=4
ROT=5
Size=3
Harvester=yes
Storage=20
Cost=1400

[AMCV]
Name=Allied MCV
Strength=1000
Armor=heavy
Speed=4
ROT=5
Size=6
DeploysInto=GACNST
Cost=3000

[MIND]
Name=Master Mind
Strength=500
Armor=medium
Speed=4
ROT=5
Size=6
Primary=MultiPsi
Cost=1750

[DEST]
Name=Destroyer
Strength=600
Armor=heavy
Speed=6
ROT=5
Naval=yes
SpeedType=Float
MovementZone=Water
Size=3
Cost=1000

[GACNST]
Strength=1000
Armor=wood
ConstructionYard=yes
BaseNormal=yes
Adjacent=8

[GAYARD]
Strength=1000
Armor=wood
Naval=yes
WaterBound=yes
UnitRepair=yes
Factory=UnitType
Power=-25
Adjacent=8

[GADEPT]
Strength=1000
Armor=wood
UnitRepair=yes
Power=-25
Adjacent=4

[GAROBO]
Strength=600
Armor=wood
PowersUnit=ROBO
Powered=yes
Power=-100
Adjacent=4

[NATBNK]
Strength=600
Armor=concrete
Bunker=yes
NumberOfDocks=1
Adjacent=4

[GAREFN]
Strength=1000
Armor=wood
Refinery=yes
ResourceDestination=yes
Adjacent=4

[YAGRND]
Strength=900
Armor=wood
Grinding=yes

[GAPOWR]
Strength=750
Armor=wood
Power=500
Adjacent=4

[M60]
Damage=15
ROF=15
Range=4
Projectile=InvisoP
Warhead=AllWH

[Para]
Damage=25
ROF=15
Range=5
Projectile=InvisoP
Warhead=AllWH

[TankGun]
Damage=40
ROF=30
Range=5
Projectile=InvisoP
Warhead=AllWH

[FortGun]
Damage=20
ROF=20
Range=5
Projectile=InvisoP
Warhead=AllWH

[IvanBomber]
Damage=100
ROF=30
Range=2
Projectile=InvisoP
Warhead=IvanAttachWH
FireInTransport=no

[PsiWave]
Damage=1
ROF=30
Range=6
Projectile=InvisoP
Warhead=MindWH

[MultiPsi]
Damage=3
ROF=30
Range=6
InfiniteMindControl=yes
Projectile=InvisoP
Warhead=MindWH

[DroneJump]
Damage=40
ROF=20
Range=3
Speed=60
LimboLaunch=yes
Projectile=JumpP
Warhead=DroneWH
FireInTransport=no

[InvisoP]
Inviso=yes

[JumpP]
Speed=60

[AllWH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[IvanAttachWH]
IvanBomb=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[IvanWH]
CellSpread=2
PercentAtMax=.5
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[SuperWH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[MindWH]
MindControl=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[DroneWH]
Parasite=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
"#;

const KINDS: [&str; 21] = [
    "GI", "IVAN", "YURI", "LCRF", "MTNK", "BFRT", "HTK", "DRON", "ROBO", "CMIN", "AMCV", "MIND",
    "DEST", "GACNST", "GAYARD", "GADEPT", "GAROBO", "NATBNK", "GAREFN", "GAPOWR", "YAGRND",
];

const K_GI: u16 = 0;
const K_IVAN: u16 = 1;
const K_YURI: u16 = 2;
const K_LCRF: u16 = 3;
const K_MTNK: u16 = 4;
const K_BFRT: u16 = 5;
const K_HTK: u16 = 6;
const K_DRON: u16 = 7;
const K_ROBO: u16 = 8;
const K_CMIN: u16 = 9;
const K_AMCV: u16 = 10;
const K_MIND: u16 = 11;
const K_DEST: u16 = 12;
const K_GACNST: u16 = 13;
const K_GAYARD: u16 = 14;
const K_GADEPT: u16 = 15;
const K_GAROBO: u16 = 16;
const K_NATBNK: u16 = 17;
const K_GAREFN: u16 = 18;
const K_GAPOWR: u16 = 19;
const K_YAGRND: u16 = 20;

struct World {
    sim: Sim,
    rules: Rules,
}

impl World {
    /// Two islands separated by a water channel with beaches on both shores:
    /// x = 0..10: Island A (Clear), x = 10: Beach A,
    /// x = 11..19: Water,
    /// x = 19: Beach B, x = 20..30: Island B (Clear).
    fn islands(vehicle_transports: bool) -> Self {
        let art = "[GI]\nSequence=GISeq\n[GISeq]\nDeploy=0,3,0\nDeployed=3,1,1\nDeployedFire=11,1,1\nUndeploy=19,2,0\n";
        let rules = Rules::load(&IniFile::parse(RULES_INI), &IniFile::parse(art));
        let kinds: Vec<String> = KINDS.iter().map(|s| (*s).into()).collect();
        let mut grid = TerrainGrid::new(0, 0, 30, 20);
        for y in 0..20 {
            grid.cell_mut(10, y).unwrap().ground = Ground::Beach;
            for x in 11..19 {
                grid.cell_mut(x, y).unwrap().ground = Ground::Water;
            }
            grid.cell_mut(19, y).unwrap().ground = Ground::Beach;
        }
        grid.configure_land(&rules.globals.land);
        let mut sim = Sim::new(77);
        sim.set_terrain(grid);
        let rates = vec![5u8; kinds.len()];
        sim.set_field_timing(rates);
        sim.enable_yard_turns([]);
        sim.configure_transports(&kinds, &rules);
        sim.configure_open_topped(&kinds, &rules);
        sim.configure_tank_bunkers(&kinds, &rules);
        sim.configure_depots(&kinds, &rules);
        sim.configure_mind_control(&kinds, &rules);
        sim.configure_demolitions(&kinds, &rules);
        sim.configure_parasites(&kinds, &rules);
        sim.configure_hover(&kinds, &rules);
        sim.configure_powered(&kinds, &rules);
        if vehicle_transports {
            sim.configure_vehicle_transports(&kinds, &rules);
        }
        sim.set_credits(50_000);
        Self { sim, rules }
    }

    /// Advance one tick and round-trip a full save/load on every tick.
    fn step(&mut self, cmds: &[Command]) -> Vec<Event> {
        self.sim.step(cmds);
        let events = self.sim.drain_events();
        let bytes = self
            .sim
            .save_bytes()
            .unwrap_or_else(|e| panic!("save failed at tick {}: {e}", self.sim.tick()));
        let restored = Sim::from_save_bytes(&bytes)
            .unwrap_or_else(|e| panic!("reload failed at tick {}: {e}", self.sim.tick()));
        assert_eq!(
            restored.state_hash(),
            self.sim.state_hash(),
            "hash mismatch at tick {}",
            self.sim.tick()
        );
        assert_eq!(
            restored.save_bytes().unwrap(),
            bytes,
            "re-encode mismatch at tick {}",
            self.sim.tick()
        );
        self.sim = restored;
        events
    }

    fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.step(&[]);
        }
    }

    fn spawn(&mut self, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
        let name = KINDS[usize::from(kind)];
        let t = self.rules.techno(name).unwrap();
        let loco = match t.kind {
            yr_rules::TechnoKind::Infantry => Loco::Foot,
            yr_rules::TechnoKind::Vehicle if t.is_hover_vehicle() => Loco::Hover,
            yr_rules::TechnoKind::Vehicle if t.naval == Some(true) => Loco::Ship,
            _ => Loco::Track,
        };
        let speed = Fix::from_raw((t.speed.unwrap_or(4) * 256 / 10) as i32);
        let hp = t.strength.unwrap_or(100);
        let armor = t.armor.map_or(0, |a| a as u8);
        let weapon = t
            .primary
            .as_deref()
            .and_then(|w| crate::WeaponSpec::from_rules(&self.rules, w));
        let (cx, cy) = centre((x, y));
        let is_harvester = t.harvester == Some(true);
        let id = self.sim.next_id_peek();
        let cmds = vec![
            Command::Spawn {
                kind,
                x: cx,
                y: cy,
                loco,
                speed,
                hp,
                armor,
                weapon,
            },
            Command::AssignOwner { id, owner },
        ];
        self.step(&cmds);
        if is_harvester {
            self.sim.units.iter_mut().find(|u| u.id == id).unwrap().role = Role::Harvester;
        }
        id
    }

    fn building(&mut self, kind: u16, owner: u8, x: u16, y: u16, w: u16, h: u16) -> u32 {
        let name = KINDS[usize::from(kind)];
        let t = self.rules.techno(name).unwrap();
        let role = if t.construction_yard == Some(true) {
            Role::ConstructionYard
        } else if t.naval == Some(true) && t.factory.is_some() {
            Role::Shipyard
        } else if t.refinery == Some(true) {
            Role::Refinery
        } else {
            Role::Combat
        };
        let id = self.sim.next_id_peek();
        self.step(&[Command::PlaceBuilding {
            kind,
            x,
            y,
            w,
            h,
            hp: t.strength.unwrap_or(600),
            armor: 0,
            power: t.power.unwrap_or(0),
            owner,
            role,
        }]);
        id
    }

    fn wait_boarded(&mut self, carrier: u32, passenger: u32, limit: usize) {
        for _ in 0..limit {
            if self
                .sim
                .passengers(carrier)
                .iter()
                .any(|u| u.id == passenger)
            {
                return;
            }
            self.step(&[]);
        }
        panic!("unit {passenger} did not board carrier {carrier}");
    }

    fn wait_arrived(&mut self, id: u32, dest: (u16, u16), limit: usize) {
        for _ in 0..limit {
            if self
                .sim
                .ground_unit(id)
                .is_some_and(|u| cell(u) == dest && u.target.is_none() && !u.walking_out())
            {
                return;
            }
            self.step(&[]);
        }
        let at = self.sim.ground_unit(id).map(cell);
        panic!("unit {id} did not reach {dest:?}, stuck at {at:?}");
    }

    fn wait_empty(&mut self, carrier: u32, limit: usize) {
        for _ in 0..limit {
            if self.sim.passengers(carrier).is_empty()
                && !self.sim.units().iter().any(|u| u.disembarking())
            {
                return;
            }
            self.step(&[]);
        }
        panic!(
            "carrier {carrier} still holds {} passengers",
            self.sim.passengers(carrier).len()
        );
    }
}

#[test]
fn hover_transport_carries_twelve_by_size_and_size_limit_mixed_soldiers_and_vehicles() {
    let mut w = World::islands(true);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 5, 10);
    assert_eq!(
        w.sim.transport_capacity(w.sim.ground_unit(lcrf).unwrap()),
        Some(12)
    );

    let bfrt = w.spawn(K_BFRT, OWNER_PLAYER, 4, 10); // Size=6
    let mtnk = w.spawn(K_MTNK, OWNER_PLAYER, 6, 10); // Size=3
    let dron = w.spawn(K_DRON, OWNER_PLAYER, 5, 9); // Size=2
    let gi = w.spawn(K_GI, OWNER_PLAYER, 5, 11); // Size=1
    let extra = w.spawn(K_GI, OWNER_PLAYER, 4, 11); // Would exceed 12
    let other_lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 6, 9); // Size=16 > SizeLimit=6
    let ship = w.spawn(K_DEST, OWNER_PLAYER, 12, 10); // Naval=yes

    // Ship and other hover transport are refused.
    assert!(w
        .sim
        .boarding_group(
            w.sim.ground_unit(lcrf).unwrap(),
            [other_lcrf, ship]
                .into_iter()
                .map(|id| w.sim.ground_unit(id).unwrap())
        )
        .is_empty());

    // Board 6 + 3 + 2 + 1 = 12.
    w.step(&[
        Command::Board {
            id: bfrt,
            carrier: lcrf,
        },
        Command::Board {
            id: mtnk,
            carrier: lcrf,
        },
        Command::Board {
            id: dron,
            carrier: lcrf,
        },
        Command::Board {
            id: gi,
            carrier: lcrf,
        },
    ]);
    for p in [bfrt, mtnk, dron, gi] {
        w.wait_boarded(lcrf, p, 80);
    }
    let host = w.sim.ground_unit(lcrf).unwrap();
    assert_eq!(w.sim.occupied_seats(host), 12);
    assert_eq!(w.sim.free_seats(host), 0);

    // 13th slot refused.
    w.step(&[Command::Board {
        id: extra,
        carrier: lcrf,
    }]);
    w.run(15);
    assert!(w.sim.ground_unit(extra).is_some());
    assert_eq!(w.sim.passengers(lcrf).len(), 4);

    // Terror Drone (Size=2) can also board HTK (SizeLimit=2), whereas MTNK (Size=3) cannot.
    let htk = w.spawn(K_HTK, OWNER_PLAYER, 2, 5);
    let dron2 = w.spawn(K_DRON, OWNER_PLAYER, 3, 5);
    let mtnk2 = w.spawn(K_MTNK, OWNER_PLAYER, 2, 6);
    w.step(&[
        Command::Board {
            id: dron2,
            carrier: htk,
        },
        Command::Board {
            id: mtnk2,
            carrier: htk,
        },
    ]);
    w.wait_boarded(htk, dron2, 60);
    assert!(w.sim.ground_unit(mtnk2).is_some());
    assert_eq!(w.sim.occupied_seats(w.sim.ground_unit(htk).unwrap()), 2);
}

#[test]
fn hover_transport_unloads_on_beach_and_land_never_on_water_and_sinking_kills_all() {
    let mut w = World::islands(true);
    let _pow = w.building(K_GAPOWR, OWNER_PLAYER, 1, 1, 2, 2);
    let _ctrl = w.building(K_GAROBO, OWNER_PLAYER, 1, 4, 2, 2);
    // Park LCRF on Beach A (10, 10) and board from Clear (9, 10).
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 10, 10);
    let mtnk = w.spawn(K_MTNK, OWNER_PLAYER, 8, 10);
    let robo = w.spawn(K_ROBO, OWNER_PLAYER, 9, 9);
    w.step(&[
        Command::Board {
            id: mtnk,
            carrier: lcrf,
        },
        Command::Board {
            id: robo,
            carrier: lcrf,
        },
    ]);
    w.wait_boarded(lcrf, mtnk, 80);
    w.wait_boarded(lcrf, robo, 80);

    // Move LCRF onto Water (14, 10): cannot unload.
    let (wx, wy) = centre((14, 10));
    w.step(&[Command::Move {
        id: lcrf,
        x: wx,
        y: wy,
    }]);
    w.wait_arrived(lcrf, (14, 10), 160);
    assert!(!w.sim.can_unload(w.sim.ground_unit(lcrf).unwrap()));
    w.step(&[Command::Unload { id: lcrf }]);
    w.run(10);
    assert_eq!(w.sim.passengers(lcrf).len(), 2);

    // Pull onto Beach B (19, 10) and unload onto Island B land (x >= 20).
    let (bx, by) = centre((19, 10));
    w.step(&[Command::Move {
        id: lcrf,
        x: bx,
        y: by,
    }]);
    w.wait_arrived(lcrf, (19, 10), 160);
    assert!(w.sim.can_unload(w.sim.ground_unit(lcrf).unwrap()));
    w.step(&[Command::Unload { id: lcrf }]);
    w.wait_empty(lcrf, 160);
    let t_cell = cell(w.sim.ground_unit(mtnk).unwrap());
    let r_cell = cell(w.sim.ground_unit(robo).unwrap());
    assert_ne!(t_cell, r_cell, "unloaded vehicles must not share a cell");
    assert_ne!(
        w.sim
            .terrain()
            .unwrap()
            .cell(t_cell.0, t_cell.1)
            .unwrap()
            .ground,
        Ground::Water
    );
    assert_ne!(
        w.sim
            .terrain()
            .unwrap()
            .cell(r_cell.0, r_cell.1)
            .unwrap()
            .ground,
        Ground::Water
    );

    // Sinking on water kills everyone inside, including a ROBO and soldiers inside a BFRT.
    let lcrf2 = w.spawn(K_LCRF, OWNER_PLAYER, 5, 15);
    let bfrt = w.spawn(K_BFRT, OWNER_PLAYER, 4, 15);
    let gi = w.spawn(K_GI, OWNER_PLAYER, 3, 15);
    let robo2 = w.spawn(K_ROBO, OWNER_PLAYER, 6, 15);
    w.step(&[Command::Board {
        id: gi,
        carrier: bfrt,
    }]);
    w.wait_boarded(bfrt, gi, 60);
    w.step(&[
        Command::Board {
            id: bfrt,
            carrier: lcrf2,
        },
        Command::Board {
            id: robo2,
            carrier: lcrf2,
        },
    ]);
    w.wait_boarded(lcrf2, bfrt, 80);
    w.wait_boarded(lcrf2, robo2, 80);
    let (wx2, wy2) = centre((11, 15));
    w.step(&[Command::Move {
        id: lcrf2,
        x: wx2,
        y: wy2,
    }]);
    w.wait_arrived(lcrf2, (11, 15), 200);
    assert_eq!(
        w.sim.terrain().unwrap().cell(11, 15).unwrap().ground,
        Ground::Water
    );
    let evs = w.step(&[Command::Destroy { id: lcrf2 }]);
    for victim in [lcrf2, bfrt, gi, robo2] {
        assert!(
            evs.iter()
                .any(|e| matches!(e, Event::Died { id } if *id == victim)),
            "unit {victim} must die when transport sinks"
        );
        assert!(w.sim.ground_unit(victim).is_none());
    }
    assert!(w.sim.passengers(bfrt).is_empty());

    // Destruction on land lets vehicles and soldiers escape onto clear neighbours.
    let lcrf3 = w.spawn(K_LCRF, OWNER_PLAYER, 24, 10);
    let tank3 = w.spawn(K_MTNK, OWNER_PLAYER, 23, 10);
    let gi3 = w.spawn(K_GI, OWNER_PLAYER, 25, 10);
    w.step(&[
        Command::Board {
            id: tank3,
            carrier: lcrf3,
        },
        Command::Board {
            id: gi3,
            carrier: lcrf3,
        },
    ]);
    w.wait_boarded(lcrf3, tank3, 60);
    w.wait_boarded(lcrf3, gi3, 60);
    w.step(&[Command::Destroy { id: lcrf3 }]);
    assert!(w.sim.ground_unit(tank3).is_some());
    assert!(w.sim.ground_unit(gi3).is_some());
    assert_ne!(
        cell(w.sim.ground_unit(tank3).unwrap()),
        cell(w.sim.ground_unit(gi3).unwrap())
    );
}

#[test]
fn a_transport_on_water_comes_ashore_for_whoever_boards_it() {
    let ground = |w: &World, id| {
        let (x, y) = cell(w.sim.ground_unit(id).unwrap());
        w.sim.terrain().unwrap().cell(x, y).unwrap().ground
    };
    let board = |ids: &[u32], carrier| -> Vec<Command> {
        ids.iter()
            .map(|&id| Command::Board { id, carrier })
            .collect()
    };
    let mut w = World::islands(true);
    w.building(K_GAPOWR, OWNER_PLAYER, 1, 1, 2, 2);
    w.building(K_GAROBO, OWNER_PLAYER, 1, 4, 2, 2);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 14, 10);
    let gi = w.spawn(K_GI, OWNER_PLAYER, 7, 10);
    let tank = w.spawn(K_MTNK, OWNER_PLAYER, 4, 12);
    let robo = w.spawn(K_ROBO, OWNER_PLAYER, 13, 14);

    // A soldier, a tank and a Robot Tank that is on the water itself.
    w.step(&board(&[gi, tank, robo], lcrf));
    let mut aboard = 0;
    for _ in 0..400 {
        w.step(&[]);
        let n = w.sim.passengers(lcrf).len();
        if n > aboard {
            assert_ne!(ground(&w, lcrf), Ground::Water, "boarded on the water");
            aboard = n;
        }
    }
    assert_eq!(aboard, 3);

    // Sent elsewhere on the water before it lands, it leaves them behind.
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 14, 4);
    let gi = w.spawn(K_GI, OWNER_PLAYER, 7, 6);
    w.step(&board(&[gi], lcrf));
    w.run(5);
    assert!(w.sim.transports.approaching(gi, lcrf));
    assert_eq!(ground(&w, lcrf), Ground::Water);
    let (x, y) = centre((16, 2));
    w.step(&[Command::Move { id: lcrf, x, y }]);
    assert!(!w.sim.transports.approaching(gi, lcrf));
    w.wait_arrived(lcrf, (16, 2), 160);
    assert!(w.sim.passengers(lcrf).is_empty());

    // Too far inland, nobody is picked up and the transport stays.
    let mut far = World::islands(true);
    let grid = far.sim.terrain.as_mut().unwrap();
    for (x, y) in (0..20).flat_map(|y| (1..10).map(move |x| (x, y))) {
        grid.cell_mut(x, y).unwrap().ground = Ground::Cliff;
    }
    let lcrf = far.spawn(K_LCRF, OWNER_PLAYER, 14, 10);
    let gi = far.spawn(K_GI, OWNER_PLAYER, 0, 10);
    far.step(&board(&[gi], lcrf));
    assert!(!far.sim.transports.approaching(gi, lcrf));
    assert_eq!(far.sim.ground_unit(lcrf).unwrap().target, None);
}

#[test]
fn infested_vehicle_cannot_board_while_drone_and_bombed_vehicle_can() {
    let mut w = World::islands(true);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 5, 10);
    let victim = w.spawn(K_MTNK, OWNER_PLAYER, 4, 10);
    let enemy_drone = w.spawn(K_DRON, OWNER_ENEMY, 3, 10);
    // Infest victim adjacent to LCRF with enemy Terror Drone.
    w.step(&[Command::Attack {
        id: enemy_drone,
        target: victim,
    }]);
    for _ in 0..40 {
        if w.sim.parasite_in(victim).is_some() {
            break;
        }
        w.step(&[]);
    }
    assert!(w.sim.parasite_in(victim).is_some());

    // Infested tank cannot board even when standing right beside LCRF.
    assert!(w
        .sim
        .boarding_group(
            w.sim.ground_unit(lcrf).unwrap(),
            [w.sim.ground_unit(victim).unwrap()].into_iter()
        )
        .is_empty());
    w.step(&[Command::Board {
        id: victim,
        carrier: lcrf,
    }]);
    w.run(10);
    assert!(w.sim.passengers(lcrf).is_empty());

    // Friendly Terror Drone can board and unload.
    let own_drone = w.spawn(K_DRON, OWNER_PLAYER, 6, 10);
    w.step(&[Command::Board {
        id: own_drone,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, own_drone, 60);
    w.step(&[Command::Unload { id: lcrf }]);
    w.wait_empty(lcrf, 60);
    assert!(w.sim.ground_unit(own_drone).is_some());

    // Bombed vehicle can board; fuse waits while inside and detonates after unloading.
    let tank = w.spawn(K_MTNK, OWNER_PLAYER, 4, 6);
    let ivan = w.spawn(K_IVAN, OWNER_PLAYER, 3, 6);
    let lcrf2 = w.spawn(K_LCRF, OWNER_PLAYER, 5, 6);
    w.step(&[Command::Attack {
        id: ivan,
        target: tank,
    }]);
    for _ in 0..30 {
        if w.sim.bomb_on(tank).is_some() {
            break;
        }
        w.step(&[]);
    }
    assert!(w.sim.bomb_on(tank).is_some());
    w.step(&[Command::Board {
        id: tank,
        carrier: lcrf2,
    }]);
    w.wait_boarded(lcrf2, tank, 40);
    // Wait past IvanTimedDelay=40 while safely inside the transport.
    w.run(50);
    assert!(
        w.sim.bomb_on(tank).is_some(),
        "bomb must wait inside transport"
    );
    assert_eq!(w.sim.passengers(lcrf2).len(), 1);
    // Unload and confirm the overdue bomb goes off once outside.
    let mut exploded = w
        .step(&[Command::Unload { id: lcrf2 }])
        .iter()
        .any(|e| matches!(e, Event::BombExploded { .. }));
    for _ in 0..40 {
        if exploded {
            break;
        }
        let evs = w.step(&[]);
        if evs.iter().any(|e| matches!(e, Event::BombExploded { .. })) {
            exploded = true;
            break;
        }
    }
    assert!(exploded, "overdue bomb must detonate after vehicle unloads");
}

#[test]
fn miner_with_ore_keeps_cargo_across_island_transport() {
    let mut w = World::islands(true);
    let _ref_a = w.building(K_GAREFN, OWNER_PLAYER, 1, 1, 3, 3);
    let _ref_b = w.building(K_GAREFN, OWNER_PLAYER, 24, 1, 3, 3);
    w.sim
        .terrain
        .as_mut()
        .unwrap()
        .set_resource(5, 5, Overlay::Ore, 10);
    let miner = w.spawn(K_CMIN, OWNER_PLAYER, 5, 5);
    // Give the miner ore cargo and an active return-to-refinery state.
    {
        let u = w.sim.units.iter_mut().find(|u| u.id == miner).unwrap();
        u.bails = 6;
        u.cargo = 300;
        u.harvest = Harvest::ToRefinery(1, 1);
    }
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 7, 5);
    w.step(&[Command::Board {
        id: miner,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, miner, 80);
    assert_eq!(w.sim.passengers(lcrf)[0].bails, 6);
    assert_eq!(w.sim.passengers(lcrf)[0].cargo, 300);

    // Cross water to Island B and unload.
    let (bx, by) = centre((21, 5));
    w.step(&[Command::Move {
        id: lcrf,
        x: bx,
        y: by,
    }]);
    w.wait_arrived(lcrf, (21, 5), 250);
    w.step(&[Command::Unload { id: lcrf }]);
    w.wait_empty(lcrf, 80);
    let unloaded = w.sim.ground_unit(miner).unwrap();
    assert_eq!((unloaded.bails, unloaded.cargo), (6, 300));
    assert_eq!(unloaded.harvest, Harvest::Idle);
}

#[test]
fn fortress_with_soldiers_inside_rides_silently_and_keeps_passengers() {
    let mut w = World::islands(true);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 6, 10);
    let bfrt = w.spawn(K_BFRT, OWNER_PLAYER, 5, 10);
    let gi1 = w.spawn(K_GI, OWNER_PLAYER, 4, 10);
    let gi2 = w.spawn(K_GI, OWNER_PLAYER, 4, 11);
    w.step(&[
        Command::Board {
            id: gi1,
            carrier: bfrt,
        },
        Command::Board {
            id: gi2,
            carrier: bfrt,
        },
    ]);
    w.wait_boarded(bfrt, gi1, 60);
    w.wait_boarded(bfrt, gi2, 60);

    // Board the loaded Battle Fortress onto LCRF (6 slots).
    w.step(&[Command::Board {
        id: bfrt,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, bfrt, 80);
    assert_eq!(w.sim.occupied_seats(w.sim.ground_unit(lcrf).unwrap()), 6);

    // Place an enemy right beside LCRF: GI inside BFRT inside LCRF must NOT fire.
    let foe = w.spawn(K_GI, OWNER_ENEMY, 7, 10);
    let foe_hp = w.sim.ground_unit(foe).unwrap().hp;
    w.run(25);
    assert_eq!(
        w.sim.ground_unit(foe).unwrap().hp,
        foe_hp,
        "soldiers inside BFRT inside closed LCRF must stay silent"
    );

    // Cross water to Island B and unload BFRT; soldiers resume firing and can unload.
    let (bx, by) = centre((22, 10));
    w.step(&[Command::Move {
        id: lcrf,
        x: bx,
        y: by,
    }]);
    w.wait_arrived(lcrf, (22, 10), 360);
    w.step(&[Command::Unload { id: lcrf }]);
    w.wait_empty(lcrf, 80);
    assert_eq!(w.sim.passengers(bfrt).len(), 2);

    let foe_b = w.spawn(K_GI, OWNER_ENEMY, 24, 10);
    let mut fired = false;
    for _ in 0..40 {
        let evs = w.step(&[]);
        if evs
            .iter()
            .any(|e| matches!(e, Event::OpenToppedFired { carrier, .. } if *carrier == bfrt))
        {
            fired = true;
            break;
        }
    }
    assert!(fired, "unloaded BFRT must resume open-topped fire");
    let _ = foe_b;
    w.step(&[Command::Unload { id: bfrt }]);
    w.wait_empty(bfrt, 80);
    assert!(w.sim.ground_unit(gi1).is_some() && w.sim.ground_unit(gi2).is_some());

    // A BFRT carrying a YURI who currently holds a mind-controlled victim cannot board LCRF.
    let bfrt2 = w.spawn(K_BFRT, OWNER_PLAYER, 5, 14);
    let yuri = w.spawn(K_YURI, OWNER_PLAYER, 4, 14);
    let lcrf2 = w.spawn(K_LCRF, OWNER_PLAYER, 6, 14);
    w.step(&[Command::Board {
        id: yuri,
        carrier: bfrt2,
    }]);
    w.wait_boarded(bfrt2, yuri, 60);
    let target = w.spawn(K_MTNK, OWNER_ENEMY, 7, 14);
    w.step(&[Command::Attack { id: bfrt2, target }]);
    for _ in 0..40 {
        if w.sim.mind_controller(target) == Some(yuri) {
            break;
        }
        w.step(&[]);
    }
    assert_eq!(w.sim.mind_controller(target), Some(yuri));
    w.step(&[Command::Board {
        id: bfrt2,
        carrier: lcrf2,
    }]);
    w.run(15);
    assert!(
        w.sim.passengers(lcrf2).is_empty(),
        "BFRT whose open-topped passenger holds a mind link must not board closed transport"
    );
}

#[test]
fn a_grinder_pays_for_everybody_inside_a_transport() {
    let mut w = World::islands(true);
    let kinds: Vec<String> = KINDS.iter().map(|s| (*s).into()).collect();
    w.sim.configure_support(&kinds, &w.rules);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 6, 10);
    let bfrt = w.spawn(K_BFRT, OWNER_PLAYER, 5, 10);
    let inner = w.spawn(K_GI, OWNER_PLAYER, 4, 10);
    let outer = w.spawn(K_GI, OWNER_PLAYER, 7, 10);
    for (id, carrier) in [(inner, bfrt), (bfrt, lcrf), (outer, lcrf)] {
        w.step(&[Command::Board { id, carrier }]);
        w.wait_boarded(carrier, id, 80);
    }
    let building = w.building(K_YAGRND, OWNER_PLAYER, 2, 4, 2, 2);
    let before = w.sim.credits();
    w.step(&[Command::EnterBuilding { id: lcrf, building }]);
    for _ in 0..200 {
        w.step(&[]);
    }
    assert!(w.sim.ground_unit(lcrf).is_none());
    assert_eq!(w.sim.contained_units().count(), 0);
    assert_eq!(w.sim.credits() - before, 900 + 2000 + 100 + 100);
}

#[test]
fn mind_controlled_vehicle_and_active_controller_refused_while_idle_mastermind_boards() {
    let mut w = World::islands(true);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 6, 10);
    let mind = w.spawn(K_MIND, OWNER_PLAYER, 5, 10);
    let foe = w.spawn(K_MTNK, OWNER_ENEMY, 2, 10);

    // Mastermind takes foe; neither the controlled tank nor the active Mastermind can board.
    w.step(&[Command::Attack {
        id: mind,
        target: foe,
    }]);
    for _ in 0..40 {
        if w.sim.mind_controller(foe) == Some(mind) {
            break;
        }
        w.step(&[]);
    }
    assert_eq!(w.sim.mind_controller(foe), Some(mind));
    w.step(&[
        Command::Board {
            id: foe,
            carrier: lcrf,
        },
        Command::Board {
            id: mind,
            carrier: lcrf,
        },
    ]);
    w.run(15);
    assert!(w.sim.passengers(lcrf).is_empty());

    // Destroy the victim so the Mastermind is free again -> now it boards (6 slots).
    w.step(&[Command::Destroy { id: foe }]);
    w.step(&[Command::Board {
        id: mind,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, mind, 60);
    assert_eq!(w.sim.occupied_seats(w.sim.ground_unit(lcrf).unwrap()), 6);

    // If LCRF is mind-controlled while carrying MIND, MIND stays inside until release.
    let enemy_yuri = w.spawn(K_YURI, OWNER_ENEMY, 7, 10);
    w.step(&[Command::Attack {
        id: enemy_yuri,
        target: lcrf,
    }]);
    for _ in 0..40 {
        if w.sim.mind_controller(lcrf) == Some(enemy_yuri) {
            break;
        }
        w.step(&[]);
    }
    assert_eq!(w.sim.mind_controller(lcrf), Some(enemy_yuri));
    assert!(!w.sim.can_unload(w.sim.ground_unit(lcrf).unwrap()));
    w.step(&[Command::Destroy { id: enemy_yuri }]);
    assert!(w.sim.mind_controller(lcrf).is_none());
    w.step(&[Command::Unload { id: lcrf }]);
    w.wait_empty(lcrf, 60);
    assert!(w.sim.ground_unit(mind).is_some());
}

#[test]
fn deployed_units_and_offline_robot_tank_cannot_board_while_working_robot_and_mcv_can() {
    let mut w = World::islands(true);
    let _pow = w.building(K_GAPOWR, OWNER_PLAYER, 1, 1, 2, 2);
    let ctrl = w.building(K_GAROBO, OWNER_PLAYER, 1, 4, 2, 2);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 6, 10);

    // Deployed GI cannot board.
    let gi = w.spawn(K_GI, OWNER_PLAYER, 5, 10);
    let stance = crate::FiringStance::from_rules(&w.rules, "GI", K_GI).unwrap();
    w.step(&[Command::SetStance {
        id: gi,
        stance: Some(stance),
    }]);
    w.run(20);
    w.step(&[Command::Board {
        id: gi,
        carrier: lcrf,
    }]);
    w.run(10);
    assert!(w.sim.passengers(lcrf).is_empty());

    // Turning MCV (pending_yard) cannot board; idle MCV (Size=6) can board and unload.
    let mcv = w.spawn(K_AMCV, OWNER_PLAYER, 5, 12);
    w.step(&[Command::SetMapUnitFacing { id: mcv, facing: 0 }]);
    let yard_spec = BuildingSpec {
        w: 4,
        h: 4,
        hp: 1000,
        armor: 0,
        power: 0,
        role: Role::ConstructionYard,
        adjacent: 8,
        base_normal: true,
        free_unit: None,
        slaves: None,
        water_bound: false,
    };
    w.step(&[Command::Deploy {
        id: mcv,
        vehicle_kind: K_AMCV,
        building_kind: K_GACNST,
        building: yard_spec,
    }]);
    assert!(w.sim.ground_unit(mcv).unwrap().deploying());
    w.step(&[Command::Board {
        id: mcv,
        carrier: lcrf,
    }]);
    w.run(3);
    assert!(w.sim.passengers(lcrf).is_empty());
    // Stop cancels pending deployment -> now MCV can board.
    w.step(&[Command::Stop { id: mcv }]);
    w.step(&[Command::Board {
        id: mcv,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, mcv, 80);

    // Working ROBO boards, survives water crossing even when GAROBO is destroyed,
    // and deactivates on land after unloading.
    let robo = w.spawn(K_ROBO, OWNER_PLAYER, 7, 10);
    w.step(&[Command::Board {
        id: robo,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, robo, 60);
    let (wx, wy) = centre((15, 10));
    w.step(&[Command::Move {
        id: lcrf,
        x: wx,
        y: wy,
    }]);
    w.wait_arrived(lcrf, (15, 10), 160);
    // Destroy GAROBO while ROBO is inside LCRF over water: ROBO stays alive inside!
    w.step(&[Command::Destroy { id: ctrl }]);
    w.run(5);
    assert_eq!(w.sim.passengers(lcrf).len(), 2);

    // Unload onto Island B land: ROBO deactivates once out on land.
    let (bx, by) = centre((21, 10));
    w.step(&[Command::Move {
        id: lcrf,
        x: bx,
        y: by,
    }]);
    w.wait_arrived(lcrf, (21, 10), 160);
    w.step(&[Command::Unload { id: lcrf }]);
    w.wait_empty(lcrf, 120);
    w.run(2);
    assert!(w.sim.ground_unit(robo).is_some());
    assert!(w.sim.is_deactivated(robo));

    // Offline ROBO cannot re-board LCRF and is omitted from boarding_group.
    assert!(w
        .sim
        .boarding_group(
            w.sim.ground_unit(lcrf).unwrap(),
            [w.sim.ground_unit(robo).unwrap()].into_iter()
        )
        .is_empty());
    w.step(&[Command::Board {
        id: robo,
        carrier: lcrf,
    }]);
    w.run(10);
    assert!(w.sim.passengers(lcrf).is_empty());
}

#[test]
fn vehicles_waiting_for_dock_or_bunker_switch_cleanly() {
    let mut w = World::islands(true);
    let depot = w.building(K_GADEPT, OWNER_PLAYER, 1, 1, 3, 3);
    let bunker = w.building(K_NATBNK, OWNER_PLAYER, 1, 15, 2, 2);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 7, 10);

    // Tank 1 enters depot dock so Tank 2 waits for the dock.
    let t1 = w.spawn(K_MTNK, OWNER_PLAYER, 4, 2);
    let t2 = w.spawn(K_MTNK, OWNER_PLAYER, 5, 2);
    w.step(&[
        Command::SetMapUnitHealth {
            id: t1,
            health: 128,
        },
        Command::SetMapUnitHealth {
            id: t2,
            health: 128,
        },
    ]);
    w.step(&[
        Command::EnterBuilding {
            id: t1,
            building: depot,
        },
        Command::EnterBuilding {
            id: t2,
            building: depot,
        },
    ]);
    for _ in 0..40 {
        if w.sim.docked_at(t1) == Some(depot) {
            break;
        }
        w.step(&[]);
    }
    assert_eq!(w.sim.docked_at(t1), Some(depot));
    assert!(w.sim.support.orders.contains_key(&t2));

    // Tank 1 (already on dock) cannot board; Tank 2 (waiting for dock) switches cleanly!
    w.step(&[Command::Board {
        id: t1,
        carrier: lcrf,
    }]);
    w.run(5);
    assert!(w.sim.passengers(lcrf).is_empty());

    w.step(&[Command::Board {
        id: t2,
        carrier: lcrf,
    }]);
    assert!(!w.sim.support.orders.contains_key(&t2));
    w.wait_boarded(lcrf, t2, 120);

    // Tank 3 ordered to Tank Bunker switches to boarding LCRF cleanly.
    let t3 = w.spawn(K_MTNK, OWNER_PLAYER, 6, 15);
    w.step(&[Command::EnterBuilding {
        id: t3,
        building: bunker,
    }]);
    assert!(w.sim.bunkers.orders.contains_key(&t3));
    w.step(&[Command::Board {
        id: t3,
        carrier: lcrf,
    }]);
    assert!(!w.sim.bunkers.orders.contains_key(&t3));
    w.wait_boarded(lcrf, t3, 120);

    // Tank 4 already inside a Tank Bunker cannot board LCRF.
    let t4 = w.spawn(K_MTNK, OWNER_PLAYER, 3, 15);
    w.step(&[Command::EnterBuilding {
        id: t4,
        building: bunker,
    }]);
    for _ in 0..40 {
        if w.sim.is_bunkered(t4) {
            break;
        }
        w.step(&[]);
    }
    assert!(w.sim.is_bunkered(t4));
    w.step(&[Command::Board {
        id: t4,
        carrier: lcrf,
    }]);
    w.run(10);
    assert_eq!(w.sim.passengers(lcrf).len(), 2);
}

#[test]
fn shipyard_builds_hover_transport_with_water_rally_and_older_matches_omit_table() {
    let mut w = World::islands(true);
    let yard = w.building(K_GAYARD, OWNER_PLAYER, 11, 2, 4, 4);
    // Shipyard rally on water works; on land fails.
    w.step(&[Command::SetRally {
        id: yard,
        cell: (5, 5),
    }]);
    assert_eq!(
        w.sim
            .buildings()
            .iter()
            .find(|b| b.id == yard)
            .unwrap()
            .rally,
        None
    );
    w.step(&[Command::SetRally {
        id: yard,
        cell: (15, 8),
    }]);
    assert_eq!(
        w.sim
            .buildings()
            .iter()
            .find(|b| b.id == yard)
            .unwrap()
            .rally,
        Some((15, 8))
    );

    let spec = UnitSpec {
        loco: Loco::Hover,
        speed: Fix::from_raw(6 * 256 / 10),
        hp: 300,
        armor: 1,
        weapon: None,
        role: Role::Combat,
    };
    w.step(&[Command::Produce {
        factory: Factory::Naval,
        kind: K_LCRF,
        product: Product::Unit(spec),
        cost: 900,
        ticks: 5,
    }]);
    let mut built = None;
    for _ in 0..20 {
        let evs = w.step(&[]);
        if let Some(id) = evs.iter().find_map(|e| match *e {
            Event::Produced { id, kind } if kind == K_LCRF => Some(id),
            _ => None,
        }) {
            built = Some(id);
            break;
        }
    }
    let lcrf = built.expect("shipyard must produce LCRF");
    w.wait_arrived(lcrf, (15, 8), 160);

    // Older match without configure_vehicle_transports omits table and rejects vehicles.
    let mut old = World::islands(false);
    assert!(!old.sim.uses_vehicle_transports());
    let old_lcrf = old.spawn(K_LCRF, OWNER_PLAYER, 5, 10);
    let old_tank = old.spawn(K_MTNK, OWNER_PLAYER, 4, 10);
    assert_eq!(
        old.sim
            .transport_capacity(old.sim.ground_unit(old_lcrf).unwrap()),
        None
    );
    old.step(&[Command::Board {
        id: old_tank,
        carrier: old_lcrf,
    }]);
    old.run(10);
    assert!(old.sim.ground_unit(old_tank).is_some());
    let json = String::from_utf8(old.sim.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(!json.contains("vehicle_transports"), "{json}");
}

#[test]
fn invalid_vehicle_transport_saves_are_rejected() {
    let mut w = World::islands(true);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 5, 10);
    let bfrt = w.spawn(K_BFRT, OWNER_PLAYER, 4, 10);
    let gi = w.spawn(K_GI, OWNER_PLAYER, 3, 10);
    w.step(&[Command::Board {
        id: gi,
        carrier: bfrt,
    }]);
    w.wait_boarded(bfrt, gi, 60);
    w.step(&[Command::Board {
        id: bfrt,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, bfrt, 60);

    // Tamper: zero capacity in vehicle_transports.
    let mut bad = w.sim.clone();
    bad.vehicle_transports
        .carriers
        .get_mut(&K_LCRF)
        .unwrap()
        .capacity = 0;
    assert!(bad.save_bytes().is_err());

    // Tamper: zero vehicle size.
    let mut bad = w.sim.clone();
    bad.vehicle_transports.vehicle_sizes.insert(K_MTNK, 0);
    assert!(bad.save_bytes().is_err());

    // Tamper: cyclic nested transport (lcrf inside bfrt while bfrt inside lcrf).
    let mut bad = w.sim.clone();
    let fake = bad.ground_unit(lcrf).unwrap().clone();
    bad.transports.inside.get_mut(&bfrt).unwrap().push(fake);
    assert!(bad.save_bytes().is_err());

    // Tamper: unloading while on water.
    let mut bad = w.sim.clone();
    let (wx, wy) = centre((14, 10));
    {
        let u = bad.units.iter_mut().find(|u| u.id == lcrf).unwrap();
        u.x = wx;
        u.y = wy;
    }
    bad.transports.unloading.insert(lcrf);
    assert!(bad.save_bytes().is_err());

    // Tamper: nine more seats beside the six of the Fortress. Six fit.
    let tanks = [6, 7, 8].map(|y| w.spawn(K_MTNK, OWNER_PLAYER, 2, y));
    let mut bad = w.sim.clone();
    for (i, id) in tanks.into_iter().enumerate() {
        let at = bad.units.iter().position(|u| u.id == id).unwrap();
        let tank = bad.units.remove(at);
        bad.transports.inside.get_mut(&lcrf).unwrap().push(tank);
        assert_eq!(bad.save_bytes().is_ok(), i < 2);
    }

    // Tamper: a drone in a passenger, and a passenger that lost its power.
    let drone = w.spawn(K_DRON, OWNER_ENEMY, 2, 2);
    let mut bad = w.sim.clone();
    let at = bad.units.iter().position(|u| u.id == drone).unwrap();
    let unit = bad.units.remove(at);
    let rider = crate::parasite::Rider {
        unit,
        bite_in: 5,
        shaken: 0,
    };
    bad.parasites.riders.insert(tanks[0], rider);
    assert!(bad.save_bytes().is_ok());
    let rider = bad.parasites.riders.remove(&tanks[0]).unwrap();
    bad.parasites.riders.insert(bfrt, rider);
    assert!(bad.save_bytes().is_err());

    w.building(K_GAPOWR, OWNER_PLAYER, 21, 1, 2, 2);
    w.building(K_GAROBO, OWNER_PLAYER, 21, 4, 2, 2);
    let robo = w.spawn(K_ROBO, OWNER_PLAYER, 5, 12);
    w.step(&[Command::Board {
        id: robo,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, robo, 80);
    let mut bad = w.sim.clone();
    bad.powered.off.insert(robo);
    assert!(bad.save_bytes().is_err());
}

#[test]
fn a_vehicle_without_a_size_takes_one_seat() {
    let ini = RULES_INI.replace("Crusher=yes\nSize=3\n", "Crusher=yes\n");
    assert_ne!(ini, RULES_INI);
    let rules = Rules::load(&IniFile::parse(&ini), &IniFile::parse(""));
    let kinds: Vec<String> = KINDS.iter().map(|s| (*s).into()).collect();
    let mut w = World::islands(true);
    w.sim.configure_vehicle_transports(&kinds, &rules);
    let lcrf = w.spawn(K_LCRF, OWNER_PLAYER, 5, 10);
    let tank = w.spawn(K_MTNK, OWNER_PLAYER, 4, 10);
    w.step(&[Command::Board {
        id: tank,
        carrier: lcrf,
    }]);
    w.wait_boarded(lcrf, tank, 80);
    assert_eq!(w.sim.occupied_seats(w.sim.ground_unit(lcrf).unwrap()), 1);
}
