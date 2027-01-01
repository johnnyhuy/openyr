use super::*;
use crate::{
    terrain::Loco, Command, Event, Fix, Rank, Role, TerrainGrid, WeaponSpec, OWNER_ENEMY,
    OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

const BOMBER: u16 = 0;
const TRUCK: u16 = 1;
const RIFLE: u16 = 2;
const TANK: u16 = 3;
const IFV: u16 = 4;
const YARD: u16 = 5;
const ROCKET: u16 = 6;
const KINDS: [&str; 7] = ["Bomber", "Truck", "Rifle", "Tank", "IFV", "Yard", "Rocket"];

const RULES: &str = "[General]
VeteranRatio=3.0
VeteranCap=2
[InfantryTypes]
0=Bomber
1=Rifle
[VehicleTypes]
0=Truck
1=Tank
2=IFV
3=Rocket
[BuildingTypes]
0=Yard
[Bomber]
Strength=75
Armor=flak
Speed=6
Cost=200
PhysicalSize=1
IFVMode=11
Primary=TBomb
Explodes=yes
DeathWeapon=TBomb
CanPassiveAquire=no
CanRetaliate=no
Trainable=no
[Truck]
Strength=150
Armor=light
Speed=5
ROT=5
Turret=no
Cost=1500
Primary=DBomb
Explodes=yes
DeathWeapon=DBomb
CanPassiveAquire=no
CanRetaliate=no
Trainable=no
[Rifle]
Strength=100
Armor=none
Speed=4
Cost=200
Primary=Gun
[Tank]
Strength=400
Armor=heavy
Speed=7
ROT=5
Cost=800
Primary=Cannon
[IFV]
Strength=200
Armor=light
Speed=10
ROT=5
Cost=600
Turret=yes
Passengers=1
SizeLimit=1
Gunner=yes
Primary=Missiles
WeaponCount=12
Weapon1=Missiles
Weapon12=IFVBomb
[Rocket]
Strength=150
Armor=light
Speed=4
ROT=5
Turret=no
Cost=800
Primary=Cannon
CanPassiveAquire=no
[Yard]
Strength=1000
Armor=steel
Cost=3000
[TBomb]
Projectile=Invis
Damage=225
Warhead=TBombWH
Range=1.5
ROF=10
Suicide=yes
FireInTransport=no
[IFVBomb]
Projectile=Invis
Damage=250
Warhead=TBombWH
Range=1.5
ROF=10
Suicide=yes
[DBomb]
Projectile=InvisLow
Damage=300
Warhead=DBombWH
Range=1
ROF=80
Speed=35
RadLevel=100
Suicide=yes
[Gun]
Damage=20
ROF=10
Range=5
Projectile=Invis
Warhead=BulletWH
[Cannon]
Damage=100
ROF=30
Range=6
Projectile=Shell
Speed=40
Warhead=ShellWH
[Missiles]
Damage=30
ROF=20
Range=6
Projectile=Shell
Speed=40
Warhead=ShellWH
[Invis]
Inviso=yes
[InvisLow]
Inviso=yes
[Shell]
Image=SHELL
[TBombWH]
CellSpread=2
PercentAtMax=.5
Verses=150%,100%,100%,90%,50%,50%,100%,150%,30%,100%,100%
[DBombWH]
CellSpread=8
PercentAtMax=.1
Verses=100%,100%,100%,100%,50%,50%,80%,150%,10%,100%,100%
[BulletWH]
Bullets=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[ShellWH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

fn rules_with(extra: &str) -> Rules {
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse(extra));
    Rules::load(&ini, &IniFile::default())
}

fn centre(cell: u16) -> Fix {
    Fix::from_int(i32::from(cell)) + Fix::from_raw(128)
}

fn setup(extra: &str, armed: bool) -> (Sim, Rules) {
    let rules = rules_with(extra);
    let kinds = KINDS.map(String::from);
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 16));
    sim.set_field_timing(vec![0, 5, 0, 5, 5, 0, 5]);
    sim.enable_measured_steering();
    sim.enable_yard_turns([]);
    sim.configure_turrets(&kinds, &rules);
    sim.configure_vehicle_aim(&rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_explosions(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_transports(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    if armed {
        sim.configure_suicides(&kinds, &rules);
    }
    (sim, rules)
}

fn spawn(sim: &mut Sim, rules: &Rules, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
    let t = rules.techno(KINDS[usize::from(kind)]).unwrap();
    let id = sim.next_id_peek();
    let loco = if t.kind == yr_rules::TechnoKind::Infantry {
        Loco::Foot
    } else {
        Loco::Track
    };
    let armor = t
        .armor
        .and_then(|a| yr_rules::Armor::ALL.iter().position(|x| *x == a))
        .unwrap_or(0) as u8;
    let weapon = t
        .primary
        .as_deref()
        .and_then(|w| WeaponSpec::trigger(rules, w));
    sim.step(&[
        Command::Spawn {
            kind,
            x: centre(x),
            y: centre(y),
            loco,
            speed: Fix::from_raw((t.speed.unwrap_or(5) * 256 / 10) as i32),
            hp: t.strength.unwrap_or(100),
            armor,
            weapon,
        },
        Command::AssignOwner { id, owner },
    ]);
    sim.drain_events();
    id
}

fn hp(sim: &Sim, id: u32) -> Option<i64> {
    sim.units()
        .iter()
        .find(|u| u.id == id)
        .map(|u| u.hp)
        .or_else(|| sim.buildings().iter().find(|b| b.id == id).map(|b| b.hp))
}

#[test]
fn suicide_attack_on_unit_deals_damage_once_hits_friends_and_kills_firer() {
    let (mut sim, rules) = setup("", true);
    assert!(sim.has_suicide_rules());
    let bomber = spawn(&mut sim, &rules, BOMBER, OWNER_PLAYER, 5, 5);
    let target = spawn(&mut sim, &rules, TANK, OWNER_ENEMY, 6, 5);
    let nearby_enemy = spawn(&mut sim, &rules, TANK, OWNER_ENEMY, 7, 5);
    let nearby_friend = spawn(&mut sim, &rules, TANK, OWNER_PLAYER, 6, 6);
    let far = spawn(&mut sim, &rules, TANK, OWNER_ENEMY, 12, 5);

    sim.step(&[Command::Attack { id: bomber, target }]);
    let events = sim.drain_events();

    assert!(hp(&sim, bomber).is_none(), "bomber must die on suicide");
    // TBomb: 225 * 50% (heavy) = 112 direct damage, once (NOT 224!).
    assert_eq!(hp(&sim, target), Some(400 - 112));
    // 1 cell from target with CellSpread=2, PercentAtMax=.5 -> 75% of 112 = 84.
    assert_eq!(hp(&sim, nearby_enemy), Some(400 - 84));
    assert_eq!(hp(&sim, nearby_friend), Some(400 - 84));
    assert_eq!(hp(&sim, far), Some(400));

    // Must not trigger a second DeathWeapon explosion on the next tick.
    sim.step(&[]);
    assert_eq!(hp(&sim, target), Some(400 - 112));
    assert_eq!(hp(&sim, nearby_enemy), Some(400 - 84));
    assert_eq!(hp(&sim, nearby_friend), Some(400 - 84));

    // Bomber died via Died with no enemy FatalHit; Impact carries bomber's weapon.
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::Died { id } if *id == bomber)));
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::FatalHit { target, .. } if *target == bomber)));
    let w = WeaponSpec::from_rules(&rules, "TBomb").unwrap();
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Impact { target: t, origin: Some(o), .. }
            if *t == target && o.shooter == bomber && o.weapon == w.source
    )));
}

#[test]
fn suicide_attack_on_large_building_reaches_edge_and_explodes_once() {
    let (mut sim, rules) = setup("", true);
    let truck = spawn(&mut sim, &rules, TRUCK, OWNER_PLAYER, 4, 6);
    let yard = sim.next_id_peek();
    sim.step(&[Command::PlaceBuilding {
        kind: YARD,
        x: 10,
        y: 5,
        w: 4,
        h: 4,
        hp: 1000,
        armor: 7, // steel: 150% -> 450 damage from DBomb (300)
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::ConstructionYard,
    }]);
    let bystander = spawn(&mut sim, &rules, TANK, OWNER_ENEMY, 10, 4);
    sim.units
        .iter_mut()
        .find(|u| u.id == bystander)
        .unwrap()
        .weapon = None;
    sim.step(&[Command::Attack {
        id: truck,
        target: yard,
    }]);
    let mut exploded = false;
    for _ in 0..160 {
        if hp(&sim, truck).is_none() {
            exploded = true;
            break;
        }
        sim.step(&[]);
    }
    assert!(
        exploded,
        "demo truck never reached and detonated on 4x4 yard"
    );
    // DBomb against steel (150%): 450 damage once, NOT 900!
    assert_eq!(hp(&sim, yard), Some(1000 - 450));
    assert!(hp(&sim, bystander).unwrap() < 400);
    // No second explosion on subsequent ticks.
    let after_bystander = hp(&sim, bystander);
    sim.step(&[]);
    assert_eq!(hp(&sim, yard), Some(1000 - 450));
    assert_eq!(hp(&sim, bystander), after_bystander);
}

#[test]
fn suicide_attack_on_ground_splashes_adjacent_targets_and_survives_save_load() {
    let (mut sim, rules) = setup("", true);
    let bomber = spawn(&mut sim, &rules, BOMBER, OWNER_PLAYER, 2, 5);
    let enemy = spawn(&mut sim, &rules, RIFLE, OWNER_ENEMY, 7, 5);
    let friend = spawn(&mut sim, &rules, TANK, OWNER_PLAYER, 6, 6);
    let yard = sim.next_id_peek();
    sim.step(&[Command::PlaceBuilding {
        kind: YARD,
        x: 7,
        y: 6,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 7,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    let ground = (centre(6), centre(5));
    assert!(sim.can_attack_ground(sim.units().iter().find(|u| u.id == bomber).unwrap(), ground));
    sim.step(&[Command::AttackGround {
        id: bomber,
        x: ground.0,
        y: ground.1,
    }]);
    // Mid-approach save/reload must preserve exact hash, bytes, and detonation.
    sim.step(&[]);
    let saved = sim.save_bytes().unwrap();
    let mut restored = Sim::from_save_bytes(&saved).unwrap();
    assert_eq!(sim.state_hash(), restored.state_hash());
    assert_eq!(saved, restored.save_bytes().unwrap());

    let mut ground_impact = false;
    let mut fatal_shooter = None;
    for _ in 0..80 {
        sim.step(&[]);
        restored.step(&[]);
        assert_eq!(sim.state_hash(), restored.state_hash());
        for event in sim.drain_events() {
            if let Event::Impact {
                target: 0,
                x,
                y,
                origin: Some(o),
                ..
            } = event
            {
                assert_eq!((x, y), ground);
                assert_eq!(o.shooter, bomber);
                ground_impact = true;
            }
            if let Event::FatalHit {
                target,
                origin: Some(o),
                ..
            } = event
            {
                if target == enemy {
                    fatal_shooter = Some(o.shooter);
                }
            }
        }
        restored.drain_events();
        if hp(&sim, bomber).is_none() {
            break;
        }
    }
    assert!(ground_impact, "ground suicide must emit target=0 Impact");
    assert!(hp(&sim, bomber).is_none());
    // Enemy rifle at 1 cell: 75% of 225*150% (337) = 252 >= 100 -> dead, credited to bomber!
    assert!(hp(&sim, enemy).is_none());
    assert_eq!(fatal_shooter, Some(bomber));
    assert!(hp(&sim, friend).unwrap() < 400);
    assert!(hp(&sim, yard).unwrap() < 1000);
}

#[test]
fn affects_allies_no_spares_friendly_units_in_suicide_blast() {
    let (mut sim, rules) = setup("[TBombWH]\nAffectsAllies=no\n", true);
    let bomber = spawn(&mut sim, &rules, BOMBER, OWNER_PLAYER, 5, 5);
    let enemy = spawn(&mut sim, &rules, TANK, OWNER_ENEMY, 6, 5);
    let friend = spawn(&mut sim, &rules, TANK, OWNER_PLAYER, 6, 6);
    sim.step(&[Command::Attack {
        id: bomber,
        target: enemy,
    }]);
    assert!(hp(&sim, bomber).is_none());
    assert_eq!(hp(&sim, enemy), Some(400 - 112));
    assert_eq!(hp(&sim, friend), Some(400));
}

#[test]
fn shot_down_bomber_explodes_via_death_weapon_and_credits_killer_only_for_bomber() {
    let (mut sim, rules) = setup("", true);
    let bomber = spawn(&mut sim, &rules, BOMBER, OWNER_PLAYER, 6, 5);
    let killer = spawn(&mut sim, &rules, TANK, OWNER_ENEMY, 2, 5);
    let bystander = spawn(&mut sim, &rules, RIFLE, OWNER_PLAYER, 6, 6);
    sim.step(&[Command::Attack {
        id: killer,
        target: bomber,
    }]);
    for _ in 0..40 {
        sim.step(&[]);
        if hp(&sim, bomber).is_none() {
            break;
        }
    }
    assert!(hp(&sim, bomber).is_none());
    // DeathWeapon kills bystander on same tick (resolve_death_explosions).
    assert!(hp(&sim, bystander).is_none());
    // Killer gets XP for bomber (200), NOT for bystander (200).
    let killer_unit = sim.units().iter().find(|u| u.id == killer).unwrap();
    assert_eq!(killer_unit.experience, 200);
    assert_eq!(sim.rank(killer_unit), Rank::Rookie);
}

#[test]
fn passive_acquire_no_prevents_idle_and_attack_move_acquisition() {
    let (mut sim, rules) = setup("", true);
    let bomber = spawn(&mut sim, &rules, BOMBER, OWNER_PLAYER, 5, 5);
    let truck = spawn(&mut sim, &rules, TRUCK, OWNER_PLAYER, 5, 6);
    let rocket = spawn(&mut sim, &rules, ROCKET, OWNER_PLAYER, 5, 7);
    let enemy = spawn(&mut sim, &rules, TANK, OWNER_ENEMY, 6, 6);
    // Keep enemy unarmed so we test passive acquire first.
    sim.units.iter_mut().find(|u| u.id == enemy).unwrap().weapon = None;
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(hp(&sim, enemy), Some(400));
    assert!(hp(&sim, bomber).is_some());
    assert!(hp(&sim, truck).is_some());
    assert!(hp(&sim, rocket).is_some());
    // AttackMove past the enemy must still not acquire.
    sim.step(&[
        Command::AttackMove {
            id: bomber,
            x: centre(10),
            y: centre(5),
        },
        Command::AttackMove {
            id: truck,
            x: centre(10),
            y: centre(6),
        },
        Command::AttackMove {
            id: rocket,
            x: centre(10),
            y: centre(7),
        },
    ]);
    for _ in 0..30 {
        sim.step(&[]);
    }
    assert_eq!(hp(&sim, enemy), Some(400));
    assert!(hp(&sim, bomber).is_some());
    assert!(hp(&sim, truck).is_some());
    assert!(hp(&sim, rocket).is_some());
    // Explicit attack order works.
    sim.step(&[Command::Attack {
        id: rocket,
        target: enemy,
    }]);
    for _ in 0..30 {
        sim.step(&[]);
        if hp(&sim, enemy).unwrap() < 400 {
            break;
        }
    }
    assert!(hp(&sim, enemy).unwrap() < 400);
}

#[test]
fn ifv_carrying_suicide_passenger_is_passive_and_kills_both_on_detonation() {
    let (mut sim, rules) = setup("", true);
    let ifv = spawn(&mut sim, &rules, IFV, OWNER_PLAYER, 5, 5);
    let bomber = spawn(&mut sim, &rules, BOMBER, OWNER_PLAYER, 4, 5);
    let enemy = spawn(&mut sim, &rules, TANK, OWNER_ENEMY, 6, 5);
    sim.units.iter_mut().find(|u| u.id == enemy).unwrap().weapon = None;

    // Board bomber into IFV.
    sim.step(&[Command::Board {
        id: bomber,
        carrier: ifv,
    }]);
    for _ in 0..20 {
        sim.step(&[]);
        if !sim.passengers(ifv).is_empty() {
            break;
        }
    }
    assert_eq!(sim.passengers(ifv).len(), 1);
    // Loaded IFV holds CRTerrorBomb (Suicide=yes) and must not auto-detonate.
    for _ in 0..15 {
        sim.step(&[]);
    }
    assert!(hp(&sim, ifv).is_some());
    assert_eq!(hp(&sim, enemy), Some(400));

    // Order attack -> detonates IFVBomb (250 * 50% = 125) and kills both IFV and bomber.
    sim.drain_events();
    sim.step(&[Command::Attack {
        id: ifv,
        target: enemy,
    }]);
    let mut events = sim.drain_events();
    for _ in 0..20 {
        if hp(&sim, ifv).is_none() {
            break;
        }
        sim.step(&[]);
        events.extend(sim.drain_events());
    }
    assert!(hp(&sim, ifv).is_none(), "IFV must die on suicide shot");
    assert!(
        hp(&sim, bomber).is_none(),
        "passenger must die with IFV instead of escaping"
    );
    assert!(sim.passengers(ifv).is_empty());
    assert_eq!(hp(&sim, enemy), Some(400 - 125));
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::Died { id } if *id == ifv)));
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::Died { id } if *id == bomber)));
}

#[test]
fn older_matches_without_suicide_table_keep_bytes_hash_and_old_behaviour() {
    let (mut old, rules) = setup("", false);
    assert!(!old.has_suicide_rules());
    let bomber = spawn(&mut old, &rules, BOMBER, OWNER_PLAYER, 5, 5);
    let enemy = spawn(&mut old, &rules, TANK, OWNER_ENEMY, 6, 5);
    old.units.iter_mut().find(|u| u.id == enemy).unwrap().weapon = None;
    let bytes = old.save_bytes().unwrap();
    let json = String::from_utf8_lossy(&bytes[12..]);
    assert!(!json.contains("suicides"));
    assert!(!json.contains("attack_ground"));

    // Setup fingerprint matches between armed and unarmed sims on the same state.
    let mut new_sim = old.clone();
    new_sim.configure_suicides(&KINDS.map(String::from), &rules);
    assert!(new_sim.has_suicide_rules());
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        new_sim.setup_fingerprint_bytes().unwrap()
    );

    // Older match ignores AttackGround and keeps passive acquire / non-suicide firing.
    old.step(&[Command::AttackGround {
        id: bomber,
        x: centre(6),
        y: centre(5),
    }]);
    assert!(hp(&old, bomber).is_some(), "older match does not suicide");
}

#[test]
fn hostile_suicide_and_attack_ground_saves_are_rejected() {
    let (mut sim, rules) = setup("", true);
    let bomber = spawn(&mut sim, &rules, BOMBER, OWNER_PLAYER, 2, 5);
    let _rifle = spawn(&mut sim, &rules, RIFLE, OWNER_PLAYER, 3, 5);
    sim.step(&[Command::AttackGround {
        id: bomber,
        x: centre(6),
        y: centre(5),
    }]);
    let bytes = sim.save_bytes().unwrap();
    let base: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    let try_load = |json: serde_json::Value| {
        let mut raw = bytes[..12].to_vec();
        raw.extend(serde_json::to_vec(&json).unwrap());
        Sim::from_save_bytes(&raw)
    };
    assert!(try_load(base.clone()).is_ok());

    // Corrupted blast radius (0 and too large).
    for bad_radius in [0, 100_000] {
        let mut j = base.clone();
        j["suicides"]["weapons"]["0"]["64"]["blast"]["radius"] = bad_radius.into();
        assert!(try_load(j).is_err(), "accepted radius {bad_radius}");
    }
    // Corrupted blast edge (> 1_000_000).
    let mut j = base.clone();
    j["suicides"]["weapons"]["0"]["64"]["blast"]["edge"] = 1_000_001.into();
    assert!(try_load(j).is_err());

    // Empty weapon slots map for a kind.
    let mut j = base.clone();
    j["suicides"]["weapons"]["0"] = serde_json::json!({});
    assert!(try_load(j).is_err());

    // Invalid slot number (100).
    let mut j = base.clone();
    j["suicides"]["weapons"]["0"]["100"] = serde_json::json!({});
    assert!(try_load(j).is_err());

    // attack_ground on a non-suicide unit (rifle at index 1).
    let mut j = base.clone();
    j["units"][1]["attack_ground"] = j["units"][0]["attack_ground"].clone();
    assert!(try_load(j).is_err());

    // attack_ground alongside attack.
    let mut j = base.clone();
    j["units"][0]["attack"] = 2.into();
    assert!(try_load(j).is_err());

    // attack_ground with suicides removed.
    let mut j = base.clone();
    j.as_object_mut().unwrap().remove("suicides");
    assert!(try_load(j).is_err());
}
