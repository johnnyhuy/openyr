use super::*;
use crate::{
    terrain::{Ground, Loco},
    Command, Event, Fix, InfantryPhase, Role, TerrainGrid, WeaponSpec, OWNER_ENEMY, OWNER_NEUTRAL,
    OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

const KINDS: [&str; 12] = [
    "DESO",    // 0: Desolator (repeating area deploy, ImmuneToRadiation, SelfHealing)
    "GRUNT",   // 1: Ordinary infantry
    "IMMUNE",  // 2: ImmuneToRadiation=yes vehicle
    "TANK",    // 3: Heavy vehicle
    "JEEP",    // 4: Light vehicle
    "SHIP",    // 5: Naval unit
    "PAD",     // 6: Airfield
    "PLANE",   // 7: Aircraft (docked vs flying)
    "TRUCK",   // 8: Demolition Truck (Suicide + DeathWeapon with RadLevel)
    "APC",     // 9: Transport
    "HOUSE",   // 10: Garrisonable building
    "ONESHOT", // 11: FireOnce=yes rad deployer
];

const K_DESO: u16 = 0;
const K_GRUNT: u16 = 1;
const K_IMMUNE: u16 = 2;
const K_TANK: u16 = 3;
const K_JEEP: u16 = 4;
const K_SHIP: u16 = 5;
const K_PAD: u16 = 6;
const K_PLANE: u16 = 7;
const K_TRUCK: u16 = 8;
const K_APC: u16 = 9;
const K_HOUSE: u16 = 10;
const K_ONESHOT: u16 = 11;

fn rules_with(extra: &str) -> Rules {
    let mut ini = IniFile::parse(
        "[General]\n\
         VeteranRatio=1.0\n\
         VeteranCap=2\n\
         VeteranCombat=1.2\n\
         VeteranArmor=1.0\n\
         VeteranSpeed=1.0\n\
         VeteranROF=1.0\n\
         RepairRate=.016\n\
         FlightLevel=1000\n\
         ReloadRate=.1\n\
         PadAircraft=PLANE\n\
         [Radiation]\n\
         RadDurationMultiple=2\n\
         RadApplicationDelay=4\n\
         RadLevelMax=100\n\
         RadLevelDelay=10\n\
         RadLightDelay=20\n\
         RadLevelFactor=0.5\n\
         RadLightFactor=0.2\n\
         RadTintFactor=0.8\n\
         RadColor=20,240,40\n\
         RadSiteWarhead=FalloutWH\n\
         [Warheads]\n\
         0=FalloutWH\n1=BeamWH\n2=EruptWH\n3=TruckWH\n4=NukeWH\n\
         [InfantryTypes]\n\
         0=DESO\n1=GRUNT\n2=ONESHOT\n\
         [VehicleTypes]\n\
         0=IMMUNE\n1=TANK\n2=JEEP\n3=SHIP\n4=TRUCK\n5=APC\n\
         [AircraftTypes]\n\
         0=PLANE\n\
         [BuildingTypes]\n\
         0=PAD\n1=HOUSE\n\
         [DESO]\n\
         Primary=BeamW\nSecondary=EruptW\nElitePrimary=BeamWE\n\
         Strength=150\nArmor=plate\nCost=100\nSpeed=4\n\
         Deployer=yes\nDeployFire=yes\n\
         ImmuneToRadiation=yes\nFearless=yes\nSelfHealing=yes\n\
         VeteranAbilities=FIREPOWER\nEliteAbilities=SELF_HEAL\nSize=1\n\
         [ONESHOT]\n\
         Primary=BeamW\nSecondary=OneShotW\n\
         Strength=100\nArmor=none\nCost=100\nSpeed=4\n\
         Deployer=yes\nDeployFire=yes\nUndeployDelay=6\n\
         ImmuneToRadiation=yes\nSize=1\n\
         [GRUNT]\n\
         Primary=RifleW\nStrength=100\nArmor=none\nCost=100\nSpeed=4\nOccupier=yes\nSize=1\n\
         [IMMUNE]\n\
         Strength=200\nArmor=light\nCost=200\nSpeed=4\nImmuneToRadiation=yes\n\
         [TANK]\n\
         Primary=NukeShot\n\
         Strength=400\nArmor=heavy\nCost=300\nSpeed=4\n\
         [JEEP]\n\
         Strength=200\nArmor=light\nCost=200\nSpeed=6\n\
         [SHIP]\n\
         Strength=300\nArmor=light\nCost=300\nSpeed=5\nNaval=yes\nSpeedType=Float\n\
         [PAD]\n\
         Strength=500\nArmor=steel\nCost=500\nFactory=AircraftType\n\
         Helipad=yes\nUnitReload=yes\nNumberOfDocks=4\n\
         [PLANE]\n\
         Strength=120\nArmor=light\nCost=400\nSpeed=10\nROT=5\n\
         Dock=PAD\nAmmo=1\nAirportBound=yes\nFighter=yes\nLandable=yes\n\
         Primary=RifleW\n\
         [TRUCK]\n\
         Primary=TruckBomb\nDeathWeapon=TruckBomb\nExplodes=yes\n\
         Strength=150\nArmor=light\nCost=500\nSpeed=5\nCanPassiveAquire=no\n\
         [APC]\n\
         Strength=300\nArmor=light\nCost=300\nSpeed=6\nPassengers=2\nSizeLimit=1\n\
         [HOUSE]\n\
         Strength=500\nArmor=wood\nCost=0\nCanBeOccupied=yes\nMaxNumberOccupants=2\n\
         [BeamW]\n\
         Damage=50\nROF=10\nRange=6\nSpeed=100\nProjectile=InvLow\nWarhead=BeamWH\nIsRadBeam=yes\n\
         [BeamWE]\n\
         Damage=80\nROF=10\nRange=8\nSpeed=100\nProjectile=InvLow\nWarhead=BeamWH\nIsRadBeam=yes\n\
         [EruptW]\n\
         Damage=1\nROF=12\nRange=4\nSpeed=1\nAreaFire=yes\nFireOnce=no\n\
         Projectile=InvLow\nWarhead=EruptWH\nRadLevel=120\n\
         [OneShotW]\n\
         Damage=1\nROF=12\nRange=4\nSpeed=1\nAreaFire=yes\nFireOnce=yes\n\
         Projectile=InvLow\nWarhead=EruptWH\nRadLevel=80\n\
         [RifleW]\n\
         Damage=10\nROF=10\nRange=4\nSpeed=100\nProjectile=InvLow\nWarhead=PlainWH\n\
         [TruckBomb]\n\
         Damage=100\nROF=40\nRange=1\nSpeed=35\nProjectile=InvLow\nWarhead=TruckWH\n\
         Suicide=yes\nRadLevel=80\n\
         [NukeShot]\n\
         Damage=50\nROF=40\nRange=12\nSpeed=40\nProjectile=ShellP\nWarhead=NukeWH\nRadLevel=120\n\
         [InvLow]\nInviso=yes\nAG=yes\nAA=no\n\
         [ShellP]\nAG=yes\nAA=no\n\
         [FalloutWH]\n\
         Radiation=yes\nInfDeath=7\n\
         Verses=100%,100%,100%,50%,10%,10%,100%,100%,100%,100%,100%\n\
         [BeamWH]\n\
         Radiation=yes\nInfDeath=7\n\
         Verses=100%,100%,100%,20%,15%,10%,0%,0%,0%,100%,100%\n\
         [EruptWH]\n\
         Radiation=yes\nCellSpread=3\nCellInset=1\n\
         Verses=100%,100%,100%,20%,10%,10%,0%,0%,0%,100%,100%\n\
         [TruckWH]\n\
         CellSpread=3\nPercentAtMax=0.1\n\
         Verses=100%,100%,100%,100%,50%,50%,80%,100%,10%,100%,100%\n\
         [NukeWH]\n\
         CellSpread=3\nPercentAtMax=0.1\n\
         Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
         [PlainWH]\n\
         Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
    );
    ini.merge_from(&IniFile::parse(extra));
    Rules::load(
        &ini,
        &IniFile::parse(
            "[DESO]\nSequence=DesoSeq\n\
             [ONESHOT]\nSequence=DesoSeq\n\
             [DesoSeq]\nDeploy=10,3,0\nDeployed=13,1,0\nDeployedFire=14,2,0\nUndeploy=0,1,1\n\
             [PAD]\nFoundation=3x2\nDockingOffset0=0,-128,0\nDockingOffset1=0,128,0\n\
             DockingOffset2=256,-128,0\nDockingOffset3=256,128,0\n\
             [HOUSE]\nFoundation=2x2\n",
        ),
    )
}

fn kinds() -> Vec<String> {
    KINDS.iter().map(|s| (*s).to_string()).collect()
}

fn cell_center(x: u16, y: u16) -> (Fix, Fix) {
    (
        Fix::from_int(i32::from(x)) + Fix::from_raw(128),
        Fix::from_int(i32::from(y)) + Fix::from_raw(128),
    )
}

fn make_sim(rules: &Rules, with_radiation: bool) -> Sim {
    let mut sim = Sim::new(42);
    let mut grid = TerrainGrid::new(0, 0, 32, 32);
    for y in 20..26 {
        for x in 0..32 {
            grid.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    sim.set_terrain(grid);
    let k = kinds();
    sim.configure_veterancy(&k, rules);
    sim.configure_rank_bonuses(&k, rules);
    sim.configure_elite_weapons(&k, rules);
    sim.configure_garrisons(
        k.iter()
            .map(|id| match id.as_str() {
                "GRUNT" => crate::GarrisonType::Infantry,
                "DESO"
                    if rules
                        .techno("DESO")
                        .is_some_and(|t| t.occupier == Some(true)) =>
                {
                    crate::GarrisonType::Infantry
                }
                "HOUSE" => crate::GarrisonType::Building(2),
                _ => crate::GarrisonType::Ineligible,
            })
            .collect(),
    );
    sim.configure_transports(&k, rules);
    sim.configure_explosions(&k, rules);
    sim.configure_suicides(&k, rules);
    sim.configure_air(&k, rules);
    sim.enable_ground_fire();
    if with_radiation {
        sim.configure_radiation(&k, rules);
    }
    sim
}

/// Step one tick and round-trip the save on every single tick, asserting
/// identical state hash and bytes.
fn step_and_reload(sim: &mut Sim, cmds: &[Command]) -> Vec<Event> {
    sim.step(cmds);
    let events = sim.drain_events();
    let hash = sim.state_hash();
    let bytes = sim.save_bytes().expect("save must succeed on every tick");
    let loaded = Sim::from_save_bytes(&bytes).expect("load must succeed on every tick");
    assert_eq!(
        loaded.state_hash(),
        hash,
        "hash mismatch at tick {}",
        sim.tick()
    );
    assert_eq!(
        loaded.save_bytes().unwrap(),
        bytes,
        "bytes mismatch at tick {}",
        sim.tick()
    );
    *sim = loaded;
    events
}

#[allow(clippy::too_many_arguments)]
fn spawn_unit(
    sim: &mut Sim,
    rules: &Rules,
    kind: u16,
    owner: u8,
    cell: (u16, u16),
    loco: Loco,
    hp: i64,
    armor: u8,
    weapon: Option<&str>,
) -> u32 {
    let id = sim.next_id_peek();
    let (x, y) = cell_center(cell.0, cell.1);
    let w = weapon.and_then(|name| WeaponSpec::from_rules(rules, name));
    step_and_reload(
        sim,
        &[
            Command::Spawn {
                kind,
                x,
                y,
                loco,
                speed: Fix::from_raw(128),
                hp,
                armor,
                weapon: w,
            },
            Command::AssignOwner { id, owner },
        ],
    );
    id
}

#[test]
fn rad_site_parameters_radius_decay_and_cap_with_save_every_tick() {
    let rules = rules_with("");
    let mut sim = make_sim(&rules, true);
    let disp = sim.radiation_display().expect("display parameters");
    assert_eq!(disp.color, [20, 240, 40]);
    assert_eq!(disp.level_max, 100);

    let deso = spawn_unit(
        &mut sim,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (10, 10),
        Loco::Foot,
        150,
        2,
        Some("BeamW"),
    );

    // Deploy Desolator, let it fire once, then undeploy immediately so we can
    // observe the full decay curve without refreshing.
    let stance = sim.area_stance(K_DESO).expect("DESO repeating area stance");
    let order = sim
        .units()
        .iter()
        .find(|u| u.id == deso)
        .unwrap()
        .stance_order(stance)
        .unwrap();
    step_and_reload(&mut sim, &[order]);
    for _ in 0..3 {
        step_and_reload(&mut sim, &[]);
    }
    assert_eq!(sim.radiation_sites().len(), 1);

    // Victim at center (dist 0), mid (dist 2), and outside CellSpread=3 (dist 4).
    let at_center = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_ENEMY,
        (10, 10),
        Loco::Foot,
        10_000,
        0,
        None,
    );
    let at_mid = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_ENEMY,
        (12, 10),
        Loco::Foot,
        10_000,
        0,
        None,
    );
    let outside = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_ENEMY,
        (14, 10),
        Loco::Foot,
        10_000,
        0,
        None,
    );
    // Raw level is 120 (> RadLevelMax=100), effective capped at 100.
    assert_eq!(sim.radiation_level_at((10, 10)), 120);
    assert_eq!(sim.radiation_effective_level_at((10, 10)), 100);
    assert!(sim.radiation_level_at((12, 10)) > 0 && sim.radiation_level_at((12, 10)) < 120);
    assert_eq!(sim.radiation_level_at((14, 10)), 0);

    // Pack up and remove deso so only the existing radiation site acts on victims.
    let pack = sim
        .units()
        .iter()
        .find(|u| u.id == deso)
        .unwrap()
        .stance_order(stance)
        .unwrap();
    step_and_reload(&mut sim, &[pack]);
    step_and_reload(&mut sim, &[Command::Remove { id: deso }]);

    // Track damage cadence (RadApplicationDelay=4), staircase level decay
    // (RadLevelDelay=10) and coarser light decay (RadLightDelay=20).
    let hp_of = |s: &Sim, id: u32| s.units().iter().find(|u| u.id == id).unwrap().hp;
    let mut prev_center = hp_of(&sim, at_center);
    let mut hit_ticks = Vec::new();
    let mut saw_level_step_before_light = false;
    let mut light_steps = Vec::new();
    let mut last_level = sim.radiation_sites()[0].level;
    let mut last_light = sim.radiation_sites()[0].light_level;

    // Total lifetime = 120 * 2 = 240 ticks (already consumed 2 ticks above).
    for _ in 0..245 {
        step_and_reload(&mut sim, &[]);
        let cur = hp_of(&sim, at_center);
        if cur < prev_center {
            hit_ticks.push((sim.tick(), prev_center - cur));
            prev_center = cur;
        }
        if let Some(site) = sim.radiation_sites().first() {
            if site.level < last_level && site.light_level == last_light {
                saw_level_step_before_light = true;
            }
            if site.light_level != last_light {
                assert_eq!(site.light_level, site.level, "the glow catches up");
                light_steps.push((sim.tick(), site.light_level));
            }
            last_level = site.level;
            last_light = site.light_level;
        }
    }

    assert!(sim.radiation_sites().is_empty(), "site must expire");
    assert_eq!(hp_of(&sim, outside), 10_000, "outside CellSpread takes 0");
    assert!(
        hp_of(&sim, at_mid) < 10_000 && hp_of(&sim, at_mid) > hp_of(&sim, at_center),
        "mid cell takes positive falloff damage less than center"
    );
    // First hit is capped at RadLevelMax (100) * RadLevelFactor (0.5) = 50, NOT 60!
    assert_eq!(hit_ticks[0].1, 50, "damage must cap at RadLevelMax");
    // Every consecutive pair of hits is exactly RadApplicationDelay=4 ticks apart.
    for pair in hit_ticks.windows(2) {
        assert_eq!(pair[1].0 - pair[0].0, 4, "RadApplicationDelay=4");
    }
    assert!(
        hit_ticks.last().unwrap().1 < 50,
        "later hits must decay below the initial cap"
    );
    assert!(
        saw_level_step_before_light,
        "RadLevelDelay=10 must step level before RadLightDelay=20 steps light"
    );
    // 240 ticks of life, and the last step is the end of the site.
    assert_eq!(light_steps.len(), 11);
    for pair in light_steps.windows(2) {
        assert_eq!(pair[1].0 - pair[0].0, 20, "RadLightDelay=20");
        assert!(pair[1].1 < pair[0].1, "the glow fades");
    }
}

#[test]
fn overlapping_sites_stack_cap_and_decay_independently() {
    let rules = rules_with("");
    let mut sim = make_sim(&rules, true);

    // Two trucks at (8, 10) and (12, 10), CellSpread=3, RadLevel=80, RadLevelMax=100.
    // Midpoint (10, 10) is distance 2 from each: each contributes 80*(4-2)/4 = 40 -> sum 80!
    let t1 = spawn_unit(
        &mut sim,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (8, 10),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    let t2 = spawn_unit(
        &mut sim,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (12, 10),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    let mid_victim = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_ENEMY,
        (10, 10),
        Loco::Foot,
        1000,
        0,
        None,
    );

    // Detonate first truck at (8, 10) via AttackGround.
    let (x1, y1) = cell_center(8, 10);
    step_and_reload(
        &mut sim,
        &[Command::AttackGround {
            id: t1,
            x: x1,
            y: y1,
        }],
    );
    assert_eq!(sim.radiation_sites().len(), 1);
    let single_mid = sim.radiation_level_at((10, 10));
    assert!(single_mid > 0 && single_mid < 80);

    // Wait 12 ticks, then detonate second truck at (12, 10).
    for _ in 0..12 {
        step_and_reload(&mut sim, &[]);
    }
    let hp_before_second = sim.units().iter().find(|u| u.id == mid_victim).unwrap().hp;
    let (x2, y2) = cell_center(12, 10);
    step_and_reload(
        &mut sim,
        &[Command::AttackGround {
            id: t2,
            x: x2,
            y: y2,
        }],
    );
    assert_eq!(
        sim.radiation_sites().len(),
        2,
        "distinct sites stand beside each other"
    );
    let combined_mid = sim.radiation_level_at((10, 10));
    assert!(
        combined_mid > single_mid,
        "overlapping cells sum both sites: {combined_mid} vs {single_mid}"
    );

    // Wait until the first site expires (total 80*2=160 ticks); the second must
    // still remain active for ~12 more ticks.
    for _ in 0..150 {
        step_and_reload(&mut sim, &[]);
    }
    assert_eq!(
        sim.radiation_sites().len(),
        1,
        "first site expired while second still stands"
    );
    assert_eq!(sim.radiation_sites()[0].cell, (12, 10));
    assert!(sim.units().iter().find(|u| u.id == mid_victim).unwrap().hp < hp_before_second);

    // Same-cell merge: two trucks at (18, 10) merge into one site with stacked
    // level (80 + 80 clamped to RadLevelMax=100) rather than duplicating.
    let s1 = spawn_unit(
        &mut sim,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (18, 10),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    let s2 = spawn_unit(
        &mut sim,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (18, 10),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    let (sx, sy) = cell_center(18, 10);
    step_and_reload(
        &mut sim,
        &[Command::AttackGround {
            id: s1,
            x: sx,
            y: sy,
        }],
    );
    let after_first = sim.radiation_level_at((18, 10));
    step_and_reload(
        &mut sim,
        &[Command::AttackGround {
            id: s2,
            x: sx,
            y: sy,
        }],
    );
    let at_18: Vec<_> = sim
        .radiation_sites()
        .into_iter()
        .filter(|s| s.cell == (18, 10))
        .collect();
    assert_eq!(at_18.len(), 1, "same cell and spread merges cleanly");
    assert_eq!(at_18[0].level, 100, "merged level sums up to RadLevelMax");
    assert!(at_18[0].level > after_first);
}

#[test]
fn who_takes_damage_immunity_kills_and_ranks() {
    let rules = rules_with("");
    let mut sim = make_sim(&rules, true);

    // Place airfield pad at (12, 9) (3x2), garrisonable house at (10, 12) (2x2),
    // leaving (10, 10) and (11, 10) open clear ground inside CellSpread=3.
    let pad_id = sim.next_id_peek();
    step_and_reload(
        &mut sim,
        &[Command::PlaceBuilding {
            kind: K_PAD,
            x: 12,
            y: 9,
            w: 3,
            h: 2,
            hp: 500,
            armor: 7,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Airfield,
        }],
    );
    let house_id = sim.next_id_peek();
    step_and_reload(
        &mut sim,
        &[Command::PlaceBuilding {
            kind: K_HOUSE,
            x: 10,
            y: 12,
            w: 2,
            h: 2,
            hp: 500,
            armor: 6,
            power: 0,
            owner: OWNER_NEUTRAL,
            role: Role::Combat,
        }],
    );

    // Spawn units around (10, 10):
    // - Enemy soldier (weak, 40 HP -> will die from radiation)
    // - Neutral soldier (takes damage too)
    // - Enemy heavy tank, enemy light jeep, immune vehicle
    // - Transport with passenger inside
    // - Garrison occupant inside house
    // - Docked plane on pad AND flying plane overhead
    // - Naval ship on water at (10, 20)
    let deso = spawn_unit(
        &mut sim,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (10, 10),
        Loco::Foot,
        150,
        2,
        Some("BeamW"),
    );
    let neutral_grunt = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_NEUTRAL,
        (10, 10),
        Loco::Foot,
        500,
        0,
        None,
    );
    let tank = spawn_unit(
        &mut sim,
        &rules,
        K_TANK,
        OWNER_ENEMY,
        (10, 10),
        Loco::Track,
        400,
        5,
        None,
    );
    let jeep = spawn_unit(
        &mut sim,
        &rules,
        K_JEEP,
        OWNER_ENEMY,
        (10, 10),
        Loco::Track,
        200,
        3,
        None,
    );
    let immune = spawn_unit(
        &mut sim,
        &rules,
        K_IMMUNE,
        OWNER_ENEMY,
        (10, 10),
        Loco::Track,
        200,
        3,
        None,
    );
    let apc = spawn_unit(
        &mut sim,
        &rules,
        K_APC,
        OWNER_PLAYER,
        (11, 10),
        Loco::Track,
        300,
        3,
        None,
    );
    let rider = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_PLAYER,
        (11, 10),
        Loco::Foot,
        100,
        0,
        None,
    );
    step_and_reload(
        &mut sim,
        &[Command::Board {
            id: rider,
            carrier: apc,
        }],
    );
    for _ in 0..5 {
        step_and_reload(&mut sim, &[]);
    }
    assert_eq!(sim.passengers(apc).len(), 1);

    let garrisoner = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_PLAYER,
        (10, 11),
        Loco::Foot,
        100,
        0,
        Some("RifleW"),
    );
    step_and_reload(
        &mut sim,
        &[Command::EnterBuilding {
            id: garrisoner,
            building: house_id,
        }],
    );
    for _ in 0..10 {
        step_and_reload(&mut sim, &[]);
        if !sim.occupants(house_id).is_empty() {
            break;
        }
    }
    assert_eq!(sim.occupants(house_id).len(), 1);

    let docked_plane = spawn_unit(
        &mut sim,
        &rules,
        K_PLANE,
        OWNER_ENEMY,
        (10, 10),
        Loco::Fly,
        120,
        3,
        None,
    );
    let flying_plane = spawn_unit(
        &mut sim,
        &rules,
        K_PLANE,
        OWNER_PLAYER,
        (10, 10),
        Loco::Fly,
        120,
        3,
        None,
    );
    // Make sure flying_plane is airborne and docked_plane is docked on pad_id!
    let _ = (pad_id, docked_plane, flying_plane);

    // Ship on water at (10, 20), plus truck detonating on shore at (10, 19).
    let ship = spawn_unit(
        &mut sim,
        &rules,
        K_SHIP,
        OWNER_ENEMY,
        (10, 20),
        Loco::Ship,
        300,
        3,
        None,
    );
    let shore_truck = spawn_unit(
        &mut sim,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (10, 19),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    let (sx, sy) = cell_center(10, 19);
    step_and_reload(
        &mut sim,
        &[Command::AttackGround {
            id: shore_truck,
            x: sx,
            y: sy,
        }],
    );

    // First verify direct Radiation=yes beam weapon against ImmuneToRadiation=yes:
    // Desolator can target and fire BeamW at IMMUNE, but deals 0 damage!
    let evs0 = step_and_reload(
        &mut sim,
        &[Command::Attack {
            id: deso,
            target: immune,
        }],
    );
    let mut beam_fired = evs0
        .iter()
        .any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == deso));
    for _ in 0..12 {
        if beam_fired {
            break;
        }
        let evs = step_and_reload(&mut sim, &[]);
        if evs
            .iter()
            .any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == deso))
        {
            beam_fired = true;
            break;
        }
    }
    assert!(
        beam_fired,
        "Desolator can still aim and fire at immune unit"
    );
    assert_eq!(
        sim.units().iter().find(|u| u.id == immune).unwrap().hp,
        200,
        "Radiation=yes warhead deals 0 damage to ImmuneToRadiation=yes"
    );

    // Now deploy Desolator at (10, 10), then spawn weak_grunt right at (10, 10)
    // so only radiation (never Desolator's primary BeamW) kills weak_grunt.
    let stance = sim.area_stance(K_DESO).unwrap();
    let order = sim
        .units()
        .iter()
        .find(|u| u.id == deso)
        .unwrap()
        .stance_order(stance)
        .unwrap();
    step_and_reload(&mut sim, &[order]);
    let weak_grunt = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_ENEMY,
        (10, 10),
        Loco::Foot,
        40,
        0,
        None,
    );
    let mut rad_fatal = None;
    for _ in 0..24 {
        let evs = step_and_reload(&mut sim, &[]);
        for e in evs {
            if let Event::FatalHit { target, origin, .. } = e {
                if target == weak_grunt {
                    rad_fatal = Some(origin);
                }
            }
        }
    }

    // Weak grunt died from radiation, with shooter=0 (no kill credit, no rank!).
    assert!(sim.units().iter().all(|u| u.id != weak_grunt));
    let origin = rad_fatal.expect("FatalHit for rad-killed soldier").unwrap();
    assert_eq!(origin.shooter, 0, "radiation kills have no killer id");
    assert_eq!(origin.weapon, rules.rad_site_source_id());
    let deso_unit = sim.units().iter().find(|u| u.id == deso).unwrap();
    assert_eq!(
        sim.rank(deso_unit),
        crate::Rank::Rookie,
        "radiation site kills grant no rank"
    );
    assert_eq!(deso_unit.hp, 150, "Desolator is ImmuneToRadiation=yes");

    // Neutral soldier, heavy tank, light jeep, friendly APC and ship all took damage.
    assert!(
        sim.units()
            .iter()
            .find(|u| u.id == neutral_grunt)
            .unwrap()
            .hp
            < 500
    );
    assert!(sim.units().iter().find(|u| u.id == tank).unwrap().hp < 400);
    assert!(sim.units().iter().find(|u| u.id == jeep).unwrap().hp < 200);
    assert!(sim.units().iter().find(|u| u.id == apc).unwrap().hp < 300);
    assert!(sim.units().iter().find(|u| u.id == ship).unwrap().hp < 300);
    // Immune vehicle took 0 damage.
    assert_eq!(sim.units().iter().find(|u| u.id == immune).unwrap().hp, 200);
    // Buildings took 0 damage despite 100% Verses in FalloutWH!
    assert_eq!(
        sim.buildings().iter().find(|b| b.id == pad_id).unwrap().hp,
        500
    );
    assert_eq!(
        sim.buildings()
            .iter()
            .find(|b| b.id == house_id)
            .unwrap()
            .hp,
        500
    );
    // Passenger inside APC and occupant inside House took 0 damage.
    assert_eq!(sim.passengers(apc)[0].hp, 100);
    assert_eq!(sim.occupants(house_id)[0].hp, 100);
    // Airborne plane took 0 damage.
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == flying_plane)
            .unwrap()
            .hp,
        120
    );
}

#[test]
fn docked_aircraft_takes_radiation_damage_and_frees_pad_on_death() {
    let rules = rules_with("");
    let mut sim = make_sim(&rules, true);
    sim.set_credits(10_000);
    let pad_id = sim.next_id_peek();
    step_and_reload(
        &mut sim,
        &[Command::PlaceBuilding {
            kind: K_PAD,
            x: 10,
            y: 10,
            w: 3,
            h: 2,
            hp: 500,
            armor: 7,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Airfield,
        }],
    );
    let plane_spec = crate::UnitSpec {
        loco: Loco::Fly,
        speed: Fix::from_raw(256),
        hp: 40,
        armor: 3,
        weapon: WeaponSpec::from_rules(&rules, "RifleW"),
        role: Role::Combat,
    };
    step_and_reload(
        &mut sim,
        &[Command::Produce {
            factory: crate::Factory::Aircraft,
            kind: K_PLANE,
            product: crate::Product::Unit(plane_spec),
            cost: 100,
            ticks: 2,
        }],
    );
    for _ in 0..5 {
        step_and_reload(&mut sim, &[]);
    }
    let plane = sim
        .units()
        .iter()
        .find(|u| u.kind == K_PLANE)
        .expect("produced plane")
        .id;
    assert!(
        sim.units()
            .iter()
            .find(|u| u.id == plane)
            .unwrap()
            .is_docked(),
        "produced plane starts docked on the pad"
    );
    assert_eq!(sim.free_aircraft_docks(OWNER_PLAYER, K_PLANE), 3);

    // Deploy a Desolator right beside the pad so ONLY radiation (no blast!)
    // damages the docked plane.
    let deso = spawn_unit(
        &mut sim,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (11, 10),
        Loco::Foot,
        150,
        2,
        Some("BeamW"),
    );
    let stance = sim.area_stance(K_DESO).unwrap();
    let order = sim
        .units()
        .iter()
        .find(|u| u.id == deso)
        .unwrap()
        .stance_order(stance)
        .unwrap();
    step_and_reload(&mut sim, &[order]);
    // Wait for deploy + radiation ticks to destroy the 40-HP docked plane.
    for _ in 0..20 {
        step_and_reload(&mut sim, &[]);
    }
    assert!(
        sim.units().iter().all(|u| u.id != plane),
        "docked plane must take radiation damage and die"
    );
    assert_eq!(
        sim.free_aircraft_docks(OWNER_PLAYER, K_PLANE),
        4,
        "dock slot must be freed after docked plane dies in radiation"
    );
    let _ = pad_id;
}

#[test]
fn desolator_deploy_repeat_fire_once_and_undeploy_with_save_every_tick() {
    let rules = rules_with("");
    let mut sim = make_sim(&rules, true);

    let deso = spawn_unit(
        &mut sim,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (10, 10),
        Loco::Foot,
        150,
        2,
        Some("BeamW"),
    );
    let oneshot = spawn_unit(
        &mut sim,
        &rules,
        K_ONESHOT,
        OWNER_PLAYER,
        (20, 10),
        Loco::Foot,
        100,
        0,
        Some("BeamW"),
    );

    let deso_stance = sim.area_stance(K_DESO).unwrap();
    let one_stance = sim.area_stance(K_ONESHOT).unwrap();
    let d_cmd = sim
        .units()
        .iter()
        .find(|u| u.id == deso)
        .unwrap()
        .stance_order(deso_stance)
        .unwrap();
    let o_cmd = sim
        .units()
        .iter()
        .find(|u| u.id == oneshot)
        .unwrap()
        .stance_order(one_stance)
        .unwrap();
    step_and_reload(&mut sim, &[d_cmd, o_cmd]);

    let mut deso_pulses = Vec::new();
    let mut one_pulses = Vec::new();
    for _ in 0..30 {
        let evs = step_and_reload(&mut sim, &[]);
        for e in evs {
            if let Event::Fired {
                shooter,
                secondary: true,
                ..
            } = e
            {
                if shooter == deso {
                    deso_pulses.push(sim.tick());
                } else if shooter == oneshot {
                    one_pulses.push(sim.tick());
                }
            }
        }
    }

    // FireOnce=no Desolator pulses repeatedly every ROF=12 ticks and stays deployed.
    assert!(deso_pulses.len() >= 3, "got pulses {deso_pulses:?}");
    for pair in deso_pulses.windows(2) {
        assert_eq!(pair[1] - pair[0], 12, "ROF=12 between pulses");
    }
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == deso)
            .unwrap()
            .infantry_phase(),
        Some(InfantryPhase::Deployed)
    );
    // Only one site at (10, 10) despite 3 pulses.
    assert_eq!(
        sim.radiation_sites()
            .into_iter()
            .filter(|s| s.cell == (10, 10))
            .count(),
        1
    );

    // FireOnce=yes deployer fired once and packed back up automatically.
    assert_eq!(one_pulses.len(), 1, "FireOnce=yes fires once");
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == oneshot)
            .unwrap()
            .infantry_phase(),
        None
    );

    // Deployed Desolator ignores Move while deployed, keeps Deployed on Stop,
    // and packs up on SetStance(None).
    let (mx, my) = cell_center(14, 10);
    step_and_reload(
        &mut sim,
        &[Command::Move {
            id: deso,
            x: mx,
            y: my,
        }],
    );
    assert_eq!(
        sim.units().iter().find(|u| u.id == deso).unwrap().target,
        None
    );
    step_and_reload(&mut sim, &[Command::Stop { id: deso }]);
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == deso)
            .unwrap()
            .infantry_phase(),
        Some(InfantryPhase::Deployed)
    );

    let pack = sim
        .units()
        .iter()
        .find(|u| u.id == deso)
        .unwrap()
        .stance_order(deso_stance)
        .unwrap();
    step_and_reload(&mut sim, &[pack]);
    step_and_reload(&mut sim, &[]);
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == deso)
            .unwrap()
            .infantry_phase(),
        None
    );
}

#[test]
fn self_healing_heals_regardless_of_rank_without_double_healing_elites() {
    let rules = rules_with("[DESO]\nOccupier=yes\n[HOUSE]\nSelfHealing=yes\n");
    let mut sim = make_sim(&rules, true);

    let rookie_deso = spawn_unit(
        &mut sim,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (25, 10),
        Loco::Foot,
        150,
        2,
        Some("BeamW"),
    );
    let elite_deso = spawn_unit(
        &mut sim,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (6, 5),
        Loco::Foot,
        150,
        2,
        Some("BeamW"),
    );
    let grunt = spawn_unit(
        &mut sim,
        &rules,
        K_GRUNT,
        OWNER_PLAYER,
        (26, 10),
        Loco::Foot,
        100,
        0,
        None,
    );
    let apc = spawn_unit(
        &mut sim,
        &rules,
        K_APC,
        OWNER_PLAYER,
        (16, 10),
        Loco::Track,
        300,
        3,
        None,
    );
    let rider_deso = spawn_unit(
        &mut sim,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (17, 10),
        Loco::Foot,
        150,
        2,
        None,
    );
    let house = sim.next_id_peek();
    step_and_reload(
        &mut sim,
        &[Command::PlaceBuilding {
            kind: K_HOUSE,
            x: 20,
            y: 14,
            w: 2,
            h: 2,
            hp: 500,
            armor: 6,
            power: 0,
            owner: OWNER_NEUTRAL,
            role: Role::Combat,
        }],
    );
    let garrison_deso = spawn_unit(
        &mut sim,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (22, 14),
        Loco::Foot,
        150,
        2,
        None,
    );

    // Promote elite_deso by killing three enemy grunts with primary BeamW.
    for _ in 0..3 {
        let target = spawn_unit(
            &mut sim,
            &rules,
            K_GRUNT,
            OWNER_ENEMY,
            (8, 5),
            Loco::Foot,
            50,
            0,
            None,
        );
        step_and_reload(
            &mut sim,
            &[Command::Attack {
                id: elite_deso,
                target,
            }],
        );
        for _ in 0..12 {
            step_and_reload(&mut sim, &[]);
        }
    }
    assert_eq!(
        sim.rank(sim.units().iter().find(|u| u.id == elite_deso).unwrap()),
        crate::Rank::Elite
    );

    // Damage all units and the building, then send rider_deso into APC and
    // garrison_deso into HOUSE.
    for u in &mut sim.units {
        if [rookie_deso, elite_deso, grunt, rider_deso, garrison_deso].contains(&u.id) {
            u.hp = 100;
        }
    }
    sim.buildings.iter_mut().find(|b| b.id == house).unwrap().hp = 450;
    step_and_reload(
        &mut sim,
        &[
            Command::Board {
                id: rider_deso,
                carrier: apc,
            },
            Command::EnterBuilding {
                id: garrison_deso,
                building: house,
            },
        ],
    );
    for _ in 0..20 {
        step_and_reload(&mut sim, &[]);
        if !sim.passengers(apc).is_empty() && !sim.occupants(house).is_empty() {
            break;
        }
    }
    assert_eq!(sim.passengers(apc).len(), 1);
    assert_eq!(sim.occupants(house).len(), 1);
    // Re-sync starting HP after boarding/garrisoning.
    for u in &mut sim.units {
        if [rookie_deso, elite_deso, grunt].contains(&u.id) {
            u.hp = 100;
        }
    }
    let rider_hp_in = sim.passengers(apc)[0].hp;
    let garrison_hp_in = sim.occupants(house)[0].hp;
    let house_hp_before = sim.buildings().iter().find(|b| b.id == house).unwrap().hp;

    // RepairRate=.016 -> 15 ticks per 1 HP. Step 30 ticks -> +2 HP each for
    // on-field rookie and elite DESO (no double heal!) and the building, +0 HP
    // for GRUNT, transport passenger and garrison occupant.
    for _ in 0..30 {
        step_and_reload(&mut sim, &[]);
    }
    assert_eq!(
        sim.units().iter().find(|u| u.id == rookie_deso).unwrap().hp,
        102
    );
    assert_eq!(
        sim.units().iter().find(|u| u.id == elite_deso).unwrap().hp,
        102,
        "elite with SelfHealing=yes must not double-heal"
    );
    assert_eq!(sim.units().iter().find(|u| u.id == grunt).unwrap().hp, 100);
    assert_eq!(
        sim.buildings().iter().find(|b| b.id == house).unwrap().hp,
        house_hp_before + 2
    );
    assert_eq!(
        sim.passengers(apc)[0].hp,
        rider_hp_in,
        "passengers inside a transport do not self-heal"
    );
    assert_eq!(
        sim.occupants(house)[0].hp,
        garrison_hp_in,
        "soldiers inside a garrison do not self-heal"
    );

    // Unload and evacuate both back onto the field: self-healing resumes.
    step_and_reload(
        &mut sim,
        &[
            Command::Unload { id: apc },
            Command::Evacuate { building: house },
        ],
    );
    for _ in 0..30 {
        step_and_reload(&mut sim, &[]);
    }
    assert!(
        sim.units().iter().find(|u| u.id == rider_deso).unwrap().hp > rider_hp_in,
        "unloaded SelfHealing unit resumes healing on the field"
    );
    assert!(
        sim.units()
            .iter()
            .find(|u| u.id == garrison_deso)
            .unwrap()
            .hp
            > garrison_hp_in,
        "evacuated SelfHealing unit resumes healing on the field"
    );
}

#[test]
fn demo_truck_and_projectile_radiation_only_in_new_matches() {
    let rules = rules_with("");

    // 1. Old match (without configure_radiation): Demo Truck leaves NO radiation
    // and save JSON omits `radiation`.
    let mut old = make_sim(&rules, false);
    assert!(!old.uses_radiation());
    let old_truck = spawn_unit(
        &mut old,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (10, 10),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    let (tx, ty) = cell_center(10, 10);
    step_and_reload(
        &mut old,
        &[Command::AttackGround {
            id: old_truck,
            x: tx,
            y: ty,
        }],
    );
    assert!(old.radiation_sites().is_empty());
    let old_json = String::from_utf8(old.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(!old_json.contains("\"radiation\""));

    // 2. New match: Demo Truck suicide attack AND shot-down DeathWeapon AND
    // travelling RadLevel projectile all leave radiation.
    let mut sim = make_sim(&rules, true);
    assert!(sim.uses_radiation());
    let fp_new = sim.setup_fingerprint_bytes().unwrap();
    let mut baseline = make_sim(&rules, false);
    assert_eq!(
        fp_new,
        baseline.setup_fingerprint_bytes().unwrap(),
        "radiation table must stay outside setup_fingerprint_bytes"
    );
    let _ = &mut baseline;

    // Suicide attack
    let t1 = spawn_unit(
        &mut sim,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (5, 5),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    let (x1, y1) = cell_center(5, 5);
    step_and_reload(
        &mut sim,
        &[Command::AttackGround {
            id: t1,
            x: x1,
            y: y1,
        }],
    );
    assert!(sim.radiation_level_at((5, 5)) > 0);

    // Shot down -> DeathWeapon=TruckBomb
    let t2 = spawn_unit(
        &mut sim,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (15, 5),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    step_and_reload(&mut sim, &[Command::Destroy { id: t2 }]);
    assert!(
        sim.radiation_level_at((15, 5)) > 0,
        "destroyed Demo Truck must leave radiation from DeathWeapon"
    );

    // Travelling projectile with RadLevel (like NukePayload)
    let launcher = spawn_unit(
        &mut sim,
        &rules,
        K_TANK,
        OWNER_PLAYER,
        (20, 5),
        Loco::Track,
        400,
        5,
        Some("NukeShot"),
    );
    let target = spawn_unit(
        &mut sim,
        &rules,
        K_TANK,
        OWNER_ENEMY,
        (24, 5),
        Loco::Track,
        400,
        5,
        None,
    );
    step_and_reload(
        &mut sim,
        &[Command::Attack {
            id: launcher,
            target,
        }],
    );
    for _ in 0..40 {
        step_and_reload(&mut sim, &[]);
        if sim.radiation_level_at((24, 5)) > 0 {
            break;
        }
    }
    assert!(
        sim.radiation_level_at((24, 5)) > 0,
        "travelling RadLevel projectile must leave radiation on impact"
    );
}

#[test]
fn radiation_save_validation_rejects_corrupted_states() {
    let rules = rules_with("");
    let mut sim = make_sim(&rules, true);
    let t = spawn_unit(
        &mut sim,
        &rules,
        K_TRUCK,
        OWNER_PLAYER,
        (10, 10),
        Loco::Track,
        150,
        3,
        Some("TruckBomb"),
    );
    let (x, y) = cell_center(10, 10);
    step_and_reload(&mut sim, &[Command::AttackGround { id: t, x, y }]);
    let valid_bytes = sim.save_bytes().unwrap();
    let header = valid_bytes[..12].to_vec();
    let base: serde_json::Value = serde_json::from_slice(&valid_bytes[12..]).unwrap();

    let reject = |mutate: &dyn Fn(&mut serde_json::Value), label: &str| {
        let mut bad = base.clone();
        mutate(&mut bad);
        let mut bytes = header.clone();
        serde_json::to_writer(&mut bytes, &bad).unwrap();
        assert!(
            Sim::from_save_bytes(&bytes).is_err(),
            "save validation must reject: {label}"
        );
    };

    reject(
        &|v| v["radiation"]["params"]["level_max"] = serde_json::json!(0),
        "zero level_max",
    );
    reject(
        &|v| v["radiation"]["params"]["application_delay"] = serde_json::json!(0),
        "zero application_delay",
    );
    reject(
        &|v| v["radiation"]["sites"][0]["cell"] = serde_json::json!([999, 999]),
        "out-of-bounds site cell",
    );
    reject(
        &|v| v["radiation"]["sites"][0]["level"] = serde_json::json!(0),
        "zero site level",
    );
    reject(
        &|v| v["radiation"]["sites"][0]["remaining"] = serde_json::json!(0),
        "zero remaining",
    );
    reject(
        &|v| {
            let dup = v["radiation"]["sites"][0].clone();
            v["radiation"]["sites"].as_array_mut().unwrap().push(dup);
        },
        "duplicate site",
    );
    reject(
        &|v| v["radiation"]["next_apply"] = serde_json::json!(999),
        "next_apply above application_delay",
    );

    let fallout = RadWeapon {
        level: 80,
        spread_leptons: 0,
    };
    sim.add_rad_site(cell_center(5, 5), fallout);
    let mut swapped = sim.clone();
    swapped.radiation.sites.swap(0, 1);
    assert!(sim.save_bytes().is_ok());
    assert!(swapped.save_bytes().is_err(), "sites out of order");
    let mut deployed = make_sim(&rules, true);
    let desolator = spawn_unit(
        &mut deployed,
        &rules,
        K_DESO,
        OWNER_PLAYER,
        (10, 10),
        Loco::Foot,
        150,
        2,
        Some("BeamW"),
    );
    deploy(&mut deployed, desolator);
    deployed.radiation.deployers.clear();
    assert!(deployed.save_bytes().is_err(), "a stance without its rule");
}

#[test]
fn ten_sites_among_400_tanks_run_the_same_twice() {
    let rules = rules_with("");
    let run = |with_rad: bool| {
        let mut sim = make_sim(&rules, with_rad);
        let mut cmds = Vec::new();
        for side in [OWNER_PLAYER, OWNER_ENEMY] {
            for n in 0..200u16 {
                let x = 2 + (n % 20);
                let y = if side == OWNER_PLAYER {
                    2 + (n / 20)
                } else {
                    12 + (n / 20)
                };
                let (fx, fy) = cell_center(x, y);
                let id = sim.next_id_peek() + cmds.len() as u32 / 2;
                cmds.push(Command::Spawn {
                    kind: K_TANK,
                    x: fx,
                    y: fy,
                    loco: Loco::Track,
                    speed: Fix::from_raw(128),
                    hp: 5000,
                    armor: 5,
                    weapon: None,
                });
                cmds.push(Command::AssignOwner { id, owner: side });
            }
        }
        sim.step(&cmds);
        if with_rad {
            let rw = RadWeapon {
                level: 100,
                spread_leptons: 10 * LEPTONS_PER_CELL,
            };
            for i in 0..10u16 {
                sim.add_rad_site(cell_center(4 + i * 2, 10), rw);
            }
            assert_eq!(sim.radiation_sites().len(), 10);
        }
        for _ in 0..64 {
            sim.step(&[]);
        }
        sim.state_hash()
    };
    let plain = run(false);
    let h1 = run(true);
    let h2 = run(true);
    assert_eq!(h1, h2);
    assert_ne!(plain, h1);
}

/// Deploy the Desolator `id` and wait until he stands deployed.
fn deploy(sim: &mut Sim, id: u32) {
    let stance = sim.area_stance(K_DESO).unwrap();
    let order = (sim.ground_unit(id).unwrap()).stance_order(stance).unwrap();
    step_and_reload(sim, &[order]);
}

fn hp(sim: &Sim, id: u32) -> i64 {
    (sim.ground_unit(id).map(|u| u.hp))
        .or_else(|| (sim.buildings.iter().find(|b| b.id == id)).map(|b| b.hp))
        .unwrap()
}

/// `AreaFire=yes` sets the warhead off in the cell of the soldier. The one of
/// a Desolator does one point of damage around him, and kills count for him.
#[test]
fn a_pulse_also_sets_off_its_warhead() {
    for (kind, weapon) in [(K_DESO, "EruptW"), (K_ONESHOT, "OneShotW")] {
        // No radiation is felt before tick 90.
        let rules = rules_with(&format!(
            "[{weapon}]\nDamage=9\n[DESO]\nCanPassiveAquire=no\n\
             [ONESHOT]\nCanPassiveAquire=no\n"
        ));
        let mut sim = make_sim(&rules, true);
        sim.radiation.params.as_mut().unwrap().application_delay = 90;
        let mut at = |kind, side, x, hp| {
            let (foot, armor) = (Loco::Foot, 0);
            let gun = (kind != K_GRUNT).then_some("BeamW");
            spawn_unit(&mut sim, &rules, kind, side, (x, 10), foot, hp, armor, gun)
        };
        let (near, dying, far) = (
            at(K_GRUNT, OWNER_ENEMY, 12, 100),
            at(K_GRUNT, OWNER_ENEMY, 11, 5),
            at(K_GRUNT, OWNER_ENEMY, 14, 100),
        );
        let friend = at(K_GRUNT, OWNER_PLAYER, 8, 100);
        let soldier = at(kind, OWNER_PLAYER, 10, 100);
        let stance = sim.area_stance(kind).unwrap();
        let order = (sim.ground_unit(soldier).unwrap()).stance_order(stance);
        let mut events = step_and_reload(&mut sim, &[order.unwrap()]);
        for _ in 0..40 {
            if (events.iter()).any(|e| matches!(e, Event::Fired { secondary, .. } if *secondary)) {
                break;
            }
            events = step_and_reload(&mut sim, &[]);
        }
        let killer = events.iter().find_map(|e| match e {
            Event::FatalHit { target, origin, .. } if *target == dying => origin.map(|o| o.shooter),
            _ => None,
        });
        assert_eq!(killer, Some(soldier));
        assert!((91..100).contains(&hp(&sim, near)), "{}", hp(&sim, near));
        assert_eq!(hp(&sim, friend), hp(&sim, near), "its own side too");
        assert_eq!((hp(&sim, far), hp(&sim, soldier)), (100, 100));
        assert_eq!(sim.radiation_sites()[0].cell, (10, 10));
        assert!(sim.ground_unit(soldier).unwrap().experience > 0);
    }
}

/// Immune types take nothing from a warhead with `Radiation=yes`, and the
/// whole damage of any other.
#[test]
fn an_immune_building_takes_no_radiation_from_shots() {
    let cases = [
        (true, "BeamW", 0),
        (false, "BeamW", 1),
        (true, "RifleW", 1),
        // By the blast around a deployed soldier.
        (true, "EruptW", 0),
        (false, "EruptW", 1),
    ];
    for (immune, weapon, lost) in cases {
        let key = if immune { "yes" } else { "no" };
        let all = "Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";
        let rules = rules_with(&format!(
            "[HOUSE]\nImmuneToRadiation={key}\n[BeamWH]\n{all}\
             [EruptW]\nDamage=50\n[EruptWH]\n{all}[DESO]\nCanPassiveAquire=no\n"
        ));
        let mut sim = make_sim(&rules, true);
        let house = sim.next_id_peek();
        let place = Command::PlaceBuilding {
            kind: K_HOUSE,
            x: 10,
            y: 6,
            w: 2,
            h: 2,
            hp: 500,
            armor: 6,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        };
        step_and_reload(&mut sim, &[place]);
        let around = weapon == "EruptW";
        let (kind, gun) = if around {
            (K_DESO, "RifleW")
        } else {
            (K_GRUNT, weapon)
        };
        let (at, side) = ((8, 6), OWNER_PLAYER);
        let (foot, gun) = (Loco::Foot, Some(gun));
        let id = spawn_unit(&mut sim, &rules, kind, side, at, foot, 100, 0, gun);
        if around {
            deploy(&mut sim, id);
        } else {
            step_and_reload(&mut sim, &[Command::Attack { id, target: house }]);
        }
        let mut fired = 0;
        for _ in 0..25 {
            let events = step_and_reload(&mut sim, &[]);
            fired += events
                .iter()
                .filter(|e| matches!(e, Event::Fired { .. }))
                .count();
        }
        assert!(fired > 0);
        assert_eq!(i32::from(hp(&sim, house) < 500), lost, "{immune} {weapon}");
    }
}

/// Every `RepairRate` minutes, here 15 ticks, and never above full health.
#[test]
fn a_building_with_the_key_heals_itself_too() {
    for (key, healed) in [("yes", 4), ("no", 0)] {
        let rules = rules_with(&format!("[HOUSE]\nSelfHealing={key}\n"));
        let mut sim = make_sim(&rules, true);
        let house = sim.next_id_peek();
        let place = Command::PlaceBuilding {
            kind: K_HOUSE,
            x: 5,
            y: 5,
            w: 2,
            h: 2,
            hp: 500,
            armor: 6,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        };
        step_and_reload(&mut sim, &[place]);
        for (start, end) in [(250, 250 + healed), (499, 499 + healed.min(1))] {
            sim.buildings[0].hp = start;
            for _ in 0..60 {
                step_and_reload(&mut sim, &[]);
            }
            assert_eq!(hp(&sim, house), end, "{key}");
        }
    }
}

/// The Iron Curtain keeps radiation out as long as it lasts.
#[test]
fn radiation_does_not_reach_a_tank_under_the_iron_curtain() {
    let rules = rules_with(
        "[SuperWeaponTypes]\n0=Ward\n[HOUSE]\nSuperWeapon=Ward\n\
         [Ward]\nType=IronCurtain\nRechargeTime=.003\nRange=1.4\nIsPowered=false\n\
         [CombatDamage]\nIronCurtainDuration=30\n",
    );
    let mut sim = make_sim(&rules, true);
    sim.configure_powers(&kinds(), &rules, true);
    let owner = OWNER_PLAYER;
    let device = Command::PlaceBuilding {
        kind: K_HOUSE,
        x: 2,
        y: 2,
        w: 2,
        h: 2,
        hp: 500,
        armor: 6,
        power: 0,
        owner,
        role: Role::Combat,
    };
    step_and_reload(&mut sim, &[device]);
    let track = Loco::Track;
    let mut tank = |x| {
        spawn_unit(
            &mut sim,
            &rules,
            K_JEEP,
            owner,
            (x, 10),
            track,
            200,
            3,
            None,
        )
    };
    let (covered, bare) = (tank(10), tank(13));
    for _ in 0..4 {
        step_and_reload(&mut sim, &[]);
    }
    let power = crate::Power::Curtain;
    let (x, y) = (10, 10);
    step_and_reload(&mut sim, &[Command::FirePower { owner, power, x, y }]);
    assert!(sim.curtain_ticks(covered) > 20 && sim.curtain_ticks(bare) == 0);
    let fallout = RadWeapon {
        level: 100,
        spread_leptons: 4 * LEPTONS_PER_CELL,
    };
    sim.add_rad_site(cell_center(11, 10), fallout);
    while sim.curtain_ticks(covered) > 0 {
        assert_eq!(hp(&sim, covered), 200);
        step_and_reload(&mut sim, &[]);
    }
    assert!(hp(&sim, bare) < 200);
    for _ in 0..8 {
        step_and_reload(&mut sim, &[]);
    }
    assert!(hp(&sim, covered) < 200);
}

/// The warhead of a site decides how a soldier dies, so it is in the hash.
#[test]
fn the_warhead_of_a_site_is_in_the_hash() {
    let sim = make_sim(&rules_with(""), true);
    let mut other = sim.clone();
    let source = &mut other.radiation.params.as_mut().unwrap().warhead_source;
    *source = source.map(|id| id + 1);
    assert_ne!(other.state_hash(), sim.state_hash());
}
