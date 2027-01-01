use super::*;
use crate::{terrain::Loco, Command, Fix, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
use yr_formats::IniFile;

// Coil bolt 200 at 7 cells, charged bolt 300 at 8, trooper assault 10 at
// 1.83 cells with an electric assault warhead that would hurt the coil's
// armour if it ever dealt damage.
const RULES: &str = "[BuildingTypes]\n0=Coil\n1=Plant\n[InfantryTypes]\n0=Trooper\n1=Target\n\
    [Coil]\nPrimary=Bolt\nSecondary=OPBolt\nPowered=yes\nOverpowerable=yes\n\
    [Plant]\n[Trooper]\nPrimary=TroopBolt\nSecondary=Assault\n[Target]\n\
    [Bolt]\nDamage=200\nROF=80\nRange=7\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n\
    [OPBolt]\nDamage=300\nROF=80\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\nReport=TeslaCoilSuper\n\
    [TroopBolt]\nDamage=50\nROF=60\nRange=4\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n\
    [Assault]\nDamage=10\nROF=25\nRange=1.83\nProjectile=BeamP\nWarhead=AssaultWH\nIsElectricBolt=yes\nReport=TeslaTroopRechargeCoil\n\
    [BeamP]\nInviso=yes\n[BeamWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
    [AssaultWH]\nElectricAssault=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";

fn rules() -> Rules {
    Rules::load(&IniFile::parse(RULES), &IniFile::default())
}

fn site(kind: u16, x: u16, y: u16, owner: u8, power: i64) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 3,
        h: 3,
        hp: 100_000,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    }
}

fn spawn(s: &mut Sim, kind: u16, x: i32, y: i32, owner: u8) -> u32 {
    spawn_armed(s, kind, x, y, owner, None)
}

fn spawn_armed(
    s: &mut Sim,
    kind: u16,
    x: i32,
    y: i32,
    owner: u8,
    weapon: Option<crate::WeaponSpec>,
) -> u32 {
    let id = s.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 100_000,
            armor: 0,
            weapon,
        },
        Command::AssignOwner { id, owner },
    ]);
    id
}

/// Coil at (20,8) owned by the player, `troopers` charging it from the
/// west, one plant when `powered`, and an enemy target east at x=29.
/// Building ids are 1 coil, 2 plant, then troopers, then the target unit.
fn scene(troopers: usize, powered: bool) -> (Sim, u32, Vec<u32>) {
    scene_with(&rules(), troopers, powered)
}

fn scene_with(rules: &Rules, troopers: usize, powered: bool) -> (Sim, u32, Vec<u32>) {
    let kinds = ["Coil", "Plant", "Trooper", "Target"].map(str::to_owned);
    let mut s = Sim::new(17);
    s.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    s.configure_target_rules(&kinds, rules);
    s.configure_defences(&kinds, rules);
    s.configure_overpower(&kinds, rules);
    let mut cmds = vec![site(0, 20, 8, OWNER_PLAYER, -75)];
    if powered {
        cmds.push(site(1, 2, 2, OWNER_PLAYER, 100_000));
    }
    s.step(&cmds);
    s.drain_events();
    let mut donors = Vec::new();
    for &(x, y) in &[(19, 9), (19, 8), (19, 10)][..troopers] {
        donors.push(spawn(&mut s, 2, x, y, OWNER_PLAYER));
    }
    for &id in &donors {
        s.step(&[Command::Attack { id, target: 1 }]);
    }
    s.drain_events();
    let target = spawn(&mut s, 3, 29, 9, OWNER_ENEMY);
    (s, target, donors)
}

fn hp(s: &Sim, id: u32) -> i64 {
    s.units().iter().find(|u| u.id == id).unwrap().hp
}

fn coil_hp(s: &Sim) -> i64 {
    s.buildings().iter().find(|b| b.id == 1).unwrap().hp
}

fn fired(s: &mut Sim) -> Vec<(u32, u32, bool)> {
    s.drain_events()
        .into_iter()
        .filter_map(|e| match e {
            crate::Event::Fired {
                shooter,
                target,
                secondary,
                ..
            } => Some((shooter, target, secondary)),
            _ => None,
        })
        .collect()
}

#[test]
fn one_two_and_three_troopers_on_powered_and_unpowered_coils() {
    // (troopers, powered, expected damage of the coil's first shot)
    for (troopers, powered, damage) in [
        (0, true, 200),
        (1, true, 300),
        (2, true, 300),
        (3, true, 300),
        (0, false, 0),
        (1, false, 0),
        (2, false, 200),
        (3, false, 300),
    ] {
        let (mut s, target, _) = scene(troopers, powered);
        assert_eq!(
            hp(&s, target),
            100_000 - damage,
            "{troopers} troopers, powered={powered}"
        );
        assert_eq!(coil_hp(&s), 100_000, "charging never hurts the coil");
        // The shot names the weapon that left, for its sound and its look.
        let shot = fired(&mut s).into_iter().find(|shot| shot.0 == 1);
        assert_eq!(shot, (damage > 0).then_some((1, target, damage == 300)));
    }
}

#[test]
fn charging_beams_repeat_and_the_coil_reverts_when_troopers_stop_or_die() {
    let (mut s, target, donors) = scene(1, true);
    assert!(s.can_charge_coil(donors[0], 1));
    let mut shots = fired(&mut s);
    for _ in 0..30 {
        s.step(&[]);
        shots.extend(fired(&mut s));
        if shots.contains(&(donors[0], 1, true)) {
            break;
        }
    }
    assert!(
        shots.contains(&(donors[0], 1, true)),
        "trooper beams at its coil: {shots:?}"
    );
    assert_eq!(hp(&s, target), 100_000 - 300);
    // Stop the trooper. After the coil's reload it is back to 200.
    s.step(&[Command::Stop { id: donors[0] }]);
    let _ = fired(&mut s);
    let before = hp(&s, target);
    for _ in 0..82 {
        s.step(&[]);
    }
    let _ = fired(&mut s);
    assert_eq!(
        hp(&s, target),
        before - 200,
        "uncharged coil fires its own bolt"
    );
    // Charge again, then kill the trooper mid-charge.
    s.step(&[Command::Attack {
        id: donors[0],
        target: 1,
    }]);
    let _ = fired(&mut s);
    s.step(&[Command::Destroy { id: donors[0] }]);
    let _ = fired(&mut s);
    let before = hp(&s, target);
    for _ in 0..82 {
        s.step(&[]);
    }
    assert_eq!(hp(&s, target), before - 200, "dead trooper charges nothing");
    assert_eq!(coil_hp(&s), 100_000);
}

#[test]
fn an_enemy_trooper_on_your_coil_still_hurts_it() {
    let rules = rules();
    let kinds = ["Coil", "Plant", "Trooper", "Target"].map(str::to_owned);
    let mut s = Sim::new(17);
    s.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    s.configure_target_rules(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.configure_overpower(&kinds, &rules);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -75),
        site(1, 2, 2, OWNER_PLAYER, 100_000),
    ]);
    s.drain_events();
    let bolt = crate::WeaponSpec::from_rules(&rules, "TroopBolt").unwrap();
    let enemy = spawn_armed(&mut s, 2, 24, 9, OWNER_ENEMY, Some(bolt));
    s.step(&[Command::Attack {
        id: enemy,
        target: 1,
    }]);
    for _ in 0..70 {
        s.step(&[]);
        if coil_hp(&s) < 100_000 {
            break;
        }
    }
    assert!(coil_hp(&s) < 100_000, "enemy bolt damages the coil");
    assert!(!s.can_charge_coil(enemy, 1));
}

#[test]
fn old_matches_without_the_table_keep_coils_on_grid_power() {
    let rules = rules();
    let kinds = ["Coil", "Plant", "Trooper", "Target"].map(str::to_owned);
    let mut s = Sim::new(17);
    s.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    s.configure_target_rules(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    assert!(!s.charges_coils());
    let bytes = s.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("overpower"));
    let mut armed = s.clone();
    armed.configure_overpower(&kinds, &rules);
    assert!(armed.charges_coils());
    assert_eq!(
        s.setup_fingerprint_bytes().unwrap(),
        armed.setup_fingerprint_bytes().unwrap()
    );
    // A save on any tick continues exactly with donors mid-charge.
    let (mut s, _, _) = scene(2, false);
    let bytes = s.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    for _ in 0..90 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(s.state_hash(), copy.state_hash());
        assert_eq!(s.drain_events(), copy.drain_events());
    }
}

#[test]
fn a_trooper_sent_from_far_away_walks_until_it_can_charge() {
    // Its own gun reaches four cells from the coil's centre, which is too
    // far for the assault weapon.
    let rules = rules();
    let bolt = crate::WeaponSpec::from_rules(&rules, "TroopBolt").unwrap();
    let (mut s, _, _) = scene(0, true);
    let id = s.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(8),
            y: Fix::from_int(9),
            loco: Loco::Foot,
            speed: Fix::from_raw(20),
            hp: 100,
            armor: 0,
            weapon: Some(bolt),
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::Attack { id, target: 1 },
    ]);
    let mut beams = 0;
    for _ in 0..400 {
        s.step(&[]);
        beams += fired(&mut s)
            .iter()
            .filter(|&&shot| shot == (id, 1, true))
            .count();
    }
    let u = s.units().iter().find(|u| u.id == id).unwrap();
    assert!(beams > 3, "{beams} beams from {:?}", (u.x, u.y));
    assert!(u.target.is_none() && u.path.is_empty(), "it stands still");
    assert_eq!(coil_hp(&s), 100_000);
}

#[test]
fn a_charged_bolt_with_a_longer_reload_can_be_saved() {
    let text = RULES.replace(
        "[OPBolt]\nDamage=300\nROF=80",
        "[OPBolt]\nDamage=300\nROF=200",
    );
    let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
    let (mut s, target, _) = scene_with(&rules, 1, true);
    assert_eq!(hp(&s, target), 100_000 - 300);
    let bytes = s.save_bytes().expect("the longer reload saves");
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    for _ in 0..210 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(s.state_hash(), copy.state_hash());
    }
    assert_eq!(hp(&s, target), 100_000 - 600);
}

#[test]
fn a_promoted_trooper_charges_at_the_rate_of_its_rank() {
    let text = format!(
        "{RULES}\n[General]\nVeteranRatio=3.0\nVeteranROF=0.6\nVeteranCap=2\n\
         [Trooper]\nCost=100\nVeteranAbilities=ROF\n"
    );
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse(&text[RULES.len()..]));
    let rules = Rules::load(&ini, &IniFile::default());
    // The assault weapon reloads in 25 ticks, and 15 is 60% of that.
    for (experience, reload) in [(0, 25), (301, 15)] {
        let (mut s, _, donors) = scene_with(&rules, 1, true);
        let kinds = ["Coil", "Plant", "Trooper", "Target"].map(str::to_owned);
        s.configure_veterancy(&kinds, &rules);
        s.configure_rank_bonuses(&kinds, &rules);
        let unit = s.units.iter_mut().find(|u| u.id == donors[0]).unwrap();
        unit.experience = experience;
        let mut ticks = Vec::new();
        for tick in 0..90 {
            s.step(&[]);
            if fired(&mut s).contains(&(donors[0], 1, true)) {
                ticks.push(tick);
            }
        }
        let gaps: Vec<_> = ticks.windows(2).map(|w| w[1] - w[0]).collect();
        // The first one was already reloading at the usual rate.
        assert!(gaps.len() >= 2, "{ticks:?}");
        assert!(gaps.iter().all(|&gap| gap == reload), "{ticks:?}");
    }
}

#[test]
fn a_trooper_on_its_way_out_of_a_barracks_does_not_charge() {
    for (leaving, damage) in [(false, 200), (true, 0)] {
        let (mut s, target, donors) = scene(2, false);
        // Nothing has been fired for a while, and the coil has no power.
        for _ in 0..100 {
            s.step(&[]);
        }
        let before = hp(&s, target);
        let unit = s.units.iter_mut().find(|u| u.id == donors[0]).unwrap();
        // It cannot move, so it stays on its way out.
        unit.landing = leaving.then_some((10, 9));
        for _ in 0..80 {
            s.step(&[]);
        }
        let lost = before - hp(&s, target);
        assert_eq!(lost, damage, "leaving={leaving}");
    }
}

#[test]
fn charging_can_be_saved_on_every_tick() {
    let (mut s, _, donors) = scene(3, false);
    let mut copy = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    for tick in 0..200 {
        let commands = match tick {
            90 => vec![Command::Stop { id: donors[0] }],
            120 => vec![Command::Move {
                id: donors[1],
                x: Fix::from_int(10),
                y: Fix::from_int(9),
            }],
            150 => vec![Command::Destroy { id: donors[2] }],
            _ => Vec::new(),
        };
        s.step(&commands);
        copy.step(&commands);
        let bytes = s.save_bytes().unwrap();
        assert_eq!(copy.save_bytes().unwrap(), bytes, "{tick}");
        copy = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(copy.state_hash(), s.state_hash(), "{tick}");
        s.drain_events();
        copy.drain_events();
    }
}
