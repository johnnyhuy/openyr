//! Saves, hashes and the repeatable draw.
use super::*;

/// A little war over the crates, with every kind turned on.
fn war(crates: bool) -> Sim {
    let mut w = World::bare(ALL, "[CrateRules]\nCrateMinimum=120\nCrateRegen=.1\n");
    if !crates {
        w.sim.crates = Crates::default();
    }
    armies(w)
}

/// The same armies in a match where crates were never configured.
fn war_without_crates() -> Sim {
    armies(World::bare_without_crates(
        ALL,
        "[CrateRules]\nCrateMinimum=120\nCrateRegen=.1\n",
    ))
}

fn armies(mut w: World) -> Sim {
    computer(&mut w.sim);
    for n in 0..8 {
        w.unit(TANK, P, 4 + n, 4);
        w.unit(RIFLE, E, 24 + n, 14);
    }
    w.sim
        .units
        .iter_mut()
        .for_each(|u| u.speed = Fix::from_raw(400));
    w.sim
}

/// Everybody drives back and forth across the map.
fn orders(sim: &Sim, tick: u64) -> Vec<Command> {
    if !tick.is_multiple_of(60) {
        return Vec::new();
    }
    let turn = (tick / 60) as i32;
    (sim.units().iter().enumerate())
        .map(|(n, u)| Command::Move {
            id: u.id,
            x: Fix::from_int((turn * 13 + n as i32 * 5) % 38 + 1),
            y: Fix::from_int((turn * 7 + n as i32 * 3) % 18 + 1),
        })
        .collect()
}

#[test]
fn a_save_on_any_tick_goes_on_to_the_same_crates() {
    let mut sim = war(true);
    let mut twin = war(true);
    let (mut found, mut seen) = (Vec::new(), BTreeSet::new());
    for tick in 0..200 {
        let orders = orders(&sim, tick);
        sim.step(&orders);
        twin.step(&orders);
        found.extend(opened(&sim.drain_events()));
        twin.drain_events();
        let bytes = sim.save_bytes().unwrap();
        let copy = Sim::from_save_bytes(&bytes).expect("every tick loads");
        assert_eq!(copy.save_bytes().unwrap(), bytes);
        assert_eq!(copy.state_hash(), twin.state_hash());
        seen.extend(sim.crates().map(|(cell, _)| cell));
        sim = copy;
    }
    assert!(found.len() > 20, "{} crates", found.len());
    assert!(seen.len() > 200, "{} places", seen.len());
    let kinds: BTreeSet<_> = found.into_iter().collect();
    assert_eq!(kinds.len(), 8, "{kinds:?}");
}

#[test]
fn a_match_without_crates_saves_and_draws_nothing_new() {
    let mut sim = war(false);
    let mut never = war_without_crates();
    let rng = sim.rng.clone();
    assert_eq!(sim.state_hash(), never.state_hash());
    for tick in 0..200 {
        let orders = orders(&sim, tick);
        sim.step(&orders);
        never.step(&orders);
        assert_eq!(sim.state_hash(), never.state_hash(), "tick {tick}");
    }
    assert_eq!(sim.rng, rng);
    assert_eq!(never.rng, rng);
    let bytes = sim.save_bytes().unwrap();
    assert_eq!(bytes, never.save_bytes().unwrap());
    let text = String::from_utf8_lossy(&bytes).into_owned();
    assert!(!text.contains("crates") && !text.contains("boosts"));
    assert_eq!(sim.crates().count(), 0);
    // Turned on, the setup still has the key of a match without.
    let (on, off) = (war(true), war(false));
    assert_eq!(
        on.setup_fingerprint_bytes().unwrap(),
        off.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(on.state_hash(), off.state_hash());
}

#[test]
fn older_rules_never_have_crates() {
    let rules = load(ALL, "");
    let mut sim = Sim::new_with_legacy_kernels(1);
    sim.set_terrain(TerrainGrid::new(0, 0, 8, 8));
    sim.configure_crates(&names(), &rules, setup(&rules));
    assert!(!sim.drops_crates());
}

#[test]
fn everything_about_crates_is_in_the_hash() {
    let mut sim = war(true);
    sim.step(&[]);
    let hash = sim.state_hash();
    let edits: [fn(&mut Sim); 22] = [
        |s| s.crates.live[0].cell = (39, 29),
        |s| s.crates.live[0].left += 1,
        |s| s.crates.live.truncate(100),
        |s| s.crates.live.swap(0, 1),
        |s| s.units[0].boosts = SPEED,
        |s| s.crates.table.as_mut().unwrap().count += 1,
        |s| s.crates.table.as_mut().unwrap().radius += 1,
        |s| s.crates.table.as_mut().unwrap().lasts[0] -= 1,
        |s| s.crates.table.as_mut().unwrap().lasts[1] += 1,
        |s| s.crates.table.as_mut().unwrap().shares[3].share += 1,
        |s| s.crates.table.as_mut().unwrap().shares[3].water = false,
        |s| s.crates.table.as_mut().unwrap().shares[3].value = Decimal::ONE,
        |s| s.crates.table.as_mut().unwrap().unit = Some(TANK),
        |s| s.crates.table.as_mut().unwrap().bailout = false,
        |s| s.crates.table.as_mut().unwrap().goodies.swap(0, 1),
        |s| s.crates.table.as_mut().unwrap().bases.clear(),
        |s| s.crates.table.as_mut().unwrap().miners.clear(),
        |s| s.crates.table.as_mut().unwrap().refineries.clear(),
        |s| s.crates.table.as_mut().unwrap().homes.clear(),
        |s| {
            let homes = &mut s.crates.table.as_mut().unwrap().homes;
            homes.get_mut(&E).unwrap().yard.as_mut().unwrap().1.hp += 1;
        },
        |s| {
            let table = s.crates.table.as_mut().unwrap();
            table.specs.get_mut(&TANK).unwrap().hp += 1;
        },
        |s| s.crates.table.as_mut().unwrap().area = Some([0, 1, 2, 3]),
    ];
    for (n, edit) in edits.into_iter().enumerate() {
        let mut other = sim.clone();
        edit(&mut other);
        assert_ne!(other.state_hash(), hash, "edit {n}");
    }
}

#[test]
fn hostile_crate_state_does_not_load() {
    let mut sim = war(true);
    sim.step(&[]);
    assert!(sim.save_bytes().is_ok());
    let edits: [fn(&mut Sim); 16] = [
        |s| s.crates.live[0].cell = s.crates.live[1].cell,
        |s| s.crates.live[0].cell = (200, 3),
        |s| s.crates.live[0].left = 0,
        |s| s.crates.live[0].left = 181,
        |s| {
            let more = (0..121).map(|n| Crate {
                cell: (n % 30, n / 30),
                left: 50,
            });
            s.crates.live = more.collect();
        },
        |s| s.crates.table = None,
        |s| s.units[0].boosts = 8,
        |s| {
            s.crates = Crates::default();
            s.units[0].boosts = ARMOR;
        },
        |s| s.crates.table.as_mut().unwrap().count = 256,
        |s| s.crates.table.as_mut().unwrap().radius = -1,
        |s| s.crates.table.as_mut().unwrap().lasts = [5, 4],
        |s| s.crates.table.as_mut().unwrap().shares[0].value = Decimal::ZERO,
        |s| s.crates.table.as_mut().unwrap().shares.swap(0, 1),
        |s| {
            let table = s.crates.table.as_mut().unwrap();
            table.shares.iter_mut().for_each(|s| s.share = 0);
        },
        |s| {
            s.crates.table.as_mut().unwrap().specs.remove(&TANK);
        },
        |s| {
            let homes = &mut s.crates.table.as_mut().unwrap().homes;
            homes.get_mut(&E).unwrap().yard.as_mut().unwrap().1.role = Role::Combat;
        },
    ];
    for (n, edit) in edits.into_iter().enumerate() {
        let mut bad = sim.clone();
        edit(&mut bad);
        assert!(bad.validate_crates().is_err(), "edit {n}");
        assert!(bad.save_bytes().is_err(), "edit {n}");
    }
}

#[test]
fn kinds_past_the_end_of_the_list_do_not_fit() {
    let sim = war(true);
    assert!(sim.crate_kinds_fit(KINDS.len()));
    assert!(!sim.crate_kinds_fit(usize::from(MILL)));
    assert!(war(false).crate_kinds_fit(0));
}
