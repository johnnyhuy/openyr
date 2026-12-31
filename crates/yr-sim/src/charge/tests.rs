use super::*;
use crate::{
    ai::{AttackTeam, SkirmishAi},
    terrain::Loco,
    veterancy::Rank,
    Command, Event, Fix, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER,
};
use yr_formats::IniFile;

const RULES: &str = "\
[General]
VeteranRatio=3.0
VeteranCap=2
[VehicleTypes]
0=SREF
1=Target
2=Ally
[SREF]
Cost=1200
Strength=150
Turret=yes
WeaponCount=1
Weapon1=Comet
EliteWeapon1=SuperComet
IsChargeTurret=true
[Target]
Cost=100000
Strength=1000
[Ally]
Cost=100
Strength=1000
[Comet]
Damage=100
ROF=100
Range=10
Projectile=LargeCometP
Speed=40
Report=PrismTankAttack
Warhead=CometWH
IsLaser=true
[SuperComet]
Damage=150
ROF=100
Range=10
Projectile=SuperCometP
Speed=10
Report=PrismTankAttack
Warhead=CometWH
IsLaser=true
[LargeCometP]
Inviso=yes
Image=none
[SuperCometP]
Inviso=yes
Image=none
[CometWH]
Verses=100%,100%,100%,75%,50%,50%,200%,200%,200%,100%,100%
";

const SREF: u16 = 0;
const TARGET: u16 = 1;
const ALLY: u16 = 2;

fn rules_with(extra: &str) -> (Rules, Vec<String>) {
    let mut ini = IniFile::parse(RULES);
    if !extra.is_empty() {
        ini.merge_from(&IniFile::parse(extra));
    }
    let rules = Rules::load(&ini, &IniFile::default());
    let kinds = ["SREF", "Target", "Ally"]
        .into_iter()
        .map(str::to_string)
        .collect();
    (rules, kinds)
}

fn configured(extra: &str) -> Sim {
    let (rules, kinds) = rules_with(extra);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 40, 24));
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_charge_turrets(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    sim
}

struct Unit {
    kind: u16,
    x: i32,
    y: i32,
    owner: u8,
    hp: i64,
}

fn spawn_all(sim: &mut Sim, units: &[Unit]) -> (Vec<u32>, Vec<Event>) {
    let mut commands = Vec::new();
    let mut ids = Vec::new();
    for (id, unit) in (sim.next_id_peek()..).zip(units) {
        commands.push(Command::Spawn {
            kind: unit.kind,
            x: Fix::from_int(unit.x),
            y: Fix::from_int(unit.y),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: unit.hp,
            armor: 0,
            weapon: None,
        });
        commands.push(Command::AssignOwner {
            id,
            owner: unit.owner,
        });
        ids.push(id);
    }
    sim.step(&commands);
    (ids, sim.drain_events())
}

fn hp(sim: &Sim, id: u32) -> i64 {
    sim.units().iter().find(|u| u.id == id).unwrap().hp
}

fn fired(events: &[Event]) -> Vec<(u32, u32, Option<u8>, bool)> {
    events
        .iter()
        .filter_map(|event| match *event {
            Event::Fired {
                shooter,
                target,
                mode,
                secondary,
                elite,
                follow_up,
            } => {
                assert!(!secondary && !follow_up, "unexpected shot shape: {event:?}");
                Some((shooter, target, mode, elite))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn comet_damage_reload_and_the_tenth_cell_follow_the_weapon() {
    let mut sim = configured("");
    let (ids, events) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 15,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
        ],
    );
    let (tank, target) = (ids[0], ids[1]);
    assert_eq!(fired(&events), [(tank, target, Some(0), false)]);
    assert_eq!(hp(&sim, target), 900, "one Comet hit of 100");
    assert!(
        sim.projectiles().is_empty(),
        "the invisible laser hits at once"
    );
    let mut shots = vec![sim.tick()];
    for _ in 0..205 {
        sim.step(&[]);
        let events = sim.drain_events();
        if !events.is_empty() {
            assert_eq!(fired(&events), [(tank, target, Some(0), false)]);
            shots.push(sim.tick());
        }
        assert!(sim.projectiles().is_empty());
    }
    assert_eq!(shots.len(), 3, "tick {}, {shots:?}", sim.tick());
    assert_eq!(
        shots.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>(),
        [100, 100],
        "ROF=100 ticks"
    );
    assert_eq!(hp(&sim, target), 700);

    // The inclusive tenth cell fires; the eleventh does not.
    for (offset, expected) in [(Fix::ZERO, 1), (Fix::from_int(1), 0)] {
        let mut sim = configured("");
        let commands = vec![
            Command::Spawn {
                kind: SREF,
                x: Fix::from_int(5),
                y: Fix::from_int(5),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 150,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::Spawn {
                kind: TARGET,
                x: Fix::from_int(15) + offset,
                y: Fix::from_int(5),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 1000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
        ];
        sim.step(&commands);
        let mut count = fired(&sim.drain_events()).len();
        for _ in 0..5 {
            sim.step(&[]);
            count += fired(&sim.drain_events()).len();
        }
        assert_eq!(count, expected, "offset {offset:?}");
    }
}

#[test]
fn an_idle_tank_and_an_order_both_fire_weapon_one() {
    let mut sim = configured("");
    let (ids, events) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 13,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
        ],
    );
    assert_eq!(fired(&events), [(ids[0], ids[1], Some(0), false)]);

    let mut sim = configured("");
    let (ids, _) = spawn_all(
        &mut sim,
        &[Unit {
            kind: SREF,
            x: 5,
            y: 5,
            owner: OWNER_PLAYER,
            hp: 150,
        }],
    );
    let (tank, target) = (ids[0], sim.next_id_peek());
    sim.drain_events();
    sim.step(&[
        Command::Spawn {
            kind: TARGET,
            x: Fix::from_int(13),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: tank, target },
    ]);
    assert_eq!(fired(&sim.drain_events()), [(tank, target, Some(0), false)]);
    assert_eq!(hp(&sim, target), 900);

    // Attack-move also engages with the charge turret weapon.
    let mut sim = configured("");
    let (ids, _) = spawn_all(
        &mut sim,
        &[Unit {
            kind: SREF,
            x: 5,
            y: 5,
            owner: OWNER_PLAYER,
            hp: 150,
        }],
    );
    let (tank, target) = (ids[0], sim.next_id_peek());
    sim.drain_events();
    sim.step(&[
        Command::Spawn {
            kind: TARGET,
            x: Fix::from_int(13),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
        Command::AttackMove {
            id: tank,
            x: Fix::from_int(14),
            y: Fix::from_int(5),
        },
    ]);
    let mut shots = fired(&sim.drain_events());
    for _ in 0..5 {
        if !shots.is_empty() {
            break;
        }
        sim.step(&[]);
        shots = fired(&sim.drain_events());
    }
    assert_eq!(shots, [(tank, target, Some(0), false)]);
}

#[test]
fn a_team_member_attacks_with_weapon_one() {
    let mut sim = configured("");
    let (ids, _) = spawn_all(
        &mut sim,
        &[Unit {
            kind: SREF,
            x: 5,
            y: 5,
            owner: OWNER_ENEMY,
            hp: 150,
        }],
    );
    let tank = ids[0];
    sim.drain_events();
    let team = AttackTeam::try_new(&[(SREF, 1)], 1, &[(0, 1)], &[], 6).unwrap();
    let mut ai = SkirmishAi::new(OWNER_ENEMY, OWNER_PLAYER, Vec::new());
    ai.set_attack_team(team);
    sim.set_ai(Some(ai));
    sim.tick = 30;
    let target = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TARGET,
            x: Fix::from_int(13),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_PLAYER,
        },
    ]);
    let events = sim.drain_events();
    assert_eq!(
        sim.ai_players()[0].attack_team().unwrap().member_ids(),
        &[tank]
    );
    assert_eq!(fired(&events), [(tank, target, Some(0), false)]);
    assert_eq!(hp(&sim, target), 900);
}

#[test]
fn a_computer_sends_its_spare_prism_tanks_to_attack() {
    for armed in [true, false] {
        let mut sim = configured("");
        if !armed {
            sim.charge_turrets = Default::default();
        }
        let vehicle = |kind, x, speed| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::from_raw(speed),
            hp: 1000,
            armor: 0,
            weapon: None,
        };
        let owner = |id, owner| Command::AssignOwner { id, owner };
        sim.step(&[
            vehicle(SREF, 5, 40),
            owner(1, OWNER_ENEMY),
            vehicle(TARGET, 35, 0),
            owner(2, OWNER_PLAYER),
        ]);
        // A computer without a base sends everything that can fight.
        sim.set_ai(Some(SkirmishAi::new(OWNER_ENEMY, OWNER_PLAYER, Vec::new())));
        for _ in 0..90 {
            sim.step(&[]);
        }
        let x = sim.units().iter().find(|u| u.id == 1).unwrap().x;
        assert_eq!(x > Fix::from_int(6), armed, "armed {armed} x {x:?}");
    }
}

#[test]
fn an_elite_fires_supercomet_and_a_promotion_changes_the_next_shot() {
    let mut sim = configured("");
    let (ids, _) = spawn_all(
        &mut sim,
        &[Unit {
            kind: SREF,
            x: 5,
            y: 5,
            owner: OWNER_PLAYER,
            hp: 150,
        }],
    );
    let tank = ids[0];
    let kind = sim.units[0].kind;
    sim.units[0].experience = sim.veterancy.limit(kind);
    assert_eq!(sim.rank(&sim.units[0]), Rank::Elite);
    let weapon = sim.unit_weapon(&sim.units[0]).unwrap();
    assert_eq!(
        (weapon.damage, weapon.rof_ticks, weapon.range),
        (150, 100, Fix::from_int(10))
    );
    let (ids, events) = spawn_all(
        &mut sim,
        &[Unit {
            kind: TARGET,
            x: 15,
            y: 5,
            owner: OWNER_ENEMY,
            hp: 1000,
        }],
    );
    assert_eq!(fired(&events), [(tank, ids[0], Some(0), true)]);
    assert_eq!(hp(&sim, ids[0]), 850, "SuperComet deals 150");

    // A promotion earned by the first shot takes effect on the next one.
    let mut sim = configured("");
    let (ids, events) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 12,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 100,
            },
        ],
    );
    let (tank, first) = (ids[0], ids[1]);
    let first_tick = sim.tick();
    assert_eq!(fired(&events), [(tank, first, Some(0), false)]);
    assert!(!sim.units().iter().any(|u| u.id == first));
    assert_eq!(sim.rank(&sim.units[0]), Rank::Elite);
    let (ids2, _) = spawn_all(
        &mut sim,
        &[Unit {
            kind: TARGET,
            x: 12,
            y: 5,
            owner: OWNER_ENEMY,
            hp: 1000,
        }],
    );
    let second = ids2[0];
    let mut shot = None;
    for _ in 0..120 {
        sim.step(&[]);
        let events = sim.drain_events();
        if let Some(shot_now) = fired(&events).into_iter().next() {
            shot = Some((sim.tick(), shot_now));
            break;
        }
    }
    let (tick, shot_now) = shot.expect("the next shot fires after the reload");
    assert_eq!(
        tick - first_tick,
        100,
        "the shot that earned the rank keeps the wait"
    );
    assert_eq!(shot_now, (tank, second, Some(0), true));
    assert_eq!(hp(&sim, second), 850);
}

#[test]
fn rank_bonuses_raise_the_damage_and_shorten_the_elite_reload() {
    let extra = "\
[General]
VeteranCombat=1.1
VeteranROF=0.6
[SREF]
VeteranAbilities=FIREPOWER
EliteAbilities=FIREPOWER,ROF
";
    let (rules, kinds) = rules_with(extra);
    for (rank, damage, reload) in [
        (Rank::Rookie, 100, 100),
        (Rank::Veteran, 110, 100),
        (Rank::Elite, 165, 60),
    ] {
        let mut sim = configured(extra);
        sim.configure_rank_bonuses(&kinds, &rules);
        spawn_all(
            &mut sim,
            &[Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            }],
        );
        sim.units[0].experience = match rank {
            Rank::Rookie => 0,
            Rank::Veteran => sim.veterancy.limit(SREF) / 2 + 1,
            Rank::Elite => sim.veterancy.limit(SREF),
        };
        assert_eq!(sim.rank(&sim.units[0]), rank);
        let (ids, _) = spawn_all(
            &mut sim,
            &[Unit {
                kind: TARGET,
                x: 12,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            }],
        );
        assert_eq!(hp(&sim, ids[0]), 1000 - damage, "{rank:?}");
        for _ in 1..reload {
            sim.step(&[]);
        }
        assert_eq!(hp(&sim, ids[0]), 1000 - damage, "{rank:?}");
        sim.step(&[]);
        assert_eq!(hp(&sim, ids[0]), 1000 - 2 * damage, "{rank:?}");
    }
}

#[test]
fn unit_reload_reports_rank_bonus_and_elite_weapon_without_changing_saves() {
    let extra = "\
[General]
VeteranCombat=1.1
VeteranROF=0.6
[SREF]
VeteranAbilities=FIREPOWER
EliteAbilities=FIREPOWER,ROF
";
    let (rules, kinds) = rules_with(extra);
    let mut sim = configured(extra);
    sim.configure_rank_bonuses(&kinds, &rules);
    spawn_all(
        &mut sim,
        &[Unit {
            kind: SREF,
            x: 5,
            y: 5,
            owner: OWNER_PLAYER,
            hp: 150,
        }],
    );
    for (rank, reload) in [(Rank::Rookie, 100), (Rank::Veteran, 100), (Rank::Elite, 60)] {
        sim.units[0].experience = match rank {
            Rank::Rookie => 0,
            Rank::Veteran => sim.veterancy.limit(SREF) / 2 + 1,
            Rank::Elite => sim.veterancy.limit(SREF),
        };
        assert_eq!(sim.rank(&sim.units[0]), rank);
        assert_eq!(sim.unit_reload(&sim.units[0]), Some(reload), "{rank:?}");
    }
    let hash = sim.state_hash();
    let saved = sim.save_bytes().unwrap();
    let _ = sim.unit_reload(&sim.units[0]);
    assert_eq!(sim.state_hash(), hash);
    assert_eq!(sim.save_bytes().unwrap(), saved);

    let elite_extra = "[SuperComet]\nROF=70\n";
    let (elite_rules, elite_kinds) = rules_with(elite_extra);
    let mut elite = configured(elite_extra);
    elite.configure_rank_bonuses(&elite_kinds, &elite_rules);
    spawn_all(
        &mut elite,
        &[Unit {
            kind: SREF,
            x: 5,
            y: 5,
            owner: OWNER_PLAYER,
            hp: 150,
        }],
    );
    elite.units[0].experience = elite.veterancy.limit(SREF);
    assert_eq!(elite.rank(&elite.units[0]), Rank::Elite);
    assert_eq!(elite.unit_weapon(&elite.units[0]).unwrap().rof_ticks, 70);
    assert_eq!(elite.unit_reload(&elite.units[0]), Some(70));

    let mut promoted = configured(extra);
    promoted.configure_rank_bonuses(&kinds, &rules);
    let (ids, _) = spawn_all(
        &mut promoted,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 12,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 100,
            },
        ],
    );
    let index = promoted.units.iter().position(|u| u.id == ids[0]).unwrap();
    assert_eq!(promoted.rank(&promoted.units[index]), Rank::Elite);
    assert_eq!(promoted.units[index].cooldown, 100);
    assert_eq!(promoted.unit_reload(&promoted.units[index]), Some(60));
    assert_eq!(hp(&promoted, ids[0]), 150);
}

/// No installed type is like any of these. A gunner already chooses among the
/// numbered weapons, and buildings and infantry have weapons of their own.
#[test]
fn only_a_vehicle_that_can_hurt_something_without_a_gunner_is_armed() {
    let turret = "Cost=100\nWeaponCount=1\nWeapon1=Comet\nIsChargeTurret=yes\n";
    let text = format!(
        "{RULES}
[InfantryTypes]\n0=Foot\n[BuildingTypes]\n0=Block\n
[VehicleTypes]\n3=Plain\n4=Carrier\n5=Healer\n
[Foot]\n{turret}[Block]\n{turret}[Plain]\n{turret}
[Carrier]\n{turret}Gunner=yes\nPassengers=1\n
[Healer]\n{turret}Weapon1=Mend\n
[Mend]\nDamage=-50\nROF=100\nRange=10\nProjectile=LargeCometP\nWarhead=CometWH\n"
    );
    let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
    let kinds = ["Foot", "Block", "Plain", "Carrier", "Healer"].map(str::to_string);
    assert!(kinds
        .iter()
        .all(|id| rules.techno(id).unwrap().is_charge_turret));
    let mut sim = Sim::new(7);
    sim.configure_charge_turrets(&kinds, &rules);
    let armed: Vec<_> = (0..5)
        .filter(|&kind| sim.charge_turrets.weapon(kind).is_some())
        .collect();
    assert_eq!(armed, [2]);
}

#[test]
fn an_elite_weapon_that_heals_leaves_the_usual_one() {
    let mut sim = configured("[SuperComet]\nDamage=-50\n");
    spawn_all(
        &mut sim,
        &[Unit {
            kind: SREF,
            x: 5,
            y: 5,
            owner: OWNER_PLAYER,
            hp: 150,
        }],
    );
    sim.units[0].experience = sim.veterancy.limit(SREF);
    assert_eq!(sim.rank(&sim.units[0]), Rank::Elite);
    assert_eq!(sim.unit_weapon(&sim.units[0]).unwrap().damage, 100);
    let copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
}

#[test]
fn comet_without_spread_hits_only_the_target_and_a_travelling_variant_spreads() {
    // Installed CometWH has no CellSpread, so neighbours and allies are safe.
    let mut sim = configured("");
    let (ids, events) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 15,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
            Unit {
                kind: ALLY,
                x: 15,
                y: 6,
                owner: OWNER_PLAYER,
                hp: 1000,
            },
            Unit {
                kind: TARGET,
                x: 16,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
        ],
    );
    assert_eq!(fired(&events).len(), 1);
    assert_eq!(hp(&sim, ids[1]), 900);
    assert_eq!(hp(&sim, ids[2]), 1000, "no friendly fire without spread");
    assert_eq!(hp(&sim, ids[3]), 1000, "no splash without spread");

    // When the rules do give the warhead a spread, the numbered slot keeps
    // the profile and friendly fire follows the usual area rules.
    let extra = "[LargeCometP]\nInviso=no\nImage=Dart\n\
                 [CometWH]\nCellSpread=2\nPercentAtMax=.5\n\
                 Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";
    let mut sim = configured(extra);
    let (ids, events) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 13,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
            Unit {
                kind: ALLY,
                x: 13,
                y: 6,
                owner: OWNER_PLAYER,
                hp: 1000,
            },
            Unit {
                kind: TARGET,
                x: 15,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
        ],
    );
    let mut seen = fired(&events);
    for _ in 0..40 {
        if hp(&sim, ids[1]) < 1000 {
            break;
        }
        sim.step(&[]);
        seen.extend(fired(&sim.drain_events()));
    }
    assert_eq!(seen, [(ids[0], ids[1], Some(0), false)]);
    assert_eq!(hp(&sim, ids[1]), 900, "direct hit");
    assert_eq!(hp(&sim, ids[2]), 925, "one cell away takes 75");
    assert_eq!(hp(&sim, ids[3]), 950, "two cells away takes 50");
}

#[test]
fn minimum_range_and_range_tables_follow_the_first_numbered_slot() {
    let mut sim = configured("[Comet]\nMinimumRange=4\n");
    let (ids, _) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 8,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
        ],
    );
    sim.drain_events();
    for _ in 0..10 {
        sim.step(&[]);
        assert!(
            fired(&sim.drain_events()).is_empty(),
            "three cells is too close"
        );
    }
    assert_eq!(hp(&sim, ids[1]), 1000);
    // The inclusive limit allows exactly four cells.
    let mut sim = configured("[Comet]\nMinimumRange=4\n");
    let (ids, events) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 9,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
        ],
    );
    assert_eq!(fired(&events), [(ids[0], ids[1], Some(0), false)]);
}

#[test]
fn every_tick_save_restores_the_same_hash_while_shots_reload() {
    let mut sim = configured("");
    let (ids, events) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 14,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
        ],
    );
    assert_eq!(fired(&events).len(), 1);
    let mut saved = sim.save_bytes().unwrap();
    assert!(String::from_utf8_lossy(&saved).contains("charge_turrets"));
    let mut shots = 1;
    for tick in 0..260u32 {
        let mut copy = Sim::from_save_bytes(&saved).unwrap_or_else(|e| panic!("tick {tick}: {e}"));
        copy.step(&[]);
        sim.step(&[]);
        shots += fired(&sim.drain_events()).len();
        copy.drain_events();
        saved = sim
            .save_bytes()
            .unwrap_or_else(|e| panic!("tick {tick}: {e}"));
        assert_eq!(copy.state_hash(), sim.state_hash(), "tick {tick}");
        assert_eq!(copy.save_bytes().unwrap(), saved, "tick {tick}");
    }
    assert!(shots >= 2, "{shots}");
    assert_eq!(hp(&sim, ids[1]), 1000 - 100 * shots as i64);
}

#[test]
fn an_older_save_keeps_its_unarmed_vehicle_bytes_and_hash() {
    let mut sim = configured("");
    // An older match saved no charge table, no SREF elite table and no
    // weapon on the tank.
    sim.charge_turrets = Default::default();
    sim.elites = Default::default();
    let (ids, _) = spawn_all(
        &mut sim,
        &[
            Unit {
                kind: SREF,
                x: 5,
                y: 5,
                owner: OWNER_PLAYER,
                hp: 150,
            },
            Unit {
                kind: TARGET,
                x: 12,
                y: 5,
                owner: OWNER_ENEMY,
                hp: 1000,
            },
        ],
    );
    let bytes = sim.save_bytes().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("charge_turrets"));
    let hash = sim.state_hash();
    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(restored.save_bytes().unwrap(), bytes);
    assert_eq!(restored.state_hash(), hash);
    assert_eq!(restored.unit_weapon(&restored.units[0]), None);
    for _ in 0..150 {
        restored.step(&[]);
        assert!(fired(&restored.drain_events()).is_empty());
    }
    assert_eq!(hp(&restored, ids[1]), 1000);

    // The setup fingerprint ignores the new table; the state hash includes it.
    let with_table = configured("");
    let mut without = configured("");
    without.charge_turrets = Default::default();
    without.elites = Default::default();
    assert!(with_table.arms_charge_turrets());
    assert!(!without.arms_charge_turrets());
    assert_eq!(
        with_table.setup_fingerprint_bytes().unwrap(),
        without.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(with_table.state_hash(), without.state_hash());
    assert!(String::from_utf8_lossy(&with_table.save_bytes().unwrap()).contains("charge_turrets"));
    assert!(!String::from_utf8_lossy(&without.save_bytes().unwrap()).contains("charge_turrets"));
}

#[test]
fn a_changed_charge_table_changes_the_hash_and_a_damaged_one_is_refused() {
    let mut sim = configured("");
    let _ = spawn_all(
        &mut sim,
        &[Unit {
            kind: SREF,
            x: 5,
            y: 5,
            owner: OWNER_PLAYER,
            hp: 150,
        }],
    );
    let bytes = sim.save_bytes().unwrap();
    let header = bytes[..12].to_vec();
    let original: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    assert!(original["charge_turrets"]["0"].is_object());
    let hash = sim.state_hash();
    let encode = |value: &serde_json::Value| {
        let mut out = header.clone();
        out.extend(serde_json::to_vec(value).unwrap());
        out
    };
    for edit in [
        |j: &mut serde_json::Value| j["charge_turrets"]["0"]["damage"] = 101.into(),
        |j: &mut serde_json::Value| j["charge_turrets"]["0"]["rof_ticks"] = 90.into(),
    ] {
        let mut json = original.clone();
        edit(&mut json);
        let loaded = Sim::from_save_bytes(&encode(&json)).unwrap();
        assert_ne!(loaded.state_hash(), hash);
        assert!(loaded.save_bytes().is_ok());
    }
    type Damage = fn(&mut serde_json::Value);
    let damaged: [(&str, Damage); 12] = [
        ("healing weapon", |j| {
            j["charge_turrets"]["0"]["damage"] = (-50).into();
        }),
        ("healing elite weapon", |j| {
            j["elites"]["weapons"]["0"]["0"]["damage"] = (-50).into();
        }),
        ("zero damage", |j| {
            j["charge_turrets"]["0"]["damage"] = 0.into();
        }),
        ("zero reload", |j| {
            j["charge_turrets"]["0"]["rof_ticks"] = 0.into();
        }),
        ("zero range", |j| {
            j["charge_turrets"]["0"]["range"] = 0.into();
        }),
        ("negative speed", |j| {
            j["charge_turrets"]["0"]["projectile_speed"] = (-1).into();
        }),
        ("range past limit", |j| {
            j["charge_turrets"]["0"]["range"] = i32::MAX.into();
        }),
        ("damage past limit", |j| {
            j["charge_turrets"]["0"]["damage"] = i64::MAX.into();
        }),
        ("missing field", |j| {
            j["charge_turrets"]["0"]
                .as_object_mut()
                .unwrap()
                .remove("rof_ticks");
        }),
        ("unknown field", |j| {
            j["charge_turrets"]["0"]["extra"] = 1.into();
        }),
        ("wrong shape", |j| {
            j["charge_turrets"] = serde_json::json!([]);
        }),
        ("bad slot key", |j| {
            j["charge_turrets"]["x"] = j["charge_turrets"]["0"].clone();
        }),
    ];
    for (name, edit) in damaged {
        let mut json = original.clone();
        edit(&mut json);
        assert!(Sim::from_save_bytes(&encode(&json)).is_err(), "{name}");
    }
    // A save that keeps the Prism Tank's elite slot must keep the charge
    // table that lets that numbered slot be validated.
    let mut json = original.clone();
    assert!(json.get("charge_turrets").is_some());
    assert!(json.get("elites").is_some());
    json.as_object_mut().unwrap().remove("charge_turrets");
    assert!(Sim::from_save_bytes(&encode(&json)).is_err());
}
