use super::*;
use crate::{terrain::Loco, Command, Fix, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
use yr_formats::IniFile;

// Tower damage 100, so a helper at 150% adds 150 and the sums are exact.
// The support weapon reaches 12 cells while the shot reaches 8, so helpers
// west of the master can lend a shot at a target east of it that none of
// them could hit alone.
const RULES: &str = "[BuildingTypes]\n0=Tower\n1=Plant\n[InfantryTypes]\n0=Troop\n\
    [General]\nPrismType=Tower\nPrismSupportModifier=150%\nPrismSupportMax=8\nPrismSupportDelay=45\nPrismSupportDuration=15\nPrismSupportHeight=420\n\
    [Tower]\nPrimary=Shot\nSecondary=Support\nPowered=yes\n\
    [Plant]\n[Troop]\n\
    [Shot]\nDamage=100\nROF=45\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsLaser=yes\n\
    [Support]\nDamage=0\nROF=45\nRange=12\nProjectile=BeamP\nWarhead=Dummy\nIsLaser=yes\n\
    [BeamP]\nInviso=yes\n[BeamWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
    [Dummy]\nVerses=0%,0%,0%,0%,0%,0%,0%,0%,0%,0%,0%";

fn rules() -> Rules {
    Rules::load(&IniFile::parse(RULES), &IniFile::default())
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

fn armed(rules: &Rules) -> Sim {
    let kinds = ["Tower", "Plant", "Troop"].map(str::to_owned);
    let mut s = Sim::new(17);
    s.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    s.configure_target_rules(&kinds, rules);
    s.configure_defences(&kinds, rules);
    s.configure_prism_support(&kinds, rules);
    s
}

fn spawn_target(s: &mut Sim, x: i32) -> u32 {
    let id = s.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(x),
            y: Fix::from_int(9),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 100_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_ENEMY,
        },
    ]);
    id
}

// Helper spots west, north and south of a master at (20,8), all within the
// 12 cell support reach of its centre and too far from a target at x=30.
const SPOTS: [(u16, u16); 9] = [
    (12, 8),
    (15, 8),
    (18, 8),
    (12, 2),
    (15, 2),
    (18, 2),
    (12, 14),
    (15, 14),
    (18, 14),
];

/// Master at (20,8) with `helpers` towers around it and one enemy target.
/// The first volley fires on the spawn tick and stays in the event queue.
fn scene(helpers: usize, powered: bool) -> (Sim, u32) {
    let rules = rules();
    let mut s = armed(&rules);
    let mut cmds = vec![site(0, 20, 8, OWNER_PLAYER, -50)];
    for &(x, y) in &SPOTS[..helpers] {
        cmds.push(site(0, x, y, OWNER_PLAYER, -50));
    }
    if powered {
        cmds.push(site(1, 2, 2, OWNER_PLAYER, 100_000));
    }
    s.step(&cmds);
    s.drain_events();
    let target = spawn_target(&mut s, 30);
    (s, target)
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

fn hp(s: &Sim, id: u32) -> i64 {
    s.units().iter().find(|u| u.id == id).unwrap().hp
}

#[test]
fn one_two_eight_and_nine_helpers_deal_the_exact_sum() {
    for (helpers, damage) in [(0, 100), (1, 250), (2, 400), (8, 1300), (9, 1300)] {
        let (s, target) = scene(helpers, true);
        assert_eq!(hp(&s, target), 100_000 - damage, "{helpers} helpers");
    }
}

#[test]
fn helper_just_inside_and_just_outside_support_range() {
    for (x, damage) in [(8, 250), (7, 100)] {
        let rules = rules();
        let mut s = armed(&rules);
        s.step(&[
            site(0, 20, 8, OWNER_PLAYER, -50),
            site(0, x, 8, OWNER_PLAYER, -50),
            site(1, 2, 2, OWNER_PLAYER, 100_000),
        ]);
        s.drain_events();
        let target = spawn_target(&mut s, 30);
        assert_eq!(hp(&s, target), 100_000 - damage, "helper at x={x}");
    }
}

#[test]
fn helper_beams_come_first_in_pick_order_and_helper_waits_the_delay() {
    let (mut s, target) = scene(2, true);
    let shots = fired(&mut s);
    assert_eq!(shots.len(), 3, "{shots:?}");
    assert_eq!(shots[2], (1, target, false), "master fires last: {shots:?}");
    assert!(
        shots[..2].iter().all(|&(_, t, sec)| t == 1 && sec),
        "{shots:?}"
    );
    for _ in 0..44 {
        s.step(&[]);
        assert!(fired(&mut s).is_empty(), "nobody fires while reloading");
    }
    let mut next = Vec::new();
    for _ in 0..10 {
        s.step(&[]);
        next = fired(&mut s);
        if !next.is_empty() {
            break;
        }
    }
    assert_eq!(
        next.len(),
        3,
        "helpers lend again after the delay: {next:?}"
    );
}

#[test]
fn reloading_unpowered_and_enemy_neighbours_do_not_help() {
    let (mut s, target) = scene(1, false);
    assert_eq!(hp(&s, target), 100_000, "unpowered towers stay silent");
    assert!(fired(&mut s).is_empty());
    let rules = rules();
    let mut s = armed(&rules);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(0, 16, 8, OWNER_ENEMY, -50),
        site(1, 2, 2, OWNER_PLAYER, 100_000),
        site(1, 40, 2, OWNER_ENEMY, 100_000),
    ]);
    s.drain_events();
    let target = spawn_target(&mut s, 30);
    assert_eq!(
        hp(&s, target),
        100_000 - 100,
        "enemy neighbour must not help"
    );
}

#[test]
fn two_masters_on_one_tick_share_no_helper_and_a_dead_helper_stops_helping() {
    let rules = rules();
    let mut s = armed(&rules);
    s.step(&[
        site(0, 12, 8, OWNER_PLAYER, -50),
        site(0, 36, 8, OWNER_PLAYER, -50),
        site(0, 24, 8, OWNER_PLAYER, -50),
        site(1, 2, 2, OWNER_PLAYER, 100_000),
    ]);
    s.drain_events();
    let (first, second) = (s.next_id_peek(), s.next_id_peek() + 1);
    let spawn = |id: u32, x: i32| {
        [
            Command::Spawn {
                kind: 2,
                x: Fix::from_int(x),
                y: Fix::from_int(9),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100_000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_ENEMY,
            },
        ]
    };
    s.step(&[spawn(first, 4), spawn(second, 44)].concat());
    let shots = fired(&mut s);
    assert_eq!(
        hp(&s, first),
        100_000 - 250,
        "lower id master is helped: {shots:?}"
    );
    assert_eq!(
        hp(&s, second),
        100_000 - 100,
        "second master is not: {shots:?}"
    );
    s.step(&[Command::Destroy { id: 3 }]);
    s.drain_events();
    let before = hp(&s, first);
    let mut beams = Vec::new();
    for _ in 0..90 {
        s.step(&[]);
        beams.extend(fired(&mut s));
    }
    assert!(
        beams
            .iter()
            .all(|&(shooter, _, sec)| !(shooter == 3 && sec)),
        "dead helper lends nothing: {beams:?}"
    );
    assert!(hp(&s, first) < before, "master keeps firing alone");
}

#[test]
fn old_matches_without_the_table_stay_quiet_and_keep_their_bytes() {
    let rules = rules();
    let kinds = ["Tower", "Plant", "Troop"].map(str::to_owned);
    let mut s = Sim::new(17);
    s.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    s.configure_target_rules(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    assert!(!s.lends_prism_support());
    let bytes = s.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("prism"));
    let mut armed = s.clone();
    armed.configure_prism_support(&kinds, &rules);
    assert!(armed.lends_prism_support());
    assert_eq!(
        s.setup_fingerprint_bytes().unwrap(),
        armed.setup_fingerprint_bytes().unwrap()
    );
}

#[test]
fn a_save_between_the_beam_and_the_shot_continues_exactly() {
    let (mut s, target) = scene(1, true);
    let _ = fired(&mut s);
    let bytes = s.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    for _ in 0..50 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(s.state_hash(), copy.state_hash());
        assert_eq!(s.drain_events(), copy.drain_events());
    }
    assert!(hp(&s, target) < 100_000 - 250);
}

#[test]
fn absurd_mod_values_cannot_overflow_the_damage_sum() {
    let text = RULES
        .replace(
            "PrismSupportModifier=150%",
            "PrismSupportModifier=999999999%",
        )
        .replace("Damage=100", "Damage=1000000000");
    let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
    let spec = crate::WeaponSpec::from_rules(&rules, "Shot").unwrap();
    let boosted = boosted_damage(
        spec.damage,
        8,
        rules.globals.prism_support_modifier.unwrap(),
    );
    assert!(boosted > 0, "saturated sum stays positive: {boosted}");
    let kinds = ["Tower", "Plant", "Troop"].map(str::to_owned);
    let mut s = Sim::new(17);
    s.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    s.configure_target_rules(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.configure_prism_support(&kinds, &rules);
    assert!(s.lends_prism_support());
    assert!(s.save_bytes().is_ok(), "boosted values must stay saveable");
}

#[test]
fn towers_that_all_reach_the_target_combine_every_volley() {
    // Ids 1, 2 and 3 stand in a row and each could fire alone. Whichever
    // tower leads, the other two have to be ready on the same tick.
    let rules = rules();
    for leader_last in [false, true] {
        let mut s = armed(&rules);
        let mut rows = [(20, 8), (20, 5), (20, 11)];
        if leader_last {
            rows.reverse();
        }
        let mut cmds: Vec<_> = rows
            .iter()
            .map(|&(x, y)| site(0, x, y, OWNER_PLAYER, -50))
            .collect();
        cmds.push(site(1, 2, 2, OWNER_PLAYER, 100_000));
        s.step(&cmds);
        s.drain_events();
        let target = spawn_target(&mut s, 26);
        let mut volleys = vec![(0, 100_000 - hp(&s, target))];
        for tick in 1..=225 {
            let before = hp(&s, target);
            s.step(&[]);
            if hp(&s, target) != before {
                volleys.push((tick, before - hp(&s, target)));
            }
        }
        assert_eq!(
            volleys,
            [0, 45, 90, 135, 180, 225].map(|tick| (tick, 400)),
            "leader last: {leader_last}"
        );
    }
}

#[test]
fn a_helper_waits_the_whole_delay_whichever_id_it_has() {
    let rules = rules();
    for leader in [1, 2] {
        let helper = 3 - leader;
        let mut s = armed(&rules);
        // Only the leader reaches the first target.
        let mut cells = [(20, 8), (12, 8)];
        if leader == 2 {
            cells.reverse();
        }
        let mut cmds: Vec<_> = cells
            .iter()
            .map(|&(x, y)| site(0, x, y, OWNER_PLAYER, -50))
            .collect();
        cmds.push(site(1, 2, 2, OWNER_PLAYER, 100_000));
        s.step(&cmds);
        s.drain_events();
        spawn_target(&mut s, 30);
        assert_eq!(fired(&mut s).len(), 2, "one beam and one shot");
        // Give the helper a target of its own and take the leader away.
        s.step(&[Command::Destroy { id: leader }]);
        spawn_target(&mut s, 7);
        let mut first = None;
        for tick in 3..=60 {
            s.step(&[]);
            if fired(&mut s).iter().any(|shot| shot.0 == helper) {
                first = first.or(Some(tick));
            }
        }
        assert_eq!(first, Some(45), "helper {helper}");
    }
}

#[test]
fn a_boosted_travelling_shot_can_still_be_saved() {
    let text = RULES
        .replace("PrismSupportModifier=150%", "PrismSupportModifier=100000%")
        .replace("Damage=100\n", "Damage=100000000\n")
        .replace("[BeamP]\nInviso=yes", "[BeamP]\nImage=Round")
        .replace(
            "IsLaser=yes\n\
    [Support]",
            "Speed=20\n[Support]",
        );
    let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
    let mut s = armed(&rules);
    s.step(&[
        site(0, 20, 8, OWNER_PLAYER, -50),
        site(0, 15, 8, OWNER_PLAYER, -50),
        site(1, 2, 2, OWNER_PLAYER, 100_000),
    ]);
    s.drain_events();
    spawn_target(&mut s, 27);
    assert_eq!(s.projectiles().len(), 1, "the shot is still flying");
    let bytes = s.save_bytes().expect("a flying boosted shot saves");
    assert!(Sim::from_save_bytes(&bytes).is_ok());
}

#[test]
fn a_support_weapon_that_reaches_too_far_is_ignored() {
    // Its warhead is unknown, so it is read without the usual checks.
    for (range, lends) in [("12", true), ("100000", false)] {
        let support = "[Support]\nDamage=0\nROF=45\nRange=12\nProjectile=BeamP\nWarhead=Dummy";
        let odd = format!("[Support]\nDamage=0\nROF=45\nRange={range}\nProjectile=BeamP");
        assert!(RULES.contains(support));
        let text = RULES.replace(support, &odd);
        let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
        let s = armed(&rules);
        assert!(s.save_bytes().is_ok(), "{range}");
        assert_eq!(s.lends_prism_support(), lends, "{range}");
    }
}

#[test]
fn volleys_can_be_saved_on_every_tick() {
    let (mut s, _) = scene(2, true);
    let mut copy = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    let mut beams = 0;
    for tick in 0..140 {
        s.step(&[]);
        copy.step(&[]);
        let bytes = s.save_bytes().unwrap();
        assert_eq!(copy.save_bytes().unwrap(), bytes, "{tick}");
        copy = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(copy.state_hash(), s.state_hash(), "{tick}");
        beams += fired(&mut s).len();
        copy.drain_events();
    }
    // Four volleys of two helpers and the tower that fires. The first one
    // had left when the scene was ready.
    assert_eq!(beams, 12);
}
