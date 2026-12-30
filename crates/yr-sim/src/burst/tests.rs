use super::*;
use crate::{terrain::Loco, Command, Event};
use yr_formats::IniFile;

fn setup(count: &str) -> Sim {
    let ini = IniFile::parse(&format!(
        "[VehicleTypes]\n0=Van\n[Van]\nPrimary=Rocket\n[Rocket]\nBurst={count}\n\
         Damage=10\nSpeed=32\nRange=6\nMinimumRange=1\nROF=9\nProjectile=Tip\n\
         Warhead=Shock\n[Tip]\nImage=Dart\n[Shock]\n"
    ));
    let rules = Rules::load(&ini, &IniFile::default());
    let mut sim = Sim::new(47);
    let kinds = ["Van".into()];
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    let spawn = |x, weapon| Command::Spawn {
        kind: 0,
        x: Fix::from_int(x),
        y: Fix::ONE,
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 300,
        armor: 0,
        weapon,
    };
    sim.step(&[
        spawn(1, WeaponSpec::trigger(&rules, "Rocket")),
        spawn(5, None),
        spawn(6, None),
        Command::Attack { id: 1, target: 2 },
    ]);
    sim
}

#[test]
fn four_rounds_alternate_sides_then_wait_for_a_full_reload() {
    let mut sim = setup("4");
    let mut launches = Vec::new();
    let mut impacts = Vec::new();
    for step in 0..=12 {
        if step != 0 {
            sim.step(&[]);
        }
        for event in sim.drain_events() {
            match event {
                Event::Fired { follow_up, .. } => launches.push((step, follow_up)),
                Event::Impact { target: 2, .. } => impacts.push(step),
                _ => {}
            }
        }
        let bytes = sim.save_bytes().unwrap();
        let copy = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(sim.state_hash(), copy.state_hash());
        sim = copy;
    }
    assert_eq!(
        launches,
        [(0, false), (1, true), (2, false), (3, true), (12, false)]
    );
    assert_eq!(impacts, [7, 8, 9, 10]);
    assert_eq!(sim.units[1].hp, 260);
}

#[test]
fn only_an_uninterrupted_order_with_a_live_target_in_range_can_follow_up() {
    for commands in [
        vec![
            Command::Stop { id: 1 },
            Command::Attack { id: 1, target: 2 },
        ],
        vec![Command::Move {
            id: 1,
            x: Fix::ONE,
            y: Fix::ONE,
        }],
        vec![Command::Attack { id: 1, target: 3 }],
    ] {
        let mut sim = setup("2");
        sim.step(&commands);
        assert_eq!(sim.units[0].shots, 1);
        assert_eq!(sim.projectiles.len(), 1);
        assert_eq!(sim.units[0].cooldown, 8);
        assert!(sim.units[0].burst.is_none());
    }
    for x in [1, 8] {
        let mut sim = setup("2");
        sim.units[1].x = Fix::from_int(x);
        sim.step(&[]);
        sim.units[1].x = Fix::from_int(5);
        sim.step(&[]);
        assert_eq!(sim.units[0].shots, 1);
    }
    let mut sim = setup("2");
    sim.step(&[Command::Destroy { id: 2 }]);
    assert_eq!(sim.units[0].shots, 1);
    assert!(sim.projectiles.is_empty());
    let mut same = setup("2");
    same.step(&[Command::Attack { id: 1, target: 2 }]);
    assert_eq!(same.units[0].shots, 2);
}

#[test]
fn invalid_counts_and_legacy_matches_keep_single_rounds() {
    let one = setup("1");
    for count in ["", "-1", "0", "256", "invalid"] {
        assert_eq!(
            setup(count).save_bytes().unwrap(),
            one.save_bytes().unwrap()
        );
    }
    let mut old = Sim::from_save_bytes(&one.save_bytes().unwrap()).unwrap();
    assert!(old.bursts.empty());
    old.step(&[]);
    assert_eq!(old.units[0].shots, 1);
    let pair = setup("2");
    let mut no_order = pair.clone();
    no_order.units[0].burst = None;
    assert_ne!(pair.state_hash(), no_order.state_hash());
    assert_ne!(one.state_hash(), no_order.state_hash());
    assert_eq!(
        pair.setup_fingerprint_bytes().unwrap(),
        one.setup_fingerprint_bytes().unwrap()
    );
}

#[test]
fn saves_reject_unreachable_round_numbers_targets_slots_and_clocks() {
    let sim = setup("2");
    for change in 0..7 {
        let mut bad = sim.clone();
        let u = &mut bad.units[0];
        let p = u.burst.as_mut().unwrap();
        match change {
            0 => p.fired = 0,
            1 => p.fired = 2,
            2 => p.target = 3,
            3 => p.slot = SECONDARY,
            4 => u.cooldown -= 1,
            5 => {
                bad.bursts.0.get_mut(&0).unwrap().insert(PRIMARY, 1);
            }
            _ => {
                bad.bursts.0.get_mut(&0).unwrap().insert(255, 2);
            }
        }
        assert!(bad.save_bytes().is_err(), "{change}");
    }
}

#[test]
fn a_fatal_first_round_clears_the_pending_round_before_saving() {
    let mut sim = setup("2");
    sim.set_terrain(crate::TerrainGrid::new(0, 0, 16, 16));
    sim.step(&[
        Command::Stop { id: 1 },
        Command::PlaceBuilding {
            kind: 1,
            x: 3,
            y: 1,
            w: 1,
            h: 1,
            hp: 1,
            armor: 0,
            power: 0,
            owner: crate::OWNER_PLAYER,
            role: crate::Role::Combat,
        },
    ]);
    let target = sim.buildings[0].id;
    sim.units[0].weapon.as_mut().unwrap().projectile_speed = Fix::from_int(4);
    sim.units[0].cooldown = 0;
    sim.step(&[Command::Attack { id: 1, target }]);
    assert!(sim.buildings.is_empty());
    assert_eq!(sim.units[0].shots, 2);
    assert!(sim.units[0].attack.is_none());
    assert!(sim.units[0].burst.is_none());
    assert!(sim.save_bytes().is_ok());
}
