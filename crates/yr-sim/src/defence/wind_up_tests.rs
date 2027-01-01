//! Pre-firing wind-up (`IsAnimDelayedFire=yes` / `DelayedFireDelay=`) for base
//! defences (#1835).
use super::*;
use crate::{
    terrain::Loco, Command, EngineerAction, Fix, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Decimal;

const BASE_RULES: &str = "\
[BuildingTypes]\n0=Tower\n1=Coil\n2=Plain\n3=Plant\n\
[InfantryTypes]\n0=Trooper\n1=Worker\n\
[General]\nPrismType=Tower\nPrismSupportModifier=150%\nPrismSupportMax=8\nPrismSupportDelay=45\nPrismSupportDuration=15\nPrismSupportHeight=420\n\
[Tower]\nPrimary=PrismShot\nSecondary=PrismSupport\nPowered=yes\nCapturable=yes\n\
[Coil]\nPrimary=CoilBolt\nSecondary=OPCoilBolt\nPowered=yes\nOverpowerable=yes\nCapturable=yes\n\
[Plain]\nPrimary=GunShot\nPowered=yes\n\
[Plant]\n\
[Trooper]\nPrimary=TroopBolt\nSecondary=AssaultBolt\n\
[Worker]\nEngineer=yes\n\
[PrismShot]\nDamage=100\nROF=45\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsLaser=yes\n\
[PrismSupport]\nDamage=0\nROF=45\nRange=12\nProjectile=BeamP\nWarhead=Dummy\nIsLaser=yes\n\
[CoilBolt]\nDamage=200\nROF=80\nRange=7\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n\
[OPCoilBolt]\nDamage=300\nROF=80\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n\
[GunShot]\nDamage=50\nROF=20\nRange=8\nProjectile=BeamP\nWarhead=GunWH\n\
[TroopBolt]\nDamage=20\nROF=40\nRange=3\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n\
[AssaultBolt]\nDamage=10\nROF=25\nRange=2\nProjectile=BeamP\nWarhead=AssaultWH\nIsElectricBolt=yes\n\
[BeamP]\nInviso=yes\n\
[BeamWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[GunWH]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Dummy]\nVerses=0%,0%,0%,0%,0%,0%,0%,0%,0%,0%,0%\n\
[AssaultWH]\nElectricAssault=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

fn kinds() -> Vec<String> {
    [
        "Tower", "Coil", "Plain", "Plant", "Trooper", "Worker", "Target",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn rules_with_delay(delay: i64) -> Rules {
    let art = format!(
        "[Tower]\nIsAnimDelayedFire=yes\nDelayedFireDelay={delay}\n\
         [Coil]\nIsAnimDelayedFire=yes\nDelayedFireDelay={delay}\n\
         [Plain]\nIsAnimDelayedFire=no\nDelayedFireDelay={delay}\n"
    );
    Rules::load(&IniFile::parse(BASE_RULES), &IniFile::parse(&art))
}

fn armed(rules: &Rules, with_wind_up: bool) -> Sim {
    let kinds = kinds();
    let mut s = Sim::new(19);
    s.set_terrain(TerrainGrid::new(0, 0, 36, 32));
    s.configure_target_rules(&kinds, rules);
    s.configure_defences(&kinds, rules);
    s.configure_prism_support(&kinds, rules);
    s.configure_overpower(&kinds, rules);
    s.configure_engineers(&kinds, rules);
    if with_wind_up {
        s.configure_defence_wind_ups(&kinds, rules);
    }
    s
}

fn site(kind: u16, x: u16, y: u16, owner: u8, power: i64) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 2,
        h: 2,
        hp: 5000,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    }
}

fn enemy_with_id(id: u32, x: i32, y: i32, speed: i32) -> (u32, [Command; 2]) {
    (
        id,
        [
            Command::Spawn {
                kind: 6,
                x: Fix::from_int(x),
                y: Fix::from_int(y),
                loco: Loco::Track,
                speed: Fix::from_raw(speed),
                hp: 100_000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_ENEMY,
            },
        ],
    )
}

fn enemy_at(s: &Sim, x: i32, y: i32, speed: i32) -> (u32, [Command; 2]) {
    enemy_with_id(s.next_id_peek(), x, y, speed)
}

fn unit_hp(s: &Sim, id: u32) -> i64 {
    s.units().iter().find(|u| u.id == id).unwrap().hp
}

fn step_checked(s: &mut Sim, commands: &[Command]) -> Vec<Event> {
    let bytes = s.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), s.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    copy.step(commands);
    s.step(commands);
    assert_eq!(copy.state_hash(), s.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), s.save_bytes().unwrap());
    let events = s.drain_events();
    assert_eq!(copy.drain_events(), events);
    events
}

#[test]
fn shot_leaves_after_exact_delay_for_1_28_and_60_and_plain_building_fires_at_once() {
    for delay in [1u32, 28, 60] {
        let rules = rules_with_delay(i64::from(delay));
        for kind in [0u16, 1] {
            let mut s = armed(&rules, true);
            assert!(s.winds_up_defences());
            s.step(&[
                site(kind, 20, 8, OWNER_PLAYER, -50),
                site(3, 2, 2, OWNER_PLAYER, 1000),
            ]);
            s.drain_events();
            let (target, spawn) = enemy_at(&s, 26, 9, 0);
            let mut wind_ups = Vec::new();
            let mut shots = Vec::new();
            for tick in 0..=delay + 2 {
                let events = step_checked(&mut s, if tick == 0 { &spawn } else { &[] });
                for event in events {
                    match event {
                        Event::DefenceWindUp {
                            shooter: 1,
                            target: t,
                        } => {
                            wind_ups.push((tick, t));
                        }
                        Event::Fired {
                            shooter: 1,
                            target: t,
                            ..
                        } => {
                            shots.push((tick, t));
                        }
                        _ => {}
                    }
                }
            }
            assert_eq!(wind_ups, [(0, target)], "kind={kind} delay={delay}");
            assert_eq!(shots, [(delay, target)], "kind={kind} delay={delay}");
        }
    }
    // A building without IsAnimDelayedFire=yes (even with DelayedFireDelay=28)
    // fires immediately on tick 0 with no wind-up event.
    let rules = rules_with_delay(28);
    let mut s = armed(&rules, true);
    s.step(&[
        site(2, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let (target, spawn) = enemy_at(&s, 26, 9, 0);
    let events = step_checked(&mut s, &spawn);
    assert!(
        events
            .iter()
            .all(|e| !matches!(e, Event::DefenceWindUp { .. })),
        "no wind-up for plain building: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Fired { shooter: 1, target: t, .. } if *t == target)),
        "plain building fires on tick 0: {events:?}"
    );
}

#[test]
fn reload_counts_from_the_shot_so_a_coil_fires_every_108_ticks() {
    let rules = rules_with_delay(28);
    let mut s = armed(&rules, true);
    s.step(&[
        site(1, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let (_, spawn) = enemy_at(&s, 26, 9, 0);
    let mut wind_ups = Vec::new();
    let mut shots = Vec::new();
    for tick in 0..=260 {
        let events = step_checked(&mut s, if tick == 0 { &spawn } else { &[] });
        for e in events {
            match e {
                Event::DefenceWindUp { shooter: 1, .. } => wind_ups.push(tick),
                Event::Fired { shooter: 1, .. } => shots.push(tick),
                _ => {}
            }
        }
    }
    assert_eq!(wind_ups, [0, 108, 216]);
    assert_eq!(shots, [28, 136, 244]);
}

#[test]
fn building_keeps_its_target_during_wind_up_even_if_a_closer_enemy_arrives() {
    let rules = rules_with_delay(28);
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let (first, spawn_first) = enemy_at(&s, 28, 9, 0);
    step_checked(&mut s, &spawn_first);
    for _ in 1..10 {
        step_checked(&mut s, &[]);
    }
    // Spawn a closer enemy mid-wind-up.
    let (_closer, spawn_closer) = enemy_at(&s, 24, 9, 0);
    step_checked(&mut s, &spawn_closer);
    let mut hit_target = None;
    for _ in 11..=28 {
        for e in step_checked(&mut s, &[]) {
            if let Event::Fired {
                shooter: 1, target, ..
            } = e
            {
                hit_target = Some(target);
            }
        }
    }
    assert_eq!(hit_target, Some(first));
}

#[test]
fn losing_the_only_target_by_death_range_sight_or_allegiance_ends_wind_up_without_reload() {
    let rules = rules_with_delay(28);
    for cause in ["death", "range", "sight", "owner"] {
        let mut s = armed(&rules, true);
        if cause == "sight" {
            // Tower at (20,8) has no sight on its own; give a scout unit sight 10.
            s.enable_exploration(vec![0, 0, 0, 0, 0, 0, 10]);
        }
        s.step(&[
            site(0, 20, 8, OWNER_PLAYER, -50),
            site(3, 2, 2, OWNER_PLAYER, 1000),
        ]);
        let scout = if cause == "sight" {
            let id = s.next_id_peek();
            s.step(&[
                Command::Spawn {
                    kind: 6,
                    x: Fix::from_int(26),
                    y: Fix::from_int(9),
                    loco: Loco::Track,
                    speed: Fix::ZERO,
                    hp: 100,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
            ]);
            Some(id)
        } else {
            None
        };
        s.drain_events();
        let (target, spawn) = enemy_at(&s, 28, 9, 256);
        let events = step_checked(&mut s, &spawn);
        assert!(
            events.contains(&Event::DefenceWindUp { shooter: 1, target }),
            "{cause}"
        );
        for _ in 1..10 {
            step_checked(&mut s, &[]);
        }
        assert_eq!(s.defence_wind_up_elapsed(1), Some(9), "{cause}");
        // Remove the target from eligibility at tick 10.
        match cause {
            "death" => {
                step_checked(&mut s, &[Command::Destroy { id: target }]);
            }
            "range" => {
                step_checked(
                    &mut s,
                    &[Command::Move {
                        id: target,
                        x: Fix::from_int(34),
                        y: Fix::from_int(9),
                    }],
                );
                // Walk two ticks so it crosses the 8-cell edge (centre at 21, target > 29).
                for _ in 0..3 {
                    step_checked(&mut s, &[]);
                }
            }
            "sight" => {
                step_checked(&mut s, &[Command::Destroy { id: scout.unwrap() }]);
                // Exploration refreshes before reap_dead; the next tick drops sight.
                step_checked(&mut s, &[]);
            }
            "owner" => {
                step_checked(
                    &mut s,
                    &[Command::AssignOwner {
                        id: target,
                        owner: OWNER_PLAYER,
                    }],
                );
            }
            _ => unreachable!(),
        }
        assert_eq!(s.defence_wind_up_elapsed(1), None, "{cause} ended wind-up");
        assert!(s.defences.ready(1), "{cause} started no reload");
        // If sight was removed, restore a scout so a new enemy can be seen.
        if cause == "sight" {
            let id = s.next_id_peek();
            step_checked(
                &mut s,
                &[
                    Command::Destroy { id: target },
                    Command::Spawn {
                        kind: 6,
                        x: Fix::from_int(26),
                        y: Fix::from_int(9),
                        loco: Loco::Track,
                        speed: Fix::ZERO,
                        hp: 100,
                        armor: 0,
                        weapon: None,
                    },
                    Command::AssignOwner {
                        id,
                        owner: OWNER_PLAYER,
                    },
                ],
            );
            step_checked(&mut s, &[]);
        }
        // Next tick a new target enters and starts a full fresh 28-tick wind-up.
        let (fresh, spawn_fresh) = enemy_at(&s, 26, 9, 0);
        let start_events = step_checked(&mut s, &spawn_fresh);
        assert!(
            start_events.contains(&Event::DefenceWindUp {
                shooter: 1,
                target: fresh,
            }),
            "{cause} starts fresh wind-up"
        );
        let mut fired_at = None;
        for step in 1..=28 {
            for e in step_checked(&mut s, &[]) {
                if let Event::Fired {
                    shooter: 1,
                    target: t,
                    ..
                } = e
                {
                    fired_at = Some((step, t));
                }
            }
        }
        assert_eq!(fired_at, Some((28, fresh)), "{cause} full fresh delay");
    }
}

#[test]
fn targets_coming_and_going_cannot_silence_a_tower_while_one_stays_in_range() {
    // Target B stays in range at x=28 (dist 7). Closer Target A dances in and
    // out every 10 ticks at x=24 -> dies -> new closer target spawns. If the
    // wind-up restarted every time A disappeared, the tower would stay silent
    // forever despite B standing in range the entire time.
    let rules = rules_with_delay(28);
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let next = s.next_id_peek();
    let (steady, spawn_steady) = enemy_with_id(next, 28, 9, 0);
    let (mut decoy, spawn_decoy) = enemy_with_id(next + 1, 24, 9, 0);
    let first = step_checked(&mut s, &[spawn_steady, spawn_decoy].concat());
    assert!(first.contains(&Event::DefenceWindUp {
        shooter: 1,
        target: decoy,
    }));
    let mut shot_tick = None;
    let mut shot_target = None;
    for tick in 1..=60 {
        let mut cmds = Vec::new();
        if tick == 10 || tick == 20 {
            cmds.push(Command::Destroy { id: decoy });
        } else if tick == 11 || tick == 21 {
            let (next_decoy, spawn_next) = enemy_at(&s, 24, 9, 0);
            decoy = next_decoy;
            cmds.extend(spawn_next);
        }
        for e in step_checked(&mut s, &cmds) {
            if let Event::Fired {
                shooter: 1, target, ..
            } = e
            {
                shot_tick.get_or_insert(tick);
                shot_target.get_or_insert(target);
            }
        }
    }
    assert_eq!(
        shot_tick,
        Some(28),
        "wind-up kept running and fired at tick 28"
    );
    assert_eq!(shot_target, Some(steady));
}

#[test]
fn power_loss_sale_capture_destruction_and_stop_end_wind_up_cleanly() {
    let rules = rules_with_delay(28);

    // 1. Power loss cancels wind-up; restoring power starts a fresh 28-tick wind-up.
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 100),
    ]);
    s.drain_events();
    let (target, spawn) = enemy_at(&s, 26, 9, 0);
    step_checked(&mut s, &spawn);
    for _ in 1..10 {
        step_checked(&mut s, &[]);
    }
    assert_eq!(s.defence_wind_up_elapsed(1), Some(9));
    // Cut power by destroying the plant (id 2).
    step_checked(&mut s, &[Command::Destroy { id: 2 }]);
    assert_eq!(s.defence_wind_up_elapsed(1), None);
    for _ in 0..5 {
        let events = step_checked(&mut s, &[]);
        assert!(events.iter().all(|e| !matches!(e, Event::Fired { .. })));
    }
    // Restore power; fresh wind-up begins and fires 28 ticks later.
    let restore = step_checked(&mut s, &[site(3, 2, 2, OWNER_PLAYER, 100)]);
    assert!(restore.contains(&Event::DefenceWindUp { shooter: 1, target }));
    let mut fired_after = None;
    for step in 1..=28 {
        if step_checked(&mut s, &[])
            .iter()
            .any(|e| matches!(e, Event::Fired { shooter: 1, .. }))
        {
            fired_after = Some(step);
        }
    }
    assert_eq!(fired_after, Some(28));

    // 2. Sale during wind-up leaves clean saveable state.
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 100),
    ]);
    s.drain_events();
    let (_, spawn) = enemy_at(&s, 26, 9, 0);
    step_checked(&mut s, &spawn);
    step_checked(&mut s, &[]);
    let sold = step_checked(
        &mut s,
        &[Command::Sell {
            id: 1,
            cost: 1500,
            percent: Decimal::HALF,
        }],
    );
    assert!(sold.iter().any(|e| matches!(e, Event::Sold { id: 1, .. })));
    assert!(s.save_bytes().is_ok());

    // 3. Destruction during wind-up leaves clean saveable state.
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 100),
    ]);
    s.drain_events();
    let (_, spawn) = enemy_at(&s, 26, 9, 0);
    step_checked(&mut s, &spawn);
    step_checked(&mut s, &[Command::Destroy { id: 1 }]);
    assert!(s.save_bytes().is_ok());

    // 4. Capture during wind-up clears wind-up and leaves clean saveable state.
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_ENEMY, -50),
        site(3, 30, 2, OWNER_ENEMY, 100),
        site(3, 2, 2, OWNER_PLAYER, 100),
    ]);
    s.drain_events();
    let target = s.next_id_peek();
    step_checked(
        &mut s,
        &[
            Command::Spawn {
                kind: 6,
                x: Fix::from_int(26),
                y: Fix::from_int(9),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100_000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: target,
                owner: OWNER_PLAYER,
            },
        ],
    );
    assert_eq!(s.defence_wind_up_elapsed(1), Some(0));
    let eng = s.next_id_peek();
    step_checked(
        &mut s,
        &[
            Command::Spawn {
                kind: 5,
                x: Fix::from_int(19),
                y: Fix::from_int(9),
                loco: Loco::Foot,
                speed: Fix::from_raw(128),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: eng,
                owner: OWNER_PLAYER,
            },
            Command::Engineer {
                id: eng,
                building: 1,
                action: EngineerAction::Capture,
            },
        ],
    );
    for _ in 0..10 {
        step_checked(&mut s, &[]);
        if s.buildings()[0].owner == OWNER_PLAYER {
            break;
        }
    }
    assert_eq!(s.buildings()[0].owner, OWNER_PLAYER);
    assert_eq!(s.defence_wind_up_elapsed(1), None);
    assert!(s.save_bytes().is_ok());

    // 5. Stop during wind-up clears wind-up cleanly.
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 100),
    ]);
    s.drain_events();
    let (target, spawn) = enemy_at(&s, 26, 9, 0);
    step_checked(&mut s, &spawn);
    for _ in 1..15 {
        step_checked(&mut s, &[]);
    }
    assert_eq!(s.defence_wind_up_elapsed(1), Some(14));
    // Stop and remove the enemy on the same tick -> wind-up is cleared.
    step_checked(
        &mut s,
        &[Command::Stop { id: 1 }, Command::Destroy { id: target }],
    );
    assert_eq!(s.defence_wind_up_elapsed(1), None);
    assert!(s.save_bytes().is_ok());
}

#[test]
fn manual_attack_order_during_wind_up_keeps_elapsed_time_and_switches_target() {
    let rules = rules_with_delay(28);
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let next = s.next_id_peek();
    let (first, spawn_a) = enemy_with_id(next, 25, 9, 0);
    let (second, spawn_b) = enemy_with_id(next + 1, 27, 9, 0);
    let start = step_checked(&mut s, &[spawn_a, spawn_b].concat());
    assert!(start.contains(&Event::DefenceWindUp {
        shooter: 1,
        target: first,
    }));
    for _ in 1..12 {
        step_checked(&mut s, &[]);
    }
    // Re-order onto second target mid-wind-up; no second wind-up event, time kept.
    let reorder = step_checked(
        &mut s,
        &[Command::Attack {
            id: 1,
            target: second,
        }],
    );
    assert!(
        reorder
            .iter()
            .all(|e| !matches!(e, Event::DefenceWindUp { .. })),
        "reordering keeps existing wind-up: {reorder:?}"
    );
    let mut fired = None;
    for tick in 13..=28 {
        for e in step_checked(&mut s, &[]) {
            if let Event::Fired {
                shooter: 1, target, ..
            } = e
            {
                fired = Some((tick, target));
            }
        }
    }
    assert_eq!(fired, Some((28, second)));
}

#[test]
fn helping_towers_do_not_wind_up_winding_up_tower_may_help_and_three_towers_keep_lockstep() {
    let rules = rules_with_delay(28);

    // 1. Out-of-range helper does not wind up; lends when firing tower fires at tick 28.
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(0, 12, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let (target, spawn) = enemy_at(&s, 29, 9, 0);
    let mut helper_wind_ups = 0;
    let mut beams_at_28 = Vec::new();
    for tick in 0..=28 {
        for e in step_checked(&mut s, if tick == 0 { &spawn } else { &[] }) {
            match e {
                Event::DefenceWindUp { shooter: 2, .. } => helper_wind_ups += 1,
                Event::Fired {
                    shooter,
                    target: t,
                    secondary,
                    ..
                } if tick == 28 => beams_at_28.push((shooter, t, secondary)),
                _ => {}
            }
        }
    }
    assert_eq!(
        helper_wind_ups, 0,
        "helping tower out of range never winds up"
    );
    assert_eq!(beams_at_28, [(2, 1, true), (1, target, false)]);
    assert_eq!(unit_hp(&s, target), 100_000 - 250);

    // 2. A tower winding up for its own target may help another firing tower,
    //    then waits PrismSupportDelay (45) and restarts its own 28-tick wind-up.
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50), // id 1
        site(0, 12, 8, OWNER_PLAYER, -50), // id 2 (can reach west enemy)
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let (east, spawn_east) = enemy_at(&s, 29, 9, 0);
    step_checked(&mut s, &spawn_east); // tick 0: tower 1 starts wind-up
    for _ in 1..10 {
        step_checked(&mut s, &[]);
    }
    let (west, spawn_west) = enemy_at(&s, 5, 9, 0);
    let west_start = step_checked(&mut s, &spawn_west); // tick 10: tower 2 starts wind-up
    assert!(west_start.contains(&Event::DefenceWindUp {
        shooter: 2,
        target: west,
    }));
    for _ in 11..28 {
        step_checked(&mut s, &[]);
    }
    // Tick 28: tower 1 fires and borrows tower 2 even though tower 2 was winding up!
    let at_28 = step_checked(&mut s, &[]);
    assert!(at_28.contains(&Event::Fired {
        shooter: 2,
        target: 1,
        mode: None,
        secondary: true,
        follow_up: false,
        elite: false,
    }));
    assert_eq!(unit_hp(&s, east), 100_000 - 250);
    assert_eq!(s.defence_wind_up_elapsed(2), None, "helper wind-up cleared");
    // Remove tower 1 so tower 2 fires alone once its 45-tick support delay + 28-tick wind-up finishes.
    step_checked(&mut s, &[Command::Destroy { id: 1 }]); // tick 29
    let mut second_wind_up = None;
    let mut second_shot = None;
    for tick in 30..=110 {
        for e in step_checked(&mut s, &[]) {
            match e {
                Event::DefenceWindUp {
                    shooter: 2,
                    target: t,
                } if t == west => {
                    second_wind_up.get_or_insert(tick);
                }
                Event::Fired {
                    shooter: 2,
                    target: t,
                    secondary: false,
                    ..
                } if t == west => {
                    second_shot.get_or_insert(tick);
                }
                _ => {}
            }
        }
    }
    assert_eq!(second_wind_up, Some(28 + 45));
    assert_eq!(second_shot, Some(28 + 45 + 28));

    // 3. Three towers in reach of one target keep lockstep for five volleys in either order.
    for leader_last in [false, true] {
        let mut s = armed(&rules, true);
        let mut rows = [(20, 8), (20, 5), (20, 11)];
        if leader_last {
            rows.reverse();
        }
        let mut cmds: Vec<_> = rows
            .iter()
            .map(|&(x, y)| site(0, x, y, OWNER_PLAYER, -50))
            .collect();
        cmds.push(site(3, 2, 2, OWNER_PLAYER, 1000));
        s.step(&cmds);
        s.drain_events();
        let (target, spawn) = enemy_at(&s, 26, 9, 0);
        let mut volleys = Vec::new();
        for tick in 0..=320 {
            let before = if tick == 0 {
                100_000
            } else {
                unit_hp(&s, target)
            };
            s.step(if tick == 0 { &spawn } else { &[] });
            s.drain_events();
            let after = unit_hp(&s, target);
            if after != before {
                volleys.push((tick, before - after));
            }
        }
        assert_eq!(
            volleys,
            [28, 101, 174, 247, 320].map(|t| (t, 400)),
            "leader_last={leader_last}"
        );
    }
}

#[test]
fn coil_takes_charged_weapon_when_it_fires_not_when_wind_up_starts() {
    let rules = rules_with_delay(28);

    // 1. Starts uncharged, trooper charges mid-wind-up -> fires OPCoilBolt (300, secondary=true).
    let mut s = armed(&rules, true);
    s.step(&[
        site(1, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let (target, spawn) = enemy_at(&s, 26, 9, 0);
    step_checked(&mut s, &spawn);
    for _ in 1..15 {
        step_checked(&mut s, &[]);
    }
    let trooper = s.next_id_peek();
    step_checked(
        &mut s,
        &[
            Command::Spawn {
                kind: 4,
                x: Fix::from_int(19),
                y: Fix::from_int(9),
                loco: Loco::Foot,
                speed: Fix::ZERO,
                hp: 500,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: trooper,
                owner: OWNER_PLAYER,
            },
            Command::Attack {
                id: trooper,
                target: 1,
            },
        ],
    );
    let mut fired = None;
    for _ in 16..=28 {
        for e in step_checked(&mut s, &[]) {
            if let Event::Fired {
                shooter: 1,
                secondary,
                ..
            } = e
            {
                fired = Some(secondary);
            }
        }
    }
    assert_eq!(fired, Some(true));
    assert_eq!(unit_hp(&s, target), 100_000 - 300);

    // 2. Starts charged, trooper dies mid-wind-up -> fires normal CoilBolt (200, secondary=false).
    let mut s = armed(&rules, true);
    s.step(&[
        site(1, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    let trooper = s.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: 4,
            x: Fix::from_int(19),
            y: Fix::from_int(9),
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 500,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: trooper,
            owner: OWNER_PLAYER,
        },
        Command::Attack {
            id: trooper,
            target: 1,
        },
    ]);
    s.drain_events();
    let (target, spawn) = enemy_at(&s, 26, 9, 0);
    step_checked(&mut s, &spawn);
    for _ in 1..15 {
        step_checked(&mut s, &[]);
    }
    step_checked(&mut s, &[Command::Destroy { id: trooper }]);
    let mut fired = None;
    for _ in 16..=28 {
        for e in step_checked(&mut s, &[]) {
            if let Event::Fired {
                shooter: 1,
                secondary,
                ..
            } = e
            {
                fired = Some(secondary);
            }
        }
    }
    assert_eq!(fired, Some(false));
    assert_eq!(unit_hp(&s, target), 100_000 - 200);
}

#[test]
fn rule_off_keeps_exact_hash_bytes_and_events_and_fingerprint_ignores_wind_up() {
    let rules = rules_with_delay(28);
    let mut legacy = armed(&rules, false);
    assert!(!legacy.winds_up_defences());
    let mut armed_sim = armed(&rules, true);
    assert!(armed_sim.winds_up_defences());
    assert_eq!(
        legacy.setup_fingerprint_bytes().unwrap(),
        armed_sim.setup_fingerprint_bytes().unwrap(),
        "setup fingerprint unchanged by wind-up config"
    );
    let setup = [
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(1, 20, 12, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ];
    legacy.step(&setup);
    armed_sim.step(&setup);
    legacy.drain_events();
    armed_sim.drain_events();
    let (_, spawn) = enemy_at(&legacy, 26, 10, 0);
    // Check legacy has no wind_up field in save JSON and fires on tick 0.
    let mut legacy_copy = Sim::from_save_bytes(&legacy.save_bytes().unwrap()).unwrap();
    for tick in 0..=120 {
        let cmds = if tick == 0 { &spawn[..] } else { &[] };
        legacy.step(cmds);
        legacy_copy.step(cmds);
        let bytes = legacy.save_bytes().unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("wind_up"));
        assert_eq!(bytes, legacy_copy.save_bytes().unwrap(), "tick {tick}");
        assert_eq!(legacy.state_hash(), legacy_copy.state_hash(), "tick {tick}");
        let events = legacy.drain_events();
        assert!(events
            .iter()
            .all(|e| !matches!(e, Event::DefenceWindUp { .. })));
        assert_eq!(events, legacy_copy.drain_events(), "tick {tick}");
    }
    // Fingerprint must not depend on a running wind-up or queued DefenceWindUp event.
    armed_sim.step(&spawn);
    assert!(armed_sim.defence_wind_up_elapsed(1).is_some());
    assert!(armed_sim
        .events()
        .iter()
        .any(|e| matches!(e, Event::DefenceWindUp { .. })));
    let fp_with_running = armed_sim.setup_fingerprint_bytes().unwrap();
    let mut cleared = armed_sim.clone();
    cleared.defences.active.clear();
    cleared.drain_events();
    assert_eq!(fp_with_running, cleared.setup_fingerprint_bytes().unwrap());
}

#[test]
fn save_and_load_on_every_tick_through_power_loss_capture_sale_troopers_and_helpers() {
    let rules = rules_with_delay(10);
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),  // 1: firing prism tower
        site(0, 14, 8, OWNER_PLAYER, -50),  // 2: helping prism tower
        site(1, 20, 14, OWNER_PLAYER, -50), // 3: tesla coil
        site(0, 20, 20, OWNER_PLAYER, -50), // 4: prism tower to sell
        site(0, 20, 26, OWNER_ENEMY, -50),  // 5: enemy prism tower to capture
        site(3, 2, 2, OWNER_PLAYER, 1000),  // 6: power plant
        site(3, 30, 2, OWNER_ENEMY, 1000),  // 7: enemy plant
    ]);
    s.drain_events();
    let next = s.next_id_peek();
    let (_, spawn_prism_target) = enemy_with_id(next, 27, 9, 0);
    let (_, spawn_coil_target) = enemy_with_id(next + 1, 26, 15, 0);
    let (_, spawn_sell_target) = enemy_with_id(next + 2, 26, 21, 0);
    let cap_target = next + 3;
    let spawn_cap_target = [
        Command::Spawn {
            kind: 6,
            x: Fix::from_int(26),
            y: Fix::from_int(27),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 100_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: cap_target,
            owner: OWNER_PLAYER,
        },
    ];
    step_checked(
        &mut s,
        &[
            spawn_prism_target,
            spawn_coil_target,
            spawn_sell_target,
            spawn_cap_target,
        ]
        .concat(),
    );
    let mut trooper_id = None;
    for tick in 1..=80 {
        let mut cmds = Vec::new();
        match tick {
            4 => {
                // Spawn trooper charging coil 3 mid-wind-up.
                let id = s.next_id_peek();
                trooper_id = Some(id);
                cmds.extend([
                    Command::Spawn {
                        kind: 4,
                        x: Fix::from_int(19),
                        y: Fix::from_int(15),
                        loco: Loco::Foot,
                        speed: Fix::ZERO,
                        hp: 500,
                        armor: 0,
                        weapon: None,
                    },
                    Command::AssignOwner {
                        id,
                        owner: OWNER_PLAYER,
                    },
                    Command::Attack { id, target: 3 },
                ]);
            }
            5 => {
                // Sell tower 4 mid-wind-up.
                cmds.push(Command::Sell {
                    id: 4,
                    cost: 1500,
                    percent: Decimal::HALF,
                });
            }
            6 => {
                // Send player engineer to capture enemy tower 5 mid-wind-up.
                let eng = s.next_id_peek();
                cmds.extend([
                    Command::Spawn {
                        kind: 5,
                        x: Fix::from_int(19),
                        y: Fix::from_int(27),
                        loco: Loco::Foot,
                        speed: Fix::from_raw(128),
                        hp: 100,
                        armor: 0,
                        weapon: None,
                    },
                    Command::AssignOwner {
                        id: eng,
                        owner: OWNER_PLAYER,
                    },
                    Command::Engineer {
                        id: eng,
                        building: 5,
                        action: EngineerAction::Capture,
                    },
                ]);
            }
            15 => {
                // Cut power while towers/coils are active.
                cmds.push(Command::Destroy { id: 6 });
            }
            22 => {
                // Restore power and remove trooper.
                cmds.push(site(3, 2, 2, OWNER_PLAYER, 1000));
                if let Some(id) = trooper_id.take() {
                    cmds.push(Command::Destroy { id });
                }
            }
            _ => {}
        }
        step_checked(&mut s, &cmds);
    }
    assert!(
        s.buildings()
            .iter()
            .any(|b| b.id == 5 && b.owner == OWNER_PLAYER),
        "tower 5 was captured during the chaos scene"
    );
}

#[test]
fn hostile_wind_up_saves_are_rejected_and_wind_up_enters_state_hash() {
    let rules = rules_with_delay(28);
    let mut s = armed(&rules, true);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(3, 2, 2, OWNER_PLAYER, 1000),
    ]);
    s.drain_events();
    let (target, spawn) = enemy_at(&s, 26, 9, 0);
    s.step(&spawn);
    assert!(s.save_bytes().is_ok());

    // Hash changes with wind_up target, remaining, and gun delay.
    let base_hash = s.state_hash();
    let mut other = s.clone();
    other
        .defences
        .active
        .get_mut(&1)
        .unwrap()
        .wind_up
        .as_mut()
        .unwrap()
        .remaining -= 1;
    assert_ne!(base_hash, other.state_hash());
    let mut other = s.clone();
    other
        .defences
        .active
        .get_mut(&1)
        .unwrap()
        .wind_up
        .as_mut()
        .unwrap()
        .target = 2;
    assert_ne!(base_hash, other.state_hash());
    let mut other = s.clone();
    other.defences.guns.get_mut(&0).unwrap().wind_up = 29;
    assert_ne!(base_hash, other.state_hash());

    // Reject forged invalid states.
    for case in 0..8 {
        let mut bad = s.clone();
        match case {
            0 => {
                bad.defences
                    .active
                    .get_mut(&1)
                    .unwrap()
                    .wind_up
                    .as_mut()
                    .unwrap()
                    .remaining = 0
            }
            1 => {
                bad.defences
                    .active
                    .get_mut(&1)
                    .unwrap()
                    .wind_up
                    .as_mut()
                    .unwrap()
                    .remaining = 29
            }
            2 => bad.defences.guns.get_mut(&0).unwrap().wind_up = 0,
            3 => bad.defences.active.get_mut(&1).unwrap().remaining = 1,
            4 => {
                bad.defences
                    .active
                    .get_mut(&1)
                    .unwrap()
                    .wind_up
                    .as_mut()
                    .unwrap()
                    .target = 1
            }
            5 => {
                bad.defences
                    .active
                    .get_mut(&1)
                    .unwrap()
                    .wind_up
                    .as_mut()
                    .unwrap()
                    .target = 999
            }
            6 => bad.defences.active.get_mut(&1).unwrap().order = Some(target + 1),
            7 => bad.defences.guns.get_mut(&0).unwrap().wind_up = u32::MAX,
            _ => unreachable!(),
        }
        assert!(
            bad.validate_save().is_err(),
            "case {case} must fail validation"
        );
    }
}

#[test]
fn gattling_with_delayed_fire_spins_up_during_wind_up() {
    let rules_ini = IniFile::parse(
        "[BuildingTypes]\n0=Cannon\n1=Plant\n\
         [Cannon]\nPowered=yes\nIsGattling=yes\nWeaponCount=4\nWeaponStages=2\n\
         Weapon1=G1\nWeapon2=A1\nWeapon3=G2\nWeapon4=A2\n\
         Stage1=3\nStage2=6\nRateUp=1\nRateDown=1\n\
         [Plant]\n\
         [G1]\nDamage=10\nROF=10\nRange=8\nProjectile=Low\nWarhead=AP\n\
         [G2]\nDamage=25\nROF=10\nRange=8\nProjectile=Low\nWarhead=AP\n\
         [A1]\nDamage=10\nROF=10\nRange=8\nProjectile=High\nWarhead=AP\n\
         [A2]\nDamage=25\nROF=10\nRange=8\nProjectile=High\nWarhead=AP\n\
         [Low]\nInviso=yes\n[High]\nInviso=yes\nAA=yes\nAG=no\n\
         [AP]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
    );
    let art_ini = IniFile::parse("[Cannon]\nIsAnimDelayedFire=yes\nDelayedFireDelay=4\n");
    let rules = Rules::load(&rules_ini, &art_ini);
    let kinds = ["Cannon", "Plant", "Target"].map(str::to_owned);
    let mut s = Sim::new(23);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.configure_gattlings(&kinds, &rules);
    s.configure_defence_gattlings(&kinds, &rules);
    s.configure_defence_wind_ups(&kinds, &rules);
    s.step(&[
        site(0, 12, 8, OWNER_PLAYER, -50),
        site(1, 2, 2, OWNER_PLAYER, 200),
    ]);
    s.drain_events();
    let id = s.next_id_peek();
    let spawn = [
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(18),
            y: Fix::from_int(9),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_ENEMY,
        },
    ];
    let mut first_shot = None;
    for tick in 0..=4 {
        for e in step_checked(&mut s, if tick == 0 { &spawn } else { &[] }) {
            if let Event::Fired {
                shooter: 1, mode, ..
            } = e
            {
                first_shot = Some((tick, mode));
            }
        }
    }
    // Four ticks of wind-up at RateUp=1 pass Stage1=3, so the first shot
    // leaves at tick 4 from stage 2 (slot 2 = Weapon3 = G2).
    assert_eq!(first_shot, Some((4, Some(2))));
}
