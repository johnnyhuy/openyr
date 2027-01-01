//! Yuri Clones, Yuri Prime, the Master Mind and the Psychic Tower take the
//! minds of their enemies in a new match (#964).
use super::{infantry::build_infantry, *};

/// An enemy of this type without a gun, this many cells from that unit.
fn enemy(s: &mut Session, near: u32, id: &str, distance: i32) -> u32 {
    let (x, y) = beside(s, near, distance);
    enemy_at(s, id, (x, y))
}

pub(super) fn enemy_at(s: &mut Session, id: &str, (x, y): (Fix, Fix)) -> u32 {
    let unit = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let (loco, hp, armor) = match id {
        "INIT" => (Loco::Foot, 100, 0),
        // The Slave Miner beside the barracks shoots at it all the time.
        "YURI" => (Loco::Foot, 10_000, 0),
        _ => (Loco::Track, 300, 5),
    };
    s.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco,
            speed: Fix::from_raw(20),
            hp,
            armor,
            weapon: None,
        },
        Command::AssignOwner {
            id: unit,
            owner: OWNER_ENEMY,
        },
    ]);
    unit
}

fn held(s: &Session) -> Vec<u32> {
    s.sim.mind_links().map(|l| l.victim).collect()
}

pub(super) fn run(
    s: &mut Session,
    audio: &mut AudioScene,
    orders: &[Command],
    ticks: u32,
) -> Vec<Event> {
    let mut all = Vec::new();
    for tick in 0..ticks {
        s.step(if tick == 0 { orders } else { &[] });
        let events = s.sim.drain_events();
        audio.update(s, &events);
        all.extend(events);
    }
    all
}

#[test]
fn retail_yuri_clone_is_trained_and_holds_one_mind() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let country = Country::Yuri;
    let (mut s, yuri, mut audio, capture) = build_infantry(root, country, "YURI", "NAPSIS", false);
    // The rules give the clone 12, and no sight reaches further than ten.
    let kind = usize::from(unit(&s, yuri).kind);
    assert_eq!(s.sim.exploration_sight().unwrap()[kind], 10);
    // Another clone is immune. It stays what it is while the first one waits.
    let clone = enemy(&mut s, yuri, "YURI", 1);
    run(&mut s, &mut audio, &[], 30);
    assert!(held(&s).is_empty());
    let first = enemy(&mut s, yuri, "LTNK", 3);
    run(&mut s, &mut audio, &[], 30);
    assert_eq!(held(&s), [first]);
    let tank = unit(&s, first);
    assert_eq!((tank.owner, tank.hp), (OWNER_PLAYER, 300));
    assert_eq!(unit(&s, clone).owner, OWNER_ENEMY);
    resume(root, country, &mut s);

    // The unit obeys, and an order trades it for another one.
    let (x, y) = beside(&s, first, 2);
    let from = (tank_at(&s, first), Command::Move { id: first, x, y });
    run(&mut s, &mut audio, &[from.1], 60);
    assert_ne!(tank_at(&s, first), from.0);
    let second = enemy(&mut s, yuri, "LTNK", 4);
    run(&mut s, &mut audio, &[], 250);
    assert_eq!(held(&s), [first], "it is full");
    let order = Command::Attack {
        id: yuri,
        target: second,
    };
    run(&mut s, &mut audio, &[order], 250);
    assert_eq!(held(&s), [second]);
    assert_eq!(unit(&s, first).owner, OWNER_ENEMY);

    // The wave kills soldiers and nobody else. It runs on its own.
    let soldier = enemy(&mut s, yuri, "INIT", 2);
    // The base shot at it until it was taken.
    let hp = unit(&s, second).hp;
    let order = s.deploy(yuri).unwrap();
    let events = run(&mut s, &mut audio, &[order], 12);
    assert!(events.contains(&Event::Died { id: soldier }));
    assert!(!events.contains(&Event::Died { id: clone }));
    assert_eq!(held(&s), [second]);
    assert_eq!(unit(&s, second).hp, hp);
    resume(root, country, &mut s);
    assert!(s.deploy(yuri).is_none());
    run(&mut s, &mut audio, &[], 180);
    assert!(s.deploy(yuri).is_some());

    run(&mut s, &mut audio, &[Command::Destroy { id: yuri }], 1);
    assert!(held(&s).is_empty());
    assert_eq!(unit(&s, second).owner, OWNER_ENEMY);
    assert_eq!(unit(&s, second).hp, hp);
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for cue in ["YuriMindControl", "YuriDeploy", "MindCleared"] {
        assert!(cues.contains(&format!("\t{cue}\t")), "{cue}\n{cues}");
    }
}

fn tank_at(s: &Session, id: u32) -> (Fix, Fix) {
    (unit(s, id).x, unit(s, id).y)
}

/// A building of this type on open ground near that unit.
pub(super) fn building(s: &mut Session, near: u32, id: &str, owner: u8, power: i64) -> u32 {
    let (x, y) = beside(s, near, 4);
    let grid = s.sim.terrain().unwrap();
    let (cx, cy) = (x.to_int_floor(), y.to_int_floor());
    let (x, y) = (-4..=4)
        .flat_map(|dy| (-4..=4).map(move |dx| ((cx + dx) as u16, (cy + dy) as u16)))
        .find(|&(x, y)| grid.supports_foundation(x, y, 2, 2))
        .unwrap();
    let building = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    s.step(&[Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 2,
        h: 2,
        hp: 455,
        armor: 7,
        power,
        owner,
        role: Role::Combat,
    }]);
    assert!(s.sim.buildings().iter().any(|b| b.id == building), "{id}");
    building
}

#[test]
fn retail_yuri_prime_also_takes_a_building_on_an_order() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let country = Country::Yuri;
    let (mut s, prime, mut audio, _capture) =
        build_infantry(root, country, "YURIPR", "YATECH", true);
    let power = building(&mut s, prime, "YAPOWR", OWNER_ENEMY, 100);
    let side = |s: &Session| {
        let b = s.sim.buildings().iter().find(|b| b.id == power).unwrap();
        (b.owner, b.hp)
    };
    run(&mut s, &mut audio, &[], 30);
    assert_eq!((held(&s), side(&s)), (vec![], (OWNER_ENEMY, 455)));
    let before = s.sim.power();
    let order = Command::Attack {
        id: prime,
        target: power,
    };
    run(&mut s, &mut audio, &[order], 250);
    assert_eq!((held(&s), side(&s)), (vec![power], (OWNER_PLAYER, 455)));
    assert_ne!(s.sim.power(), before);
    resume(root, country, &mut s);
    // His wave also hurts vehicles.
    let tank = enemy(&mut s, prime, "LTNK", 2);
    let order = s.deploy(prime).unwrap();
    run(&mut s, &mut audio, &[order], 12);
    let hp = unit(&s, tank).hp;
    assert!((175..230).contains(&hp), "{hp}");
    assert_eq!((held(&s), side(&s)), (vec![power], (OWNER_PLAYER, 455)));
    run(&mut s, &mut audio, &[Command::Destroy { id: prime }], 1);
    assert_eq!((held(&s), side(&s)), (vec![], (OWNER_ENEMY, 455)));
}

#[test]
fn retail_master_mind_takes_everybody_and_pays_for_more_than_three() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let country = Country::Yuri;
    let (mut s, mind) = build(root, country, "MIND", Some("YATECH"));
    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();
    for n in 1..=3 {
        enemy(&mut s, mind, "LTNK", 1 + n);
        run(&mut s, &mut audio, &[], 15);
        assert_eq!(held(&s).len(), n as usize);
    }
    let events = run(&mut s, &mut audio, &[], 200);
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::Hit { target, .. } if *target == mind)));
    // Its gun reaches six cells. One at five along both axes stands seven
    // away and is left alone.
    let far = enemy(&mut s, mind, "LTNK", 5);
    run(&mut s, &mut audio, &[], 60);
    let (a, b) = (unit(&s, mind), unit(&s, far));
    let away = |a: Fix, b: Fix| i64::from((a - b).raw()).pow(2);
    assert!(away(a.x, b.x) + away(a.y, b.y) > (6i64 * 256).pow(2));
    assert!(!held(&s).contains(&far));
    enemy(&mut s, mind, "LTNK", 3);
    let mut hits = Vec::new();
    for _ in 0..200 {
        for event in run(&mut s, &mut audio, &[], 1) {
            match event {
                Event::Hit { target, damage, .. } if target == mind => {
                    hits.push((s.sim.tick(), damage));
                }
                _ => {}
            }
        }
    }
    assert_eq!(held(&s).len(), 4);
    assert!(hits.len() >= 3, "{hits:?}");
    assert!(hits.iter().all(|&(_, damage)| damage == 50), "{hits:?}");
    assert!(hits.windows(2).all(|w| w[1].0 - w[0].0 == 60), "{hits:?}");
    resume(root, country, &mut s);
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    assert!(cues.contains("\tMasterMindOverloadVoice\t"), "{cues}");
}

#[test]
fn retail_psychic_tower_holds_three_and_lets_go_without_power() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let country = Country::Yuri;
    let mut s = start(root, country);
    own(&mut s, "NAPSIS");
    let site = s.sim.buildings().last().unwrap().centre();
    let guide = enemy_at(&mut s, "YURI", site);
    let tower = building(&mut s, guide, "YAPSYT", OWNER_PLAYER, -100);
    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();
    for _ in 0..4 {
        enemy(&mut s, guide, "LTNK", 3);
        run(&mut s, &mut audio, &[], 110);
    }
    let taken = held(&s);
    assert_eq!(taken.len(), 3);
    assert!(s.sim.mind_links().all(|l| l.controller == tower));
    resume(root, country, &mut s);
    // Every source of power the player has.
    let plants: Vec<Command> = (s.sim.buildings().iter())
        .filter(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    run(&mut s, &mut audio, &plants, 2);
    assert!(held(&s).is_empty());
    assert!(taken.iter().all(|&id| unit(&s, id).owner == OWNER_ENEMY));
    run(&mut s, &mut audio, &[], 200);
    assert!(held(&s).is_empty());
}
