use super::*;
use crate::{
    terrain::Loco, Command, Event, Fix, Rank, Role, TerrainGrid, Unit, WeaponSpec, OWNER_ENEMY,
    OWNER_PLAYER,
};
use yr_formats::IniFile;

const V3: u16 = 0;
const DRED: u16 = 1;
const VLAD: u16 = 2;
const BSUB: u16 = 3;
const TARGET: u16 = 4;
const ALLY: u16 = 5;
const KINDS: [&str; 7] = ["V3", "DRED", "VLAD", "BSUB", "Target", "Ally", "Tank"];

/// The installed missile keys and warhead values in compact form. Every
/// expected number in these tests is worked out from these lines.
const MISSILES: &str = "[General]
VeteranRatio=3.0
VeteranCap=2
VeteranCombat=1.1
VeteranROF=0.6
V3RocketType=V3ROCKET
V3RocketDamage=200
V3RocketEliteDamage=400
V3RocketPauseFrames=0
V3RocketTiltFrames=2
DMislType=DMISL
DMislDamage=300
DMislEliteDamage=600
DMislPauseFrames=0
DMislTiltFrames=2
CMislType=CMISL
CMislDamage=200
CMislEliteDamage=250
CMislPauseFrames=0
CMislTiltFrames=2
[CombatDamage]
V3Warhead=V3WH
V3EliteWarhead=V3EWH
DMislWarhead=DMISLWH
DMislEliteWarhead=DMISLEWH
CMislWarhead=CMISLWH
CMislEliteWarhead=CMISLEWH
[VehicleTypes]
0=V3
1=DRED
2=VLAD
3=BSUB
4=Target
5=Ally
6=Tank
[AircraftTypes]
0=V3ROCKET
1=DMISL
2=CMISL
[V3]
Cost=800
Primary=V3Launcher
Spawns=V3ROCKET
VeteranAbilities=FIREPOWER,ROF
EliteAbilities=STRONGER,FIREPOWER,ROF
[DRED]
Cost=2000
Primary=DredLauncher
Spawns=DMISL
VeteranAbilities=FIREPOWER,ROF
EliteAbilities=STRONGER,FIREPOWER,ROF
[VLAD]
Cost=2500
Primary=DredLauncher
Spawns=DMISL
VeteranAbilities=FIREPOWER,ROF
EliteAbilities=STRONGER,FIREPOWER,ROF
[BSUB]
Cost=2000
Primary=BoomerTorpedo
ElitePrimary=BoomerTorpedoE
Secondary=CruiseLauncher
Spawns=CMISL
VeteranAbilities=FIREPOWER,ROF
EliteAbilities=STRONGER,FIREPOWER,ROF
[Target]
Cost=100
Speed=0
[Ally]
Cost=100
Speed=0
[Tank]
Cost=100
Speed=0
[V3Launcher]
Spawner=yes
Damage=1
ROF=150
Range=18
MinimumRange=5
Projectile=Order
Warhead=Special
[DredLauncher]
Spawner=yes
Damage=50
ROF=50
Burst=2
Range=25
MinimumRange=8
Projectile=Order
Warhead=Special
[CruiseLauncher]
Spawner=yes
Damage=25
ROF=50
Burst=2
Range=20
Projectile=Order
Warhead=Special
[BoomerTorpedo]
Damage=60
ROF=120
Burst=2
Range=7
Projectile=Float
Warhead=AP
[BoomerTorpedoE]
Damage=60
ROF=120
Burst=4
Range=7
Projectile=Float
Warhead=AP
[Order]
Inviso=yes
[Float]
Inviso=yes
[V3ROCKET]
MissileSpawn=yes
Speed=15
Image=ROCKET
[DMISL]
MissileSpawn=yes
Speed=18
Image=MISSILE
[CMISL]
MissileSpawn=yes
Speed=20
Image=MISSILE
[V3WH]
CellSpread=1
PercentAtMax=.25
Rocker=yes
Verses=100%,90%,80%,90%,70%,70%,100%,100%,50%,80%,0%
[V3EWH]
CellSpread=2
PercentAtMax=.5
Rocker=yes
Verses=100%,90%,80%,80%,70%,70%,100%,75%,50%,80%,0%
[DMISLWH]
CellSpread=1.5
PercentAtMax=.25
Rocker=no
Verses=100%,90%,80%,100%,80%,80%,85%,65%,28%,80%,0%
[DMISLEWH]
CellSpread=3
PercentAtMax=.5
Rocker=no
Verses=100%,90%,80%,100%,80%,80%,85%,65%,28%,80%,0%
[CMISLWH]
CellSpread=1.5
PercentAtMax=.25
Rocker=no
Verses=100%,90%,80%,100%,80%,80%,85%,65%,28%,80%,0%
[CMISLEWH]
CellSpread=3
PercentAtMax=.5
Rocker=no
Verses=100%,90%,80%,100%,80%,80%,85%,65%,28%,80%,0%
[AP]
[Special]
";

fn arena_with(text: &str, elite_missiles: bool) -> (Sim, Rules) {
    let rules = Rules::load(&IniFile::parse(text), &IniFile::default());
    let kinds: Vec<String> = KINDS.iter().map(|s| s.to_string()).collect();
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 32));
    sim.configure_launchers(&kinds, &rules);
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_rank_bonuses(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    if elite_missiles {
        sim.configure_elite_missiles(&kinds, &rules);
    }
    (sim, rules)
}

fn arena() -> (Sim, Rules) {
    arena_with(MISSILES, true)
}

fn missiles_only(text: &str) -> (Sim, Rules) {
    let rules = Rules::load(&IniFile::parse(text), &IniFile::default());
    let kinds: Vec<String> = KINDS.iter().map(|s| s.to_string()).collect();
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 32));
    sim.configure_launchers(&kinds, &rules);
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_rank_bonuses(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_elite_missiles(&kinds, &rules);
    (sim, rules)
}

fn centre(cell: u16) -> Fix {
    Fix::from_int(i32::from(cell)) + Fix::from_raw(128)
}

fn place(sim: &mut Sim, kind: u16, (x, y): (Fix, Fix), owner: u8, hp: i64, armor: u8) -> u32 {
    let id = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp,
            armor,
            weapon: None,
        },
        Command::AssignOwner { id, owner },
    ]);
    id
}

fn unit_mut(sim: &mut Sim, id: u32) -> &mut Unit {
    sim.units.iter_mut().find(|u| u.id == id).unwrap()
}

fn unit_hp(sim: &Sim, id: u32) -> i64 {
    sim.units.iter().find(|u| u.id == id).unwrap().hp
}

fn arm(sim: &mut Sim, rules: &Rules, id: u32, kind: u16, rank: Rank) {
    let t = rules.techno(KINDS[usize::from(kind)]).unwrap();
    let weapon = t
        .primary
        .as_deref()
        .and_then(|name| WeaponSpec::trigger(rules, name));
    let limit = sim.veterancy.limit(kind);
    let u = unit_mut(sim, id);
    u.weapon = weapon;
    u.experience = if rank == Rank::Elite { limit } else { 0 };
}

fn place_shot(
    sim: &mut Sim,
    rules: &Rules,
    kind: u16,
    elite: bool,
    target_offset: i64,
) -> (u32, u32, u32) {
    let shooter = place(sim, kind, (centre(4), centre(4)), OWNER_PLAYER, 1_000, 0);
    let target = place(
        sim,
        TARGET,
        (centre(16), centre(4)),
        OWNER_ENEMY,
        1_000_000,
        0,
    );
    let ally = place(
        sim,
        ALLY,
        (
            Fix::from_raw(centre(16).raw() + target_offset as i32),
            centre(4),
        ),
        OWNER_PLAYER,
        1_000_000,
        0,
    );
    arm(
        sim,
        rules,
        shooter,
        kind,
        if elite { Rank::Elite } else { Rank::Rookie },
    );
    (shooter, target, ally)
}

fn fire_and_destroy(sim: &mut Sim, shooter: u32, target: u32) -> (crate::ShotOrigin, bool) {
    sim.drain_events();
    sim.step(&[Command::Attack {
        id: shooter,
        target,
    }]);
    let p = sim
        .projectiles()
        .iter()
        .find(|p| p.owner == shooter)
        .copied()
        .expect("missile did not launch");
    let origin = p.origin.expect("launch has no origin");
    let elite = p.launch.expect("launch has no profile").elite;
    sim.step(&[Command::Destroy { id: shooter }]);
    (origin, elite)
}

fn wait_for_flight(sim: &mut Sim) {
    for _ in 0..2_000 {
        if sim.projectiles().is_empty() {
            return;
        }
        sim.step(&[]);
    }
    panic!("missile did not arrive");
}

#[test]
fn elite_missiles_at_centre_and_edge_match_hand_calculation() {
    // Damage includes FIREPOWER 1.1 for elite launchers. The edge is exactly
    // one CellSpread from the centre, where PercentAtMax gives 25% or 50%.
    for (kind, elite, direct, edge, radius) in [
        (V3, false, 200, 50, 256),
        (V3, true, 440, 220, 512),
        (DRED, false, 300, 75, 384),
        (DRED, true, 660, 330, 768),
        (VLAD, false, 300, 75, 384),
        (VLAD, true, 660, 330, 768),
        (BSUB, false, 200, 50, 384),
        (BSUB, true, 275, 137, 768),
    ] {
        let (mut sim, rules) = arena();
        let (shooter, target, ally) = place_shot(&mut sim, &rules, kind, elite, radius);
        let name = KINDS[usize::from(kind)];
        let weapon = if kind == BSUB {
            rules.weapons.get("CruiseLauncher").unwrap()
        } else if kind == V3 {
            rules.weapons.get("V3Launcher").unwrap()
        } else {
            rules.weapons.get("DredLauncher").unwrap()
        };
        let (origin, launch_elite) = fire_and_destroy(&mut sim, shooter, target);
        assert_eq!(
            origin.weapon,
            Some(weapon.source_id_for(elite)),
            "{name} {elite}"
        );
        assert_eq!(origin.damage, direct, "{name} {elite}");
        assert_eq!(launch_elite, elite, "{name} {elite}");
        let ally_before = unit_hp(&sim, ally);
        wait_for_flight(&mut sim);
        assert_eq!(unit_hp(&sim, target), 1_000_000 - direct, "{name} {elite}");
        assert_eq!(ally_before - unit_hp(&sim, ally), edge, "{name} {elite}");
    }
}

#[test]
fn elite_area_reaches_an_ally_outside_the_rookie_radius() {
    // A friendly unit at 1.5 cells for V3, and at 2.5 cells for DMISL and
    // CMISL, is outside each rookie radius. The elite warhead reaches it.
    for (kind, elite, offset, damage) in [
        (V3, false, 384, 0),
        (V3, true, 384, 275),
        (DRED, false, 640, 0),
        (DRED, true, 640, 385),
        (BSUB, false, 640, 0),
        (BSUB, true, 640, 160),
    ] {
        let (mut sim, rules) = arena();
        let (shooter, target, ally) = place_shot(&mut sim, &rules, kind, elite, offset);
        let (_, _) = fire_and_destroy(&mut sim, shooter, target);
        let ally_before = unit_hp(&sim, ally);
        wait_for_flight(&mut sim);
        assert_eq!(
            ally_before - unit_hp(&sim, ally),
            damage,
            "{} {elite}",
            KINDS[usize::from(kind)]
        );
    }
}

#[test]
fn elite_area_hits_a_multi_cell_building_once() {
    for (elite, expected) in [(false, 0), (true, 220)] {
        let (mut sim, rules) = arena();
        let shooter = place(&mut sim, V3, (centre(4), centre(4)), OWNER_PLAYER, 1_000, 0);
        let target = place(
            &mut sim,
            TARGET,
            (centre(16), centre(4)),
            OWNER_ENEMY,
            1_000_000,
            0,
        );
        let building = sim.next_id_peek();
        sim.step(&[Command::PlaceBuilding {
            kind: TARGET,
            x: 18,
            y: 4,
            w: 2,
            h: 2,
            hp: 1_000_000,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        }]);
        let before = sim
            .buildings()
            .iter()
            .find(|b| b.id == building)
            .unwrap()
            .hp;
        arm(
            &mut sim,
            &rules,
            shooter,
            V3,
            if elite { Rank::Elite } else { Rank::Rookie },
        );
        fire_and_destroy(&mut sim, shooter, target);
        wait_for_flight(&mut sim);
        let after = sim
            .buildings()
            .iter()
            .find(|b| b.id == building)
            .unwrap()
            .hp;
        assert_eq!(before - after, expected, "{elite}");
    }
}

#[test]
fn rank_and_loss_after_launch_do_not_change_the_missile() {
    // A rookie shot promoted in flight keeps its ordinary damage and radius.
    let (mut sim, rules) = arena();
    let (shooter, target, ally) = place_shot(&mut sim, &rules, V3, false, 384);
    sim.drain_events();
    sim.step(&[Command::Attack {
        id: shooter,
        target,
    }]);
    let p = sim
        .projectiles()
        .iter()
        .find(|p| p.owner == shooter)
        .unwrap();
    assert_eq!(p.origin.unwrap().damage, 200);
    let limit = sim.veterancy.limit(V3);
    unit_mut(&mut sim, shooter).experience = limit;
    wait_for_flight(&mut sim);
    assert_eq!(unit_hp(&sim, target), 1_000_000 - 200);
    assert_eq!(unit_hp(&sim, ally), 1_000_000);

    // An elite shot whose launcher is destroyed in flight keeps the elite
    // damage and wider area.
    let (mut sim, rules) = arena();
    let (shooter, target, ally) = place_shot(&mut sim, &rules, V3, true, 512);
    let (origin, launch_elite) = fire_and_destroy(&mut sim, shooter, target);
    assert_eq!((origin.damage, launch_elite), (440, true));
    let ally_before = unit_hp(&sim, ally);
    wait_for_flight(&mut sim);
    assert_eq!(unit_hp(&sim, target), 1_000_000 - 440);
    assert_eq!(ally_before - unit_hp(&sim, ally), 220);
}

#[test]
fn elite_missiles_save_and_resume_on_every_tick_of_a_flight() {
    for (kind, elite, direct) in [
        (V3, true, 440),
        (DRED, true, 660),
        (BSUB, true, 275),
        (V3, false, 200),
    ] {
        let (mut sim, rules) = arena();
        let (shooter, target, _) = place_shot(&mut sim, &rules, kind, elite, 512);
        fire_and_destroy(&mut sim, shooter, target);
        assert!(!sim.projectiles().is_empty());
        let mut saved = sim.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(restored.state_hash(), sim.state_hash());
        assert_eq!(restored.save_bytes().unwrap(), saved);
        let mut ticks = 0;
        while !sim.projectiles().is_empty() {
            sim.drain_events();
            restored.drain_events();
            sim.step(&[]);
            restored.step(&[]);
            assert_eq!(sim.state_hash(), restored.state_hash(), "tick {ticks}");
            assert_eq!(sim.drain_events(), restored.drain_events(), "tick {ticks}");
            saved = sim.save_bytes().unwrap();
            let again = Sim::from_save_bytes(&saved).unwrap();
            assert_eq!(again.save_bytes().unwrap(), saved);
            ticks += 1;
            assert!(ticks < 500, "flight did not end");
        }
        assert!(ticks > 0);
        assert_eq!(unit_hp(&sim, target), 1_000_000 - direct);
        assert_eq!(
            unit_hp(&restored, target),
            1_000_000 - direct,
            "{} {elite}",
            KINDS[usize::from(kind)]
        );
    }
}

#[test]
fn partial_or_hostile_rule_keys_fall_back_for_that_part_only() {
    let without_damage = MISSILES.replace("V3RocketEliteDamage=400\n", "");
    let without_warhead = MISSILES.replace("V3EliteWarhead=V3EWH\n", "");
    let hostile = MISSILES
        .replace("V3RocketEliteDamage=400", "V3RocketEliteDamage=-5")
        .replace("V3EliteWarhead=V3EWH", "V3EliteWarhead=Missing");
    for (text, offset, direct, edge) in [
        // Elite damage survives; the ordinary warhead keeps radius 1.
        (without_warhead.as_str(), 256, 440, 110),
        // Elite warhead survives; the ordinary damage gets FIREPOWER.
        (without_damage.as_str(), 512, 220, 110),
        // Both parts are hostile, so both fall back to the ordinary profile.
        (hostile.as_str(), 256, 220, 55),
        (hostile.as_str(), 512, 220, 0),
    ] {
        let (mut sim, rules) = arena_with(text, true);
        let (shooter, target, ally) = place_shot(&mut sim, &rules, V3, true, offset);
        fire_and_destroy(&mut sim, shooter, target);
        let ally_before = unit_hp(&sim, ally);
        wait_for_flight(&mut sim);
        assert_eq!(unit_hp(&sim, target), 1_000_000 - direct, "{offset}");
        assert_eq!(ally_before - unit_hp(&sim, ally), edge, "{offset}");
    }
}

#[test]
fn old_matches_keep_ordinary_missiles_and_bsub_elite_torpedoes() {
    // An old match has BSUB elite weapons already but no elite missile table.
    let (mut sim, rules) = arena_with(MISSILES, false);
    assert!(sim.arms_elites());
    assert!(!sim.arms_elite_missiles());
    let boat = place(
        &mut sim,
        BSUB,
        (centre(4), centre(4)),
        OWNER_PLAYER,
        1_000,
        0,
    );
    arm(&mut sim, &rules, boat, BSUB, Rank::Elite);
    let u = sim.units.iter().find(|u| u.id == boat).unwrap();
    assert_eq!(
        sim.unit_weapon(u),
        WeaponSpec::trigger(&rules, "BoomerTorpedoE")
    );
    let target = place(
        &mut sim,
        TARGET,
        (centre(16), centre(4)),
        OWNER_ENEMY,
        1_000_000,
        0,
    );
    let (origin, launch_elite) = fire_and_destroy(&mut sim, boat, target);
    assert_eq!(
        origin.weapon,
        Some(rules.weapons.get("CruiseLauncher").unwrap().source_id())
    );
    assert_eq!(origin.damage, 220);
    assert!(launch_elite);
    wait_for_flight(&mut sim);
    assert_eq!(unit_hp(&sim, target), 1_000_000 - 220);

    // BSUB's elite primary torpedo still fires at a water target.
    let (mut sim, rules) = arena_with(MISSILES, false);
    sim.terrain.as_mut().unwrap().cell_mut(8, 4).unwrap().ground = crate::terrain::Ground::Water;
    let boat = place(
        &mut sim,
        BSUB,
        (centre(4), centre(4)),
        OWNER_PLAYER,
        1_000,
        0,
    );
    arm(&mut sim, &rules, boat, BSUB, Rank::Elite);
    let water_target = place(
        &mut sim,
        TARGET,
        (centre(8), centre(4)),
        OWNER_ENEMY,
        1_000_000,
        0,
    );
    sim.step(&[Command::Attack {
        id: boat,
        target: water_target,
    }]);
    assert_eq!(unit_hp(&sim, water_target), 1_000_000 - 66);
    let events = sim.drain_events();
    assert!(
        events.iter().any(|event| matches!(
            event,
            Event::Fired {
                shooter,
                secondary: false,
                elite: true,
                ..
            } if *shooter == boat
        )),
        "{events:?}"
    );

    // V3 has no elite weapon table in an old match, so it fires the ordinary
    // missile even when its launcher is elite.
    let (mut sim, rules) = arena_with(MISSILES, false);
    let (shooter, target, ally) = place_shot(&mut sim, &rules, V3, true, 512);
    let (origin, launch_elite) = fire_and_destroy(&mut sim, shooter, target);
    assert_eq!(
        origin.weapon,
        Some(rules.weapons.get("V3Launcher").unwrap().source_id())
    );
    assert_eq!(origin.damage, 220);
    assert!(!launch_elite);
    let ally_before = unit_hp(&sim, ally);
    wait_for_flight(&mut sim);
    assert_eq!(unit_hp(&sim, target), 1_000_000 - 220);
    assert_eq!(unit_hp(&sim, ally), ally_before);

    // The new match keeps BSUB's elite primary torpedo unchanged.
    let (mut sim, rules) = arena();
    let boat = place(
        &mut sim,
        BSUB,
        (centre(4), centre(4)),
        OWNER_PLAYER,
        1_000,
        0,
    );
    arm(&mut sim, &rules, boat, BSUB, Rank::Elite);
    let u = sim.units.iter().find(|u| u.id == boat).unwrap();
    assert_eq!(
        sim.unit_weapon(u),
        WeaponSpec::trigger(&rules, "BoomerTorpedoE")
    );
}

#[test]
fn a_lost_target_removes_an_elite_missile_without_area_damage() {
    let (mut sim, rules) = arena();
    let (shooter, target, ally) = place_shot(&mut sim, &rules, V3, true, 256);
    sim.drain_events();
    sim.step(&[Command::Attack {
        id: shooter,
        target,
    }]);
    let before = unit_hp(&sim, ally);
    sim.step(&[Command::Destroy { id: target }]);
    assert!(sim.projectiles().is_empty());
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(unit_hp(&sim, ally), before);
    assert!(!sim.events().iter().any(|e| matches!(
        e,
        Event::Hit { target: id, .. } if *id == ally
    )));
}

#[test]
fn elite_missiles_keep_the_computers_target_choice() {
    for elite in [false, true] {
        let (mut sim, rules) = arena();
        let shooter = place(&mut sim, V3, (centre(4), centre(4)), OWNER_PLAYER, 1_000, 0);
        let near = place(
            &mut sim,
            TARGET,
            (centre(16), centre(4)),
            OWNER_ENEMY,
            1_000,
            0,
        );
        place(
            &mut sim,
            TARGET,
            (centre(18), centre(4)),
            OWNER_ENEMY,
            1_000,
            0,
        );
        arm(
            &mut sim,
            &rules,
            shooter,
            V3,
            if elite { Rank::Elite } else { Rank::Rookie },
        );
        let range = {
            let u = sim.units.iter().find(|u| u.id == shooter).unwrap();
            sim.unit_weapon(u).unwrap().range
        };
        sim.step(&[]);
        let u = sim.units.iter().find(|u| u.id == shooter).unwrap();
        assert_eq!(u.attack, Some(near), "{elite}");
        assert_eq!(range, Fix::from_int(18), "{elite}");
    }
}

#[test]
fn elite_launchers_fall_back_instead_of_dropping_on_bad_parts() {
    for (value, expected_damage) in [("-1", 200), ("0", 200), ("2147483648", 200)] {
        let text = MISSILES.replace(
            "V3RocketEliteDamage=400",
            &format!("V3RocketEliteDamage={value}"),
        );
        let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
        let spec = WeaponSpec::from_rules_for(&rules, "V3Launcher", true).unwrap();
        assert_eq!(spec.damage, expected_damage, "{value}");
    }
    for (value, direct, edge) in [
        ("-1", 220, 110),
        ("0", 220, 110),
        ("2147483648", 220, 110),
        ("9223372036854775807", 220, 110),
    ] {
        let text = MISSILES.replace(
            "V3RocketEliteDamage=400",
            &format!("V3RocketEliteDamage={value}"),
        );
        let (mut sim, rules) = arena_with(&text, true);
        assert!(sim.missile_source(V3, false, true).is_some(), "{value}");
        let (shooter, target, ally) = place_shot(&mut sim, &rules, V3, true, 512);
        let (origin, launch_elite) = fire_and_destroy(&mut sim, shooter, target);
        assert_eq!(origin.damage, direct, "{value}");
        assert!(launch_elite, "{value}");
        let ally_before = unit_hp(&sim, ally);
        wait_for_flight(&mut sim);
        assert_eq!(unit_hp(&sim, target), 1_000_000 - direct, "{value}");
        assert_eq!(ally_before - unit_hp(&sim, ally), edge, "{value}");
    }
    let max = i64::from(i32::MAX);
    let text = MISSILES.replace(
        "V3RocketEliteDamage=400",
        &format!("V3RocketEliteDamage={max}"),
    );
    let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
    assert_eq!(
        WeaponSpec::from_rules_for(&rules, "V3Launcher", true)
            .unwrap()
            .damage,
        max
    );
    let (sim, _) = arena_with(&text, true);
    assert!(sim.missile_source(V3, false, true).is_some());
    assert!(sim.save_bytes().is_ok());

    for (combat, offset, edge) in [
        (
            "Verses=99999999%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            256,
            110,
        ),
        ("Verses=100%,100%", 512, 0),
        ("Verses=bad", 256, 110),
    ] {
        let text = MISSILES.replace(
            "[V3EWH]\nCellSpread=2\nPercentAtMax=.5\nRocker=yes\nVerses=100%,90%,80%,80%,70%,70%,100%,75%,50%,80%,0%",
            &format!("[V3EWH]\nCellSpread=2\nPercentAtMax=.5\nRocker=yes\n{combat}"),
        );
        let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
        let spec = WeaponSpec::from_rules_for(&rules, "V3Launcher", true).unwrap();
        assert_eq!(spec.damage, 400, "{combat}");
        let (mut sim, rules) = arena_with(&text, true);
        let (shooter, target, ally) = place_shot(&mut sim, &rules, V3, true, offset);
        fire_and_destroy(&mut sim, shooter, target);
        let ally_before = unit_hp(&sim, ally);
        wait_for_flight(&mut sim);
        assert_eq!(unit_hp(&sim, target), 1_000_000 - 440, "{combat}");
        assert_eq!(ally_before - unit_hp(&sim, ally), edge, "{combat}");
    }
    for text in [
        MISSILES.replace("V3EliteWarhead=V3EWH", "V3EliteWarhead=Missing"),
        MISSILES.replace("CMislEliteWarhead=CMISLEWH", "CMislEliteWarhead=Missing"),
    ] {
        let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
        let weapon = if text.contains("CMislEliteWarhead=Missing") {
            "CruiseLauncher"
        } else {
            "V3Launcher"
        };
        let spec = WeaponSpec::from_rules_for(&rules, weapon, true).unwrap();
        assert!(spec.damage > 1, "{weapon}");
    }
}

#[test]
fn new_matches_store_one_elite_table_with_the_missile_flag() {
    let (sim, _) = arena();
    let bytes = sim.save_bytes().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    assert!(json.get("elite_missiles").is_none());
    assert_eq!(json["elites"]["missiles"], true);
    let (old, _) = arena_with(MISSILES, false);
    let bytes = old.save_bytes().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    assert!(json["elites"].get("missiles").is_none());
}

#[test]
fn elite_missiles_alone_arm_the_table_and_leave_elite_weapon_names_off() {
    let (mut sim, rules) = missiles_only(MISSILES);
    assert!(sim.arms_elite_missiles());
    assert!(sim.arms_elites());
    assert!(sim.missile_source(V3, false, true).is_some());
    let boat = place(
        &mut sim,
        BSUB,
        (centre(4), centre(4)),
        OWNER_PLAYER,
        1_000,
        0,
    );
    arm(&mut sim, &rules, boat, BSUB, Rank::Elite);
    let u = sim.units.iter().find(|u| u.id == boat).unwrap();
    assert_eq!(
        sim.unit_weapon(u),
        WeaponSpec::trigger(&rules, "BoomerTorpedo")
    );
}

#[test]
fn elite_missile_table_hashes_its_flag_and_entries() {
    let (sim, _) = arena();
    let hash = sim.state_hash();
    let mut flag = sim.clone();
    flag.elites.missiles = false;
    assert_ne!(hash, flag.state_hash());
    let mut table = serde_json::to_value(&sim.elites).unwrap();
    table["tables"]["blasts"]["0"]["64"]["radius"] = 513.into();
    let mut changed = sim.clone();
    changed.elites = serde_json::from_value(table).unwrap();
    assert_ne!(hash, changed.state_hash());
}

#[test]
fn elite_missile_table_is_not_part_of_the_setup_fingerprint() {
    let (with, _) = arena();
    let (without, _) = arena_with(MISSILES, false);
    assert!(with.arms_elite_missiles() && !without.arms_elite_missiles());
    assert_eq!(
        with.setup_fingerprint_bytes().unwrap(),
        without.setup_fingerprint_bytes().unwrap()
    );
}

fn savable(sim: &Sim) -> Vec<u8> {
    sim.save_bytes().unwrap()
}

fn load_crafted(base: &[u8], edit: impl FnOnce(&mut serde_json::Value)) -> Result<Sim, String> {
    let mut json: serde_json::Value = serde_json::from_slice(&base[12..]).unwrap();
    edit(&mut json);
    let mut bytes = base[..12].to_vec();
    bytes.extend(serde_json::to_vec(&json).unwrap());
    Sim::from_save_bytes(&bytes).map_err(|error| error.to_string())
}

#[test]
fn an_elite_trigger_without_its_launcher_is_refused() {
    let (sim, _) = arena();
    let bytes = savable(&sim);
    assert!(load_crafted(&bytes, |_| {}).is_ok());
    let refused = |name: &str, edit: &dyn Fn(&mut serde_json::Value)| {
        let error = load_crafted(&bytes, edit).expect_err(name);
        assert!(!error.is_empty(), "{name}");
    };
    refused("tank in the weapons only", &|json| {
        json["elites"]["weapons"]["6"] = json["elites"]["weapons"]["0"].clone();
    });
    refused("V3 missing from the launchers", &|json| {
        json["elites"]["tables"]["launchers"]
            .as_object_mut()
            .unwrap()
            .remove("0");
    });
}

#[test]
fn every_table_the_rules_can_make_can_be_saved() {
    let gun = "[Gun]\nDamage=20\nROF=20\nRange=5\nProjectile=Float\nWarhead=AP\n\
               [GunE]\nDamage=30\nROF=20\nRange=5\nProjectile=Float\nWarhead=AP\n";
    let with = |from: &str, to: &str| {
        assert_eq!(MISSILES.matches(from).count(), 1, "{from}");
        MISSILES.replace(from, to) + gun
    };
    let cases = [
        (
            "a tank with an ordinary elite gun beside the launchers",
            with(
                "[Tank]\nCost=100\n",
                "[Tank]\nCost=100\nPrimary=Gun\nElitePrimary=GunE\n",
            ),
        ),
        (
            "a launcher that trades its missile for a gun",
            with(
                "[V3]\nCost=800\nPrimary=V3Launcher\n",
                "[V3]\nCost=800\nPrimary=V3Launcher\nElitePrimary=GunE\n",
            ),
        ),
        (
            "a gun that becomes a launcher",
            with(
                "[Tank]\nCost=100\n",
                "[Tank]\nCost=100\nPrimary=Gun\nElitePrimary=V3Launcher\nSpawns=V3ROCKET\n",
            ),
        ),
        (
            "a launcher with a second gun",
            with(
                "[V3]\nCost=800\nPrimary=V3Launcher\n",
                "[V3]\nCost=800\nPrimary=V3Launcher\nSecondary=Gun\nEliteSecondary=GunE\n",
            ),
        ),
        (
            "only the damage differs, and nothing has an area",
            MISSILES
                .replace("EliteWarhead=", "Unused=")
                .replace("CellSpread=", "Unused="),
        ),
    ];
    for (name, text) in cases {
        for elite_weapons in [true, false] {
            let (sim, _) = if elite_weapons {
                arena_with(&text, true)
            } else {
                missiles_only(&text)
            };
            let bytes = (sim.save_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
            let back = Sim::from_save_bytes(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(back.state_hash(), sim.state_hash(), "{name}");
        }
    }
}

#[test]
fn a_type_that_launches_only_as_an_elite_counts_as_armed_with_missiles() {
    // No type has a launcher to begin with, so only the tank's elite weapon
    // can set the flag that a restart reads.
    let text = MISSILES
        .replace("Primary=V3Launcher", "")
        .replace("Primary=DredLauncher", "")
        .replace("Secondary=CruiseLauncher", "")
        .replace(
            "[Tank]\nCost=100\n",
            "[Tank]\nCost=100\nPrimary=BoomerTorpedo\nElitePrimary=V3Launcher\nSpawns=V3ROCKET\n",
        );
    let (sim, _) = arena_with(&text, true);
    assert!(sim.arms_elite_missiles());
    let launcher = sim.elites.tables.launchers.kinds().copied();
    assert_eq!(launcher.collect::<Vec<_>>(), [6]);
    assert!(!arena_with(&text, false).0.arms_elite_missiles());
}

#[test]
fn forged_elite_blast_is_refused_when_the_elite_warhead_has_no_area() {
    let text = MISSILES.replace(
        "[CMISLEWH]\nCellSpread=3\nPercentAtMax=.5\n",
        "[CMISLEWH]\nPercentAtMax=.5\n",
    );
    let (mut sim, _) = arena_with(&text, true);
    let forged = serde_json::from_value(serde_json::json!([BSUB, 65 | 128 | 256])).unwrap();
    sim.projectiles.push(crate::Projectile {
        house: None,
        blast: Some(forged),
        launch: None,
        origin: None,
        x: Fix::ONE,
        y: Fix::ONE,
        owner: 999,
        target: 0,
        ground: None,
        damage: 220,
        speed: Fix::ONE,
        stops_at_walls: false,
        boost: crate::ShotBoost::None,
        penetrates_bunker: false,
    });
    assert!(sim.save_bytes().is_err());
}

#[test]
fn damaged_elite_missiles_and_tables_are_refused_by_saves() {
    let (mut sim, rules) = arena();
    let (shooter, target, _) = place_shot(&mut sim, &rules, V3, true, 512);
    fire_and_destroy(&mut sim, shooter, target);
    assert!(sim.save_bytes().is_ok());
    assert!(sim.arms_elite_missiles());
    let mut bad = sim.clone();
    bad.projectiles[0].origin.as_mut().unwrap().damage = 220;
    assert!(bad.save_bytes().is_err(), "rookie damage on elite shot");
    let mut bad = sim.clone();
    bad.projectiles[0].launch.as_mut().unwrap().elite = false;
    assert!(bad.save_bytes().is_err(), "unmarked elite shot");
    let mut bad = sim.clone();
    bad.projectiles[0].origin.as_mut().unwrap().weapon =
        Some(rules.weapons.get("V3Launcher").unwrap().source_id());
    assert!(bad.save_bytes().is_err(), "ordinary source on elite shot");
    let mut bad = sim.clone();
    bad.projectiles[0].blast = None;
    assert!(bad.save_bytes().is_err(), "elite shot without its area");
    let mut bad = sim.clone();
    bad.elites = Default::default();
    assert!(bad.save_bytes().is_err(), "elite shot without the table");
    let mut table = serde_json::to_value(&sim.elites).unwrap();
    table["tables"]["launchers"]["0"]["weapon"]["damage"] = 0.into();
    let mut bad = sim.clone();
    bad.elites = serde_json::from_value(table).unwrap();
    assert!(bad.save_bytes().is_err(), "damaged elite launcher");
}

/// Measured at b510ba8d before elite missiles existed. The old path keeps
/// every state hash and save byte for 300 ticks.
#[test]
fn a_match_from_before_elite_missiles_keeps_every_hash_and_byte() {
    let rows = "\
[General]\nVeteranRatio=3.0\nVeteranCap=2\nVeteranCombat=1.1\n\
V3RocketType=V3ROCKET\nV3RocketDamage=200\nV3RocketEliteDamage=400\n\
V3RocketPauseFrames=0\nV3RocketTiltFrames=2\n\
CMislType=CMISL\nCMislDamage=200\nCMislEliteDamage=250\n\
CMislPauseFrames=0\nCMislTiltFrames=2\n\
[CombatDamage]\nV3Warhead=V3WH\nV3EliteWarhead=V3EWH\n\
CMislWarhead=CMISLWH\nCMislEliteWarhead=CMISLEWH\n\
[VehicleTypes]\n0=V3\n1=Boat\n2=Target\n[AircraftTypes]\n0=V3ROCKET\n1=CMISL\n\
[V3]\nPrimary=V3Launcher\nSpawns=V3ROCKET\nCost=800\n\
[Boat]\nPrimary=Torpedo\nElitePrimary=TorpedoE\nSecondary=CruiseLauncher\n\
Spawns=CMISL\nCost=2000\n[Target]\nCost=100\nSpeed=0\n\
[V3Launcher]\nSpawner=yes\nDamage=1\nROF=150\nRange=18\n\
Projectile=Order\nWarhead=Special\n\
[Torpedo]\nDamage=60\nROF=120\nRange=7\nProjectile=Float\nWarhead=AP\n\
[TorpedoE]\nDamage=60\nROF=120\nRange=7\nProjectile=Float\nWarhead=AP\n\
[CruiseLauncher]\nSpawner=yes\nDamage=25\nROF=50\nRange=20\n\
Projectile=Order\nWarhead=Special\n\
[Order]\nInviso=yes\n[Float]\nInviso=yes\n\
[V3ROCKET]\nMissileSpawn=yes\nSpeed=15\nImage=ROCKET\n\
[CMISL]\nMissileSpawn=yes\nSpeed=20\nImage=MISSILE\n\
[V3WH]\nCellSpread=1\nPercentAtMax=.25\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[V3EWH]\nCellSpread=2\nPercentAtMax=.5\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[CMISLWH]\nCellSpread=1.5\nPercentAtMax=.25\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[CMISLEWH]\nCellSpread=3\nPercentAtMax=.5\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[AP]\n[Special]\n";
    let rules = Rules::load(&IniFile::parse(rows), &IniFile::default());
    let kinds: Vec<String> = vec!["V3".into(), "Boat".into(), "Target".into()];
    let mut sim = Sim::new(9);
    sim.configure_launchers(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    let spawn = |kind, x, _owner, hp| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(2),
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp,
        armor: 0,
        weapon: None,
    };
    sim.step(&[
        spawn(0, 1, 0, 1000),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn(1, 2, 0, 1000),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        spawn(2, 5, 0, 100_000),
        Command::AssignOwner {
            id: 3,
            owner: OWNER_ENEMY,
        },
        spawn(2, 6, 0, 100_000),
        Command::AssignOwner {
            id: 4,
            owner: OWNER_ENEMY,
        },
    ]);
    sim.units[0].experience = sim.veterancy.limit(0);
    sim.units[1].experience = sim.veterancy.limit(1);
    sim.units[0].weapon = WeaponSpec::trigger(&rules, "V3Launcher");
    sim.units[1].weapon = WeaponSpec::trigger(&rules, "Torpedo");
    sim.step(&[
        Command::Attack { id: 1, target: 3 },
        Command::Attack { id: 2, target: 4 },
    ]);
    let mut all = 0xcbf29ce484222325u64;
    for _ in 0..300 {
        sim.step(&[]);
        let mut h = crate::hash::Hasher::new();
        h.write_u64(all);
        h.write_u64(sim.state_hash());
        let bytes = sim.save_bytes().unwrap();
        h.write_u64(bytes.len() as u64);
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            h.write_u64(u64::from_le_bytes(word));
        }
        all = h.finish();
    }
    assert_eq!(all, 6_471_505_333_246_552_616);
    assert_eq!(sim.state_hash(), 0xc3ab_8678_7cf8_33bc);
    assert_eq!(sim.save_bytes().unwrap().len(), 14_556);
}

#[test]
fn elite_launchers_that_need_no_aim_do_not_turn_first() {
    let omni = MISSILES
        .replace("[DredLauncher]\n", "[DredLauncher]\nOmniFire=yes\n")
        .replace("[CruiseLauncher]\n", "[CruiseLauncher]\nOmniFire=yes\n");
    for (kind, tick) in [(V3, 12), (DRED, 1), (VLAD, 1), (BSUB, 1)] {
        for elite in [false, true] {
            let (mut sim, rules) = arena_with(&omni, true);
            sim.set_field_timing(vec![5; KINDS.len()]);
            sim.enable_measured_steering();
            sim.enable_yard_turns([]);
            sim.configure_vehicle_aim(&rules);
            let (shooter, target, _) = place_shot(&mut sim, &rules, kind, elite, 0);
            unit_mut(&mut sim, shooter).facing = 0;
            let order = [Command::Attack {
                id: shooter,
                target,
            }];
            let fired = (1..=40).find(|&n| {
                sim.step(if n == 1 { &order } else { &[] });
                !sim.projectiles().is_empty()
            });
            assert_eq!(fired, Some(tick), "{kind} {elite}");
            let facing = if tick == 1 { 0 } else { 60 };
            assert_eq!(unit_mut(&mut sim, shooter).facing, facing, "{kind} {elite}");
        }
    }
}
