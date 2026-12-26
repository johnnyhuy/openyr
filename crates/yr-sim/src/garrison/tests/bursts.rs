use super::*;
use yr_formats::IniFile;

fn fire_at_house(owner: u8, damage: u8, count: u8, speed: u8) -> Sim {
    let ini = IniFile::parse(&format!(
        "[VehicleTypes]\n0=Van\n[Van]\nPrimary=Round\n[Round]\nBurst={count}\n\
         Damage={damage}\nSpeed={speed}\nRange=6\nROF=9\nProjectile=Tip\n\
         Warhead=Shock\n[Tip]\nImage=Dart\n[Shock]\n"
    ));
    let rules = yr_rules::Rules::load(&ini, &IniFile::default());
    let mut sim = occupied_house(owner);
    sim.configure_bursts(&["House".into(), "Walker".into(), "Van".into()], &rules);
    attack(
        &mut sim,
        11,
        crate::WeaponSpec::trigger(&rules, "Round").unwrap(),
    );
    sim
}

fn occupied_house(owner: u8) -> Sim {
    let mut sim = house(2, owner);
    let person = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    sim.step(&[enter(person)]);
    assert_eq!(sim.occupants(1)[0].id, person);
    sim
}

fn attack(sim: &mut Sim, x: i32, weapon: crate::WeaponSpec) -> Command {
    let id = sim.next_id_peek();
    let order = Command::Attack { id, target: 1 };
    sim.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(x),
            y: Fix::from_int(9),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 80,
            armor: 0,
            weapon: Some(weapon),
        },
        Command::AssignOwner {
            id,
            owner: OWNER_ENEMY,
        },
        order,
    ]);
    order
}

fn shooter(sim: &Sim) -> &Unit {
    sim.units().iter().find(|u| u.owner == OWNER_ENEMY).unwrap()
}

#[test]
fn evacuation_during_a_burst_preserves_the_released_round_and_reload() {
    for (damage, remaining_hp) in [(75, Some(25)), (100, None)] {
        // Two cells at one cell per tick. Round two leaves just before
        // the first impact empties or destroys the building on tick 5.
        let mut sim = fire_at_house(OWNER_NEUTRAL, damage, 4, 64);
        assert_eq!((sim.tick(), shooter(&sim).shots), (4, 1));
        assert!(shooter(&sim).burst.is_some());
        assert_eq!(sim.projectiles[0].x, Fix::from_int(10));
        step_across_save(&mut sim, &[]);
        assert_eq!(sim.tick(), 5);
        assert!(sim.occupants(1).is_empty());
        assert_eq!(sim.buildings().first().map(|b| b.hp), remaining_hp);
        let gun = shooter(&sim);
        assert_eq!((gun.attack, gun.shots, gun.cooldown), (None, 2, 9));
        assert_eq!(sim.projectiles.len(), 1);
        assert_eq!(sim.projectiles[0].x, Fix::from_int(10));
        assert!(gun.burst.is_none(), "tick 5, damage {damage}");
        step_across_save(&mut sim, &[]);
        assert!(sim.projectiles.is_empty());
        assert!(sim.buildings().is_empty());
        assert_eq!((shooter(&sim).shots, shooter(&sim).cooldown), (2, 8));
    }
}

#[test]
fn only_losing_the_target_interrupts_a_two_round_garrison_attack() {
    for (owner, damage, occupants, keep) in [
        (OWNER_NEUTRAL, 74, 1, true),
        (OWNER_NEUTRAL, 75, 0, false),
        (OWNER_PLAYER, 75, 0, true),
    ] {
        // At two cells per tick, the first shot arrives on release.
        let mut sim = fire_at_house(owner, damage, 2, 128);
        assert_eq!((sim.tick(), shooter(&sim).shots), (4, 1));
        assert_eq!(sim.occupants(1).len(), occupants);
        assert_eq!(shooter(&sim).attack, keep.then_some(1));
        step_across_save(&mut sim, &[]);
        assert_eq!(shooter(&sim).shots, if keep { 2 } else { 1 });
        assert_eq!(sim.buildings().is_empty(), keep);
    }
}

#[test]
fn repeating_an_attack_after_evacuation_cannot_revive_the_second_missile() {
    let ini = IniFile::parse(&crate::launcher::paired_launcher_rules());
    let rules = yr_rules::Rules::load(&ini, &IniFile::default());
    for (damage, launches) in [(74, 2), (75, 1)] {
        let mut sim = occupied_house(OWNER_NEUTRAL);
        sim.configure_launchers(&["House".into(), "Walker".into(), "Skiff".into()], &rules);
        // A separate hit lands on the launch tick. The building keeps
        // its ID even if the occupants leave and the attack ends.
        next_hit(&mut sim, damage);
        let order = attack(
            &mut sim,
            3,
            crate::WeaponSpec::trigger(&rules, "Water").unwrap(),
        );
        assert_eq!((sim.tick(), shooter(&sim).shots), (4, 1));
        assert_eq!(shooter(&sim).attack, (damage == 74).then_some(1));
        step_across_save(&mut sim, &[order]);
        while sim.tick() < 8 {
            step_across_save(&mut sim, &[]);
        }
        let gun = shooter(&sim);
        assert_eq!(gun.shots, launches, "tick 8, damage {damage}");
        assert!(!gun.slot_ready(false));
        assert_eq!(gun.slot_ready(true), launches == 1);
        assert_eq!(sim.projectiles.len(), launches as usize);
        while sim.tick() < 19 {
            step_across_save(&mut sim, &[]);
        }
        assert_eq!(sim.buildings[0].hp, 100 - damage);
        step_across_save(&mut sim, &[]);
        assert!(sim.buildings.is_empty(), "first missile hits on tick 20");
    }
}
