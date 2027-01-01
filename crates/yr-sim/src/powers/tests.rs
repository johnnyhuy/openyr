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
    s.buildings[3].power = -1;
    s.step(&[]);
    assert!(s.power_ready(A, Power::Curtain));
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
    s.buildings[0].power = -1;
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
    let rules=Rules::load(&IniFile::parse("[BuildingTypes]\n0=Can\n[Can]\nExplodes=yes\nDeathWeapon=Burst\n[Burst]\nDamage=30\nWarhead=Boom\n[Boom]\nCellSpread=4\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%"),&Default::default());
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
