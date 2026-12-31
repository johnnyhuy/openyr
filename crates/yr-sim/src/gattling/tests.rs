//! Every weapon reloads in one tick unless a test says otherwise, so the
//! damage of each tick names the stage that fired. The expected numbers are
//! worked out from the rules text here, never read from the table under test.
use super::*;
use crate::{terrain::Loco, Command, Event, Fix, OWNER_ENEMY, OWNER_PLAYER};
use yr_formats::IniFile;

const RULES: &str = "[General]
VeteranRatio=2
VeteranCap=2
[VehicleTypes]
0=Van
1=Post
[Post]
Cost=100
[Van]
Cost=100
Primary=G1
Secondary=A1
IsGattling=yes
WeaponCount=6
Weapon1=G1
Weapon2=A1
Weapon3=G2
Weapon4=A2
Weapon5=G3
Weapon6=A3
WeaponStages=3
Stage1=10
Stage2=20
Stage3=30
EliteStage1=5
EliteStage2=10
EliteStage3=15
RateUp=1
RateDown=4
[G1]
Damage=1
ROF=1
Range=5
Projectile=Low
Warhead=Hit
[G2]
Damage=2
ROF=1
Range=5
Projectile=Low
Warhead=Hit
[G3]
Damage=3
ROF=1
Range=5
Projectile=Low
Warhead=Hit
[A1]
Damage=11
ROF=1
Range=8
Projectile=High
Warhead=Hit
[A2]
Damage=12
ROF=1
Range=8
Projectile=High
Warhead=Hit
[A3]
Damage=13
ROF=1
Range=8
Projectile=High
Warhead=Hit
[E1]
Damage=101
ROF=1
Range=5
Projectile=Low
Warhead=Hit
[E3]
Damage=103
ROF=1
Range=5
Projectile=Low
Warhead=Hit
[Shell]
Damage=1
ROF=8
Burst=3
Range=5
Speed=100
Projectile=Slow
Warhead=Hit
[Low]
Inviso=yes
[High]
Inviso=yes
AA=yes
AG=no
[Any]
Inviso=yes
AA=yes
[Slow]
Image=Dart
[Hit]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";
const ELITE: &str = "[Van]\nEliteWeapon1=E1\nEliteWeapon5=E3\n";

const VAN: u32 = 1;
/// Neutral, so the van only fires at them when it is told to.
const GROUND: u32 = 2;
const AIR: u32 = 3;
const FAR: u32 = 4;

fn bare(patch: &str) -> (Sim, Rules, Vec<String>) {
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse(patch));
    let rules = Rules::load(&ini, &IniFile::default());
    let kinds: Vec<String> = ["Van", "Post"].map(String::from).into();
    let mut sim = Sim::new(7);
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    (sim, rules, kinds)
}

fn people(sim: &mut Sim, rules: &Rules) {
    let spawn = |kind, x, loco, weapon| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(5),
        loco,
        speed: Fix::ZERO,
        hp: 1_000_000,
        armor: 0,
        weapon,
    };
    sim.step(&[
        spawn(0, 5, Loco::Track, WeaponSpec::trigger(rules, "G1")),
        spawn(1, 8, Loco::Track, None),
        spawn(1, 9, Loco::Fly, None),
        spawn(1, 40, Loco::Track, None),
        Command::AssignOwner {
            id: VAN,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.drain_events();
}

fn range(patch: &str) -> Sim {
    let (mut sim, rules, kinds) = bare(patch);
    sim.configure_gattlings(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    people(&mut sim, &rules);
    sim
}

/// A step whose state a save accepts and carries on from exactly.
fn step(sim: &mut Sim, commands: &[Command]) -> Vec<Event> {
    let bytes = sim.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    copy.step(commands);
    sim.step(commands);
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.units, sim.units);
    let events = sim.drain_events();
    assert_eq!(copy.drain_events(), events);
    events
}

fn attack(target: u32) -> Command {
    Command::Attack { id: VAN, target }
}

fn hp(sim: &Sim, id: u32) -> i64 {
    sim.ground_unit(id).unwrap().hp
}

/// Damage to a target on each of the next ticks, starting with the order.
fn damage(sim: &mut Sim, target: u32, ticks: usize) -> Vec<i64> {
    let mut order = vec![attack(target)];
    (0..ticks)
        .map(|_| {
            let before = hp(sim, target);
            step(sim, &order);
            order.clear();
            before - hp(sim, target)
        })
        .collect()
}

fn rest(sim: &mut Sim, ticks: usize) {
    let mut order = vec![Command::Stop { id: VAN }];
    for _ in 0..ticks {
        assert!(step(sim, &order).is_empty());
        order.clear();
    }
}

/// The timer and the number of the stage, as the rules count them.
fn dial(sim: &Sim) -> (i32, u8) {
    let spin = sim.ground_unit(VAN).unwrap().spin.unwrap_or_default();
    (spin.timer, spin.stage + 1)
}

fn runs(list: &[(i64, usize)]) -> Vec<i64> {
    list.iter()
        .flat_map(|&(value, n)| std::iter::repeat_n(value, n))
        .collect()
}

fn promote(sim: &mut Sim) {
    let i = sim.units.iter().position(|u| u.id == VAN).unwrap();
    sim.units[i].experience = 401;
    assert_eq!(sim.rank(&sim.units[i]), Rank::Elite);
}

#[test]
fn each_stage_starts_on_the_tick_after_its_timer_is_reached() {
    for (target, [one, two, three]) in [(GROUND, [1, 2, 3]), (AIR, [11, 12, 13])] {
        let mut sim = range("");
        assert_eq!(
            damage(&mut sim, target, 60),
            runs(&[(one, 10), (two, 10), (three, 40)])
        );
        assert_eq!(dial(&sim), (30, 3), "the last stage is the limit");
    }
}

#[test]
fn a_rest_falls_back_at_the_rate_down() {
    // 30, then 26, 22, 18, 14, 10, 6, 2 and nothing. Stage 2 ends at 20 and
    // stage 1 at 10, which belongs to the stage the timer is moving into.
    for spun in [30, 90] {
        for (ticks, left, stage) in [
            (0, 30, 3),
            (1, 26, 3),
            (2, 22, 3),
            (3, 18, 2),
            (4, 14, 2),
            (5, 10, 1),
            (6, 6, 1),
            (7, 2, 1),
            (8, 0, 1),
            (9, 0, 1),
        ] {
            let mut sim = range("");
            damage(&mut sim, GROUND, spun);
            rest(&mut sim, ticks);
            assert_eq!(dial(&sim), (left, stage), "{ticks}");
            assert_eq!(damage(&mut sim, GROUND, 1), [i64::from(stage)]);
        }
    }
    let mut sim = range("");
    damage(&mut sim, GROUND, 15);
    rest(&mut sim, 4);
    assert_eq!(sim.ground_unit(VAN).unwrap().spin, None, "nothing to save");
}

#[test]
fn a_rate_down_of_zero_resets_the_timer_at_once() {
    let mut sim = range("[Van]\nRateDown=0");
    damage(&mut sim, GROUND, 40);
    rest(&mut sim, 1);
    assert_eq!(dial(&sim), (0, 1));
    assert_eq!(damage(&mut sim, GROUND, 11), runs(&[(1, 10), (2, 1)]));
}

#[test]
fn the_reload_runs_the_timer_and_finishes_with_the_weapon_that_began_it() {
    let mut sim = range("[G1]\nROF=8\n[G2]\nROF=3\n[G3]\nROF=5");
    let seen = damage(&mut sim, GROUND, 33);
    let shots: Vec<_> = (seen.iter().enumerate())
        .filter(|(_, &d)| d > 0)
        .map(|(i, &d)| (i + 1, d))
        .collect();
    assert_eq!(
        shots,
        [(1, 1), (9, 1), (17, 2), (20, 2), (23, 3), (28, 3), (33, 3)]
    );
}

#[test]
fn a_burst_finishes_with_the_weapon_that_began_it() {
    // Each stage ends during a burst of three. The reload is eight ticks.
    let mut sim = range(
        "[Van]\nWeapon1=Shell\nWeapon3=Shell\nWeapon5=Shell\nStage1=1\nStage2=12\nStage3=99\n",
    );
    let mut order = vec![attack(GROUND)];
    let mut fired = Vec::new();
    for tick in 1..=21 {
        for e in step(&mut sim, &order) {
            if let Event::Fired { mode, .. } = e {
                fired.push((tick, mode.unwrap()));
            }
        }
        order.clear();
    }
    assert_eq!(
        fired,
        [(1, 0), (2, 0), (3, 0), (11, 2), (12, 2), (13, 2), (21, 4)]
    );
}

/// Each step saves and loads, so a round still to come is checked on load
/// against the weapon for the air.
#[test]
fn a_burst_at_an_aircraft_survives_a_save_between_its_rounds() {
    let mut sim = range(
        "[Van]\nWeapon2=Flak\nWeapon4=Flak\nWeapon6=Flak\n
[Flak]\nDamage=1\nROF=8\nBurst=3\nRange=8\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n
[Dart]\nImage=Dart\nAA=yes\nAG=no\n",
    );
    damage(&mut sim, AIR, 40);
    assert!(sim.ground_unit(VAN).unwrap().shots > 3);
}

#[test]
fn a_stage_that_cannot_hit_the_target_uses_the_one_before_it() {
    let ground = |patch: &str| damage(&mut range(patch), GROUND, 30);
    let air = |patch: &str| damage(&mut range(patch), AIR, 30);
    let planes = runs(&[(11, 10), (12, 10), (13, 10)]);
    for hole in ["Weapon5=Nowhere", "Weapon5=A3", "Weapon5=Dud"] {
        let patch = format!("[Van]\n{hole}\n[Dud]\nDamage=0\nROF=1\nRange=5\nWarhead=Hit");
        assert_eq!(ground(&patch), runs(&[(1, 10), (2, 20)]), "{hole}");
        assert_eq!(air(&patch), planes, "{hole}");
    }
    let one = "[Van]\nWeapon3=A2\nWeapon4=G2\nWeapon5=A3\nWeapon6=G3";
    assert_eq!(ground(one), runs(&[(1, 30)]), "two steps back");
    assert_eq!(air(one), runs(&[(11, 30)]), "two steps back");
    // There is nothing before the first stage, and an even weapon is never
    // used on the ground even if it could hit it.
    let none = "[Van]\nWeapon1=Nowhere\n[A1]\nProjectile=Any";
    assert_eq!(ground(none), [0; 30]);
    assert_eq!(air(none), planes);
}

#[test]
fn a_new_target_of_the_other_kind_keeps_the_stage() {
    let mut sim = range("");
    assert_eq!(damage(&mut sim, GROUND, 15), runs(&[(1, 10), (2, 5)]));
    assert_eq!(damage(&mut sim, AIR, 8), runs(&[(12, 5), (13, 3)]));
    assert_eq!(damage(&mut sim, GROUND, 2), [3, 3]);
}

#[test]
fn a_target_out_of_reach_lets_the_timer_fall_and_a_new_owner_does_not() {
    let mut sim = range("");
    damage(&mut sim, GROUND, 30);
    step(&mut sim, &[attack(FAR)]);
    step(&mut sim, &[]);
    assert_eq!(dial(&sim), (22, 3));
    assert_eq!(damage(&mut sim, GROUND, 1), [3]);
    let owner = OWNER_ENEMY;
    step(&mut sim, &[Command::AssignOwner { id: VAN, owner }]);
    // The order stands, so the van goes on firing.
    assert_eq!(dial(&sim), (24, 3));
}

#[test]
fn a_force_shield_on_the_target_leaves_the_timer_rising() {
    let shield = "[BuildingTypes]\n0=Lab\n[Lab]\nSuperWeapon=Shield\n\
                  [Shield]\nType=ForceShield\nRechargeTime=.01\n[General]\n\
                  ForceShieldRadius=2\nForceShieldDuration=60\nForceShieldBlackoutDuration=4\n";
    let (mut sim, rules, mut kinds) = bare(shield);
    kinds.push("Lab".into());
    sim.set_terrain(crate::TerrainGrid::new(0, 0, 48, 12));
    sim.configure_force_shield(&kinds, &rules);
    sim.configure_gattlings(&kinds, &rules);
    people(&mut sim, &rules);
    let lab = sim.next_id_peek();
    let place = Command::PlaceBuilding {
        kind: 2,
        x: 6,
        y: 6,
        w: 1,
        h: 1,
        hp: 1_000,
        armor: 0,
        power: 10,
        owner: OWNER_ENEMY,
        role: crate::Role::Combat,
    };
    step(&mut sim, &[place, Command::Stop { id: VAN }]);
    // The van fires at the enemy building by itself until the shield is up.
    while !sim.force_shield_ready(OWNER_ENEMY) {
        step(&mut sim, &[]);
        assert!(sim.tick() < 100);
    }
    let owner = OWNER_ENEMY;
    step(&mut sim, &[Command::FireForceShield { owner, x: 6, y: 6 }]);
    let hp = |sim: &Sim| sim.buildings().iter().find(|b| b.id == lab).unwrap().hp;
    let (before, health) = (dial(&sim).0, hp(&sim));
    for _ in 0..5 {
        step(&mut sim, &[]);
    }
    assert!(sim.building_shield_ticks(lab) > 0);
    assert_eq!((dial(&sim).0, hp(&sim)), (before + 5, health));
}

#[test]
fn the_next_target_leaves_no_gap_after_a_kill() {
    let mut sim = range("");
    for id in [GROUND, FAR] {
        let owner = OWNER_ENEMY;
        step(&mut sim, &[Command::AssignOwner { id, owner }]);
    }
    // The van finds both by itself.
    sim.units[1].hp = 5;
    sim.units[3].x = Fix::from_int(9);
    for _ in 0..12 {
        step(&mut sim, &[]);
    }
    assert!(sim.ground_unit(GROUND).is_none());
    // Both ticks that changed an owner were ticks of fire too.
    assert_eq!(dial(&sim), (14, 2));
}

#[test]
fn an_elite_has_its_own_stages_and_weapons() {
    let mut sim = range(ELITE);
    promote(&mut sim);
    assert_eq!(
        damage(&mut sim, GROUND, 20),
        // `Weapon3` has no elite name.
        runs(&[(101, 5), (2, 5), (103, 10)])
    );
    assert_eq!(dial(&sim), (15, 3));
    // A stage without an elite end keeps the usual one.
    let mut sim = range(&format!("{ELITE}EliteStage2=none"));
    promote(&mut sim);
    assert_eq!(
        damage(&mut sim, GROUND, 20),
        // The third stage ends at 15, so the timer stops before 20.
        runs(&[(101, 5), (2, 15)])
    );
}

#[test]
fn a_promotion_midway_applies_the_elite_ends_to_the_same_timer() {
    let mut sim = range(ELITE);
    assert_eq!(damage(&mut sim, GROUND, 12), runs(&[(1, 10), (2, 2)]));
    promote(&mut sim);
    // The next shot is from stage 2. The timer then reads 13 of 10.
    assert_eq!(damage(&mut sim, GROUND, 3), [2, 103, 103]);
    let mut sim = range(ELITE);
    damage(&mut sim, GROUND, 30);
    promote(&mut sim);
    assert_eq!(damage(&mut sim, GROUND, 1), [103]);
    assert_eq!(dial(&sim), (15, 3), "the elite limit is lower");
    rest(&mut sim, 2);
    assert_eq!(dial(&sim), (7, 2));
}

#[test]
fn stages_out_of_order_follow_the_documented_jumps() {
    // Rising passes the end of stage 2 on the way out of stage 1, and falling
    // passes the end of stage 1. Only the exact tick belongs to stage 2.
    let disorder = "[Van]\nStage1=10\nStage2=5\nStage3=15\nRateDown=1";
    let mut sim = range(disorder);
    assert_eq!(
        damage(&mut sim, GROUND, 15),
        runs(&[(1, 10), (2, 1), (3, 4)])
    );
    rest(&mut sim, 9);
    assert_eq!(dial(&sim), (6, 3));
    rest(&mut sim, 1);
    assert_eq!(dial(&sim), (5, 2));
    rest(&mut sim, 1);
    assert_eq!(dial(&sim), (4, 1));
    let mut sim = range(&format!("{disorder}\nRateUp=4"));
    assert_eq!(damage(&mut sim, GROUND, 5), runs(&[(1, 3), (3, 2)]));
    // A last stage below the others stops the timer before they end.
    let mut sim = range("[Van]\nStage3=10");
    assert_eq!(damage(&mut sim, GROUND, 40), runs(&[(1, 10), (2, 30)]));
}

#[test]
fn a_stage_without_a_usable_end_is_never_reached() {
    for end in ["", "-1", "x", "2147483648", "9223372036854775807"] {
        let mut sim = range(&format!("[Van]\nStage2={end}"));
        assert_eq!(
            damage(&mut sim, GROUND, 30),
            runs(&[(1, 10), (3, 20)]),
            "{end}"
        );
        let mut sim = range(&format!("[Van]\nStage3={end}"));
        damage(&mut sim, GROUND, 40);
        assert_eq!(dial(&sim), (20, 2), "{end}");
    }
    // With no stage or numbered weapon left it fires its first weapon.
    for patch in [
        "WeaponStages=0",
        "WeaponCount=0",
        "IsGattling=no",
        "Gunner=yes",
    ] {
        let mut sim = range(&format!("[Van]\n{patch}"));
        assert!(!sim.spins_gattlings(), "{patch}");
        assert_eq!(damage(&mut sim, GROUND, 30), runs(&[(1, 30)]), "{patch}");
    }
}

#[test]
fn hostile_rates_stay_within_the_last_stage() {
    let most = "9223372036854775807";
    let least = "-9223372036854775808";
    let mut sim = range(&format!("[Van]\nRateUp={most}\nRateDown={most}"));
    assert_eq!(damage(&mut sim, GROUND, 3), [1, 3, 3]);
    rest(&mut sim, 1);
    assert_eq!(dial(&sim), (0, 1));
    // Negative rates turn the timer round. It never leaves its range.
    let mut sim = range(&format!("[Van]\nRateUp={least}\nRateDown=-1"));
    assert_eq!(dial(&sim), (1, 1));
    rest(&mut sim, 20);
    assert_eq!(dial(&sim), (21, 3));
    rest(&mut sim, 40);
    assert_eq!(dial(&sim), (30, 3));
    assert_eq!(damage(&mut sim, GROUND, 2), [3, 1]);
    let mut sim = range("[Van]\nRateUp=0");
    assert_eq!(damage(&mut sim, GROUND, 30), runs(&[(1, 30)]));
    let huge = "2147483647";
    let mut sim = range(&format!(
        "[Van]\nStage1={huge}\nStage2={huge}\nStage3={huge}\nRateUp={huge}"
    ));
    // Ends that are equal take a tick each.
    assert_eq!(damage(&mut sim, GROUND, 4), [1, 2, 3, 3]);
}

#[test]
fn a_save_from_before_the_stages_keeps_every_byte_and_its_first_weapon() {
    let (mut old, rules, kinds) = bare("");
    old.configure_blasts(&kinds, &rules);
    old.configure_elite_weapons(&kinds, &rules);
    people(&mut old, &rules);
    // The same match from a type that asks for no stages.
    let mut plain = range("[Van]\nIsGattling=no");
    let bytes = old.save_bytes().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("gattling") && !text.contains("spin"));
    assert_eq!(bytes, plain.save_bytes().unwrap());
    let mut old = Sim::from_save_bytes(&bytes).unwrap();
    assert!(!old.spins_gattlings());
    assert_eq!(old.save_bytes().unwrap(), bytes);
    assert_eq!(old.state_hash(), plain.state_hash());
    assert_eq!(damage(&mut old, GROUND, 60), [1; 60]);
    assert_eq!(damage(&mut old, AIR, 60), [11; 60]);
    damage(&mut plain, GROUND, 60);
    damage(&mut plain, AIR, 60);
    assert_eq!(old.state_hash(), plain.state_hash());
    let new = range("");
    assert!(new.spins_gattlings());
    assert_ne!(new.state_hash(), plain.state_hash());
    // Setup is identified without the table, as older matches were.
    let print = |sim: &Sim| sim.setup_fingerprint_bytes().unwrap();
    let mut spun = range("");
    damage(&mut spun, GROUND, 12);
    let mut still = spun.clone();
    still.units[0].spin = None;
    assert_eq!(print(&new), print(&range("[Van]\nIsGattling=no")));
    assert_eq!(print(&spun), print(&still));
    assert_ne!(spun.state_hash(), still.state_hash());
}

#[test]
fn the_table_and_timer_all_count_towards_the_hash() {
    let mut base = range("");
    damage(&mut base, GROUND, 12);
    let table = |f: fn(&mut Gattling)| {
        let mut sim = base.clone();
        f(sim.gattlings.0.get_mut(&0).unwrap());
        sim
    };
    let timer = |f: fn(&mut Spin)| {
        let mut sim = base.clone();
        f(sim.units[0].spin.as_mut().unwrap());
        sim
    };
    for (i, other) in [
        table(|g| g.rate_up += 1),
        table(|g| g.rate_down += 1),
        table(|g| g.stages[0].end += 1),
        table(|g| g.stages[1].elite_end += 1),
        table(|g| g.stages[2].slot += 2),
        table(|g| g.weapons.get_mut(&3).unwrap().damage += 1),
        timer(|s| s.timer += 1),
        timer(|s| s.stage += 1),
    ]
    .iter()
    .enumerate()
    {
        assert_ne!(other.state_hash(), base.state_hash(), "{i}");
    }
}

#[test]
fn a_save_with_a_broken_table_or_timer_is_refused() {
    let mut base = range(ELITE);
    damage(&mut base, GROUND, 12);
    let bytes = base.save_bytes().unwrap();
    let load = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        f(&mut json);
        let mut out = bytes[..12].to_vec();
        out.extend(serde_json::to_vec(&json).unwrap());
        Sim::from_save_bytes(&out)
    };
    assert!(load(&|_| {}).is_ok());
    let set = |path: &'static str, value: serde_json::Value| {
        load(&move |json| *json.pointer_mut(path).unwrap() = value.clone())
    };
    use serde_json::json;
    for (path, value) in [
        ("/units/0/spin/timer", json!(31)),
        ("/units/0/spin/timer", json!(-1)),
        ("/units/0/spin/timer", json!(4_000_000_000_u64)),
        ("/units/0/spin/stage", json!(3)),
        ("/units/0/spin/stage", json!(256)),
        ("/units/0/spin", json!({"timer": 0, "stage": 0})),
        ("/units/0/spin", json!({"timer": 1, "stage": 0, "more": 1})),
        ("/units/0/kind", json!(1)),
        ("/gattlings/0/stages", json!([])),
        ("/gattlings/0/weapons", json!({})),
        ("/gattlings/0/stages/0/end", json!(-1)),
        ("/gattlings/0/stages/0/elite_end", json!(-1)),
        ("/gattlings/0/stages/0/slot", json!(1)),
        ("/gattlings/0/stages/1/slot", json!(0)),
        ("/gattlings/0/stages/2/slot", json!(12)),
        ("/gattlings/0/weapons/0/damage", json!(-5)),
        ("/gattlings/0/weapons/0/rof_ticks", json!(0)),
        ("/elites/weapons/0/4/damage", json!(-5)),
        ("/gattlings", json!({})),
    ] {
        assert!(set(path, value.clone()).is_err(), "{path} {value}");
    }
    // A weapon in a slot no stage uses.
    assert!(load(&|json| {
        let w = json["gattlings"]["0"]["weapons"]["0"].clone();
        json["gattlings"]["0"]["weapons"]["9"] = w;
    })
    .is_err());
    // An idle target can carry no timer of its own.
    assert!(load(&|json| json["units"][1]["spin"] = json!({"timer": 1, "stage": 0})).is_err());
}
