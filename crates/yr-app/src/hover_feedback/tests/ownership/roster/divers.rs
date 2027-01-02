//! The Dolphin, which dives and fights with a wave (#1850).
use super::naval::{build_yard_and_ship, save_and_reload, spawn_kind, WATER_MAP};
use super::*;
use yr_sim::terrain::Ground;

#[test]
fn retail_dolphin_is_built_goes_down_and_sends_its_wave() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let (mut s, dolphin) =
        build_yard_and_ship(root, Country::America, "GAYARD", "DLPH", Some("GATECH"));
    assert!(s.sim.uses_diving());
    let find = |s: &Session, id: u32| s.sim.units().iter().find(|u| u.id == id).cloned();
    for _ in 0..600 {
        if s.sim.submerged(dolphin) {
            break;
        }
        s.step(&[]);
    }
    let diver = find(&s, dolphin).unwrap();
    assert!(s.sim.submerged(dolphin));
    assert!(s.sim.conceals(OWNER_ENEMY, &diver));
    assert!(!s.sim.conceals(OWNER_PLAYER, &diver));
    assert!(s.sight().contact(dolphin).is_some());

    // A Sea Scorpion has no sensors, and this one no gun.
    let (cx, cy) = (diver.x.to_int_floor(), diver.y.to_int_floor());
    let grid = s.sim.terrain().unwrap();
    let water = |x: i32, y: i32| {
        u16::try_from(x)
            .ok()
            .zip(u16::try_from(y).ok())
            .filter(|&(x, y)| grid.cell(x, y).is_some_and(|c| c.ground == Ground::Water))
    };
    let spot = [(4, 0), (-4, 0), (0, 4), (0, -4), (3, 3), (-3, -3)]
        .iter()
        .find_map(|&(dx, dy)| water(cx + dx, cy + dy))
        .expect("open water beside the new Dolphin");
    let prey = spawn_kind(&mut s, "HYD", spot, Loco::Ship, OWNER_ENEMY, None);
    let hp = find(&s, prey).unwrap().hp;
    s.step(&[Command::Attack {
        id: dolphin,
        target: prey,
    }]);
    for _ in 0..600 {
        if s.sim.sonic_waves().next().is_some() {
            break;
        }
        s.step(&[]);
    }
    assert!(s.sim.sonic_waves().any(|w| w.shooter == dolphin));
    let mut s = save_and_reload(root, WATER_MAP, &s);
    for _ in 0..25 {
        s.step(&[]);
    }
    assert!(find(&s, prey).is_none_or(|u| u.hp < hp));
    assert!(s.sim.submerged(dolphin), "its wave does not bring it up");
}
