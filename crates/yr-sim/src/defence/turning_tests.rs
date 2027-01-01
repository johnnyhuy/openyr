//! A gun at (9, 9) turns towards targets around it. North is heading 0 and
//! a gun that has never fired points there.
use super::*;
use crate::{terrain::Loco, Command, EngineerAction, Fix, Role, TerrainGrid, OWNER_ENEMY};
use yr_formats::IniFile;

const RULES: &str =
    "[BuildingTypes]\n0=Gun\n1=Plant\n[InfantryTypes]\n0=Worker\n[Worker]\nEngineer=yes\n\
    [Gun]\nPrimary=Round\nPowered=yes\nCapturable=yes\nROT=10\n[Plant]\n\
    [Round]\nDamage=10\nROF=20\nRange=10\nProjectile=Shot\nWarhead=Hit\n\
    [Shot]\nInviso=yes\nAA=yes\nAG=yes\n\
    [Hit]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

const NORTH: (i32, i32) = (9, 5);
const EAST: (i32, i32) = (13, 9);
const SOUTH: (i32, i32) = (9, 13);
const WEST: (i32, i32) = (5, 9);

fn place(kind: u16, x: u16, y: u16, owner: u8, power: i64) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    }
}

fn configured(patch: &str, owner: u8, turns: bool) -> Sim {
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse(patch));
    let rules = Rules::load(&ini, &IniFile::default());
    let kinds = ["Gun", "Plant", "Target", "Worker"].map(str::to_owned);
    let mut s = Sim::new(5);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.configure_gattlings(&kinds, &rules);
    s.configure_defence_gattlings(&kinds, &rules);
    if turns {
        s.configure_defence_turns(&kinds, &rules);
    }
    s.configure_engineers(&kinds, &rules);
    s.step(&[place(0, 8, 8, owner, -50), place(1, 1, 1, owner, 50)]);
    s.drain_events();
    s
}

fn turning(patch: &str) -> Sim {
    configured(patch, OWNER_PLAYER, true)
}

/// Step a restored copy beside the original, so every tick is also a save.
fn step(s: &mut Sim, commands: &[Command]) -> Vec<u32> {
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
        .into_iter()
        .filter_map(|e| match e {
            Event::Fired {
                shooter: 1, target, ..
            } => Some(target),
            _ => None,
        })
        .collect()
}

fn spawn_raw((x, y): (i32, i32), speed: i32, loco: Loco, s: &Sim, owner: u8) -> [Command; 2] {
    [
        Command::Spawn {
            kind: 2,
            x: Fix::from_raw(x),
            y: Fix::from_raw(y),
            loco,
            speed: Fix::from_raw(speed),
            hp: 1_000_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: s.next_id_peek(),
            owner,
        },
    ]
}

fn spawn(s: &Sim, (x, y): (i32, i32), owner: u8) -> [Command; 2] {
    spawn_raw((x * 256, y * 256), 0, Loco::Track, s, owner)
}

fn heading(s: &Sim) -> u8 {
    s.defence_facing(1).unwrap_or(0)
}

/// Heading and shots at the end of each tick, starting with the tick on
/// which the target appears.
fn trace(s: &mut Sim, first: &[Command], ticks: usize) -> Vec<(u8, usize)> {
    (0..ticks)
        .map(|n| {
            let fired = step(s, if n == 0 { first } else { &[] });
            (heading(s), fired.len())
        })
        .collect()
}

#[test]
fn a_gun_fires_on_the_tick_it_points_at_the_target() {
    // ROT 10 is 8 units a tick, and the gun fires within 4 units. By hand,
    // the first shot is on tick (turn - 4) / 8 rounded up, and at least 1.
    for (from, target, fires, shot_at) in [
        (0, NORTH, 1, 0),
        (0, EAST, 8, 64),
        (0, SOUTH, 16, 128),
        (0, WEST, 8, 192),
        // Across zero in both directions, a turn of 80 units.
        (208, (11, 7), 10, 32),
        (16, WEST, 10, 192),
        (128, WEST, 8, 192),
        (128, NORTH, 16, 0),
    ] {
        let mut s = turning("");
        s.defences.active.insert(
            1,
            Battery {
                facing: from,
                ..Default::default()
            },
        );
        let foe = spawn(&s, target, OWNER_ENEMY);
        let log = trace(&mut s, &foe, 20);
        let first = log.iter().position(|(_, shots)| *shots > 0).unwrap();
        assert_eq!((first + 1, log[first].0), (fires, shot_at), "{from}");
        let goal = crate::native::facing(target.0 - 9, target.1 - 9);
        // It turns one step a tick, and goes on to the exact bearing.
        let mut expected = from;
        for (tick, (at, _)) in log.iter().enumerate() {
            expected = crate::aim::heading_step(expected, goal, 8);
            assert_eq!(*at, expected, "{from} tick {}", tick + 1);
        }
    }
}

#[test]
fn a_turn_of_one_unit_does_not_delay_the_shot() {
    let mut s = turning("[Gun]\nROT=1");
    // 16 across and 1000 up is one unit clockwise of north.
    let foe = spawn_raw(
        (9 * 256 + 16, 9 * 256 - 1000),
        0,
        Loco::Track,
        &s,
        OWNER_ENEMY,
    );
    assert_eq!(trace(&mut s, &foe, 2), [(1, 1), (1, 0)]);
}

#[test]
fn a_slow_gun_takes_its_time_and_a_gun_without_a_rate_points_at_once() {
    // ROT 1 is one unit a tick. A quarter turn less the 4 units is 60.
    let mut s = turning("[Gun]\nROT=1");
    let foe = spawn(&s, EAST, OWNER_ENEMY);
    let log = trace(&mut s, &foe, 64);
    assert_eq!(log.iter().position(|(_, n)| *n > 0), Some(59));
    assert_eq!((log[59].0, log[63].0), (60, 64));
    for patch in [
        "[Gun]\nROT=0",
        "[Gun]\nROT=-3",
        "[Gun]\nROT=256",
        "[Gun]\nROT=x",
        "[Gun]\nTurret=no",
    ] {
        let mut s = turning(patch);
        assert!(!s.turns_defences(), "{patch}");
        let foe = spawn(&s, SOUTH, OWNER_ENEMY);
        assert_eq!(trace(&mut s, &foe, 1), [(128, 1)], "{patch}");
    }
    // A structure that does not say so has a turret.
    assert!(turning("").turns_defences());
    assert!(turning("[Gun]\nTurret=yes").turns_defences());
}

#[test]
fn the_reload_goes_on_while_the_gun_turns() {
    let mut s = turning("");
    let (north, south) = (s.next_id_peek(), s.next_id_peek() + 1);
    let foe = spawn(&s, NORTH, OWNER_ENEMY);
    assert_eq!(step(&mut s, &foe), [north]);
    // The first target goes and a second appears behind the gun. The half
    // turn needs 16 ticks of the 20, so the reload decides.
    let mut change = spawn(&s, SOUTH, OWNER_ENEMY).to_vec();
    change.push(Command::Destroy { id: north });
    let log = trace(&mut s, &change, 20);
    let shot = log.iter().position(|(_, n)| *n > 0);
    assert_eq!(shot, Some(19));
    assert_eq!(log[0].0, 8);
    assert_eq!(log[14].0, 120);
    assert_eq!(log[19].0, 128);
    assert!(s.units().iter().any(|u| u.id == south));
    // With a reload of 5 the turn decides.
    let mut s = turning("[Round]\nROF=5");
    let foe = spawn(&s, NORTH, OWNER_ENEMY);
    step(&mut s, &foe);
    let mut change = spawn(&s, SOUTH, OWNER_ENEMY).to_vec();
    change.push(Command::Destroy { id: north });
    let log = trace(&mut s, &change, 21);
    let shots: Vec<_> = (log.iter().enumerate())
        .filter(|(_, (_, n))| *n > 0)
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(shots, [16, 21]);
}

#[test]
fn the_nearest_target_wins_even_behind_the_gun() {
    let mut s = turning("");
    let ahead = s.next_id_peek();
    let foes = spawn(&s, (9, 4), OWNER_ENEMY);
    s.step(&foes);
    s.drain_events();
    s.defences.active.clear();
    let behind = s.next_id_peek();
    let foes = spawn(&s, SOUTH, OWNER_ENEMY);
    let mut fired = step(&mut s, &foes);
    for _ in 0..15 {
        fired.extend(step(&mut s, &[]));
    }
    assert_eq!(fired, [behind]);
    // An order sends it back round to the other one.
    fired = step(
        &mut s,
        &[Command::Attack {
            id: 1,
            target: ahead,
        }],
    );
    for _ in 0..19 {
        fired.extend(step(&mut s, &[]));
    }
    assert_eq!(fired, [ahead]);
    assert_eq!(s.defence_attack_order(1), Some(ahead));
}

#[test]
fn an_order_given_during_a_turn_turns_the_gun_from_where_it_is() {
    let mut s = turning("");
    let foes = [
        spawn(&s, EAST, OWNER_ENEMY),
        spawn_raw((4 * 256, 9 * 256), 0, Loco::Track, &s, OWNER_ENEMY),
    ];
    let (east, west) = (s.next_id_peek(), s.next_id_peek() + 1);
    let mut commands = foes.concat();
    commands.push(Command::AssignOwner {
        id: west,
        owner: OWNER_ENEMY,
    });
    for _ in 0..3 {
        assert!(step(&mut s, &commands).is_empty());
        commands.clear();
    }
    assert_eq!(heading(&s), 24);
    let order = Command::Attack {
        id: 1,
        target: west,
    };
    let mut fired = step(&mut s, &[order]);
    assert_eq!(heading(&s), 16);
    for _ in 0..10 {
        fired.extend(step(&mut s, &[]));
    }
    // 24 to 192 is 88 units the short way, so 11 ticks from the order.
    assert_eq!(fired, [west]);
    assert_eq!(heading(&s), 192);
    assert_ne!(east, west);
}

#[test]
fn a_gun_follows_a_target_that_moves_during_the_turn() {
    let mut s = turning("[Gun]\nROT=5\n[Round]\nROF=6");
    // It drives south along x = 13 from the north-east corner.
    let foe = spawn_raw((13 * 256, 5 * 256), 40, Loco::Track, &s, OWNER_ENEMY);
    let id = s.next_id_peek();
    let mut commands = foe.to_vec();
    commands.push(Command::Move {
        id,
        x: Fix::from_int(13),
        y: Fix::from_int(14),
    });
    let mut last = 0;
    let mut shots = 0;
    for tick in 1..=50 {
        let fired = step(&mut s, &commands);
        commands.clear();
        let (x, y) = s.target_pos(id).unwrap();
        let nine = Fix::from_int(9);
        let bearing = crate::native::facing((x - nine).raw(), (y - nine).raw());
        assert_eq!(heading(&s), crate::aim::heading_step(last, bearing, 5));
        if !fired.is_empty() {
            shots += 1;
            assert!(crate::aim::on_target(heading(&s), bearing), "tick {tick}");
        }
        last = heading(&s);
    }
    assert!(last > 64, "it ended up south of the gun: {last}");
    assert!(shots >= 7, "{shots}");
}

#[test]
fn a_gun_stays_where_it_was_when_its_target_goes() {
    for end in ["dies", "leaves", "joins"] {
        let mut s = turning("");
        let id = s.next_id_peek();
        let foe = spawn(&s, EAST, OWNER_ENEMY);
        trace(&mut s, &foe, 3);
        assert_eq!(heading(&s), 24);
        let gone = match end {
            "dies" => Command::Destroy { id },
            "leaves" => Command::Remove { id },
            _ => Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
        };
        assert_eq!(trace(&mut s, &[gone], 30), vec![(24, 0); 30], "{end}");
        // The next target is taken up from there. 24 to 128 is 104 units.
        let foe = spawn(&s, SOUTH, OWNER_ENEMY);
        let log = trace(&mut s, &foe, 13);
        assert_eq!(log[12], (128, 1), "{end}");
        assert!(log[..12].iter().all(|(_, n)| *n == 0));
    }
}

#[test]
fn an_order_whose_target_goes_during_the_turn_gives_way_to_the_nearest() {
    let mut s = turning("");
    let (far, near) = (s.next_id_peek(), s.next_id_peek() + 1);
    let mut commands = spawn_raw((9 * 256, 15 * 256), 0, Loco::Track, &s, OWNER_ENEMY).to_vec();
    commands.extend(spawn(&s, WEST, OWNER_ENEMY));
    commands.push(Command::AssignOwner {
        id: near,
        owner: OWNER_ENEMY,
    });
    commands.push(Command::Attack { id: 1, target: far });
    trace(&mut s, &commands, 4);
    // The order counts from the next tick, because the target was not there.
    step(&mut s, &[Command::Attack { id: 1, target: far }]);
    assert_eq!(s.defence_attack_order(1), Some(far));
    let mut fired = step(&mut s, &[Command::Destroy { id: far }]);
    for _ in 0..12 {
        fired.extend(step(&mut s, &[]));
    }
    assert_eq!(fired, [near]);
    assert_eq!(s.defence_attack_order(1), None);
}

#[test]
fn losing_power_stops_the_gun_where_it_is() {
    let mut s = turning("");
    let foe = spawn(&s, SOUTH, OWNER_ENEMY);
    trace(&mut s, &foe, 5);
    assert_eq!(heading(&s), 40);
    let off = trace(&mut s, &[Command::Destroy { id: 2 }], 25);
    assert_eq!(off, vec![(40, 0); 25]);
    // 40 to 128 is 88 units, eleven more ticks.
    let plant = place(1, 1, 1, OWNER_PLAYER, 50);
    let log = trace(&mut s, &[plant], 11);
    assert_eq!(log[10], (128, 1));
    assert!(log[..10].iter().all(|(_, n)| *n == 0));
    // A reload goes on without power and the turn does not.
    step(&mut s, &[]);
    assert_eq!(heading(&s), 128);
    let mut change = spawn(&s, NORTH, OWNER_ENEMY).to_vec();
    let north = s.next_id_peek();
    change.push(Command::Destroy { id: 3 });
    change.push(Command::Destroy {
        id: s.buildings().last().unwrap().id,
    });
    trace(&mut s, &change, 25);
    assert_eq!(heading(&s), 128);
    let plant = place(1, 1, 1, OWNER_PLAYER, 50);
    let log = trace(&mut s, &[plant], 16);
    assert_eq!(log[15], (0, 1));
    assert!(s.units().iter().any(|u| u.id == north));
}

#[test]
fn a_captured_gun_keeps_its_heading_and_turns_for_the_new_owner() {
    for turns in [true, false] {
        let mut s = configured("", OWNER_ENEMY, turns);
        step(&mut s, &[place(1, 20, 1, OWNER_PLAYER, 100)]);
        let mine = s.next_id_peek();
        let foe = spawn(&s, SOUTH, OWNER_PLAYER);
        trace(&mut s, &foe, 5);
        assert_eq!(heading(&s), if turns { 40 } else { 128 });
        let engineer = s.next_id_peek();
        let mut commands = vec![
            Command::Spawn {
                kind: 3,
                x: Fix::from_raw(7 * 256 + 128),
                y: Fix::from_raw(8 * 256 + 128),
                loco: Loco::Foot,
                speed: Fix::from_raw(128),
                hp: 90,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: engineer,
                owner: OWNER_PLAYER,
            },
        ];
        // The engineer stands nearer than the target, so take it out of the
        // gun's reach by capturing on the next tick.
        step(&mut s, &commands);
        commands.clear();
        let before = heading(&s);
        step(
            &mut s,
            &[Command::Engineer {
                id: engineer,
                building: 1,
                action: EngineerAction::Capture,
            }],
        );
        for _ in 0..4 {
            if s.buildings()[0].owner == OWNER_PLAYER {
                break;
            }
            step(&mut s, &[]);
        }
        assert_eq!(s.buildings()[0].owner, OWNER_PLAYER);
        if turns {
            // The gun does not jump, whatever it did in the last ticks.
            let moved = heading(&s).wrapping_sub(before);
            let moved = moved.min(moved.wrapping_neg());
            assert!(moved <= 5 * 8, "{before} to {}", heading(&s));
            assert_ne!(heading(&s), 0);
        } else {
            // Older matches forget the gun.
            assert_eq!(s.defence_facing(1), None);
        }
        let from = heading(&s);
        // Its last target is a friend now, and the new one is north.
        let state = s.defences.active.get(&1).copied().unwrap_or_default();
        assert_eq!((state.order, state.remaining), (None, 0));
        let mut foe = spawn(&s, NORTH, OWNER_ENEMY).to_vec();
        foe.push(Command::Remove { id: mine });
        step(&mut s, &foe);
        let expected = crate::aim::heading_step(from, 0, if turns { 8 } else { 0 });
        assert_eq!(heading(&s), expected);
    }
}

#[test]
fn a_captured_gun_loses_its_orders_and_reload() {
    let mut s = turning("");
    let target = s.next_id_peek();
    let mut foe = spawn(&s, EAST, OWNER_ENEMY).to_vec();
    foe.push(Command::Attack { id: 1, target });
    // It fires on tick 8 and then reloads for 20.
    assert_eq!(trace(&mut s, &foe, 10)[7], (64, 1));
    let state = s.defences.active[&1];
    assert!(state.order.is_some() && state.remaining > 10);
    s.defences.capture(1, 0);
    let state = s.defences.active[&1];
    assert_eq!((state.facing, state.order, state.remaining), (64, None, 0));
    // So the next owner's first shot does not wait for the old reload.
    assert_eq!(trace(&mut s, &[], 1), [(64, 1)]);
}

#[test]
fn a_burst_goes_on_once_it_has_begun() {
    // ROT 8 is 6 units a tick, so the gun stands at 60 on tick 10.
    let patch = "[Gun]\nROT=8\n[Round]\nBurst=3\nSpeed=64\n[Shot]\nInviso=no\n";
    let mut s = turning(patch);
    let foe = spawn(&s, EAST, OWNER_ENEMY);
    let log = trace(&mut s, &foe, 27);
    let shots: Vec<_> = (log.iter().enumerate())
        .filter(|(_, (_, n))| *n > 0)
        .map(|(i, (at, _))| (i + 1, *at))
        .collect();
    // The gun is still turning the last units while the second round leaves.
    assert_eq!(shots, [(10, 60), (11, 64), (12, 64)]);
    // The other rounds go to the same target, even when a nearer one
    // appears behind the gun.
    let mut s = turning(patch);
    let east = s.next_id_peek();
    let foe = spawn(&s, EAST, OWNER_ENEMY);
    let mut fired = Vec::new();
    for n in 0..10 {
        fired.extend(step(&mut s, if n == 0 { &foe } else { &[] }));
    }
    let near = spawn(&s, (6, 9), OWNER_ENEMY);
    fired.extend(step(&mut s, &near));
    fired.extend(step(&mut s, &[]));
    assert_eq!(fired, [east; 3]);
}

#[test]
fn a_burst_does_not_wait_for_a_gun_that_falls_behind() {
    // ROT 1 is one unit a tick. The gun already points south.
    let mut s = turning("[Gun]\nROT=1\n[Round]\nBurst=3\nSpeed=64\n[Shot]\nInviso=no\n");
    let state = Battery {
        facing: 128,
        ..Default::default()
    };
    s.defences.active.insert(1, state);
    let id = s.next_id_peek();
    let foe = spawn_raw((9 * 256, 11 * 256), 256, Loco::Fly, &s, OWNER_ENEMY);
    assert_eq!(trace(&mut s, &foe, 1), [(128, 1)]);
    // Two cells away it leaves west at a cell a tick, about 21 units.
    let west = [Command::Move {
        id,
        x: Fix::ZERO,
        y: Fix::from_int(11),
    }];
    let log = trace(&mut s, &west, 3);
    assert_eq!(log, [(129, 1), (130, 1), (131, 0)]);
    let (x, y) = s.target_pos(id).unwrap();
    let nine = Fix::from_int(9);
    let bearing = crate::native::facing((x - nine).raw(), (y - nine).raw());
    assert!(bearing > 150, "{bearing}");
}

const STAGES: &str = "[Gun]\nPrimary=\nIsGattling=yes\nWeaponCount=2\nWeapon1=Round\n\
    Weapon2=Round\nWeaponStages=2\nStage1=3\nStage2=30\nRateUp=1\nRateDown=2\n";

#[test]
fn the_stages_rise_while_the_gun_turns() {
    let mut s = turning(STAGES);
    assert!(s.spins_defence_gattlings() && s.turns_defences());
    let foe = spawn(&s, SOUTH, OWNER_ENEMY);
    let mut commands = foe.to_vec();
    for tick in 1..=30 {
        let fired = step(&mut s, &commands);
        commands.clear();
        assert_eq!(!fired.is_empty(), tick == 16, "tick {tick}");
        let spin = s.spin_of(1).unwrap();
        assert_eq!(spin.timer(), tick, "tick {tick}");
        assert_eq!(heading(&s), (tick * 8).min(128) as u8);
    }
}

#[test]
fn a_target_on_top_of_the_gun_is_shot_at_without_a_turn() {
    let mut s = turning("");
    s.defences.active.insert(
        1,
        Battery {
            facing: 90,
            ..Default::default()
        },
    );
    let foe = spawn_raw((9 * 256, 9 * 256), 0, Loco::Fly, &s, OWNER_ENEMY);
    assert_eq!(trace(&mut s, &foe, 2), [(90, 1), (90, 0)]);
}

#[test]
fn a_computer_gun_turns_in_the_same_way() {
    let mut s = configured("", OWNER_ENEMY, true);
    let foe = spawn(&s, WEST, OWNER_PLAYER);
    let log = trace(&mut s, &foe, 8);
    assert_eq!(log[7], (192, 1));
    assert!(log[..7].iter().all(|(_, n)| *n == 0));
}

#[test]
fn an_older_match_has_no_rates_and_points_at_once() {
    let mut old = configured("", OWNER_PLAYER, false);
    let new = turning("");
    assert!(!old.turns_defences() && new.turns_defences());
    assert_ne!(old.state_hash(), new.state_hash());
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        new.setup_fingerprint_bytes().unwrap()
    );
    let foe = spawn(&old, SOUTH, OWNER_ENEMY);
    assert_eq!(trace(&mut old, &foe, 3), [(128, 1), (128, 0), (128, 0)]);
    // The same match on c65e7091, the commit before guns turned.
    assert_eq!(old.state_hash(), 0x9459_9ba6_97bc_1877);
    assert_eq!(old.save_bytes().unwrap().len(), 95_138);
    let text = String::from_utf8(old.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(!text.contains("\"rot\""));
    let text = String::from_utf8(new.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(text.contains("\"rot\":10"));
}

#[test]
fn hostile_turn_rates_and_headings_are_refused() {
    let mut s = turning("");
    let foe = spawn(&s, SOUTH, OWNER_ENEMY);
    trace(&mut s, &foe, 3);
    let bytes = s.save_bytes().unwrap();
    let text = String::from_utf8(bytes[12..].to_vec()).unwrap();
    assert!(text.contains("\"facing\":24"));
    for (from, to) in [
        ("\"rot\":10", "\"rot\":256"),
        ("\"rot\":10", "\"rot\":-1"),
        ("\"rot\":10", "\"rot\":null"),
        ("\"facing\":24", "\"facing\":256"),
        ("\"facing\":24", "\"facing\":-1"),
    ] {
        let edited = text.replacen(from, to, 1);
        assert_ne!(edited, text);
        let mut hostile = bytes[..12].to_vec();
        hostile.extend(edited.into_bytes());
        assert!(Sim::from_save_bytes(&hostile).is_err(), "{to}");
    }
    let mut changed = s.clone();
    changed.defences.guns.get_mut(&0).unwrap().rot = 11;
    assert_ne!(changed.state_hash(), s.state_hash());
    let mut legacy = Sim::new_with_legacy_kernels(1);
    legacy.defences = s.defences.clone();
    legacy.defences.active.clear();
    legacy.target_rules = s.target_rules.clone();
    assert!(legacy.save_bytes().is_err());
    legacy.defences.guns.get_mut(&0).unwrap().rot = 0;
    assert!(legacy.save_bytes().is_ok());
}

#[test]
fn hostile_kept_targets_are_refused() {
    let mut s = turning("");
    let foe = spawn(&s, SOUTH, OWNER_ENEMY);
    trace(&mut s, &foe, 3);
    let text = String::from_utf8(s.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(text.contains("\"aim\":3"));
    let with = |change: &dyn Fn(&mut Sim)| {
        let mut changed = s.clone();
        change(&mut changed);
        assert_ne!(changed.state_hash(), s.state_hash());
        changed.save_bytes().is_ok()
    };
    fn gun(s: &mut Sim) -> &mut Battery {
        s.defences.active.get_mut(&1).unwrap()
    }
    // Any earlier object could have been the target, dead or alive.
    assert!(with(&|s| gun(s).aim = Some(2)));
    assert!(with(&|s| gun(s).aim = None));
    assert!(!with(&|s| gun(s).aim = Some(0)));
    assert!(!with(&|s| gun(s).aim = Some(1)));
    assert!(!with(&|s| gun(s).aim = Some(4)));
    assert!(!with(&|s| gun(s).order = Some(3)));
    assert!(!with(&|s| s.defences.guns.get_mut(&0).unwrap().rot = 0));
    // An order replaces the kept target at once, and so does its end.
    let mut ordered = s.clone();
    ordered.defences.order(1, 3);
    assert_eq!(gun(&mut ordered).aim, None);
    assert!(ordered.save_bytes().is_ok());
    let mut stopped = s.clone();
    stopped.stop_defence_attack(1);
    assert_eq!(gun(&mut stopped).aim, None);
    // A gun between two rounds of a burst has nothing left to choose.
    let mut burst = turning("[Gun]\nROT=10\n[Round]\nBurst=3\nSpeed=64\n[Shot]\nInviso=no\n");
    let foe = spawn(&burst, NORTH, OWNER_ENEMY);
    trace(&mut burst, &foe, 1);
    assert!(gun(&mut burst).pending.is_some() && burst.save_bytes().is_ok());
    gun(&mut burst).aim = Some(3);
    assert!(burst.save_bytes().is_err());
    // A gun that waits for nothing leaves no trace in the save.
    let mut quiet = configured("[Gun]\nROT=0", OWNER_PLAYER, true);
    let foe = spawn(&quiet, SOUTH, OWNER_ENEMY);
    trace(&mut quiet, &foe, 3);
    let text = String::from_utf8(quiet.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(!text.contains("\"aim\""));
}

/// Shots at a vehicle that drives past from east to west, `gap` cells south
/// of the gun at the closest. The gun starts out pointing at `from`.
fn drive_past(rot: u8, speed: i32, gap: i32, from: u8) -> usize {
    let mut s = turning(&format!("[Gun]\nROT={rot}\n[Round]\nROF=8"));
    s.defences.active.insert(
        1,
        Battery {
            facing: from,
            ..Default::default()
        },
    );
    let y = (9 + gap) * 256;
    let id = s.next_id_peek();
    let mut commands = spawn_raw((21 * 256, y), speed, Loco::Fly, &s, OWNER_ENEMY).to_vec();
    commands.push(Command::Move {
        id,
        x: Fix::from_raw(0),
        y: Fix::from_raw(y),
    });
    let mut shots = 0;
    while !commands.is_empty() || s.units()[0].target.is_some() {
        s.step(&commands);
        commands.clear();
        let at = heading(&s);
        for event in s.drain_events() {
            if matches!(event, Event::Fired { .. }) {
                let (x, y) = s.target_pos(id).unwrap();
                let nine = Fix::from_int(9);
                let bearing = crate::native::facing((x - nine).raw(), (y - nine).raw());
                assert!(crate::aim::on_target(at, bearing));
                shots += 1;
            }
        }
    }
    shots
}

#[test]
fn a_slow_gun_still_fires_at_a_vehicle_that_drives_past() {
    // 29 and 41 leptons a tick are Speed 7 and 10 on open ground.
    for (speed, gap, from) in [
        (29, 2, 64),
        (29, 6, 64),
        (41, 2, 64),
        (41, 6, 64),
        (41, 6, 192),
    ] {
        let slow = drive_past(1, speed, gap, from);
        let quick = drive_past(10, speed, gap, from);
        assert!(0 < slow && slow < quick, "{speed} {gap}: {slow} {quick}");
    }
    // One that points the wrong way can miss the whole pass.
    assert_eq!(drive_past(1, 41, 2, 0), 0);
    assert!(drive_past(10, 41, 2, 0) > 0);
}

/// Two targets east and west take turns at being the nearest.
fn swap(first: u32, tick: usize, period: usize) -> Vec<Command> {
    let near = (tick / period % 2) as u32;
    (0..2)
        .map(|n| {
            let away = if n == near { 5 } else { 8 };
            Command::Move {
                id: first + n,
                x: Fix::from_int(if n == 0 { 9 - away } else { 9 + away }),
                y: Fix::from_int(9),
            }
        })
        .collect()
}

#[test]
fn a_gun_keeps_its_target_until_it_has_fired_at_it() {
    let mut s = turning("[Gun]\nROT=1");
    // A target due south is the nearest at first. One due east comes closer
    // from the fourth tick on.
    let (south, east) = (s.next_id_peek(), s.next_id_peek() + 1);
    let foe = spawn(&s, SOUTH, OWNER_ENEMY);
    assert_eq!(trace(&mut s, &foe, 3), [(1, 0), (2, 0), (3, 0)]);
    let foe = spawn(&s, (12, 9), OWNER_ENEMY);
    // It needs 124 of the 128 units, and 121 are left.
    let log = trace(&mut s, &foe, 121);
    assert_eq!(log[119], (123, 0));
    assert_eq!(log[120], (124, 1));
    assert_eq!(s.defences.active[&1].remaining, 20);
    // Now it chooses again, and 124 to 64 is 60 units back.
    let log: Vec<_> = (0..60).map(|_| step(&mut s, &[])).collect();
    assert_eq!(heading(&s), 68 - 4);
    let first = log.iter().position(|fired| !fired.is_empty());
    assert_eq!((first, &log[first.unwrap()]), (Some(55), &vec![east]));
    assert_ne!(south, east);
}

#[test]
fn a_kept_target_is_given_up_when_the_gun_cannot_hit_it() {
    // Every way out starts with a gun that has turned 3 ticks to the south,
    // while another target is nearer in the east.
    let rules = "[Gun]\nROT=5\n[Round]\nMinimumRange=2\nRange=6";
    for end in ["dies", "goes", "joins", "far", "near", "hidden", "order"] {
        let mut s = turning(rules);
        let (south, east) = (s.next_id_peek(), s.next_id_peek() + 1);
        let foe = spawn_raw((9 * 256, 14 * 256), 256 * 8, Loco::Fly, &s, OWNER_ENEMY);
        trace(&mut s, &foe, 2);
        let foe = spawn(&s, EAST, OWNER_ENEMY);
        trace(&mut s, &foe, 1);
        assert_eq!((heading(&s), s.defences.active[&1].aim), (15, Some(south)));
        let go = |y| Command::Move {
            id: south,
            x: Fix::from_int(9),
            y: Fix::from_int(y),
        };
        if end == "hidden" {
            s.enable_exploration(vec![4; 4]);
        }
        let command = match end {
            "dies" => vec![Command::Destroy { id: south }],
            "goes" => vec![Command::Remove { id: south }],
            "joins" => vec![Command::AssignOwner {
                id: south,
                owner: OWNER_PLAYER,
            }],
            "far" => vec![go(22)],
            "near" => vec![go(10)],
            "hidden" => vec![],
            _ => vec![Command::Attack {
                id: 1,
                target: east,
            }],
        };
        let mut log = trace(&mut s, &command, 1);
        while s.units()[0].target.is_some() && s.units()[0].id == south && log.len() < 9 {
            log.extend(trace(&mut s, &[], 1));
        }
        let aim = s.defences.active[&1].aim;
        let expected = (end != "order").then_some(east);
        assert_eq!(aim, expected, "{end} {log:?}");
        let fired = (0..12).flat_map(|_| step(&mut s, &[])).next();
        assert_eq!(fired, Some(east), "{end}");
    }
}

#[test]
fn targets_that_trade_places_do_not_stop_the_gun() {
    for (rot, limit) in [(1, 260), (5, 60), (10, 45)] {
        for period in [2, 5, 20, 60] {
            let mut s = turning(&format!("[Gun]\nROT={rot}"));
            let first = s.next_id_peek();
            let mut commands = Vec::new();
            for (n, at) in [(4, 9), (17, 9)].into_iter().enumerate() {
                let at = (at.0 * 256, at.1 * 256);
                let [spawn, _] = spawn_raw(at, 5_120, Loco::Fly, &s, OWNER_ENEMY);
                commands.push(spawn);
                commands.push(Command::AssignOwner {
                    id: first + n as u32,
                    owner: OWNER_ENEMY,
                });
            }
            let mut last = 0;
            for tick in 0..1_200 {
                if tick > 0 {
                    commands = swap(first, tick, period);
                }
                s.step(&commands);
                if (s.drain_events().iter()).any(|e| matches!(e, Event::Fired { shooter: 1, .. })) {
                    last = tick;
                }
                let wait = tick - last;
                assert!(wait <= limit, "ROT {rot} period {period} waited {wait}");
            }
        }
    }
}

/// Shots in 12 runs of 1,200 ticks at vehicles that drive about within 8
/// cells of the gun.
fn shots_at_a_crowd(rot: u8, reload: u32, crowd: u32) -> usize {
    let mut shots = 0;
    for seed in 0..12u32 {
        let mut s = turning(&format!("[Gun]\nROT={rot}\n[Round]\nROF={reload}"));
        let mut noise = seed * 7_919 + 1;
        let mut cell = || loop {
            let mut next = || {
                noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (noise >> 16) as i32 % 17 - 8
            };
            let (x, y) = (next(), next());
            if (4..=64).contains(&(x * x + y * y)) {
                return (9 + x.max(-8), 9 + y.max(-8));
            }
        };
        let first = s.next_id_peek();
        for id in first..first + crowd {
            let (x, y) = cell();
            let [spawn, _] = spawn_raw((x * 256, y * 256), 179, Loco::Track, &s, OWNER_ENEMY);
            let owner = OWNER_ENEMY;
            s.step(&[spawn, Command::AssignOwner { id, owner }]);
        }
        s.drain_events();
        for tick in 0..1_200 {
            let commands: Vec<_> = (first..first + crowd)
                .filter(|id| (tick + id * 13) % 60 == 0)
                .map(|id| {
                    let (x, y) = cell();
                    let (x, y) = (Fix::from_int(x), Fix::from_int(y));
                    Command::Move { id, x, y }
                })
                .collect();
            s.step(&commands);
            shots += (s.drain_events().iter())
                .filter(|e| matches!(e, Event::Fired { shooter: 1, .. }))
                .count();
        }
    }
    shots
}

/// The table in `docs/formats/rules.md`.
#[test]
fn more_targets_do_not_mean_fewer_shots() {
    for (rot, reload) in [(1, 120), (8, 40), (10, 26)] {
        let counts = [1, 2, 4, 8, 16].map(|crowd| shots_at_a_crowd(rot, reload, crowd));
        let still = shots_at_a_crowd(0, reload, 1);
        println!("ROT {rot} reload {reload}: {counts:?}, without turning {still}");
        // The slowest gun has a longer way to its next target than to one it
        // already follows. For the others the reload is long enough.
        let share = if rot == 1 { 85 } else { 98 };
        let least = *counts.iter().min().unwrap();
        assert!(least * 100 >= counts[0] * share, "ROT {rot}: {counts:?}");
        assert!(least <= still);
    }
}
