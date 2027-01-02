use super::{Motion, BASE_PACE};
use crate::{
    terrain::{Ground, Loco, Overlay, TerrainGrid},
    Command, EngineerAction, Event, Factory, Fix, Product, Role, Sim, UnitSpec, WeaponSpec,
    OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::{Decimal, Rules};

const HOVER_RULES: &str = r#"
[General]
HoverHeight=120
HoverDampen=40%
HoverBob=.04
HoverBoost=150%
HoverAcceleration=.02
HoverBrake=.03
RepairStep=20
URepairRate=.002
RepairPercent=20%
NormalTargetingDelay=27
CloakDelay=.01
CloakingStages=1
BuildSpeed=.7
RefundPercent=50%

[Radiation]
RadDurationMultiple=2
RadApplicationDelay=2
RadLevelMax=500
RadLevelDelay=50
RadLightDelay=50
RadLevelFactor=0.5
RadLightFactor=0.1
RadTintFactor=0.5
RadColor=0,255,0
RadSiteWarhead=RadWH

[Warheads]
0=AP
1=ParaWH
2=MindWH
3=PsyWH
4=RadWH

[Clear]
Foot=100%
Track=100%
Hover=50%
Buildable=yes

[Rough]
Foot=80%
Track=60%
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
Float=100%
Buildable=no

[Beach]
Foot=0%
Track=0%
Hover=75%
Float=0%
Buildable=no

[Tiberium]
Foot=90%
Track=70%
Hover=25%
Buildable=no

[Rock]
Foot=0%
Track=0%
Hover=0%
Buildable=no

[BuildingTypes]
0=GAROBO
1=GAPOWR
2=GAWEAP
3=GADEPT
4=GAYARD
5=NATBNK
6=GAWALL
7=GASAND

[VehicleTypes]
0=ROBO
1=LCRF
2=MTNK
3=BFRT
4=SUB
5=BSUB
6=DEST
7=DLPH
8=AEGIS
9=DRON
10=MIND
11=ASWONLY

[InfantryTypes]
0=E1
1=TANY
2=ENG
3=DESO
4=YURI

[AircraftTypes]
0=ORCA

[GAROBO]
Strength=600
Armor=wood
Power=-100
Powered=true
TogglePower=yes
PowersUnit=ROBO
Capturable=true
Cost=600

[GAPOWR]
Strength=750
Armor=wood
Power=200
Cost=800

[GAWEAP]
Strength=1000
Armor=steel
Power=-25
Factory=UnitType
Cost=2000

[GADEPT]
Strength=1200
Armor=steel
Power=-25
UnitRepair=yes
Powered=false
Cost=800

[GAYARD]
Strength=1500
Armor=steel
Power=-25
Factory=UnitType
Naval=yes
WaterBound=yes
UnitRepair=yes
Powered=false
Cost=1000

[NATBNK]
Strength=600
Armor=concrete
Bunker=yes
Cost=400

[GAWALL]
Strength=300
Armor=concrete
Wall=yes
GuardRange=4

[GASAND]
Strength=100
Armor=wood
Wall=yes
Crushable=yes
GuardRange=4

[ROBO]
Primary=Robogun
Strength=180
Armor=heavy
Turret=yes
Crusher=yes
Speed=10
ROT=5
Cost=600
SpeedType=Hover
Locomotor={4A582742-9839-11d1-B709-00A024DDAFD1}
MovementZone=AmphibiousDestroyer
Accelerates=false
ImmuneToPsionics=yes
ImmuneToRadiation=yes
PoweredUnit=yes
OpportunityFire=yes

[LCRF]
Strength=300
Armor=light
Turret=no
Crusher=no
Speed=6
ROT=5
Cost=900
Naval=yes
SpeedType=Hover
Locomotor={4A582742-9839-11d1-B709-00A024DDAFD1}
MovementZone=Amphibious
Bunkerable=no

[MTNK]
Primary=TankGun
Strength=300
Armor=heavy
Turret=yes
Crusher=yes
Speed=7
ROT=5
Cost=700

[BFRT]
Primary=TankGun
Strength=600
Armor=heavy
Turret=no
Crusher=yes
OmniCrusher=yes
OmniCrushResistant=yes
Speed=4
ROT=5
Cost=2000

[SUB]
Primary=SubTorp
Strength=600
Armor=heavy
Naval=yes
Underwater=yes
Cloakable=yes
CloakingSpeed=1
NavalTargeting=5
LandTargeting=1
SpeedType=Float
Speed=5
Cost=1000

[BSUB]
Primary=SubTorp
Secondary=LandMissile
Strength=800
Armor=heavy
Naval=yes
Underwater=yes
NavalTargeting=7
LandTargeting=2
SpeedType=Float
Speed=5
Cost=2000

[DEST]
Primary=ShipGun
Secondary=DepthGun
Strength=600
Armor=heavy
Naval=yes
NavalTargeting=1
SpeedType=Float
Speed=6
Cost=1000

[DLPH]
Primary=SonicGun
Strength=200
Armor=light
Naval=yes
Underwater=yes
Organic=yes
NavalTargeting=5
LandTargeting=1
SpeedType=Float
Speed=8
Cost=500

[AEGIS]
Primary=AAGun
Strength=800
Armor=light
Naval=yes
NavalTargeting=6
LandTargeting=1
SpeedType=Float
Speed=4
Cost=1200

[DRON]
Primary=DroneJump
Strength=100
Armor=light
NavalTargeting=6
Parasiteable=no
Speed=10
Cost=500

[MIND]
Primary=MindZap
Strength=500
Armor=heavy
Speed=5
Cost=1750

[ASWONLY]
Primary=DepthGun
Strength=400
Armor=heavy
Naval=yes
NavalTargeting=2
LandTargeting=1
SpeedType=Float
Speed=5
Cost=800

[E1]
Primary=Rifle
Strength=125
Armor=flak
Crushable=yes
Speed=4
Cost=200

[TANY]
Primary=Pistols
Secondary=C4Gun
Strength=125
Armor=flak
NavalTargeting=4
Crushable=no
Speed=5
Cost=1500

[ENG]
Strength=75
Armor=flak
Engineer=yes
Speed=4
Cost=500

[DESO]
Primary=RadBeam
Secondary=RadErupt
Deployer=yes
DeployFire=yes
ImmuneToRadiation=yes
Strength=1500
Armor=flak
Speed=4
Cost=600

[YURI]
Primary=MindZap
Secondary=PsyWave
Strength=100
Armor=flak
Speed=4
Cost=800

[ORCA]
Strength=150
Armor=light
Speed=12
Cost=1200

[Robogun]
Damage=65
ROF=20
Range=5
Projectile=ShellProj
Speed=60
Warhead=AP

[TankGun]
Damage=50
ROF=20
Range=5
Projectile=ShellProj
Speed=60
Warhead=AP

[SubTorp]
Damage=60
ROF=20
Range=7
Projectile=TorpProj
Speed=40
Warhead=AP

[LandMissile]
Damage=80
ROF=30
Range=12
MinimumRange=4
Projectile=ShellProj
Speed=40
Warhead=AP

[ShipGun]
Damage=50
ROF=20
Range=6
Projectile=ShellProj
Speed=60
Warhead=AP

[DepthGun]
Damage=40
ROF=20
Range=6
Projectile=ShellProj
Speed=50
Warhead=AP

[SonicGun]
Damage=55
ROF=20
Range=6
Projectile=ShellProj
Speed=60
Warhead=AP

[AAGun]
Damage=50
ROF=15
Range=8
Projectile=AAProj
Speed=80
Warhead=AP

[DroneJump]
Damage=35
ROF=10
Range=4
Projectile=LeapProj
Speed=60
LimboLaunch=yes
Warhead=ParaWH

[MindZap]
Damage=1
ROF=15
Range=6
Projectile=InvisoProj
Speed=100
Warhead=MindWH

[PsyWave]
Damage=100
ROF=20
Range=5
AreaFire=yes
Projectile=InvisoProj
Speed=100
Warhead=PsyWH

[Rifle]
Damage=15
ROF=15
Range=4
Projectile=InvisoProj
Speed=100
Warhead=AP

[Pistols]
Damage=30
ROF=10
Range=5
Projectile=InvisoProj
Speed=100
Warhead=AP

[C4Gun]
Damage=500
ROF=10
Range=1.5
Projectile=InvisoProj
Speed=100
Warhead=AP

[RadBeam]
Damage=50
ROF=20
Range=6
RadLevel=200
Projectile=InvisoProj
Speed=100
Warhead=RadWH

[RadErupt]
Damage=1
ROF=20
Range=4
RadLevel=300
AreaFire=yes
FireOnce=no
Projectile=InvisoProj
Speed=100
Warhead=RadWH

[ShellProj]
AA=no
AG=yes

[TorpProj]
AA=no
AG=yes

[AAProj]
AA=yes
AG=no

[LeapProj]
AA=no
AG=yes

[InvisoProj]
Inviso=yes
AA=no
AG=yes

[AP]
Wall=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[ParaWH]
Parasite=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[MindWH]
MindControl=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[PsyWH]
PsychicDamage=yes
CellSpread=4
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%

[RadWH]
Radiation=yes
CellSpread=2
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
"#;

const HOVER_ART: &str = r#"
[GAROBO]
Foundation=2x2
[GAPOWR]
Foundation=2x2
[GAWEAP]
Foundation=5x3
[GADEPT]
Foundation=3x3
DockingOffset0=0,0,0
[GAYARD]
Foundation=4x4
DockingOffset0=0,0,0
[NATBNK]
Foundation=2x2
[GAWALL]
Foundation=1x1
ToOverlay=GAWALL
DamageLevels=2
[GASAND]
Foundation=1x1
ToOverlay=GASAND
DamageLevels=2
[YURI]
Sequence=YuriSeq
[DESO]
Sequence=YuriSeq
[YuriSeq]
Deploy=0,2,0
Deployed=2,1,0
DeployedFire=3,2,0
Undeploy=2,2,0
"#;

const KINDS: &[&str] = &[
    "GAROBO", "GAPOWR", "GAWEAP", "GADEPT", "GAYARD", "NATBNK", "GAWALL", "GASAND", "ROBO", "LCRF",
    "MTNK", "BFRT", "SUB", "BSUB", "DEST", "DLPH", "AEGIS", "DRON", "MIND", "ASWONLY", "E1",
    "TANY", "ENG", "DESO", "YURI", "ORCA",
];

fn kind_id(name: &str) -> u16 {
    KINDS.iter().position(|&k| k == name).unwrap() as u16
}

fn rules() -> Rules {
    Rules::load(&IniFile::parse(HOVER_RULES), &IniFile::parse(HOVER_ART))
}

fn kinds_vec() -> Vec<String> {
    KINDS.iter().map(|s| (*s).to_string()).collect()
}

fn centre(x: u16, y: u16) -> (Fix, Fix) {
    (
        Fix::from_int(i32::from(x)) + Fix::from_raw(128),
        Fix::from_int(i32::from(y)) + Fix::from_raw(128),
    )
}

fn make_sim(grid: TerrainGrid) -> (Sim, Rules) {
    let r = rules();
    let k = kinds_vec();
    let mut sim = Sim::new(42);
    let mut g = grid;
    g.configure_land(&r.globals.land);
    sim.set_terrain(g);
    let rates: Vec<u8> = k
        .iter()
        .map(|name| {
            r.techno(name)
                .and_then(|t| t.rot)
                .and_then(|v| u8::try_from(v).ok())
                .unwrap_or(0)
        })
        .collect();
    sim.set_field_timing(rates);
    sim.enable_yard_turns([]);
    sim.enable_measured_steering();
    sim.configure_turrets(&k, &r);
    sim.configure_vehicle_aim(&r);
    sim.configure_target_rules(&k, &r);
    sim.configure_naval(&k, &r);
    sim.configure_diving(&k, &r);
    sim.configure_crushing(&k, &r);
    sim.configure_omni_crushing(&k, &r);
    sim.configure_walls(&k, &r);
    sim.configure_depots(&k, &r);
    sim.configure_tank_bunkers(&k, &r);
    sim.configure_parasites(&k, &r);
    sim.configure_mind_control(&k, &r);
    sim.configure_radiation(&k, &r);
    sim.configure_passing_fire(&k, &r);
    sim.configure_engineers(&k, &r);
    sim.configure_hover(&k, &r);
    sim.configure_powered(&k, &r);
    sim.set_credits_of(OWNER_PLAYER, 10_000);
    sim.set_credits_of(OWNER_ENEMY, 10_000);
    (sim, r)
}

fn spawn_unit(sim: &mut Sim, r: &Rules, name: &str, (x, y): (u16, u16), owner: u8) -> u32 {
    let t = r.techno(name).unwrap();
    let loco = match t.kind {
        yr_rules::TechnoKind::Infantry => Loco::Foot,
        yr_rules::TechnoKind::Aircraft => Loco::Fly,
        yr_rules::TechnoKind::Vehicle if t.is_hover_vehicle() => Loco::Hover,
        yr_rules::TechnoKind::Vehicle if t.naval == Some(true) => Loco::Ship,
        _ => Loco::Track,
    };
    let speed = Fix::from_raw((t.speed.unwrap_or(5) * 256 / 10) as i32);
    let weapon = t.primary.as_deref().and_then(|w| WeaponSpec::trigger(r, w));
    let id = sim.next_id_peek();
    let (cx, cy) = centre(x, y);
    sim.step(&[
        Command::Spawn {
            kind: kind_id(name),
            x: cx,
            y: cy,
            loco,
            speed,
            hp: t.strength.unwrap_or(100),
            armor: t.armor.map_or(0, |a| a.index() as u8),
            weapon,
        },
        Command::AssignOwner { id, owner },
    ]);
    id
}

fn place_bldg(sim: &mut Sim, r: &Rules, name: &str, (x, y): (u16, u16), owner: u8) -> u32 {
    let t = r.techno(name).unwrap();
    let (w, h) = t.art.as_ref().and_then(|a| a.foundation).unwrap_or((2, 2));
    let role = crate::building::building_role(t);
    let id = sim.next_id_peek();
    sim.step(&[Command::PlaceBuilding {
        kind: kind_id(name),
        x,
        y,
        w: u16::from(w),
        h: u16::from(h),
        hp: t.strength.unwrap_or(500),
        armor: t.armor.map_or(0, |a| a.index() as u8),
        power: t.power.unwrap_or(0),
        owner,
        role,
    }]);
    id
}

/// Advance one tick and prove that saving and reloading on this tick reproduces
/// the exact state bytes, hash and subsequent step.
fn step_and_verify_save(sim: &mut Sim, cmds: &[Command]) -> Vec<Event> {
    sim.step(cmds);
    let events = sim.drain_events();
    let bytes = sim
        .save_bytes()
        .expect("save_bytes must succeed on every tick");
    let reloaded =
        Sim::from_save_bytes(&bytes).expect("from_save_bytes must succeed on every tick");
    assert_eq!(
        sim.state_hash(),
        reloaded.state_hash(),
        "state hash mismatch after reload"
    );
    assert_eq!(
        bytes,
        reloaded.save_bytes().unwrap(),
        "re-encoded bytes differ"
    );
    *sim = reloaded;
    events
}

#[test]
fn hover_terrain_speeds_beaches_cliffs_walls_and_acceleration_round_trip() {
    let mut grid = TerrainGrid::new(0, 0, 40, 20);
    // Water band at x=12..20, beach at x=11 and x=20, road at y=2, cliff at (6, 8).
    for y in 0..20u16 {
        grid.cell_mut(11, y).unwrap().ground = Ground::Beach;
        for x in 12..20u16 {
            grid.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
        grid.cell_mut(20, y).unwrap().ground = Ground::Beach;
    }
    for x in 0..11u16 {
        grid.cell_mut(x, 2).unwrap().ground = Ground::Road;
    }
    grid.cell_mut(6, 8).unwrap().ground = Ground::Cliff;
    // Height cliff at x=8, y=10..15 with a ramp only at y=12.
    for y in 10..15u16 {
        grid.cell_mut(8, y).unwrap().height = 3;
    }
    grid.cell_mut(8, 12).unwrap().ramp = 1;
    // Ore cell at (4, 5).
    grid.set_resource(4, 5, Overlay::Ore, 5);

    let (mut sim, r) = make_sim(grid);
    let _powr = place_bldg(&mut sim, &r, "GAPOWR", (0, 16), OWNER_PLAYER);
    let _ctrl = place_bldg(&mut sim, &r, "GAROBO", (3, 16), OWNER_PLAYER);

    let g = sim.terrain().unwrap();
    assert_eq!(g.speed_factor(Loco::Hover, 2, 5), Some(Fix::from_raw(128))); // Clear 50%
    assert_eq!(g.speed_factor(Loco::Hover, 2, 2), Some(Fix::from_raw(192))); // Road 75%
    assert_eq!(g.speed_factor(Loco::Hover, 11, 5), Some(Fix::from_raw(192))); // Beach 75%
    assert_eq!(g.speed_factor(Loco::Hover, 15, 5), Some(Fix::from_raw(256))); // Water 100%
    assert_eq!(g.speed_factor(Loco::Hover, 4, 5), Some(Fix::from_raw(64))); // Tiberium 25%
    assert_eq!(g.speed_factor(Loco::Hover, 6, 8), None); // Cliff 0%
    assert!(
        !g.can_step(Loco::Hover, 7, 10, 8, 10),
        "hover cannot climb cliff without ramp"
    );
    assert!(g.can_step(Loco::Hover, 7, 12, 8, 12), "hover climbs ramp");

    // Concrete wall blocks ROBO; fence is flattened by ROBO (Crusher=yes) but blocks LCRF (Crusher=no).
    sim.place_map_wall(9, 5, kind_id("GAWALL"), 0);
    sim.place_map_wall(9, 6, kind_id("GASAND"), 0);
    let robo_mover = sim.kind_mover(kind_id("ROBO"), Loco::Hover);
    let lcrf_mover = sim.kind_mover(kind_id("LCRF"), Loco::Hover);
    assert!(
        !sim.terrain().unwrap().passable(robo_mover, 9, 5),
        "concrete wall blocks ROBO"
    );
    assert!(
        sim.terrain().unwrap().passable(robo_mover, 9, 6),
        "ROBO flattens fence"
    );
    assert!(
        !sim.terrain().unwrap().passable(lcrf_mover, 9, 6),
        "LCRF stopped by fence"
    );

    // Compare travel across land + beach + water for ROBO (Accelerates=false) and LCRF (Accelerates=true).
    let robo = spawn_unit(&mut sim, &r, "ROBO", (2, 6), OWNER_PLAYER);
    let lcrf = spawn_unit(&mut sim, &r, "LCRF", (2, 4), OWNER_PLAYER);
    let dest_r = centre(24, 6);
    let dest_l = centre(24, 4);
    step_and_verify_save(
        &mut sim,
        &[
            Command::Move {
                id: robo,
                x: dest_r.0,
                y: dest_r.1,
            },
            Command::Move {
                id: lcrf,
                x: dest_l.0,
                y: dest_l.1,
            },
        ],
    );
    let mut flattened_fence = false;
    let mut lcrf_accelerated = false;
    let mut first_lcrf_pace = None;
    let mut first_robo_pace = None;
    let mut prev_lcrf_pace = 0u16;
    let mut robo_boosted = false;
    let mut robo_water_step = 0i32;
    let mut robo_land_step = 0i32;
    for _ in 0..450 {
        let prev_robo_x = sim.ground_unit(robo).unwrap().x;
        let prev_robo_ground = sim
            .terrain()
            .unwrap()
            .cell(prev_robo_x.to_int_floor() as u16, 6)
            .unwrap()
            .ground;
        let events = step_and_verify_save(&mut sim, &[]);
        if events
            .iter()
            .any(|e| matches!(e, Event::WallFlattened { x: 9, y: 6, .. }))
        {
            flattened_fence = true;
        }
        let u_robo = sim.ground_unit(robo).unwrap();
        let dx = (u_robo.x - prev_robo_x).raw();
        if dx > 0 {
            if prev_robo_ground == Ground::Water {
                robo_water_step = robo_water_step.max(dx);
            } else if prev_robo_ground == Ground::Clear {
                robo_land_step = robo_land_step.max(dx);
            }
        }
        if let Some(m) = u_robo.hover_motion {
            first_robo_pace.get_or_insert(m.pace);
            if m.pace > 256 {
                robo_boosted = true;
            }
        }
        if let Some(m) = sim.ground_unit(lcrf).unwrap().hover_motion {
            first_lcrf_pace.get_or_insert(m.pace);
            if prev_lcrf_pace > 0 && m.pace > prev_lcrf_pace {
                lcrf_accelerated = true;
            }
            prev_lcrf_pace = m.pace;
        }
        if u_robo.target.is_none() && sim.ground_unit(lcrf).unwrap().target.is_none() {
            break;
        }
    }
    assert!(
        flattened_fence,
        "ROBO should flatten the fence on its route"
    );
    assert!(
        robo_boosted,
        "ROBO should gain HoverBoost on straight stretches"
    );
    assert!(
        first_robo_pace.is_some_and(|p| p >= 256),
        "ROBO (Accelerates=false) starts at full base pace, got {first_robo_pace:?}"
    );
    assert!(
        first_lcrf_pace.is_some_and(|p| p < 256),
        "LCRF (Accelerates=true) starts below base pace, got {first_lcrf_pace:?}"
    );
    assert!(
        lcrf_accelerated,
        "LCRF should accelerate over HoverAcceleration ticks"
    );
    assert!(
        robo_water_step > robo_land_step,
        "hover should be faster over water ({robo_water_step}) than clear land ({robo_land_step})"
    );
    let r_end = sim.ground_unit(robo).unwrap();
    let l_end = sim.ground_unit(lcrf).unwrap();
    assert_eq!(
        r_end.x.to_int_floor(),
        24,
        "robo at ({}, {}) target={:?} path={} hover={:?}; lcrf at ({}, {}) target={:?}",
        r_end.x.to_int_floor(),
        r_end.y.to_int_floor(),
        r_end.target,
        r_end.path.len(),
        r_end.hover_motion,
        l_end.x.to_int_floor(),
        l_end.y.to_int_floor(),
        l_end.target
    );
    assert_eq!(l_end.x.to_int_floor(), 24);
    assert!(r_end.hover_motion.is_none());
    assert!(l_end.hover_motion.is_none());
}

#[test]
fn hover_group_moves_and_factory_rollout_round_trip() {
    let mut grid = TerrainGrid::new(0, 0, 32, 24);
    for y in 0..24u16 {
        for x in 16..28u16 {
            grid.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    let (mut sim, r) = make_sim(grid);
    let _powr = place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    let _ctrl = place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    let _weap = place_bldg(&mut sim, &r, "GAWEAP", (2, 6), OWNER_PLAYER);
    let _yard = place_bldg(&mut sim, &r, "GAYARD", (20, 6), OWNER_PLAYER);

    // Produce ROBO at WarFactory (rollout) and LCRF at Shipyard (water exit).
    let robo_t = r.techno("ROBO").unwrap();
    let lcrf_t = r.techno("LCRF").unwrap();
    let robo_spec = UnitSpec {
        loco: Loco::Hover,
        speed: Fix::from_raw(256),
        hp: robo_t.strength.unwrap(),
        armor: robo_t.armor.unwrap().index() as u8,
        weapon: WeaponSpec::trigger(&r, "Robogun"),
        role: Role::Combat,
    };
    let lcrf_spec = UnitSpec {
        loco: Loco::Hover,
        speed: Fix::from_raw(153),
        hp: lcrf_t.strength.unwrap(),
        armor: lcrf_t.armor.unwrap().index() as u8,
        weapon: None,
        role: Role::Combat,
    };
    step_and_verify_save(
        &mut sim,
        &[
            Command::Produce {
                factory: Factory::Vehicle,
                kind: kind_id("ROBO"),
                product: Product::Unit(robo_spec),
                cost: 600,
                ticks: 3,
            },
            Command::Produce {
                factory: Factory::Naval,
                kind: kind_id("LCRF"),
                product: Product::Unit(lcrf_spec),
                cost: 900,
                ticks: 3,
            },
        ],
    );
    let mut produced_robo = None;
    let mut produced_lcrf = None;
    for _ in 0..80 {
        let events = step_and_verify_save(&mut sim, &[]);
        for e in events {
            if let Event::Produced { id, kind } = e {
                if kind == kind_id("ROBO") {
                    produced_robo = Some(id);
                } else if kind == kind_id("LCRF") {
                    produced_lcrf = Some(id);
                }
            }
        }
        if produced_robo.is_some_and(|id| sim.ground_unit(id).unwrap().rolling_out_of().is_none())
            && produced_lcrf.is_some()
        {
            break;
        }
    }
    let r1 = produced_robo.expect("ROBO rolled out of WarFactory");
    let _l1 = produced_lcrf.expect("LCRF exited Shipyard");
    assert!(sim.ground_unit(r1).unwrap().rolling_out_of().is_none());

    // Group move with ROBO + second ROBO + infantry to a land point, then two ROBOs to water.
    let r2 = spawn_unit(&mut sim, &r, "ROBO", (8, 12), OWNER_PLAYER);
    let gi = spawn_unit(&mut sim, &r, "E1", (9, 12), OWNER_PLAYER);
    let land_goal = centre(12, 12);
    step_and_verify_save(
        &mut sim,
        &[
            Command::Move {
                id: r1,
                x: land_goal.0,
                y: land_goal.1,
            },
            Command::Move {
                id: r2,
                x: land_goal.0,
                y: land_goal.1,
            },
            Command::Move {
                id: gi,
                x: land_goal.0,
                y: land_goal.1,
            },
        ],
    );
    for _ in 0..100 {
        step_and_verify_save(&mut sim, &[]);
        if [r1, r2, gi]
            .iter()
            .all(|&id| sim.ground_unit(id).unwrap().target.is_none())
        {
            break;
        }
    }
    let cells: Vec<_> = [r1, r2, gi]
        .iter()
        .map(|&id| {
            let u = sim.ground_unit(id).unwrap();
            (u.x.to_int_floor(), u.y.to_int_floor())
        })
        .collect();
    assert_ne!(
        cells[0], cells[1],
        "two ROBOs in a group must take distinct stopping cells"
    );
    assert_ne!(cells[0], cells[2]);
    assert_ne!(cells[1], cells[2]);
}

#[test]
fn hover_targeting_matrix_on_water_and_land_and_crushing() {
    let mut grid = TerrainGrid::new(0, 0, 40, 30);
    for y in 0..30u16 {
        for x in 20..40u16 {
            grid.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    let (mut sim, r) = make_sim(grid);
    let _p1 = place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    let _c1 = place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    let _p2 = place_bldg(&mut sim, &r, "GAPOWR", (1, 25), OWNER_ENEMY);
    let _c2 = place_bldg(&mut sim, &r, "GAROBO", (4, 25), OWNER_ENEMY);

    let robo_water = spawn_unit(&mut sim, &r, "ROBO", (25, 4), OWNER_PLAYER);
    let robo_land = spawn_unit(&mut sim, &r, "ROBO", (10, 4), OWNER_PLAYER);

    let sub = spawn_unit(&mut sim, &r, "SUB", (37, 4), OWNER_ENEMY);
    let bsub = spawn_unit(&mut sim, &r, "BSUB", (37, 8), OWNER_ENEMY);
    let dest = spawn_unit(&mut sim, &r, "DEST", (37, 12), OWNER_ENEMY);
    let dlph = spawn_unit(&mut sim, &r, "DLPH", (37, 16), OWNER_ENEMY);
    let aegis = spawn_unit(&mut sim, &r, "AEGIS", (37, 20), OWNER_ENEMY);
    let asw = spawn_unit(&mut sim, &r, "ASWONLY", (37, 24), OWNER_ENEMY);
    let mtnk = spawn_unit(&mut sim, &r, "MTNK", (10, 24), OWNER_ENEMY);
    let tany = spawn_unit(&mut sim, &r, "TANY", (12, 24), OWNER_ENEMY);
    let dron = spawn_unit(&mut sim, &r, "DRON", (14, 24), OWNER_ENEMY);
    let orca = spawn_unit(&mut sim, &r, "ORCA", (35, 24), OWNER_ENEMY);

    let can = |sim: &Sim, shooter: u32, target: u32| {
        let u = sim.ground_unit(shooter).unwrap();
        sim.can_attack_target(u, target)
    };
    let uses_sec =
        |sim: &Sim, shooter: u32, target: u32| sim.attack_uses_secondary(shooter, target);

    // On water:
    assert!(can(&sim, sub, robo_water), "sub torpedoes ROBO on water");
    assert!(!uses_sec(&sim, sub, robo_water));
    assert!(
        can(&sim, bsub, robo_water),
        "boomer torpedoes ROBO on water"
    );
    assert!(!uses_sec(&sim, bsub, robo_water));
    assert!(can(&sim, dlph, robo_water), "dolphin hits ROBO on water");
    assert!(can(&sim, dest, robo_water), "destroyer hits ROBO on water");
    assert!(
        !uses_sec(&sim, dest, robo_water),
        "destroyer uses 155mm primary, not ASW"
    );
    assert!(can(&sim, mtnk, robo_water), "tank shell hits ROBO on water");
    assert!(can(&sim, tany, robo_water), "commando hits ROBO on water");
    assert!(
        !uses_sec(&sim, tany, robo_water),
        "NavalTargeting=4 uses primary on Hover"
    );
    assert!(
        !can(&sim, aegis, robo_water),
        "AA-only ship cannot hit ROBO on water"
    );
    assert!(
        !can(&sim, asw, robo_water),
        "depth-charge-only cannot hit ROBO"
    );
    assert!(
        !can(&sim, dron, robo_water),
        "Terror Drone (NavalTargeting=6) cannot leap on ROBO over water"
    );

    // On land:
    assert!(!can(&sim, sub, robo_land), "sub cannot hit ROBO on land");
    assert!(
        !can(&sim, dlph, robo_land),
        "dolphin cannot hit ROBO on land"
    );
    assert!(
        can(&sim, bsub, robo_land),
        "boomer hits ROBO on land with secondary"
    );
    assert!(
        uses_sec(&sim, bsub, robo_land),
        "boomer uses secondary missile on land"
    );
    assert!(
        can(&sim, dest, robo_land),
        "destroyer hits ROBO on land with primary"
    );
    assert!(can(&sim, mtnk, robo_land), "tank shell hits ROBO on land");
    assert!(
        !can(&sim, aegis, robo_land),
        "AA-only cannot hit ROBO on land"
    );
    assert!(
        can(&sim, dron, robo_land),
        "Terror Drone leaps onto ROBO on land"
    );

    // What ROBO itself can hit:
    assert!(can(&sim, robo_water, dest), "ROBO hits ship on water");
    assert!(
        can(&sim, robo_water, mtnk),
        "ROBO hits tank on land from water"
    );
    assert!(
        can(&sim, robo_land, dest),
        "ROBO hits ship on water from land"
    );
    assert!(can(&sim, robo_water, sub), "ROBO hits surfaced submarine");
    assert!(
        !can(&sim, robo_water, orca),
        "ROBO cannot hit aircraft (AA=no)"
    );

    // Wait for SUB to submerge, then ROBO (NavalTargeting=0) cannot target submerged SUB.
    for _ in 0..30 {
        step_and_verify_save(&mut sim, &[]);
        if sim.submerged(sub) {
            break;
        }
    }
    assert!(sim.submerged(sub));
    assert!(
        !can(&sim, robo_water, sub),
        "ROBO (NavalTargeting=0) cannot hit submerged submarine"
    );

    // Crushing: ROBO crushes E1, cannot crush TANY (Crushable=no) or MTNK; BFRT crushes ROBO; MTNK does not crush ROBO.
    let gi = spawn_unit(&mut sim, &r, "E1", (8, 18), OWNER_ENEMY);
    let tany2 = spawn_unit(&mut sim, &r, "TANY", (10, 18), OWNER_ENEMY);
    let robo_crusher = spawn_unit(&mut sim, &r, "ROBO", (6, 18), OWNER_PLAYER);
    let bfrt = spawn_unit(&mut sim, &r, "BFRT", (6, 20), OWNER_ENEMY);
    let robo_victim = spawn_unit(&mut sim, &r, "ROBO", (8, 20), OWNER_PLAYER);

    assert!(sim.drives_over(
        sim.ground_unit(robo_crusher).unwrap(),
        sim.ground_unit(gi).unwrap()
    ));
    assert!(!sim.drives_over(
        sim.ground_unit(robo_crusher).unwrap(),
        sim.ground_unit(tany2).unwrap()
    ));
    assert!(!sim.drives_over(
        sim.ground_unit(robo_crusher).unwrap(),
        sim.ground_unit(mtnk).unwrap()
    ));
    assert!(sim.drives_over(
        sim.ground_unit(bfrt).unwrap(),
        sim.ground_unit(robo_victim).unwrap()
    ));
    assert!(!sim.drives_over(
        sim.ground_unit(mtnk).unwrap(),
        sim.ground_unit(robo_victim).unwrap()
    ));

    let gi_pos = centre(8, 18);
    let victim_pos = centre(8, 20);
    step_and_verify_save(
        &mut sim,
        &[
            Command::Move {
                id: robo_crusher,
                x: gi_pos.0,
                y: gi_pos.1,
            },
            Command::Move {
                id: bfrt,
                x: victim_pos.0,
                y: victim_pos.1,
            },
        ],
    );
    for _ in 0..80 {
        step_and_verify_save(&mut sim, &[]);
        if sim.ground_unit(gi).is_none() && sim.ground_unit(robo_victim).is_none() {
            break;
        }
    }
    assert!(sim.ground_unit(gi).is_none(), "ROBO crushed enemy infantry");
    assert!(
        sim.ground_unit(robo_victim).is_none(),
        "Battle Fortress crushed ROBO"
    );
}

#[test]
fn a_robot_tank_stops_or_sinks_without_a_working_centre() {
    let mut grid = TerrainGrid::new(0, 0, 32, 24);
    for y in 0..24u16 {
        for x in 20..30u16 {
            grid.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    let (mut sim, r) = make_sim(grid);
    let powr = place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    let ctrl1 = place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    let ctrl2 = place_bldg(&mut sim, &r, "GAROBO", (7, 1), OWNER_PLAYER);
    let robo_land = spawn_unit(&mut sim, &r, "ROBO", (5, 10), OWNER_PLAYER);
    let robo_water = spawn_unit(&mut sim, &r, "ROBO", (24, 10), OWNER_PLAYER);
    let enemy_robo = spawn_unit(&mut sim, &r, "ROBO", (12, 10), OWNER_ENEMY);
    let neutral_robo = spawn_unit(&mut sim, &r, "ROBO", (14, 10), OWNER_NEUTRAL);

    // Enemy and neutral ROBOs have no GAROBO, so they deactivate immediately.
    step_and_verify_save(&mut sim, &[]);
    assert!(!sim.is_deactivated(robo_land));
    assert!(!sim.is_deactivated(robo_water));
    assert!(
        sim.is_deactivated(enemy_robo),
        "computer ROBO without GAROBO is offline"
    );
    assert!(
        sim.is_deactivated(neutral_robo),
        "neutral ROBO without GAROBO is offline"
    );

    // Start moving robo_land and verify selling ctrl2 keeps it online (ctrl1 remains).
    let dest = centre(15, 10);
    step_and_verify_save(
        &mut sim,
        &[Command::Move {
            id: robo_land,
            x: dest.0,
            y: dest.1,
        }],
    );
    let evs = step_and_verify_save(
        &mut sim,
        &[Command::Sell {
            id: ctrl2,
            cost: 600,
            percent: Decimal::parse("50%").unwrap(),
        }],
    );
    assert!(
        !sim.is_deactivated(robo_land),
        "second centre keeps ROBO online"
    );
    assert!(!evs.iter().any(
        |e| matches!(e, Event::UnitPowerChanged { id, active: false, .. } if *id == robo_land)
    ));

    // Without the other centre the tank on land stops and the one on water sinks.
    let pos_before = {
        let u = sim.ground_unit(robo_land).unwrap();
        (u.x, u.y)
    };
    let evs = step_and_verify_save(&mut sim, &[Command::Destroy { id: ctrl1 }]);
    assert!(sim.is_deactivated(robo_land));
    assert!(
        evs.iter().any(
            |e| matches!(e, Event::UnitPowerChanged { id, active: false, .. } if *id == robo_land)
        ),
        "expected deactivation event"
    );
    assert!(
        sim.ground_unit(robo_water).is_none(),
        "ROBO on water sinks when deactivated"
    );
    assert!(
        evs.iter()
            .any(|e| matches!(e, Event::Died { id } if *id == robo_water)),
        "sunk ROBO emits Died"
    );

    // Moving ROBO stopped on the tick of deactivation and refuses orders while off.
    let pos_after = {
        let u = sim.ground_unit(robo_land).unwrap();
        (u.x, u.y)
    };
    assert_eq!(pos_before, pos_after);
    step_and_verify_save(
        &mut sim,
        &[
            Command::Move {
                id: robo_land,
                x: dest.0,
                y: dest.1,
            },
            Command::Attack {
                id: robo_land,
                target: enemy_robo,
            },
        ],
    );
    assert!(sim.ground_unit(robo_land).unwrap().target.is_none());
    assert!(sim.ground_unit(robo_land).unwrap().attack.is_none());
    assert_eq!(sim.ground_unit(robo_land).unwrap().shots, 0);

    // A new centre starts it again.
    let ctrl1 = place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    let evs = step_and_verify_save(&mut sim, &[]);
    assert!(!sim.is_deactivated(robo_land));
    assert!(
        evs.iter().any(
            |e| matches!(e, Event::UnitPowerChanged { id, active: true, .. } if *id == robo_land)
        ),
        "expected activation event"
    );

    // Low power (destroying GAPOWR) deactivates robo_land; rebuilding GAPOWR reactivates it.
    step_and_verify_save(&mut sim, &[Command::Destroy { id: powr }]);
    assert!(sim.low_power());
    assert!(sim.is_deactivated(robo_land), "low power deactivates ROBO");
    let _powr2 = place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    step_and_verify_save(&mut sim, &[]);
    assert!(
        !sim.is_deactivated(robo_land),
        "restored power reactivates ROBO"
    );

    // Capture enemy's GAROBO with player's Engineer: enemy loses ROBO control,
    // player gains it (after player destroys own ctrl1 first).
    let _enemy_powr = place_bldg(&mut sim, &r, "GAPOWR", (10, 1), OWNER_ENEMY);
    let enemy_ctrl = place_bldg(&mut sim, &r, "GAROBO", (13, 1), OWNER_ENEMY);
    step_and_verify_save(&mut sim, &[Command::Destroy { id: ctrl1 }]);
    assert!(
        sim.is_deactivated(robo_land),
        "player ROBO offline after losing ctrl1"
    );
    assert!(
        !sim.is_deactivated(enemy_robo),
        "enemy ROBO online with enemy GAROBO"
    );
    let eng = spawn_unit(&mut sim, &r, "ENG", (13, 3), OWNER_PLAYER);
    step_and_verify_save(
        &mut sim,
        &[Command::Engineer {
            id: eng,
            building: enemy_ctrl,
            action: EngineerAction::Capture,
        }],
    );
    for _ in 0..40 {
        step_and_verify_save(&mut sim, &[]);
        if !sim.is_deactivated(robo_land) && sim.is_deactivated(enemy_robo) {
            break;
        }
    }
    assert!(
        !sim.is_deactivated(robo_land),
        "capturing GAROBO activates player ROBO"
    );
    assert!(
        sim.is_deactivated(enemy_robo),
        "losing GAROBO to capture deactivates enemy ROBO"
    );
}

/// A Robot Tank built without a centre leaves the factory and stops outside.
#[test]
fn a_robot_tank_leaves_its_factory_before_it_stops() {
    let (mut sim, r) = make_sim(TerrainGrid::new(0, 0, 32, 24));
    place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    let factory = place_bldg(&mut sim, &r, "GAWEAP", (2, 6), OWNER_PLAYER);
    let t = r.techno("ROBO").unwrap();
    step_and_verify_save(
        &mut sim,
        &[Command::Produce {
            factory: Factory::Vehicle,
            kind: kind_id("ROBO"),
            product: Product::Unit(UnitSpec {
                loco: Loco::Hover,
                speed: Fix::from_raw(256),
                hp: t.strength.unwrap(),
                armor: t.armor.unwrap().index() as u8,
                weapon: WeaponSpec::trigger(&r, "Robogun"),
                role: Role::Combat,
            }),
            cost: 600,
            ticks: 3,
        }],
    );
    let (mut inside, mut out) = (0, None);
    for _ in 0..120 {
        step_and_verify_save(&mut sim, &[]);
        let Some(u) = sim.units().first() else {
            continue;
        };
        if u.rolling_out_of().is_some() {
            inside += 1;
            assert!(!sim.is_deactivated(u.id));
        } else {
            out = Some((u.id, crate::garrison::cell(u)));
            break;
        }
    }
    let (id, cell) = out.expect("the tank is out");
    assert!(inside > 1);
    let b = sim.buildings().iter().find(|b| b.id == factory).unwrap();
    let on = |at: u16, from: u16, size: u16| (from..from + size).contains(&at);
    assert!(!(on(cell.0, b.cell.0, b.size.0) && on(cell.1, b.cell.1, b.size.1)));
    step_and_verify_save(&mut sim, &[]);
    assert!(sim.is_deactivated(id));
}

/// A Robot Tank that loses its centre on the way onto a dock gets there, is
/// repaired, and stays until a centre works again.
#[test]
fn a_robot_tank_on_a_dock_waits_there_for_a_centre() {
    let (mut sim, r) = make_sim(TerrainGrid::new(0, 0, 32, 24));
    place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    let ctrl = place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    let depot = place_bldg(&mut sim, &r, "GADEPT", (10, 10), OWNER_PLAYER);
    let robo = spawn_unit(&mut sim, &r, "ROBO", (10, 16), OWNER_PLAYER);
    let full = sim.ground_unit(robo).unwrap().hp;
    sim.units.iter_mut().find(|u| u.id == robo).unwrap().hp -= 30;
    let mut orders = vec![
        Command::SetRally {
            id: depot,
            cell: (20, 12),
        },
        Command::EnterBuilding {
            id: robo,
            building: depot,
        },
    ];
    for _ in 0..120 {
        step_and_verify_save(&mut sim, &orders);
        orders.clear();
        if sim.ground_unit(robo).unwrap().walking_out() {
            break;
        }
    }
    assert!(sim.ground_unit(robo).unwrap().walking_out());
    step_and_verify_save(&mut sim, &[Command::Destroy { id: ctrl }]);
    assert!(!sim.is_deactivated(robo));
    for _ in 0..200 {
        step_and_verify_save(&mut sim, &[]);
        assert!(!sim.is_deactivated(robo) || !sim.ground_unit(robo).unwrap().walking_out());
    }
    assert!(sim.is_deactivated(robo));
    assert_eq!(sim.docked_at(robo), Some(depot));
    assert_eq!(sim.ground_unit(robo).unwrap().hp, full);

    place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    for _ in 0..60 {
        step_and_verify_save(&mut sim, &[]);
    }
    assert!(!sim.is_deactivated(robo));
    assert_eq!(sim.docked_at(robo), None);
}

/// A stopped Robot Tank does not shoot at what stands in front of it.
#[test]
fn a_robot_tank_without_a_centre_holds_its_fire() {
    for powered in [true, false] {
        let (mut sim, r) = make_sim(TerrainGrid::new(0, 0, 32, 24));
        place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
        if powered {
            place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
        }
        let robo = spawn_unit(&mut sim, &r, "ROBO", (10, 10), OWNER_PLAYER);
        spawn_unit(&mut sim, &r, "E1", (13, 10), OWNER_ENEMY);
        for _ in 0..60 {
            step_and_verify_save(&mut sim, &[]);
        }
        let u = sim.ground_unit(robo).unwrap();
        assert_eq!(u.shots > 0, powered);
        assert_eq!(sim.is_deactivated(robo), !powered);
    }
}

/// `PowersUnit=` does nothing for a vehicle without `PoweredUnit=yes`.
#[test]
fn a_centre_for_an_ordinary_vehicle_is_left_out() {
    let (mut sim, _) = make_sim(TerrainGrid::new(0, 0, 32, 24));
    let text = HOVER_RULES.replace("PoweredUnit=yes", "PoweredUnit=no");
    let r = Rules::load(&IniFile::parse(&text), &IniFile::parse(HOVER_ART));
    sim.configure_powered(&kinds_vec(), &r);
    assert!(!sim.uses_powered_units());
    let robo = spawn_unit(&mut sim, &r, "ROBO", (10, 10), OWNER_PLAYER);
    step_and_verify_save(&mut sim, &[]);
    assert!(!sim.is_deactivated(robo));
}

/// `HoverAcceleration` and `HoverBrake` set how long a start and a stop take,
/// and `Accelerates=no` skips both.
#[test]
fn a_hovercraft_takes_time_to_start_and_to_stop() {
    let (mut sim, r) = make_sim(TerrainGrid::new(0, 0, 32, 24));
    place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    let (accel, brake) = (sim.hover.accel_ticks, sim.hover.brake_ticks);
    assert!(accel > 2 && brake > accel);
    for (name, y, gradual) in [("LCRF", 8, true), ("ROBO", 12, false)] {
        let id = spawn_unit(&mut sim, &r, name, (4, y), OWNER_PLAYER);
        sim.units.iter_mut().find(|u| u.id == id).unwrap().facing = 64;
        let (x, y) = centre(24, y);
        sim.step(&[Command::Move { id, x, y }]);
        let mut paces = Vec::new();
        for _ in 0..900 {
            if let Some(m) = sim.ground_unit(id).unwrap().hover_motion {
                paces.push(m.pace);
            } else if !paces.is_empty() {
                break;
            }
            step_and_verify_save(&mut sim, &[]);
        }
        let top = paces.iter().copied().max().unwrap();
        assert_eq!(top, sim.hover.max_pace(), "{name}");
        let start = paces.iter().position(|&p| p >= 256).unwrap();
        let slow = paces.iter().rev().take_while(|&&p| p < top).count();
        assert_eq!(start + 1 >= usize::from(accel), gradual, "{name} {paces:?}");
        assert_eq!(slow >= usize::from(brake) / 2, gradual, "{name} {paces:?}");
    }
}

#[test]
fn a_hovercraft_loses_its_boost_in_a_turn() {
    // The way to the other side of the cliff has corners.
    let mut grid = TerrainGrid::new(0, 0, 40, 24);
    for y in 0..20 {
        grid.cell_mut(20, y).unwrap().ground = Ground::Cliff;
    }
    let (mut sim, r) = make_sim(grid);
    // One that turns at once does not stop for it.
    sim.set_field_timing(vec![127; kinds_vec().len()]);
    place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    for name in ["LCRF", "ROBO"] {
        let id = spawn_unit(&mut sim, &r, name, (4, 8), OWNER_PLAYER);
        let (x, y) = centre(36, 8);
        sim.step(&[Command::Move { id, x, y }]);
        let (mut last, mut turns) = (None::<Motion>, 0);
        while sim.ground_unit(id).unwrap().target.is_some() {
            let motion = sim.ground_unit(id).unwrap().hover_motion;
            if let (Some(a), Some(b)) = (last, motion) {
                if a.heading != b.heading {
                    assert!(b.pace <= BASE_PACE, "{name} {a:?} {b:?}");
                    turns += usize::from(a.pace > BASE_PACE);
                }
            }
            last = motion;
            sim.step(&[]);
        }
        assert!(turns > 0, "{name} never turned at full speed");
        sim.step(&[Command::Destroy { id }]);
    }
}

#[test]
fn immunities_terror_drone_bunker_and_depot_vs_shipyard() {
    let mut grid = TerrainGrid::new(0, 0, 32, 24);
    for y in 0..24u16 {
        for x in 18..30u16 {
            grid.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    let (mut sim, r) = make_sim(grid);
    let _powr = place_bldg(&mut sim, &r, "GAPOWR", (1, 1), OWNER_PLAYER);
    let _ctrl = place_bldg(&mut sim, &r, "GAROBO", (4, 1), OWNER_PLAYER);
    let depot = place_bldg(&mut sim, &r, "GADEPT", (5, 8), OWNER_PLAYER);
    let yard = place_bldg(&mut sim, &r, "GAYARD", (20, 6), OWNER_PLAYER);
    let bunker = place_bldg(&mut sim, &r, "NATBNK", (10, 6), OWNER_PLAYER);

    let robo = spawn_unit(&mut sim, &r, "ROBO", (8, 10), OWNER_PLAYER);
    let gi_control = spawn_unit(&mut sim, &r, "E1", (9, 10), OWNER_PLAYER);
    let lcrf = spawn_unit(&mut sim, &r, "LCRF", (19, 8), OWNER_PLAYER);
    let yuri = spawn_unit(&mut sim, &r, "YURI", (8, 16), OWNER_ENEMY);
    let deso = spawn_unit(&mut sim, &r, "DESO", (9, 11), OWNER_ENEMY);

    // 1. Immune to mind control (ImmuneToPsionics=yes).
    assert!(
        !sim.can_control(yuri, robo, true),
        "ROBO is immune to mind control"
    );

    // 2. Immune to radiation (ImmuneToRadiation=yes): deploy DESO beside ROBO and E1.
    let hp_before = sim.ground_unit(robo).unwrap().hp;
    let gi_hp_before = sim.ground_unit(gi_control).unwrap().hp;
    let stance = sim.area_stance(kind_id("DESO")).expect("DESO area stance");
    step_and_verify_save(
        &mut sim,
        &[Command::SetStance {
            id: deso,
            stance: Some(stance),
        }],
    );
    for _ in 0..25 {
        step_and_verify_save(&mut sim, &[]);
    }
    assert!(
        !sim.radiation_sites().is_empty(),
        "deployed DESO should leave a radiation site"
    );
    assert!(
        sim.ground_unit(gi_control)
            .is_none_or(|u| u.hp < gi_hp_before),
        "ordinary infantry should take radiation damage"
    );
    assert_eq!(
        sim.ground_unit(robo).unwrap().hp,
        hp_before,
        "ROBO takes no radiation damage"
    );
    step_and_verify_save(&mut sim, &[Command::Destroy { id: deso }]);

    // 3. Cannot enter Tank Bunker.
    assert!(
        !sim.can_enter_bunker(
            sim.ground_unit(robo).unwrap(),
            sim.buildings().iter().find(|b| b.id == bunker).unwrap()
        ),
        "ROBO cannot enter Tank Bunker"
    );

    // 4. Terror Drone leaps onto ROBO on land and infects it.
    let dron = spawn_unit(&mut sim, &r, "DRON", (8, 12), OWNER_ENEMY);
    step_and_verify_save(
        &mut sim,
        &[Command::Attack {
            id: dron,
            target: robo,
        }],
    );
    for _ in 0..80 {
        step_and_verify_save(&mut sim, &[]);
        if sim.parasite_in(robo).is_some() {
            break;
        }
    }
    assert_eq!(
        sim.parasite_in(robo),
        Some(dron),
        "Terror Drone infects ROBO on land"
    );
    // Wait one bite so ROBO is also damaged.
    for _ in 0..20 {
        step_and_verify_save(&mut sim, &[]);
        if sim.ground_unit(robo).unwrap().hp < hp_before {
            break;
        }
    }
    assert!(sim.ground_unit(robo).unwrap().hp < hp_before);

    // 5. Repair dock (GADEPT) takes ROBO; Shipyard (GAYARD) refuses ROBO!
    let depot_b = sim
        .buildings()
        .iter()
        .find(|b| b.id == depot)
        .unwrap()
        .clone();
    let yard_b = sim
        .buildings()
        .iter()
        .find(|b| b.id == yard)
        .unwrap()
        .clone();
    assert!(
        sim.can_enter_support(sim.ground_unit(robo).unwrap(), &depot_b),
        "GADEPT takes ROBO"
    );
    assert!(
        !sim.can_enter_support(sim.ground_unit(robo).unwrap(), &yard_b),
        "GAYARD refuses ROBO"
    );

    // Naval hover transport LCRF is taken by GAYARD when damaged, refused by GADEPT.
    sim.units.iter_mut().find(|u| u.id == lcrf).unwrap().hp -= 50;
    assert!(
        sim.can_enter_support(sim.ground_unit(lcrf).unwrap(), &yard_b),
        "GAYARD takes LCRF"
    );
    // `MovementZone=Amphibious` opens the depot on land as well.
    let zone = r.techno("LCRF").unwrap().movement_zone.as_deref();
    assert_eq!(zone, Some("Amphibious"));
    assert!(sim.can_enter_support(sim.ground_unit(lcrf).unwrap(), &depot_b));

    // Send infected + damaged ROBO to GADEPT: cures Terror Drone and repairs to full HP!
    step_and_verify_save(
        &mut sim,
        &[Command::EnterBuilding {
            id: robo,
            building: depot,
        }],
    );
    for _ in 0..120 {
        step_and_verify_save(&mut sim, &[]);
        if sim.parasite_in(robo).is_none()
            && sim.ground_unit(robo).unwrap().hp == hp_before
            && sim.docked_at(robo).is_none()
        {
            break;
        }
    }
    assert!(
        sim.parasite_in(robo).is_none(),
        "GADEPT removed Terror Drone from ROBO"
    );
    assert_eq!(
        sim.ground_unit(robo).unwrap().hp,
        hp_before,
        "GADEPT repaired ROBO to full HP"
    );
    assert!(
        sim.docked_at(robo).is_none(),
        "ROBO drove off dock after repair"
    );
}

#[test]
fn corrupted_hover_and_powered_saves_are_rejected() {
    let grid = TerrainGrid::new(0, 0, 16, 16);
    let (mut sim, r) = make_sim(grid);
    let ctrl = place_bldg(&mut sim, &r, "GAROBO", (2, 2), OWNER_PLAYER);
    let _powr = place_bldg(&mut sim, &r, "GAPOWR", (5, 2), OWNER_PLAYER);
    let robo = spawn_unit(&mut sim, &r, "ROBO", (8, 8), OWNER_PLAYER);
    step_and_verify_save(&mut sim, &[]);

    let online = sim.state_hash();
    let mut offline = sim.clone();
    offline.powered.off.insert(robo);
    assert_ne!(offline.state_hash(), online);

    let bytes = sim.save_bytes().unwrap();
    let state: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    let refused = |table: &str, key: &str, value: serde_json::Value| {
        let mut state = state.clone();
        state[table][key] = value;
        let mut raw = bytes[..12].to_vec();
        raw.extend(serde_json::to_vec(&state).unwrap());
        assert!(Sim::from_save_bytes(&raw).is_err(), "{table} {key}");
    };
    refused("hover", "boost", 99_000_000.into());
    let slot = sim.units.iter().position(|u| u.id == robo).unwrap();
    sim.units[slot].hover_motion = Some(Motion {
        pace: 1,
        heading: 0,
    });
    let bytes = sim.save_bytes().unwrap();
    let moving: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    for (pace, loads) in [(1, true), (0, false), (sim.hover.max_pace() + 1, false)] {
        let mut state = moving.clone();
        state["units"][slot]["hover_motion"]["pace"] = pace.into();
        let mut raw = bytes[..12].to_vec();
        raw.extend(serde_json::to_vec(&state).unwrap());
        assert_eq!(Sim::from_save_bytes(&raw).is_ok(), loads, "pace {pace}");
    }
    refused("powered", "off", [9999].into());
    refused("powered", "off", [ctrl].into());
    refused("powered", "units", serde_json::json!([]));
}
