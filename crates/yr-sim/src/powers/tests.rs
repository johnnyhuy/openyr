use super::*;
use crate::{Command, Role, TerrainGrid, OWNER_ENEMY as B, OWNER_PLAYER as A};
use yr_formats::IniFile;

const INI: &str = "[BuildingTypes]
0=Tower
1=Post
2=Scout
3=Dummy
[SuperWeaponTypes]
0=Ward
1=Survey
2=Warp
[Tower]
SuperWeapon=Ward
[Post]
SuperWeapon=Ward
[Scout]
SuperWeapon=Survey
[Dummy]
SuperWeapon=Warp
[Ward]
Type=IronCurtain
RechargeTime=.005
IsPowered=true
ShowTimer=yes
DisableableFromShell=yes
Range=1.4
[Survey]
Type=PsychicReveal
RechargeTime=.003
IsPowered=false
DisableableFromShell=no
[Warp]
Type=ChronoWarp
RechargeTime=2
[CombatDamage]
PsychicRevealRadius=2
IronCurtainDuration=3
";

fn setup(enabled: bool) -> Sim {
    let mut s = Sim::new(42);
    s.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    let rules = Rules::load(&IniFile::parse(INI), &IniFile::default());
    s.configure_powers(
        &["Tower", "Post", "Scout", "Dummy"].map(String::from),
        &rules,
        enabled,
    );
    s
}

fn grant(owner: u8, kind: u16, x: u16, power: i64) -> Command {
    Command::PlaceBuilding {
        kind,
        owner,
        x,
        y: 3,
        w: 1,
        h: 1,
        hp: 100,
        power,
        armor: 0,
        role: Role::Combat,
    }
}

fn reload(s: &Sim) -> Sim {
    let bytes = s.save_bytes().unwrap();
    let loaded = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(loaded.save_bytes().unwrap(), bytes);
    assert_eq!(loaded.state_hash(), s.state_hash());
    loaded
}

#[test]
fn powers_profile_precedes_grants_and_preserves_legacy_setup() {
    let old = Sim::new(42);
    assert_eq!(reload(&old).power_profile(), None);
    assert!(!String::from_utf8_lossy(&old.save_bytes().unwrap()).contains("\"powers\""));
    let mut off = setup(false);
    let on = setup(true);
    assert_eq!(reload(&off).power_profile(), Some(false));
    assert_eq!(reload(&on).power_profile(), Some(true));
    assert_ne!(on.state_hash(), off.state_hash());
    assert_eq!(
        on.setup_fingerprint_bytes().unwrap(),
        off.setup_fingerprint_bytes().unwrap()
    );
    assert!(!off.power_build_allowed(0));
    assert!(off.power_build_allowed(2));
    off.step(&[grant(A, 0, 1, 0), grant(A, 2, 2, -1), grant(A, 3, 3, 0)]);
    assert_eq!(off.power_charge(A, Power::Reveal), Some((1, 2)));
    assert_eq!(off.power_charge(A, Power::Curtain), None);
}

#[test]
fn powers_charge_once_per_owner_pause_and_follow_live_grants() {
    let mut s = setup(true);
    s.step(&[grant(A, 0, 1, 0), grant(B, 0, 2, -1), grant(A, 2, 3, 0)]);
    assert_eq!(s.power_charge(A, Power::Curtain), Some((1, 4)), "tick 1");
    assert_eq!(s.power_charge(B, Power::Curtain), Some((0, 4)));
    s.step(&[grant(A, 1, 4, 0)]);
    assert_eq!(s.power_charge(A, Power::Curtain), Some((2, 4)));
    assert!(s.power_ready(A, Power::Reveal));
    s.buildings[0].owner = B;
    s.buildings[3].power = -1;
    s.step(&[]);
    assert_eq!(s.power_charge(A, Power::Curtain), Some((2, 4)));
    s.buildings[3].power = 0;
    s.buildings[1].power = 0;
    for _ in 0..2 {
        s = reload(&s);
        s.step(&[]);
    }
    assert!(s.power_ready(A, Power::Curtain));
    s.buildings[3].power = -1;
    s.step(&[]);
    assert_eq!(s.power_charge(A, Power::Curtain), Some((4, 4)));
    assert!(
        !s.power_ready(A, Power::Curtain),
        "a full clock waits for power"
    );
    s.buildings[3].power = 0;
    assert!(s.power_ready(A, Power::Curtain));
    s.buildings[3].power = -1;
    s.buildings[3].owner = B;
    assert!(!s.power_ready(A, Power::Curtain));
    s.step(&[]);
    assert_eq!(s.power_charge(A, Power::Curtain), None);
    assert_eq!(reload(&s).power_charge(B, Power::Curtain), Some((3, 4)));
    s.step(&[grant(A, 1, 7, 0)]);
    assert_eq!(s.power_charge(A, Power::Curtain), Some((1, 4)));
}

#[test]
fn powers_reject_invalid_clocks_and_hash_charge() {
    let mut s = setup(true);
    s.step(&[grant(A, 0, 1, 0)]);
    let mut changed = s.clone();
    let c = changed
        .powers
        .as_mut()
        .unwrap()
        .clocks
        .get_mut(&Power::Curtain)
        .unwrap();
    c.elapsed.insert(A, 2);
    assert_ne!(changed.state_hash(), s.state_hash());
    for (owner, elapsed) in [(A, 0), (A, 5), (B, 1), (OWNER_NEUTRAL, 1)] {
        let mut bad = s.clone();
        bad.powers
            .as_mut()
            .unwrap()
            .clocks
            .get_mut(&Power::Curtain)
            .unwrap()
            .elapsed
            .insert(owner, elapsed);
        assert!(bad.save_bytes().is_err());
    }
    assert!(!setup(false).within_build_limit(A, 0));
}

fn fire(owner: u8, power: Power, x: u16, y: u16) -> Command {
    Command::FirePower { owner, power, x, y }
}

#[test]
fn a_charged_device_needs_power_to_fire_and_an_unpowered_one_does_not() {
    let mut s = setup(true);
    s.enable_exploration(vec![0; 4]);
    s.step(&[grant(A, 0, 1, 0), grant(A, 2, 3, 0)]);
    for _ in 0..4 {
        s.step(&[]);
    }
    assert!(s.power_ready(A, Power::Curtain) && s.power_ready(A, Power::Reveal));
    s.buildings[1].power = -1;
    assert!(s.power_held(A, Power::Curtain) && !s.power_held(A, Power::Reveal));
    assert!(s.public_timers()[0].held);
    s.step(&[fire(A, Power::Curtain, 1, 1), fire(A, Power::Reveal, 1, 1)]);
    assert_eq!(s.power_shots().len(), 1, "only the reveal went off");
    assert_eq!(s.power_charge(A, Power::Curtain), Some((4, 4)));
    s.buildings[1].power = 0;
    s.step(&[fire(A, Power::Curtain, 1, 1)]);
    assert_eq!(s.power_charge(A, Power::Curtain), Some((1, 4)));
}

#[test]
fn a_reveal_reaches_ten_cells_at_most() {
    let ini = INI.replace("PsychicRevealRadius=2", "PsychicRevealRadius=15");
    assert_ne!(ini, INI);
    let mut s = Sim::new(42);
    s.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    s.configure_powers(
        &["Tower", "Post", "Scout", "Dummy"].map(String::from),
        &Rules::load(&IniFile::parse(&ini), &IniFile::default()),
        true,
    );
    s.enable_exploration(vec![0; 4]);
    s.step(&[grant(A, 2, 23, 0)]);
    s.step(&[]);
    s.step(&[fire(A, Power::Reveal, 0, 12)]);
    assert_eq!(
        s.cell_knowledge(A, 10, 12),
        Some(crate::CellKnowledge::Visible)
    );
    assert_eq!(
        s.cell_knowledge(A, 11, 12),
        Some(crate::CellKnowledge::Unexplored)
    );
}

#[test]
fn psychic_reveal_surveys_a_clipped_circle_for_one_refresh() {
    use crate::CellKnowledge::*;
    let mut s = setup(false);
    s.enable_exploration(vec![0; 4]);
    s.step(&[grant(A, 2, 15, -1)]);
    s.step(&[]);
    assert!(s.power_ready(A, Power::Reveal));
    let mut idle = reload(&s);
    idle.step(&[]);
    s.step(&[
        fire(OWNER_NEUTRAL, Power::Reveal, 0, 0),
        fire(B, Power::Reveal, 0, 0),
        fire(A, Power::Reveal, 24, 0),
    ]);
    assert_eq!(s.save_bytes().unwrap(), idle.save_bytes().unwrap());
    let shot = fire(A, Power::Reveal, 0, 0);
    s.step(&[shot, shot]);
    assert_eq!(s.cell_knowledge(A, 2, 0), Some(Visible), "tick 4, edge");
    assert_eq!(s.cell_knowledge(A, 2, 1), Some(Unexplored));
    assert_eq!(s.cell_knowledge(B, 0, 0), Some(Unexplored));
    assert_eq!(s.power_shots().len(), 1);
    assert_eq!(s.power_charge(A, Power::Reveal), Some((1, 2)));
    let mut loaded = reload(&s);
    assert!(loaded.power_shots().is_empty());
    for sim in [&mut s, &mut loaded] {
        assert_eq!(sim.cell_knowledge(A, 0, 0), Some(Visible));
        sim.step(&[]);
        assert_eq!(sim.cell_knowledge(A, 0, 0), Some(Explored));
        assert!(sim.power_shots().is_empty());
    }
    assert_eq!(s.state_hash(), loaded.state_hash());
}

#[test]
fn psychic_reveal_cannot_spend_without_a_viewpoint_or_after_provider_loss() {
    let mut s = setup(true);
    s.step(&[grant(A, 2, 1, 0)]);
    s.step(&[]);
    s.step(&[fire(A, Power::Reveal, 1, 1)]);
    assert!(s.power_ready(A, Power::Reveal));
    s.enable_exploration(vec![0; 4]);
    s.step(&[
        Command::Destroy {
            id: s.buildings[0].id,
        },
        fire(A, Power::Reveal, 1, 1),
    ]);
    assert!(s.power_shots().is_empty());
    assert_eq!(reload(&s).power_charge(A, Power::Reveal), None);
}

fn spawn(x: i32, y: i32, loco: crate::terrain::Loco) -> Command {
    Command::Spawn {
        kind: 4,
        x: crate::Fix::from_int(x),
        y: crate::Fix::from_int(y),
        loco,
        speed: crate::Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    }
}

#[test]
fn iron_curtain_protects_both_sides_through_the_last_tick() {
    use crate::terrain::Loco::*;
    let mut s = setup(true);
    s.step(&[
        grant(A, 0, 1, 0),
        grant(B, 3, 10, 0),
        spawn(11, 5, Track),
        spawn(10, 4, Foot),
        spawn(12, 4, Track),
        spawn(10, 5, Fly),
    ]);
    let tower = s.buildings[0].id;
    let house = s.buildings[1].id;
    let tank = s.units[0].id;
    let soldier = s.units[1].id;
    s.step(&[Command::AssignOwner { id: tank, owner: B }]);
    s.step(&[]);
    s.step(&[]);
    s.step(&[
        fire(A, Power::Curtain, 10, 4),
        Command::Destroy { id: tower },
    ]);
    assert_eq!(s.curtain_ticks(tank), 3, "tick 5, corner");
    assert_eq!(s.curtain_ticks(house), 3);
    assert!(s.units.iter().all(|u| u.id != soldier));
    assert_eq!(s.curtain_ticks(s.units[1].id), 0);
    assert_eq!(s.curtain_ticks(s.units[2].id), 0);
    assert_eq!(s.power_charge(A, Power::Curtain), None);
    let mut loaded = reload(&s);
    for left in (0..=3).rev() {
        for sim in [&mut s, &mut loaded] {
            assert_eq!(sim.curtain_ticks(tank), left);
            sim.apply_impact(tank, 25, None, None);
            sim.apply_impact(house, 25, None, None);
            let want = if left == 0 { 75 } else { 100 };
            assert_eq!(sim.units[0].hp, want);
            assert_eq!(sim.buildings[0].hp, want);
            sim.step(&[]);
        }
        assert_eq!(s.state_hash(), loaded.state_hash());
        assert_eq!(s.save_bytes().unwrap(), loaded.save_bytes().unwrap());
        loaded = reload(&loaded);
    }
}

#[test]
fn iron_curtain_blocks_blast_damage_and_drops_removed_targets() {
    use crate::{terrain::Loco::Track, Fix};
    let mut s = setup(true);
    let ini = "[BuildingTypes]\n0=Can\n[Can]\nExplodes=yes\nDeathWeapon=Burst\n\
         [Burst]\nDamage=30\nWarhead=Boom\n[Boom]\nCellSpread=4\nPercentAtMax=1\n\
         Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";
    let rules = Rules::load(&IniFile::parse(ini), &Default::default());
    let blast = crate::blast::Profile::load_death(&rules, "Burst", yr_rules::Decimal::ONE).unwrap();
    s.step(&[
        grant(A, 0, 1, 0),
        grant(B, 3, 10, 0),
        spawn(11, 5, Track),
        spawn(12, 4, Track),
    ]);
    for _ in 0..3 {
        s.step(&[]);
    }
    s.step(&[fire(A, Power::Curtain, 10, 4)]);
    s.apply_profile(blast, 0, (Fix::from_int(10), Fix::from_int(4)), None);
    assert_eq!(s.units[0].hp, 100);
    assert_eq!(s.units[1].hp, 70);
    assert_eq!(s.buildings[1].hp, 100);
    let tank = s.units[0].id;
    let mut bad = s.clone();
    bad.powers.as_mut().unwrap().cover.insert(tank, 4);
    assert!(bad.save_bytes().is_err());
    s.step(&[Command::Destroy { id: tank }]);
    assert_eq!(reload(&s).curtain_ticks(tank), 0);
}

#[test]
fn a_curtained_bomber_still_dies_in_its_own_blast() {
    use crate::terrain::Loco::Track;
    let mut s = setup(true);
    let ini = "[VehicleTypes]\n0=Truck\n[Truck]\nPrimary=Bomb\n\
         [Bomb]\nDamage=60\nROF=10\nRange=2\nProjectile=Unseen\nWarhead=Boom\nSuicide=yes\n\
         [Unseen]\nInviso=yes\n[Boom]\nCellSpread=3\nPercentAtMax=1\n\
         Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";
    let rules = Rules::load(&IniFile::parse(ini), &Default::default());
    let kinds = ["Tower", "Post", "Scout", "Dummy", "Truck"].map(String::from);
    s.configure_suicides(&kinds, &rules);
    s.step(&[
        grant(A, 0, 1, 0),
        spawn(10, 5, Track),
        spawn(11, 5, Track),
        spawn(12, 5, Track),
    ]);
    let ids: Vec<_> = s.units.iter().map(|u| u.id).collect();
    for u in &mut s.units[1..] {
        u.owner = B;
    }
    s.units[0].weapon = crate::WeaponSpec::from_rules(&rules, "Bomb");
    for _ in 0..3 {
        s.step(&[]);
    }
    // The field covers the truck and its target, and not the third vehicle.
    s.step(&[fire(A, Power::Curtain, 10, 5)]);
    assert_eq!(
        ids.iter()
            .map(|&i| s.curtain_ticks(i) > 0)
            .collect::<Vec<_>>(),
        [true, true, false]
    );
    s.step(&[Command::Attack {
        id: ids[0],
        target: ids[1],
    }]);
    assert!(s.units.iter().all(|u| u.id != ids[0]), "the truck survived");
    assert_eq!(
        s.units.iter().map(|u| (u.id, u.hp)).collect::<Vec<_>>(),
        [(ids[1], 100), (ids[2], 40)]
    );
    assert_eq!(reload(&s).curtain_ticks(ids[0]), 0);
}

#[test]
fn public_powers_reveal_only_the_device_and_warn_once() {
    use crate::CellKnowledge::*;
    let mut s = setup(true);
    s.enable_exploration(vec![0; 4]);
    s.step(&[grant(B, 0, 10, -1), grant(A, 0, 1, 0), grant(B, 2, 15, 0)]);
    let remote = s.buildings[0].id;
    assert_eq!(
        s.power_warnings(),
        &[(Power::Curtain, A), (Power::Curtain, B)]
    );
    assert_eq!(s.cell_knowledge(A, 10, 3), Some(Visible));
    assert_eq!(s.cell_knowledge(A, 11, 3), Some(Unexplored));
    assert_eq!(s.cell_knowledge(A, 15, 3), Some(Unexplored));
    assert_eq!(s.cell_knowledge(B, 1, 3), Some(Visible));
    let timers = s.public_timers();
    assert_eq!(timers.len(), 2);
    assert_eq!(
        (timers[0].owner, timers[0].left, timers[0].held),
        (A, 3, false)
    );
    assert_eq!(
        (timers[1].owner, timers[1].left, timers[1].held),
        (B, 4, true)
    );
    let mut s = reload(&s);
    assert!(s.power_warnings().is_empty());
    s.step(&[grant(A, 1, 6, 0)]);
    assert!(s.power_warnings().is_empty());
    s.step(&[Command::Destroy { id: remote }]);
    assert_eq!(s.cell_knowledge(A, 10, 3), Some(Explored));
    assert_eq!(s.public_timers().len(), 1);
    s.step(&[]);
    assert_eq!(s.public_timers()[0].left, 0);
    assert!(!s.public_timers()[0].held);
    s.buildings[0].power = -1;
    s.step(&[]);
    assert!(s.public_timers()[0].held);
    assert!(reload(&s).power_warnings().is_empty());
    s.step(&[grant(B, 0, 18, -1)]);
    assert_eq!(s.power_warnings(), &[(Power::Curtain, B)]);
    assert_eq!(s.public_timers()[1].left, 4);
}

#[test]
fn powers_announce_an_engineer_capture_without_transferring_charge() {
    let mut s = setup(true);
    let rules = Rules::load(
        &IniFile::parse(&format!(
            "{INI}\n[Tower]\nCapturable=yes\n[InfantryTypes]\n0=Worker\n[Worker]\nEngineer=yes\n"
        )),
        &Default::default(),
    );
    s.configure_engineers(
        &["Tower", "Post", "Scout", "Dummy", "Worker"].map(String::from),
        &rules,
    );
    s.step(&[grant(B, 0, 7, 0)]);
    for _ in 0..3 {
        s.step(&[]);
    }
    let id = s.next_id_peek();
    s.step(&[
        spawn(5, 3, crate::terrain::Loco::Foot),
        Command::AssignOwner { id, owner: A },
    ]);
    s.step(&[Command::Engineer {
        id,
        building: s.buildings[0].id,
        action: crate::EngineerAction::Capture,
    }]);
    for _ in 0..40 {
        if s.buildings[0].owner == A {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(s.power_warnings(), &[(Power::Curtain, A)]);
    assert_eq!(s.power_charge(B, Power::Curtain), None);
    assert_eq!(reload(&s).power_charge(A, Power::Curtain), Some((1, 4)));
}
