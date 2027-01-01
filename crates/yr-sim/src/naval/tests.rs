use super::*;
use crate::{Command, Event, Role, TerrainGrid, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER};
use yr_formats::IniFile;

fn coast_grid() -> TerrainGrid {
    // 26x12 map: x < 10 is clear land, x >= 10 is flat water.
    let mut g = TerrainGrid::new(0, 0, 26, 12);
    for y in 0..12u16 {
        for x in 10..26u16 {
            g.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    g
}

fn save_round_trip(sim: &Sim) {
    let bytes = sim.save_bytes().expect("save");
    let loaded = Sim::from_save_bytes(&bytes).expect("load");
    assert_eq!(sim.state_hash(), loaded.state_hash());
    assert_eq!(bytes, loaded.save_bytes().expect("resave"));
}

#[test]
fn select_choice_matches_modenc_tables_across_all_values() {
    let air = TargetClass {
        air: true,
        ..Default::default()
    };
    let land = TargetClass::default();
    let land_organic = TargetClass {
        organic: true,
        ..Default::default()
    };
    let surface = TargetClass {
        water: true,
        naval: true,
        ..Default::default()
    };
    let underwater = TargetClass {
        water: true,
        naval: true,
        underwater: true,
        ..Default::default()
    };
    let uw_organic = TargetClass {
        air: false,
        water: true,
        naval: true,
        underwater: true,
        organic: true,
    };
    let water_amphib = TargetClass {
        water: true,
        ..Default::default()
    };
    let water_organic = TargetClass {
        water: true,
        organic: true,
        ..Default::default()
    };

    // Air always bypasses naval/land targeting (handled by AA/AG).
    for lt in 0..=2 {
        for nt in 0..=7 {
            assert_eq!(select_choice(lt, nt, air), NavalChoice::Allow);
        }
    }

    // LandTargeting on land (for naval_targeting != 2 and != 7).
    for target in [land, land_organic] {
        assert_eq!(select_choice(0, 0, target), NavalChoice::Allow);
        assert_eq!(select_choice(1, 0, target), NavalChoice::Refuse);
        assert_eq!(select_choice(2, 0, target), NavalChoice::Secondary);
        // NavalTargeting=2 is UNDERWATER_ONLY even on land.
        assert_eq!(select_choice(0, 2, target), NavalChoice::Refuse);
        // NavalTargeting=7 uses secondary on land unless LandTargeting=1 forbids it.
        assert_eq!(select_choice(2, 7, target), NavalChoice::Secondary);
        assert_eq!(select_choice(0, 7, target), NavalChoice::Secondary);
        assert_eq!(select_choice(1, 7, target), NavalChoice::Refuse);
    }

    // NavalTargeting 0..=7 on water targets.
    assert_eq!(select_choice(0, 0, surface), NavalChoice::Allow);
    assert_eq!(select_choice(0, 0, underwater), NavalChoice::Refuse);

    assert_eq!(select_choice(0, 1, surface), NavalChoice::Allow);
    assert_eq!(select_choice(0, 1, underwater), NavalChoice::Secondary);

    assert_eq!(select_choice(1, 2, surface), NavalChoice::Refuse);
    assert_eq!(select_choice(1, 2, underwater), NavalChoice::Primary);

    assert_eq!(select_choice(1, 3, surface), NavalChoice::Primary);
    assert_eq!(select_choice(1, 3, underwater), NavalChoice::Primary);
    assert_eq!(select_choice(1, 3, uw_organic), NavalChoice::Secondary);
    assert_eq!(select_choice(1, 3, water_organic), NavalChoice::Secondary);

    assert_eq!(select_choice(0, 4, surface), NavalChoice::Secondary);
    assert_eq!(select_choice(0, 4, underwater), NavalChoice::Secondary);
    assert_eq!(select_choice(0, 4, water_organic), NavalChoice::Primary);
    assert_eq!(select_choice(0, 4, water_amphib), NavalChoice::Primary);

    assert_eq!(select_choice(1, 5, surface), NavalChoice::Primary);
    assert_eq!(select_choice(1, 5, underwater), NavalChoice::Primary);

    assert_eq!(select_choice(1, 6, surface), NavalChoice::Refuse);
    assert_eq!(select_choice(1, 6, underwater), NavalChoice::Refuse);
    assert_eq!(select_choice(0, 6, water_amphib), NavalChoice::Refuse);

    assert_eq!(select_choice(2, 7, surface), NavalChoice::Primary);
    assert_eq!(select_choice(2, 7, underwater), NavalChoice::Primary);
}

const NAVAL_RULES: &str = "
[VehicleTypes]
0=DEST
1=SUB
2=BSUB
3=AEGIS
4=HYD
5=MTNK
6=PLANE
7=DEPTHSHIP
[BuildingTypes]
0=GAPOWR
1=GAYARD
2=GAPILL
[InfantryTypes]
0=E1
1=YURI
[AircraftTypes]
0=CMISL
[DEST]
Primary=155mm
Secondary=ASWLauncher
Naval=yes
NavalTargeting=1
SpeedType=Float
[SUB]
Primary=SubTorpedo
Naval=yes
Underwater=yes
NavalTargeting=5
LandTargeting=1
SpeedType=Float
[BSUB]
Primary=BoomerTorpedo
Secondary=CruiseLauncher
Naval=yes
Underwater=yes
Unnatural=yes
NavalTargeting=7
LandTargeting=2
SpeedType=Float
Spawns=CMISL
SpawnsNumber=2
SpawnRegenRate=80
SpawnReloadRate=0
[AEGIS]
Primary=Medusa
Naval=yes
NavalTargeting=6
LandTargeting=1
SpeedType=Float
[HYD]
Primary=FlakTrackGun
Secondary=FlakWeapon
Naval=yes
SpeedType=Float
[MTNK]
Primary=105mm
[PLANE]
[DEPTHSHIP]
Primary=155mm
Secondary=DepthCharge
Naval=yes
NavalTargeting=1
SpeedType=Float
[GAPOWR]
[GAYARD]
Naval=yes
WaterBound=yes
[GAPILL]
Primary=105mm
[E1]
Primary=Rifle
[YURI]
Primary=MindWave
[155mm]
Damage=60
ROF=60
Range=8
Projectile=Ballistic
Speed=15
Warhead=WH
[ASWLauncher]
Damage=1
ROF=150
Range=-2
Spawner=yes
Projectile=ASWVirt
Speed=10
Warhead=WH
[SubTorpedo]
Damage=100
ROF=60
Range=7
Projectile=Torpedo
Speed=25
Warhead=WH
[BoomerTorpedo]
Damage=60
ROF=60
Range=7
Burst=2
Projectile=Torpedo
Speed=25
Warhead=WH
[CruiseLauncher]
Damage=25
ROF=50
Burst=2
Range=20
MinimumRange=8
Spawner=yes
Projectile=InvisibleHigh
Speed=15
Warhead=WH
[Medusa]
Damage=100
ROF=15
Range=12
Projectile=MedusaProj
Speed=120
Warhead=WH
[FlakTrackGun]
Damage=25
ROF=25
Range=5
Projectile=FlakTProj
Speed=50
Warhead=WH
[FlakWeapon]
Damage=40
ROF=20
Range=12
Projectile=FlakProj
Speed=100
Warhead=WH
[105mm]
Damage=50
ROF=60
Range=6
Projectile=Ballistic
Speed=20
Warhead=WH
[DepthCharge]
Damage=45
ROF=40
Burst=2
Range=6
Projectile=Torpedo
Speed=20
Warhead=WH
[Rifle]
Damage=15
ROF=20
Range=5
Projectile=InvisibleHigh
Warhead=BulletWH
[MindWave]
Damage=1
ROF=50
Range=7
Projectile=InvisibleHigh
Warhead=MindWH
[Ballistic]
AA=no
AG=yes
[ASWVirt]
AA=no
AG=no
[Torpedo]
AA=no
AG=yes
[InvisibleHigh]
Inviso=yes
[MedusaProj]
AA=yes
AG=no
[FlakTProj]
AA=no
AG=yes
[FlakProj]
Inviso=yes
AA=yes
AG=no
FlakScatter=yes
[CMISL]
MissileSpawn=yes
Speed=32
[General]
BoomerType=CMISL
BoomerDamage=50
BoomerPauseFrames=2
BoomerTiltFrames=2
[CombatDamage]
BoomerWarhead=WH
[WH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[BulletWH]
Bullets=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[MindWH]
MindControl=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

fn kinds() -> Vec<String> {
    [
        "DEST",
        "SUB",
        "BSUB",
        "AEGIS",
        "HYD",
        "MTNK",
        "PLANE",
        "DEPTHSHIP",
        "GAPOWR",
        "GAYARD",
        "GAPILL",
        "E1",
        "YURI",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

fn setup_sim(rules: &Rules, with_naval: bool) -> Sim {
    let k = kinds();
    let mut sim = Sim::new(42);
    sim.set_terrain(coast_grid());
    sim.configure_launchers(&k, rules);
    sim.configure_minimum_ranges(&k, rules);
    sim.configure_bursts(&k, rules);
    sim.configure_target_rules(&k, rules);
    sim.configure_defences(&k, rules);
    sim.configure_mind_control(&k, rules);
    if with_naval {
        sim.configure_naval(&k, rules);
    }
    sim
}

#[test]
fn sub_bsub_aegis_dest_and_hyd_respect_naval_and_land_targeting() {
    let rules = Rules::load(&IniFile::parse(NAVAL_RULES), &IniFile::default());
    let mut sim = setup_sim(&rules, true);
    let w = |id| WeaponSpec::trigger(&rules, id);

    // Player fleet on water (x >= 10)
    // 1: SUB at (12, 5), 2: BSUB at (13, 5), 3: DEST at (14, 5), 4: AEGIS at (15, 5), 5: HYD at (16, 5)
    // Enemy targets:
    // 6: MTNK on land at (8, 5)
    // 7: enemy DEST on water at (15, 8)
    // 8: enemy SUB (underwater) on water at (14, 8)
    // 9: enemy PLANE (air) at (15, 6)
    // 10: enemy GAPOWR on land at (2, 5) (distance 11 from BSUB, outside MinimumRange=8)
    // 11: enemy GAYARD on water at (17, 5)
    sim.step(&[
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(12),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: w("SubTorpedo"),
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(13),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 1200,
            armor: 5,
            weapon: w("BoomerTorpedo"),
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(14),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: w("155mm"),
        },
        Command::AssignOwner {
            id: 3,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 3,
            x: Fix::from_int(15),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 800,
            armor: 3,
            weapon: w("Medusa"),
        },
        Command::AssignOwner {
            id: 4,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 4,
            x: Fix::from_int(16),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 400,
            armor: 5,
            weapon: w("FlakTrackGun"),
        },
        Command::AssignOwner {
            id: 5,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 5,
            x: Fix::from_int(8),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 5,
            weapon: w("105mm"),
        },
        Command::AssignOwner {
            id: 6,
            owner: OWNER_ENEMY,
        },
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(15),
            y: Fix::from_int(8),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: 7,
            owner: OWNER_ENEMY,
        },
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(14),
            y: Fix::from_int(8),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: 8,
            owner: OWNER_ENEMY,
        },
        Command::Spawn {
            kind: 6,
            x: Fix::from_int(15),
            y: Fix::from_int(6),
            loco: Loco::Fly,
            speed: Fix::ZERO,
            hp: 200,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id: 9,
            owner: OWNER_ENEMY,
        },
        Command::PlaceBuilding {
            kind: 8,
            x: 2,
            y: 4,
            w: 2,
            h: 2,
            hp: 750,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: 9,
            x: 17,
            y: 4,
            w: 2,
            h: 2,
            hp: 1500,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Shipyard,
        },
    ]);

    let unit = |id: u32| sim.units().iter().find(|u| u.id == id).unwrap();
    let (sub, bsub, dest, aegis, hyd, mtnk) =
        (unit(1), unit(2), unit(3), unit(4), unit(5), unit(6));
    let (land_tank, enemy_dest, enemy_sub, plane, land_bldg, water_yard) = (6, 7, 8, 9, 10, 11);

    // SUB: water/naval/underwater/shipyard OK, land tank/building and air refused.
    assert!(!sim.can_attack_target(sub, land_tank));
    assert!(!sim.can_attack_target(sub, land_bldg));
    assert!(!sim.can_attack_target(sub, plane));
    assert!(sim.can_attack_target(sub, enemy_dest));
    assert!(sim.can_attack_target(sub, enemy_sub));
    assert!(sim.can_attack_target(sub, water_yard));

    // BSUB: primary torpedo on ships/subs/shipyard, secondary cruise missile on land beyond min range.
    assert!(sim.can_attack_target(bsub, enemy_dest));
    assert!(!sim.attack_uses_secondary(2, enemy_dest));
    assert!(sim.can_attack_target(bsub, enemy_sub));
    assert!(!sim.attack_uses_secondary(2, enemy_sub));
    assert!(sim.can_attack_target(bsub, water_yard));
    assert!(!sim.attack_uses_secondary(2, water_yard));
    assert!(sim.can_attack_target(bsub, land_bldg));
    assert!(sim.attack_uses_secondary(2, land_bldg));
    // Close land tank (distance 5 < CruiseLauncher MinimumRange=8) cannot be shot by torpedo OR missile!
    assert!(!sim.can_attack_target(bsub, land_tank));
    assert!(!sim.can_attack_target(bsub, plane));

    // DEST: land and surface ships OK, underwater sub refused (ASWLauncher unresolved), air refused.
    assert!(sim.can_attack_target(dest, land_tank));
    assert!(sim.can_attack_target(dest, land_bldg));
    assert!(sim.can_attack_target(dest, enemy_dest));
    assert!(sim.can_attack_target(dest, water_yard));
    assert!(!sim.can_attack_target(dest, enemy_sub));
    assert!(!sim.can_attack_target(dest, plane));

    // AEGIS: air only.
    assert!(!sim.can_attack_target(aegis, land_tank));
    assert!(!sim.can_attack_target(aegis, land_bldg));
    assert!(!sim.can_attack_target(aegis, enemy_dest));
    assert!(!sim.can_attack_target(aegis, enemy_sub));
    assert!(!sim.can_attack_target(aegis, water_yard));
    assert!(sim.can_attack_target(aegis, plane));

    // HYD: ground primary on land/surface ships, air secondary on aircraft, underwater refused.
    assert!(sim.can_attack_target(hyd, land_tank));
    assert!(!sim.attack_uses_secondary(5, land_tank));
    assert!(sim.can_attack_target(hyd, enemy_dest));
    assert!(!sim.attack_uses_secondary(5, enemy_dest));
    assert!(sim.can_attack_target(hyd, plane));
    assert!(sim.attack_uses_secondary(5, plane));
    assert!(!sim.can_attack_target(hyd, enemy_sub));

    // Land tank (NavalTargeting=0): surface ship OK, underwater sub refused.
    assert!(sim.can_attack_target(mtnk, 3));
    assert!(!sim.can_attack_target(mtnk, 1));
    assert!(!sim.can_attack_target(mtnk, 2));

    save_round_trip(&sim);
}

#[test]
fn bsub_fires_torpedo_at_ship_and_cruise_missile_at_land_saving_every_tick() {
    let rules = Rules::load(&IniFile::parse(NAVAL_RULES), &IniFile::default());
    // Scene A: BSUB fires BoomerTorpedo (Burst=2) at surface ship on water.
    let mut sea = setup_sim(&rules, true);
    let w = WeaponSpec::trigger(&rules, "BoomerTorpedo");
    sea.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(13),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 1200,
            armor: 5,
            weapon: w,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(16),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    let mut primary_shots = 0;
    for _ in 0..30 {
        sea.step(&[]);
        save_round_trip(&sea);
        for e in sea.drain_events() {
            if matches!(
                e,
                Event::Fired {
                    shooter: 1,
                    secondary: false,
                    ..
                }
            ) {
                primary_shots += 1;
            }
        }
    }
    assert!(primary_shots >= 2, "BoomerTorpedo burst should fire");
    assert!(sea.units()[1].hp < 600, "target ship took torpedo damage");

    // Scene B: BSUB fires CruiseLauncher at land building beyond MinimumRange=8.
    let mut land = setup_sim(&rules, true);
    land.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(13),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 1200,
            armor: 5,
            weapon: w,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::PlaceBuilding {
            kind: 8,
            x: 2,
            y: 4,
            w: 2,
            h: 2,
            hp: 750,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    let mut missile_shots = 0;
    for _ in 0..40 {
        land.step(&[]);
        save_round_trip(&land);
        for e in land.drain_events() {
            if matches!(
                e,
                Event::Fired {
                    shooter: 1,
                    secondary: true,
                    ..
                }
            ) {
                missile_shots += 1;
            }
        }
    }
    assert!(missile_shots >= 1, "CruiseLauncher should fire at land");
    assert!(
        land.buildings()[0].hp < 750,
        "land building took cruise missile damage"
    );
}

#[test]
fn naval_secondary_weapon_fires_mid_burst_and_saves_every_tick() {
    let rules = Rules::load(&IniFile::parse(NAVAL_RULES), &IniFile::default());
    let mut sim = setup_sim(&rules, true);
    let w = WeaponSpec::trigger(&rules, "155mm");
    // DEPTHSHIP (kind 7): NavalTargeting=1, Primary=155mm, Secondary=DepthCharge (Burst=2).
    sim.step(&[
        Command::Spawn {
            kind: 7,
            x: Fix::from_int(13),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: w,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(16),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 90,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    assert!(sim.attack_uses_secondary(1, 2));
    let mut sec_shots = 0;
    for _ in 0..30 {
        sim.step(&[]);
        save_round_trip(&sim);
        for e in sim.drain_events() {
            if matches!(
                e,
                Event::Fired {
                    shooter: 1,
                    secondary: true,
                    ..
                }
            ) {
                sec_shots += 1;
            }
        }
    }
    assert!(sec_shots >= 2, "DepthCharge burst should fire");
    assert!(
        sim.units().iter().all(|u| u.id != 2),
        "underwater sub sunk by DepthCharge"
    );
}

#[test]
fn defence_mind_control_and_neutral_units_obey_naval_rules() {
    let rules = Rules::load(&IniFile::parse(NAVAL_RULES), &IniFile::default());
    let mut sim = setup_sim(&rules, true);
    // Pillbox (kind 10) and Yuri Clone (kind 12) on shore at x=9;
    // enemy SUB (kind 1, underwater) at (12, 5), enemy DEST (kind 0, surface) at (12, 7),
    // neutral land building at (6, 5) and neutral ship at (15, 5).
    sim.step(&[
        Command::PlaceBuilding {
            kind: 10,
            x: 9,
            y: 4,
            w: 1,
            h: 1,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::Spawn {
            kind: 12,
            x: Fix::from_int(3),
            y: Fix::from_int(6),
            loco: Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: WeaponSpec::trigger(&rules, "MindWave"),
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(12),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: WeaponSpec::trigger(&rules, "SubTorpedo"),
        },
        Command::AssignOwner {
            id: 3,
            owner: OWNER_ENEMY,
        },
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(12),
            y: Fix::from_int(7),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: 4,
            owner: OWNER_ENEMY,
        },
        Command::PlaceBuilding {
            kind: 8,
            x: 6,
            y: 4,
            w: 2,
            h: 2,
            hp: 750,
            armor: 0,
            power: 0,
            owner: OWNER_NEUTRAL,
            role: Role::Combat,
        },
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(15),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: 6,
            owner: OWNER_NEUTRAL,
        },
    ]);

    let yuri = sim.units().iter().find(|u| u.id == 2).unwrap();
    let sub = sim.units().iter().find(|u| u.id == 3).unwrap();
    // Yuri (NavalTargeting=0) cannot mind-control underwater SUB, CAN mind-control surface DEST.
    assert!(!sim.can_attack_target(yuri, 3));
    assert!(sim.can_attack_target(yuri, 4));
    // SUB cannot attack neutral land building (5), CAN be ordered to attack neutral ship (6).
    assert!(!sim.can_attack_target(sub, 5));
    assert!(sim.can_attack_target(sub, 6));

    // Order Yuri to take surface DEST (4). Pillbox shoots surface DEST, never underwater SUB (3).
    sim.step(&[Command::Attack { id: 2, target: 4 }]);
    for _ in 0..25 {
        sim.step(&[]);
        save_round_trip(&sim);
    }
    let sub_after = sim.units().iter().find(|u| u.id == 3).unwrap();
    let dest_after = sim.units().iter().find(|u| u.id == 4).unwrap();
    assert_eq!(sub_after.hp, 600, "pillbox must not shoot underwater SUB");
    assert_eq!(
        sub_after.owner, OWNER_ENEMY,
        "Yuri must not take underwater SUB"
    );
    assert_eq!(dest_after.owner, OWNER_PLAYER, "Yuri took surface DEST");
    // Mind-controlled DEST still refuses underwater SUB under its new owner!
    assert!(!sim.can_attack_target(dest_after, 3));
    // Neutral ship was never auto-acquired by SUB.
    let neutral_ship = sim.units().iter().find(|u| u.id == 6).unwrap();
    assert_eq!(neutral_ship.hp, 600);
}

#[test]
fn old_save_without_naval_rules_keeps_unrestricted_targeting_and_bytes() {
    let rules = Rules::load(&IniFile::parse(NAVAL_RULES), &IniFile::default());
    let mut old = setup_sim(&rules, false);
    assert!(!old.uses_naval_rules());
    old.step(&[
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(10),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: WeaponSpec::trigger(&rules, "SubTorpedo"),
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 5,
            x: Fix::from_int(8),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
    ]);
    let bytes = old.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("\"naval\""));
    assert!(
        old.can_attack_target(&old.units()[0], 2),
        "legacy save without NavalRules keeps unrestricted targeting"
    );
    save_round_trip(&old);

    // Enabling naval rules changes the state hash and serializes the table.
    let mut new = old.clone();
    new.configure_naval(&kinds(), &rules);
    assert!(new.uses_naval_rules());
    assert_ne!(old.state_hash(), new.state_hash());
    assert!(!new.can_attack_target(&new.units()[0], 2));
    // Setup fingerprint strips naval rules so legacy setup compatibility keys stay unchanged.
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        new.setup_fingerprint_bytes().unwrap()
    );
}

#[test]
fn save_rejects_hostile_naval_profiles() {
    let valid_weapon = WeaponSpec {
        source: None,
        damage: 50,
        rof_ticks: 30,
        range: Fix::from_int(5),
        projectile_speed: Fix::from_raw(32),
        verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
    };
    let bad_profiles = [
        // Empty default entry
        NavalProfile::default(),
        // NavalTargeting out of range (> 7)
        NavalProfile {
            naval_targeting: 8,
            ..Default::default()
        },
        // LandTargeting out of range (> 2)
        NavalProfile {
            land_targeting: 3,
            ..Default::default()
        },
        // Secondary attached to profile that cannot request secondary
        NavalProfile {
            naval: true,
            naval_targeting: 0,
            land_targeting: 0,
            secondary: Some(valid_weapon),
            ..Default::default()
        },
        // Non-hurting secondary weapon
        NavalProfile {
            naval_targeting: 1,
            secondary: Some(WeaponSpec {
                damage: 0,
                ..valid_weapon
            }),
            ..Default::default()
        },
    ];
    for profile in bad_profiles {
        let mut sim = Sim::new(1);
        sim.naval.0.insert(0, profile);
        assert!(sim.save_bytes().is_err(), "must reject {profile:?}");
    }
}
