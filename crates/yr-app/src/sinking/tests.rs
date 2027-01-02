use super::*;
use crate::{session::save_tests::fresh, snapshot};
use yr_sim::{
    terrain::{Ground, Loco},
    Command, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER,
};

/// A session whose one kind sinks, on a map that is water from the second
/// column on.
fn sea() -> Session {
    let mut s = fresh("Cruiser", 100, None);
    let mut grid = TerrainGrid::new(0, 0, 8, 8);
    for (x, y) in (2..8).flat_map(|x| (0..8).map(move |y| (x, y))) {
        grid.cell_mut(x, y).unwrap().ground = Ground::Water;
    }
    s.sim.set_terrain(grid);
    s.sink_kinds = vec![true];
    s
}

/// Ship 1 of the player on water, ship 2 of the enemy on land.
fn launch(s: &mut Session) {
    let spawn = |x, loco| Command::Spawn {
        kind: 0,
        x: Fix::from_int(x) + Fix::from_raw(128),
        y: Fix::from_int(3) + Fix::from_raw(128),
        loco,
        speed: Fix::ZERO,
        hp: 100,
        armor: 0,
        weapon: None,
    };
    let own = |id, owner| Command::AssignOwner { id, owner };
    s.step(&[
        spawn(5, Loco::Ship),
        own(1, OWNER_PLAYER),
        spawn(1, Loco::Track),
        own(2, OWNER_ENEMY),
    ]);
}

fn down(s: &Session) -> Vec<(u8, u16)> {
    wrecks(s).iter().map(|(w, sunk)| (w.owner, *sunk)).collect()
}

#[test]
fn a_ship_lost_at_sea_goes_down_five_leptons_a_tick_and_is_gone_at_400() {
    let mut s = sea();
    launch(&mut s);
    assert_eq!(down(&s), []);
    s.step(&[Command::Destroy { id: 1 }, Command::Destroy { id: 2 }]);
    // The one on land explodes as before.
    let mut loaded = sea();
    for sunk in (0..400).step_by(5) {
        assert_eq!(down(&s), [(OWNER_PLAYER, sunk)]);
        let save = snapshot::encode(&s).unwrap();
        snapshot::restore(&mut loaded, &save).unwrap();
        assert_eq!(down(&loaded), down(&s));
        assert!(snapshot::encode(&loaded).unwrap() == save);
        s.step(&[]);
    }
    assert_eq!(down(&s), []);
}

#[test]
fn a_wreck_stays_out_of_the_simulation() {
    let (mut s, mut plain) = (sea(), sea());
    plain.sink_kinds = vec![false];
    for s in [&mut s, &mut plain] {
        launch(s);
        s.step(&[Command::Destroy { id: 1 }]);
    }
    assert_eq!((down(&s).len(), down(&plain).len()), (1, 0));
    assert_eq!(s.sim.state_hash(), plain.sim.state_hash());
    assert!(s.sim.units().iter().all(|u| u.id != 1));
}

#[test]
fn a_saved_wreck_has_to_lie_on_water_and_have_a_known_kind() {
    let mut s = sea();
    launch(&mut s);
    s.step(&[Command::Destroy { id: 1 }]);
    let save = snapshot::encode(&s).unwrap();
    let block = s.effect_history.encode(&s.sim).unwrap();
    let at = save.windows(block.len()).position(|b| b == block).unwrap();
    let json = std::str::from_utf8(&block).unwrap();
    let change = |from: &str, to: &str| {
        assert!(json.contains(from), "{json}");
        let altered = json.replace(from, to);
        let mut bad = save[..at - 2].to_vec();
        bad.extend((altered.len() as u16).to_le_bytes());
        bad.extend(altered.as_bytes());
        bad.extend(&save[at + block.len()..]);
        bad
    };
    // A gun along the hull is not stored.
    let facing = "\"facing\":128";
    let same = format!("{facing},\"turret\":128");
    let mut loaded = sea();
    for bad in [
        change("\"x\":1408", "\"x\":384"),
        change("\"kind\":0", "\"kind\":1"),
        change(facing, &same),
    ] {
        assert!(snapshot::restore(&mut loaded, &bad).is_err());
    }
    let other = format!("{facing},\"turret\":200");
    snapshot::restore(&mut loaded, &change(facing, &other)).unwrap();
    assert_eq!(wrecks(&loaded)[0].0.turret, Some(200));
}

#[test]
fn only_heavy_ships_sink() {
    const SHIP: &str = "Naval=yes\nLocomotor={2BEA74E1-7CCA-11d3-BE14-00104B62A16C}";
    let rules = IniFile::parse(&format!(
        "[General]\nShipSinkingWeight=3.0\n[Limit]\n{SHIP}\nWeight=3\n\
         [Light]\n{SHIP}\nWeight=2.9\n[None]\n{SHIP}\n\
         [Beast]\n{SHIP}\nWeight=4\nOrganic=yes\n[Sub]\n{SHIP}\nWeight=4\nUnderwater=yes\n"
    ));
    let sinking = ["Limit", "Light", "None", "Beast", "Sub", "Missing"].map(|k| sinks(&rules, k));
    assert_eq!(sinking, [true, false, false, false, false, false]);
}
