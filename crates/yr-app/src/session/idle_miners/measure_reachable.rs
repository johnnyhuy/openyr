use crate::{
    match_config::MatchConfig,
    session::{load_with_setup, MatchRules, Session, SetupMode, StartOptions},
};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};
use yr_assets::AssetFs;
use yr_sim::{Command, Event, Role, OWNER_PLAYER};

const MAPS: [&str; 10] = [
    "EB1.MMX",
    "EB2.MMX",
    "EB4.MMX",
    "EB5.MMX",
    "INVASION.MMX",
    "AMAZON.MMX",
    "XMP23T4.MAP",
    "XMP26S6.MAP",
    "XMP30S6.MAP",
    "XMP32S8.MAP",
];
const TICKS: u32 = 9_000;

fn load(directory: &Path, map: &str, seed: u64, on: bool) -> Session {
    let mode = SetupMode {
        reachable_ore: on,
        ..MatchRules::Current.into()
    };
    let session = load_with_setup(
        || AssetFs::open(directory).map_err(|e| e.to_string()),
        map,
        seed,
        StartOptions::default(),
        MatchConfig::free_for_all(),
        mode,
        &|| false,
    )
    .unwrap()
    .session;
    assert_eq!(session.sim.uses_reachable_ore(), on, "{map}");
    session
}

/// Credits earned by the harvesters of one side, and the share of their
/// ticks that they stood still. The player has no opponent and only sends
/// its harvesters out. Otherwise two computers play beside an idle player.
fn run(directory: &Path, map: &str, seed: u64, player: bool, on: bool) -> (i64, f64) {
    let mut session = load(directory, map, seed, on);
    if player {
        session.sim.set_ai(None);
    }
    let counts = |u: &yr_sim::Unit| {
        u.role == Role::Harvester && u.hp > 0 && (u.owner == OWNER_PLAYER) == player
    };
    let ids = session.sim.units().iter().filter(|u| counts(u));
    let out: Vec<_> = ids.map(|u| Command::Harvest { id: u.id }).collect();
    let (mut earned, mut still, mut ticks) = (0, 0u64, 0u64);
    let mut before = BTreeMap::new();
    for tick in 0..TICKS {
        session.step(if player && tick == 0 { &out } else { &[] });
        let now: BTreeMap<_, _> = (session.sim.units().iter().filter(|u| counts(u)))
            .map(|u| (u.id, (u.x, u.y)))
            .collect();
        for event in session.sim.drain_events() {
            if let Event::Unloaded { id, value, .. } = event {
                earned += if now.contains_key(&id) { value } else { 0 };
            }
        }
        ticks += now.len() as u64;
        still += (now.iter().filter(|(id, at)| before.get(*id) == Some(*at))).count() as u64;
        before = now;
    }
    (earned, still as f64 / ticks.max(1) as f64)
}

#[test]
#[ignore = "measurement harness, run by hand in a release build"]
fn measure_reachable_ore_on_installed_maps() {
    let directory = crate::retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let mut jobs = Vec::new();
    for map in MAPS {
        jobs.push((map, 1, true));
        jobs.extend([1, 2, 3].map(|seed| (map, seed, false)));
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(&(map, seed, player)) =
                    jobs.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let [off, on] = [false, true].map(|on| run(&directory, map, seed, player, on));
                    println!(
                        "MEASURE {} {map} seed {seed} earned {} {} still {:.2} {:.2}",
                        if player { "player" } else { "computers" },
                        off.0,
                        on.0,
                        off.1,
                        on.1,
                    );
                }
            });
        }
    });
}

/// Kept apart from the counts above, which run side by side.
#[test]
#[ignore = "measurement harness, run by hand in a release build"]
fn time_a_tick_with_reachable_ore() {
    let directory = crate::retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    for on in [false, true] {
        let mut session = load(&directory, "EB1.MMX", 7, on);
        let (mut total, mut worst) = (0, 0);
        for _ in 0..TICKS {
            let began = Instant::now();
            session.step(&[]);
            let took = began.elapsed().as_micros();
            total += took;
            worst = worst.max(took);
            session.sim.drain_events();
        }
        let mean = total / u128::from(TICKS);
        println!("TIME EB1.MMX on={on} mean {mean} us worst {worst} us");
    }
}
