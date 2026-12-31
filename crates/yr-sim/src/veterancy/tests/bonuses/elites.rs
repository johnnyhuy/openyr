//! What an elite fires. Each expected number is worked out from the rules
//! text here and in the parent, never read from the tables under test.
use super::*;

/// Same names as the parent, with an elite weapon in each kind of slot.
/// `Plain` lists no abilities, so it has the weapon and no bonus.
const ELITE: &str = "[Tank]
ElitePrimary=GunE
[Rifle]
OccupyWeapon=Window
ElitePrimary=SmallE
EliteSecondary=HeavyE
EliteOccupyWeapon=WindowE
[Mortar]
ElitePrimary=LobE
[Plain]
Primary=Lob
ElitePrimary=LobE
[Volley]
ElitePrimary=SalvoE
[Rack]
ElitePrimary=LaunchE
[Van]
ElitePrimary=GunE
WeaponCount=4
EliteWeapon1=GunE
EliteWeapon2=SmallE
EliteWeapon3=MendE
EliteWeapon4=GunE
[GunE]
Damage=40
ROF=50
Range=8
Projectile=Ray
Warhead=Pierce
[SmallE]
Damage=30
ROF=10
Range=7
Projectile=Ray
Warhead=Hit
[HeavyE]
Damage=45
ROF=25
Range=9
Projectile=Ray
Warhead=Pierce
[Window]
Damage=20
ROF=30
Range=3
Projectile=Ray
Warhead=Hit
[WindowE]
Damage=50
ROF=15
Range=3
Projectile=Ray
Warhead=Pierce
[MendE]
Damage=-90
ROF=40
Range=4
Projectile=Ray
Warhead=Hit
[LobE]
Damage=80
ROF=40
Range=11
Speed=32
Projectile=Shell
Warhead=BurstE
[SalvoE]
Damage=45
ROF=20
Burst=5
Range=10
Speed=32
Projectile=Shell
Warhead=BurstE
[LaunchE]
Damage=1
ROF=20
Burst=2
Range=14
Projectile=Ray
Spawner=yes
Warhead=Hit
[Pierce]
Bullets=yes
Verses=50%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[BurstE]
CellSpread=4
PercentAtMax=.25
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

fn range(extra: &str) -> Sim {
    let mut sim = arena_with(extra, Match::Current);
    let (rules, kinds) = (load(extra), kinds());
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    sim
}

fn with(extra: &str) -> Sim {
    let sim = range(&format!("{ELITE}{extra}"));
    assert!(sim.arms_elites());
    sim
}

/// A unit at that rank with the weapon these rules give its kind.
fn soldier(sim: &mut Sim, kind: u16, at: (u16, u16), rank: Rank) -> u32 {
    let id = put(sim, kind, OWNER_PLAYER, at, true);
    if kind == PLAIN {
        find(sim, id).weapon = WeaponSpec::trigger(&load(ELITE), "Lob");
    }
    give(sim, id, rank);
    id
}

fn dummy(sim: &mut Sim, at: (u16, u16)) -> u32 {
    put(sim, DUMMY, OWNER_ENEMY, at, false)
}

/// One tick that must leave a state a save accepts.
fn tick(sim: &mut Sim) {
    sim.step(&[]);
    if let Err(e) = sim.validate_save() {
        panic!("tick {}: {e}", sim.tick());
    }
}

/// Damage to a target in one shot, and the ticks to the shot after it.
fn volley(sim: &mut Sim, shooter: u32, target: u32) -> (i64, u64) {
    let gap = shots_by(sim, shooter, 2, tick)[0];
    let before = hp(sim, target);
    shots_by(sim, shooter, 1, tick);
    (before - hp(sim, target), gap)
}

fn held(sim: &Sim, id: u32) -> WeaponSpec {
    sim.unit_weapon(everyone(sim).find(|u| u.id == id).unwrap())
        .unwrap()
}

#[test]
fn an_elite_fires_the_first_weapon_its_type_names() {
    // 65 at 90 percent, with VeteranCombat=1.1 before the warhead. The elite
    // weapon does 40 * 1.1 = 44 at 50 percent, every 50 * 0.6 = 30 ticks.
    for (rank, damage, ticks, cells) in [
        (Rookie, 58, 60, 6),
        (Veteran, 63, 60, 6),
        (Elite, 22, 30, 8),
    ] {
        let mut sim = with("");
        let enemy = dummy(&mut sim, (9, 5));
        let tank = soldier(&mut sim, TANK, (5, 5), rank);
        assert_eq!(held(&sim, tank).range, Fix::from_int(cells), "{rank:?}");
        assert_eq!(volley(&mut sim, tank, enemy), (damage, ticks), "{rank:?}");
        // The event names the set the shot came from.
        let flagged =
            |e: &Event| matches!(e, Event::Fired { shooter, elite: true, .. } if *shooter == tank);
        assert_eq!(sim.events().iter().any(flagged), rank == Elite);
    }
}

#[test]
fn a_deployed_elite_fires_its_second_elite_weapon() {
    // 25 at 90 percent, 27 for a veteran whose ROF makes 15 ticks into 9. The
    // elite weapon does 45 * 1.1 = 49 at 50 percent, every 25 * 0.6 = 15.
    for (rank, damage, ticks, cells) in
        [(Rookie, 22, 15, 6), (Veteran, 24, 9, 6), (Elite, 24, 15, 9)]
    {
        let mut sim = with("");
        let rifle = soldier(&mut sim, RIFLE, (5, 5), rank);
        let stance = FiringStance::from_rules(&load(ELITE), "Rifle", RIFLE).unwrap();
        let deploy = find(&mut sim, rifle).stance_order(stance).unwrap();
        step(&mut sim, &[deploy]);
        for _ in 0..4 {
            step(&mut sim, &[]);
        }
        let enemy = dummy(&mut sim, (9, 5));
        assert_eq!(held(&sim, rifle).range, Fix::from_int(cells));
        assert_eq!(volley(&mut sim, rifle, enemy), (damage, ticks), "{rank:?}");
    }
}

/// A soldier of this rank at a window of the office.
fn posted(extra: &str, rank: Rank) -> (Sim, u32, u32) {
    let mut sim = with(extra);
    let building = site(&mut sim, OFFICE, OWNER_NEUTRAL, 10, 10);
    let id = soldier(&mut sim, RIFLE, (9, 10), rank);
    step(&mut sim, &[Command::EnterBuilding { id, building }]);
    run_until(&mut sim, "entry", |s| !s.occupants(building).is_empty());
    (sim, building, id)
}

#[test]
fn an_elite_at_a_window_fires_its_window_weapon() {
    // OccupyDamageMultiplier=1.2 makes 20 into 24 and 50 into 60, then a rank
    // adds a tenth. The interval is divided by 1.2 and rounded up after ROF.
    for (rank, damage, ticks) in [(Rookie, 21, 25), (Veteran, 23, 15), (Elite, 33, 8)] {
        let (mut sim, building, rifle) = posted("", rank);
        let enemy = dummy(&mut sim, (14, 11));
        assert_eq!(volley(&mut sim, rifle, enemy), (damage, ticks), "{rank:?}");
        assert!(sim.can_order_garrison_attack(building, enemy));
        let flagged = |e: &Event| matches!(e, Event::GarrisonFired { elite: true, .. });
        assert_eq!(sim.events().iter().any(flagged), rank == Elite);
    }
}

#[test]
fn a_window_without_a_name_of_its_own_follows_the_first_weapon() {
    // SmallE does 30 * 1.2 = 36, then 39 at 90 percent.
    let bare = "[Rifle]\nOccupyWeapon=none\nEliteOccupyWeapon=none\n";
    let (mut sim, _, rifle) = posted(bare, Elite);
    let enemy = dummy(&mut sim, (14, 11));
    assert_eq!(volley(&mut sim, rifle, enemy).0, 35);
    // A name for the elite alone still applies, since the window has a weapon.
    let (mut sim, _, rifle) = posted("[Rifle]\nOccupyWeapon=none\n", Elite);
    let enemy = dummy(&mut sim, (14, 11));
    assert_eq!(volley(&mut sim, rifle, enemy).0, 33);
    // The elite name defaults to the first elite weapon, not to OccupyWeapon.
    let (mut sim, _, rifle) = posted("[Rifle]\nEliteOccupyWeapon=none\n", Elite);
    let enemy = dummy(&mut sim, (14, 11));
    assert_eq!(volley(&mut sim, rifle, enemy).0, 35);
    // Without any elite name, the window keeps the ordinary one. 24 and 26.
    let plain = "[Rifle]\nEliteOccupyWeapon=none\nElitePrimary=none\n";
    let (mut sim, _, rifle) = posted(plain, Elite);
    let enemy = dummy(&mut sim, (14, 11));
    assert_eq!(volley(&mut sim, rifle, enemy).0, 23);
    // It also keeps it when the first elite weapon cannot fire at a window.
    let mute = "[Rifle]\nEliteOccupyWeapon=none\n[SmallE]\nDamage=30\nROF=0\n";
    let (mut sim, _, rifle) = posted(mute, Elite);
    let enemy = dummy(&mut sim, (14, 11));
    assert_eq!(volley(&mut sim, rifle, enemy).0, 23);
    // Neither can a weapon that no window can fire take the place of one
    // that works. 15 * 1.2 = 18, then 19 at 90 percent.
    let mute = format!("{bare}[SmallE]\nDamage=30\nROF=0\n");
    let (mut sim, _, rifle) = posted(&mute, Elite);
    let enemy = dummy(&mut sim, (14, 11));
    assert_eq!(volley(&mut sim, rifle, enemy).0, 17);
}

/// The inner limit and the layers a window can reach follow its weapon.
#[test]
fn a_window_checks_the_limits_of_the_weapon_it_fires() {
    for (rank, allowed) in [(Veteran, true), (Elite, false)] {
        for limit in [
            "[WindowE]\nRange=9\nMinimumRange=5\n[CombatDamage]\nOccupyWeaponRange=6\n",
            "[WindowE]\nProjectile=Sky\n[Sky]\nInviso=yes\nAA=yes\nAG=no\n",
        ] {
            let (mut sim, building, _) = posted(limit, rank);
            let enemy = dummy(&mut sim, (14, 11));
            assert_eq!(sim.can_order_garrison_attack(building, enemy), allowed);
            assert_eq!(hp(&sim, enemy) < 10_000, allowed, "{rank:?} {limit}");
        }
    }
}

/// A van of this rank with a passenger of that kind.
fn manned(extra: &str, kind: u16, rank: Rank) -> (Sim, u32) {
    let mut sim = with(extra);
    let id = soldier(&mut sim, VAN, (5, 5), rank);
    let crew = soldier(&mut sim, kind, (6, 5), Rookie);
    let carrier = id;
    step(&mut sim, &[Command::Board { id: crew, carrier }]);
    run_until(&mut sim, "boarding", |s| !s.passengers(id).is_empty());
    (sim, id)
}

#[test]
fn an_elite_carrier_fires_the_elite_weapon_of_its_passengers_slot() {
    // Slot two goes from 15 at 90 percent to 30 * 1.1 = 33 at 90 percent, and
    // from 20 ticks to 10 * 0.6.
    for (rank, damage, ticks) in [(Rookie, 13, 20), (Veteran, 14, 20), (Elite, 29, 6)] {
        let (mut sim, van) = manned("", RIFLE, rank);
        let enemy = dummy(&mut sim, (9, 5));
        assert_eq!(volley(&mut sim, van, enemy), (damage, ticks), "{rank:?}");
    }
    // The repair arm is a slot like any other. 90 * 1.1 = 99 at 90 percent.
    // One that never reloads leaves the usual arm in place, 50 * 1.1 = 55.
    for (arm, repaired) in [("", 89), ("[MendE]\nROF=0\n", 49)] {
        let (mut sim, van) = manned(arm, MEDIC, Elite);
        let hurt = soldier(&mut sim, TANK, (7, 5), Rookie);
        find(&mut sim, hurt).hp = 1_000;
        let repair = Command::RepairVehicle {
            id: van,
            target: hurt,
        };
        step(&mut sim, &[repair]);
        run_until(&mut sim, "repair", |s| hp(s, hurt) > 1_000);
        assert_eq!(hp(&sim, hurt), 1_000 + repaired);
        assert!(sim.save_bytes().is_ok(), "{arm}");
    }
    // Slot four has an elite name and no weapon, so it stays empty. The van
    // fires its own first weapon instead.
    let gap = "[Rifle]\nIFVMode=3\n";
    let (sim, van) = manned(gap, RIFLE, Rookie);
    assert_eq!(held(&sim, van).damage, 65);
    let (sim, van) = manned(gap, RIFLE, Elite);
    assert_eq!(held(&sim, van).damage, 40);
}

#[test]
fn a_type_without_an_elite_weapon_keeps_its_own() {
    // Each of these leaves the tank as it was before elite weapons.
    let cases = [
        "[Tank]\nPrimary=Gun\n",
        // The Mirage Tank of the installed rules, which has no second weapon.
        "[Tank]\nEliteSecondary=GunE\n",
        "[Tank]\nEliteWeapon1=GunE\n",
        "[Tank]\nElitePrimary=gun\n",
        "[Tank]\nElitePrimary=Nowhere\n",
        "[Tank]\nElitePrimary=Dud\n[Dud]\nDamage=90\nWarhead=Hit\n",
        "[Tank]\nElitePrimary=Dud\n[Dud]\nDamage=0\nROF=9\nRange=9\nWarhead=Hit\n",
        "[Tank]\nElitePrimary=Dud\n[Dud]\nDamage=90\nRange=9\nWarhead=Hit\n",
    ];
    for extra in cases {
        let mut sim = range(extra);
        assert!(!sim.arms_elites(), "{extra}");
        assert!(!String::from_utf8_lossy(&sim.save_bytes().unwrap()).contains("elites"));
        let enemy = dummy(&mut sim, (9, 5));
        let tank = soldier(&mut sim, TANK, (5, 5), Elite);
        // The bonuses alone: 71 at 90 percent every 36 ticks.
        assert_eq!(volley(&mut sim, tank, enemy), (63, 36), "{extra}");
    }
    // Neither does a missing name in a slot that does no damage.
    assert!(!range("[Van]\nEliteWeapon3=Nowhere\n").arms_elites());
    // In a match with elite weapons, the other types still have their own.
    let mut sim = with("[Tank]\nElitePrimary=none\n");
    let enemy = dummy(&mut sim, (9, 5));
    let tank = soldier(&mut sim, TANK, (5, 5), Elite);
    assert_eq!(volley(&mut sim, tank, enemy), (63, 36));
}

#[test]
fn only_a_match_that_can_make_elites_has_the_table() {
    let (rules, kinds) = (load(ELITE), kinds());
    let mut older = arena_with(ELITE, Match::Older);
    older.configure_elite_weapons(&kinds, &rules);
    assert!(!older.arms_elites());
    // Part one of the ranks is enough, and then there are no bonuses.
    let mut marker = arena_with(ELITE, Match::Marker);
    marker.configure_elite_weapons(&kinds, &rules);
    let enemy = dummy(&mut marker, (9, 5));
    let tank = soldier(&mut marker, TANK, (5, 5), Elite);
    assert_eq!(volley(&mut marker, tank, enemy), (20, 50));
    // No unit gets past veteran here, and a structure has no rank to fire at.
    assert!(!range(&format!("{ELITE}[General]\nVeteranCap=1\n")).arms_elites());
    let closed: String = ["Tank", "Rifle", "Mortar", "Plain", "Volley", "Rack", "Van"]
        .map(|id| format!("[{id}]\nTrainable=no\n"))
        .concat();
    assert!(!range(&format!("{ELITE}{closed}")).arms_elites());
    let site = "[Office]\nTrainable=yes\nPrimary=Gun\nElitePrimary=GunE\n";
    assert!(!range(site).arms_elites());
}

#[test]
fn a_longer_elite_range_opens_fire_without_moving() {
    // The target is seven cells away. The ordinary gun reaches six.
    for (rank, waits) in [(Veteran, false), (Elite, true)] {
        let mut sim = with("");
        let enemy = dummy(&mut sim, (12, 5));
        let tank = soldier(&mut sim, TANK, (5, 5), rank);
        for _ in 0..3 {
            step(&mut sim, &[]);
        }
        // Nobody ordered it, so this is also what it picks for itself.
        assert_eq!(find(&mut sim, tank).attack == Some(enemy), waits);
        step(&mut sim, &[attack(tank, enemy)]);
        run_until(&mut sim, "hit", |s| hp(s, enemy) < 10_000);
        assert_eq!(find(&mut sim, tank).x == centre(5), waits, "{rank:?}");
    }
}

#[test]
fn a_shorter_elite_range_closes_in_after_the_promotion() {
    let mut sim = with("[GunE]\nRange=3\n");
    let enemy = dummy(&mut sim, (10, 5));
    let tank = soldier(&mut sim, TANK, (5, 5), Veteran);
    step(&mut sim, &[attack(tank, enemy)]);
    run_until(&mut sim, "hit", |s| hp(s, enemy) < 10_000);
    assert_eq!(find(&mut sim, tank).x, centre(5));
    give(&mut sim, tank, Elite);
    let before = hp(&sim, enemy);
    run_until(&mut sim, "closing in", |s| hp(s, enemy) < before);
    let gap = (centre(10) - find(&mut sim, tank).x).raw();
    assert!((1..=3 * 256).contains(&gap), "{gap}");
}

#[test]
fn an_inner_limit_belongs_to_the_weapon_that_has_it() {
    for (extra, rank, allowed) in [
        ("[GunE]\nMinimumRange=3\n", Veteran, true),
        ("[GunE]\nMinimumRange=3\n", Elite, false),
        ("[Gun]\nMinimumRange=3\n", Veteran, false),
        ("[Gun]\nMinimumRange=3\n", Elite, true),
    ] {
        let mut sim = with(extra);
        // The gun is ready as soon as there is something to shoot at.
        let tank = soldier(&mut sim, TANK, (5, 5), rank);
        let enemy = dummy(&mut sim, (7, 5));
        let u = find(&mut sim, tank).clone();
        assert_eq!(sim.can_attack_target(&u, enemy), allowed, "{extra}{rank:?}");
        for _ in 0..3 {
            step(&mut sim, &[]);
        }
        assert_eq!(hp(&sim, enemy) < 10_000, allowed, "{extra}{rank:?}");
    }
}

/// A tank with a second gun for aircraft only, both with elite versions.
const FLAK: &str = "[Tank]
Secondary=Flak
EliteSecondary=FlakE
[Gun]
Projectile=Slug
[GunE]
Projectile=Slug
[Slug]
Inviso=yes
AA=no
AG=yes
[Flak]
Damage=35
ROF=25
Range=10
Projectile=Sky
Warhead=Hit
[FlakE]
Damage=20
ROF=15
Range=8
Projectile=Sky
Warhead=Hit
[Sky]
Inviso=yes
AA=yes
AG=no
";

fn flyer(sim: &mut Sim, at: (u16, u16)) -> u32 {
    let id = dummy(sim, at);
    find(sim, id).loco = Loco::Fly;
    id
}

#[test]
fn the_gun_for_aircraft_has_its_own_elite_version() {
    // The Flak Track of the installed rules, whose elite gun reaches 8 cells
    // instead of 10. 35 and 38 at 90 percent, then 20 * 1.1 = 22.
    for (rank, damage, ticks) in [(Rookie, 31, 25), (Veteran, 34, 25), (Elite, 19, 9)] {
        let mut sim = with(FLAK);
        let plane = flyer(&mut sim, (12, 5));
        let tank = soldier(&mut sim, TANK, (5, 5), rank);
        assert!(sim.attack_uses_secondary(tank, plane));
        assert_eq!(volley(&mut sim, tank, plane), (damage, ticks), "{rank:?}");
        let ground = dummy(&mut sim, (8, 5));
        assert!(!sim.attack_uses_secondary(tank, ground));
    }
    // Nine cells away is in reach of the ordinary gun only.
    let mut sim = with(FLAK);
    let plane = flyer(&mut sim, (14, 5));
    let tank = soldier(&mut sim, TANK, (5, 5), Veteran);
    step(&mut sim, &[attack(tank, plane)]);
    run_until(&mut sim, "hit", |s| hp(s, plane) < 10_000);
    assert_eq!(find(&mut sim, tank).x, centre(5));
    give(&mut sim, tank, Elite);
    let before = hp(&sim, plane);
    run_until(&mut sim, "closing in", |s| hp(s, plane) < before);
    let gap = (centre(14) - find(&mut sim, tank).x).raw();
    assert!((7 * 256..=8 * 256).contains(&gap), "{gap}");
}

#[test]
fn an_elite_without_a_gun_for_aircraft_leaves_them_alone() {
    // Only the ordinary first weapon reaches both layers. One whose
    // projectile has no section says nothing about layers and has no limit.
    let slug = "[GunE]\nProjectile=Slug\n[Slug]\nInviso=yes\nAA=no\nAG=yes\n";
    let any = "[Gun]\nProjectile=Any\n[Any]\nInviso=yes\nAA=yes\nAG=yes\n";
    let blank = "[Gun]\nProjectile=Blank\n";
    for (gun, rank, allowed) in [
        (any, Veteran, true),
        (any, Elite, false),
        (blank, Veteran, true),
        (blank, Elite, false),
    ] {
        let mut sim = with(&format!("{slug}{gun}"));
        let tank = soldier(&mut sim, TANK, (28, 20), rank);
        let plane = flyer(&mut sim, (9, 5));
        find(&mut sim, tank).x = centre(5);
        find(&mut sim, tank).y = centre(5);
        step(&mut sim, &[]);
        step(&mut sim, &[]);
        if gun == any {
            assert_eq!(hp(&sim, plane) < 10_000, allowed, "{rank:?}");
        }
        let u = find(&mut sim, tank).clone();
        assert_eq!(sim.can_attack_target(&u, plane), allowed);
        // The computer picks a target with the same checks.
        find(&mut sim, tank).attack = None;
        crate::ai::attack_quarry(&mut sim, &[tank], 1, &[], |owner| owner == OWNER_ENEMY);
        let chosen = find(&mut sim, tank).attack;
        assert_eq!(chosen == Some(plane), allowed, "{rank:?}");
    }
}

/// Damage to the target and one cell away from a round of `base` whose
/// falloff reaches a quarter at four cells.
fn wide(base: i64) -> (i64, i64) {
    (base, base * 13 / 16)
}

/// A round in the air towards two dummies, fired at this rank.
fn airborne(kind: u16, rank: Rank) -> (Sim, u32, [u32; 2]) {
    let mut sim = with("");
    let near = [(13, 5), (13, 6)].map(|at| dummy(&mut sim, at));
    let gun = soldier(&mut sim, kind, (28, 20), rank);
    let u = find(&mut sim, gun);
    (u.x, u.y) = (centre(5), centre(5));
    step(&mut sim, &[attack(gun, near[0])]);
    run_until(&mut sim, "launch", |s| !s.projectiles().is_empty());
    find(&mut sim, gun).cooldown = 900;
    find(&mut sim, gun).cancel_salvo();
    (sim, gun, near)
}

#[test]
fn an_elite_round_keeps_its_own_area_with_and_without_the_bonus() {
    // Lob is 55 at half with half left at two cells, for both kinds. LobE is
    // 80 at full strength. Only the mortar has FIREPOWER, which makes it 88.
    for (kind, rank, expected) in [
        (PLAIN, Rookie, area(55)),
        (PLAIN, Veteran, area(55)),
        (PLAIN, Elite, wide(80)),
        (MORTAR, Rookie, area(55)),
        (MORTAR, Veteran, area(60)),
        (MORTAR, Elite, wide(88)),
    ] {
        let (sim, gun, near) = airborne(kind, rank);
        let mut lost = sim.clone();
        assert_eq!(landed(sim, near), expected, "{kind} {rank:?}");
        step(&mut lost, &[Command::Destroy { id: gun }]);
        assert_eq!(landed(lost, near), expected, "lost {kind} {rank:?}");
    }
}

#[test]
fn a_round_in_the_air_ignores_a_later_promotion() {
    for (kind, damage) in [(PLAIN, 55), (MORTAR, 60)] {
        let (mut sim, gun, near) = airborne(kind, Veteran);
        give(&mut sim, gun, Elite);
        assert_eq!(landed(sim, near), area(damage));
    }
}

#[test]
fn a_window_soldier_fires_an_elite_area_round() {
    let area = "[Rifle]\nEliteOccupyWeapon=LobE\n";
    let (mut sim, _, _) = posted(area, Elite);
    let near = [(14, 11), (14, 12)].map(|at| dummy(&mut sim, at));
    run_until(&mut sim, "launch", |s| !s.projectiles().is_empty());
    let id = sim.projectiles()[0].origin.unwrap().shooter;
    find(&mut sim, id).cooldown = 900;
    // 80 * 1.2 = 96, then 105.
    assert_eq!(landed(sim, near), wide(105));
}

#[test]
fn a_window_keeps_the_usual_shell_when_the_elite_weapon_is_too_weak_for_it() {
    // Half of SmallE is nothing. Half of 55 is 27, then 29 with FIREPOWER.
    let weak = "[Rifle]\nPrimary=Lob\nOccupyWeapon=none\nEliteOccupyWeapon=none\n\
        [SmallE]\nDamage=1\n[CombatDamage]\nOccupyDamageMultiplier=.5\n";
    let (mut sim, _, _) = posted(weak, Elite);
    let near = [(14, 11), (14, 12)].map(|at| dummy(&mut sim, at));
    run_until(&mut sim, "launch", |s| !s.projectiles().is_empty());
    let id = sim.projectiles()[0].origin.unwrap().shooter;
    find(&mut sim, id).cooldown = 900;
    assert_eq!(landed(sim, near), area(29));
}

/// Damage of each round this unit fires over so many ticks, by tick.
fn rounds(sim: &mut Sim, gun: u32, ticks: u32) -> Vec<(u64, i64)> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        sim.drain_events();
        step(sim, &[]);
        let fired = |e: &Event| matches!(e, Event::Fired { shooter, .. } if *shooter == gun);
        if sim.events().iter().any(fired) {
            let last = sim.projectiles().last().unwrap();
            out.push((sim.tick(), last.origin.unwrap().damage));
        }
    }
    out
}

/// The unit is promoted after its first round, between two ticks.
fn promoted_after_one_round(extra: &str) -> Vec<(u64, i64)> {
    let mut sim = with(extra);
    let enemy = dummy(&mut sim, (13, 5));
    let gun = soldier(&mut sim, VOLLEY, (28, 20), Veteran);
    let u = find(&mut sim, gun);
    (u.x, u.y) = (centre(5), centre(5));
    step(&mut sim, &[attack(gun, enemy)]);
    let start = sim.tick();
    assert!(find(&mut sim, gun).burst.is_some());
    give(&mut sim, gun, Elite);
    // The state on this tick has a round of the old burst and the new rank.
    let bytes = sim.save_bytes().unwrap();
    let copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    rounds(&mut sim, gun, 40)
        .into_iter()
        .map(|(tick, damage)| (tick - start, damage))
        .collect()
}

#[test]
fn a_promotion_in_a_burst_finishes_it_with_the_elite_weapon() {
    // Three rounds of 38 become five of 45 * 1.1 = 49, of which one has gone.
    // The elite reload is 20 * 0.6 = 12, counted from the last round.
    let elite = [1, 2, 3, 4, 16, 17, 18, 19, 20, 32, 33, 34, 35, 36];
    assert_eq!(promoted_after_one_round(""), elite.map(|tick| (tick, 49)));
    // A burst of one has nothing left to fire. The old reload of 30 runs out
    // first, then the elite one.
    let single = "[SalvoE]\nBurst=1\n";
    assert_eq!(promoted_after_one_round(single), [(30, 49)]);
    // Neither has a weapon that hits at once.
    let mut sim = with("[SalvoE]\nProjectile=Ray\n");
    let enemy = dummy(&mut sim, (13, 5));
    let gun = soldier(&mut sim, VOLLEY, (28, 20), Veteran);
    let u = find(&mut sim, gun);
    (u.x, u.y) = (centre(5), centre(5));
    step(&mut sim, &[attack(gun, enemy)]);
    give(&mut sim, gun, Elite);
    assert_eq!(shots(&mut sim, gun, 2), [12]);
}

#[test]
fn the_shot_that_earns_the_rank_is_not_an_elite_one() {
    let mut sim = with("");
    let weak = put(&mut sim, PLAIN, OWNER_ENEMY, (28, 20), false);
    find(&mut sim, weak).hp = 60;
    let tank = soldier(&mut sim, TANK, (5, 5), Veteran);
    find(&mut sim, tank).experience = 600;
    let u = find(&mut sim, weak);
    (u.x, u.y) = (centre(9), centre(5));
    sim.drain_events();
    step(&mut sim, &[attack(tank, weak)]);
    assert_eq!(record(&sim, tank).1, Elite);
    let shot = |sim: &Sim| {
        sim.events().iter().find_map(|e| match *e {
            Event::Fired { elite, .. } => Some(elite),
            _ => None,
        })
    };
    assert_eq!(shot(&sim), Some(false));
    let enemy = dummy(&mut sim, (9, 5));
    sim.drain_events();
    run_until(&mut sim, "next shot", |s| hp(s, enemy) < 10_000);
    assert_eq!(shot(&sim), Some(true));
    assert_eq!(hp(&sim, enemy), 10_000 - 22);
}

#[test]
fn a_round_that_lands_can_promote_the_unit_before_the_next() {
    let mut sim = with("");
    let enemy = dummy(&mut sim, (13, 5));
    let weak = put(&mut sim, PLAIN, OWNER_ENEMY, (13, 6), false);
    let gun = soldier(&mut sim, VOLLEY, (28, 20), Veteran);
    let u = find(&mut sim, gun);
    (u.x, u.y) = (centre(5), centre(5));
    u.experience = 600;
    // The second round to land finishes it, as the next salvo begins.
    find(&mut sim, weak).hp = 15;
    step(&mut sim, &[attack(gun, enemy)]);
    run_until(&mut sim, "promotion", |s| record(s, gun).1 == Elite);
    let u = find(&mut sim, gun);
    assert!(u.burst.is_some());
    assert_eq!(u.cooldown, 30);
    // One round of the old salvo has gone, so four elite ones follow.
    let ticks: Vec<_> = rounds(&mut sim, gun, 16).into_iter().collect();
    let first = ticks[0].0;
    let ticks: Vec<_> = ticks.iter().map(|&(t, d)| (t - first, d)).collect();
    assert_eq!(ticks, [(0, 49), (1, 49), (2, 49), (3, 49), (15, 49)]);
}

#[test]
fn a_launcher_changes_its_missile_timing_across_a_promotion() {
    // ROF=40 is 24 for a veteran and 20 is 12 for an elite. The two missiles
    // of a pair stay four ticks apart, and a slot needs 25 ticks to refill.
    let arena = with("");
    for (first, later, waits) in [
        (Rookie, Rookie, 1),
        (Veteran, Veteran, 1),
        (Rookie, Elite, 30),
        (Veteran, Elite, 30),
        (Elite, Elite, 1),
    ] {
        for wait in 0..waits {
            let mut sim = arena.clone();
            let enemy = dummy(&mut sim, (18, 5));
            let rack = soldier(&mut sim, RACK, (28, 20), first);
            let u = find(&mut sim, rack);
            (u.x, u.y) = (centre(5), centre(5));
            // Thirteen cells is in reach of the elite weapon only.
            if first != Elite {
                find(&mut sim, enemy).x = centre(15);
            }
            step(&mut sim, &[attack(rack, enemy)]);
            assert_eq!(sim.projectiles().len(), 1, "{first:?}");
            assert_eq!(sim.projectiles()[0].launch.unwrap().elite, first == Elite);
            for _ in 0..wait {
                tick(&mut sim);
            }
            give(&mut sim, rack, later);
            // Whatever is left of the pair must load on each tick from here.
            let mut fired = Vec::new();
            for _ in 0..75 {
                sim.drain_events();
                tick(&mut sim);
                for e in sim.events() {
                    if let Event::Fired { elite, .. } = *e {
                        assert_eq!(elite, later == Elite, "{first:?} {wait}");
                        fired.push(sim.tick());
                    }
                }
            }
            let gaps: Vec<_> = fired.windows(2).map(|w| w[1] - w[0]).collect();
            // The interval, or the refill of a slot where that takes longer.
            let reload = match later {
                Rookie => 40,
                Veteran => 24,
                Elite => 12,
            };
            assert!(gaps.contains(&4), "{gaps:?}");
            let longest = *gaps.iter().max().unwrap();
            assert_eq!(
                longest,
                u64::max(reload, 25 - 4),
                "{first:?} {wait} {gaps:?}"
            );
        }
    }
}

#[test]
fn a_launcher_whose_elite_weapon_fires_one_missile_drops_the_second() {
    for single in [
        "[LaunchE]\nBurst=1\n",
        "[LaunchE]\nSpawner=no\n",
        "[Rack]\nElitePrimary=LobE\n",
    ] {
        let arena = with(single);
        for wait in 0..30 {
            let mut sim = arena.clone();
            let enemy = dummy(&mut sim, (13, 5));
            let rack = soldier(&mut sim, RACK, (28, 20), Veteran);
            let u = find(&mut sim, rack);
            (u.x, u.y) = (centre(5), centre(5));
            step(&mut sim, &[attack(rack, enemy)]);
            for _ in 0..wait {
                tick(&mut sim);
            }
            give(&mut sim, rack, Elite);
            let gaps = shots_by(&mut sim, rack, 3, tick);
            let pace = if single.contains("LobE") { 24 } else { 12 };
            assert_eq!(gaps[1], pace, "{single}{wait}");
        }
    }
}

#[test]
fn an_elite_missile_follows_its_own_motor() {
    let slow =
        "[AircraftTypes]\n1=Dart\n[Rack]\nPrimary=Launch\n[Dart]\nMissileSpawn=yes\nSpeed=8\n";
    let mut sim = with(slow);
    let near = [(13, 5), (13, 6)].map(|at| dummy(&mut sim, at));
    let rack = soldier(&mut sim, RACK, (28, 20), Elite);
    let u = find(&mut sim, rack);
    (u.x, u.y) = (centre(5), centre(5));
    step(&mut sim, &[attack(rack, near[0])]);
    // The launcher can go before its missile lands.
    step(&mut sim, &[Command::Destroy { id: rack }]);
    // TestDamage=70 and FIREPOWER make 77 at half.
    assert_eq!(landed(sim, near), area(77));
}

/// Every kind at once, with units on the edge of a promotion.
fn brawl(mode: Match) -> (Sim, Vec<u32>) {
    let mut sim = arena_with(ELITE, mode);
    let (rules, kinds) = (load(ELITE), kinds());
    sim.configure_minimum_ranges(&kinds, &rules);
    if mode == Match::Current {
        sim.configure_elite_weapons(&kinds, &rules);
        assert!(sim.arms_elites());
    }
    let building = site(&mut sim, OFFICE, OWNER_NEUTRAL, 10, 10);
    let mut ids = Vec::new();
    for (kind, at) in [
        (RIFLE, (9, 11)),
        (RIFLE, (12, 14)),
        (TANK, (20, 5)),
        (TANK, (20, 7)),
        (MORTAR, (20, 9)),
        (VOLLEY, (20, 11)),
        (VOLLEY, (20, 13)),
        (RACK, (18, 15)),
        (RACK, (18, 17)),
        (VAN, (20, 19)),
        (RIFLE, (19, 19)),
        (RIFLE, (20, 21)),
    ] {
        let id = put(&mut sim, kind, OWNER_PLAYER, at, true);
        if mode != Match::Older {
            // One more kill makes each of them an elite.
            find(&mut sim, id).experience = 599;
        }
        find(&mut sim, id).hp = 9_000;
        ids.push(id);
    }
    if mode != Match::Older {
        // The passenger's weapon is the ordinary one until its carrier is.
        give(&mut sim, ids[9], Elite);
    }
    let stance = FiringStance::from_rules(&rules, "Rifle", RIFLE).unwrap();
    let deploy = find(&mut sim, ids[11]).stance_order(stance).unwrap();
    let enter = |id| Command::EnterBuilding { id, building };
    let carrier = ids[9];
    sim.step(&[
        enter(ids[0]),
        enter(ids[1]),
        Command::Board {
            id: ids[10],
            carrier,
        },
        deploy,
    ]);
    (sim, ids)
}

#[test]
fn a_match_saves_and_resumes_on_every_tick_around_each_promotion() {
    let (mut sim, _) = brawl(Match::Current);
    sim.set_field_timing(vec![5; NAMES.len()]);
    let mut saved = sim.save_bytes().unwrap();
    let mut seen = BTreeSet::new();
    for tick in 0..260u32 {
        let mut commands = Vec::new();
        if tick % 9 == 0 {
            commands = wave(&sim, tick);
            // One more in front of the windows.
            let id = sim.next_id_peek() + 2;
            let mut near = spawn(id, PLAIN, OWNER_ENEMY, (14, 9), None);
            if let Command::Spawn { hp, .. } = &mut near[0] {
                *hp = 10;
            }
            commands.extend(near);
        }
        let before: BTreeMap<_, _> = everyone(&sim).map(|u| (u.id, sim.rank(u))).collect();
        let mut copy = Sim::from_save_bytes(&saved).unwrap();
        copy.step(&commands);
        sim.drain_events();
        sim.step(&commands);
        copy.events.clone_from(&sim.events);
        saved = (sim.save_bytes()).unwrap_or_else(|e| panic!("tick {tick}: {e}"));
        assert_eq!(copy.state_hash(), sim.state_hash(), "tick {tick}");
        assert_eq!(copy.save_bytes().unwrap(), saved, "tick {tick}");
        let promoted: Vec<_> = everyone(&sim)
            .filter(|u| sim.rank(u) == Elite && before.get(&u.id) == Some(&Veteran))
            .collect();
        for u in &promoted {
            let shell = sim.projectiles().iter().any(|p| p.owner == u.id);
            for (state, name) in [
                (true, "promoted"),
                (u.rack.is_some(), "promoted with a pair"),
                (shell, "promoted with a shot in the air"),
                (u.infantry_phase().is_some(), "promoted while deployed"),
                (
                    sim.contained_units().any(|c| c.id == u.id),
                    "promoted at a window",
                ),
            ] {
                if state {
                    seen.insert(name);
                }
            }
        }
        for e in sim.events() {
            match *e {
                Event::Fired {
                    elite: true,
                    mode: Some(_),
                    ..
                } => seen.insert("elite passenger slot"),
                Event::GarrisonFired { elite: true, .. } => seen.insert("elite window"),
                _ => false,
            };
        }
        if (sim.projectiles().iter()).any(|p| p.launch.is_some_and(|l| l.elite)) {
            seen.insert("elite missile");
        }
    }
    println!("{seen:?}");
    for name in [
        "promoted with a pair",
        "promoted with a shot in the air",
        "promoted while deployed",
        "promoted at a window",
        "elite passenger slot",
        "elite window",
        "elite missile",
    ] {
        assert!(seen.contains(name), "never saw {name}: {seen:?}");
    }
}

/// One number for every state and every byte of a match.
fn digest(mut sim: Sim) -> (u64, u64) {
    let mut all = 0;
    for tick in 0..300u32 {
        let commands = if tick % 9 == 0 {
            wave(&sim, tick)
        } else {
            Vec::new()
        };
        sim.step(&commands);
        let mut h = Hasher::new();
        h.write_u64(all);
        h.write_u64(sim.state_hash());
        let bytes = sim.save_bytes().unwrap();
        h.write_u64(bytes.len() as u64);
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            h.write_u64(u64::from_le_bytes(word));
        }
        all = h.finish();
    }
    (sim.state_hash(), all)
}

/// Measured with this same loop at commit c6ae0acd, before elite weapons.
/// The byte digest was measured again after #1804, when every shot began
/// carrying its firer's house; the state hash did not move.
#[test]
fn a_match_from_part_two_keeps_every_hash_and_byte() {
    let (sim, _) = melee(Match::Current);
    assert!(sim.grants_rank_bonuses() && !sim.arms_elites());
    assert_eq!(digest(sim), (10364626931518563313, 11692252077160098098));
}

#[test]
fn a_save_without_the_table_keeps_the_ordinary_weapons() {
    for mode in [Match::Older, Match::Marker, Match::Current] {
        let mut sim = arena_with(ELITE, mode);
        let enemy = dummy(&mut sim, (9, 5));
        let tank = soldier(&mut sim, TANK, (5, 5), Rookie);
        if mode != Match::Older {
            give(&mut sim, tank, Elite);
        }
        let text = String::from_utf8_lossy(&sim.save_bytes().unwrap()).into_owned();
        assert!(!text.contains("elite"));
        let expected = if mode == Match::Current {
            (63, 36)
        } else {
            (58, 60)
        };
        assert_eq!(volley(&mut sim, tank, enemy), expected);
    }
}

#[test]
fn a_changed_table_changes_the_hash_and_a_damaged_one_is_refused() {
    let mut sim = with(FLAK);
    for (kind, at) in [(TANK, (5, 5)), (VOLLEY, (5, 9))] {
        soldier(&mut sim, kind, at, Elite);
    }
    let table = serde_json::to_value(&sim.elites).unwrap();
    let hash = sim.state_hash();
    type Edit = fn(&mut serde_json::Value);
    let try_with = |edit: Edit| {
        let (mut changed, mut table) = (sim.clone(), table.clone());
        edit(&mut table);
        assert_ne!(table, serde_json::to_value(&sim.elites).unwrap());
        changed.elites = serde_json::from_value(table).unwrap();
        changed
    };
    let valid: [(&str, Edit); 7] = [
        ("damage", |t| t["weapons"]["0"]["64"]["damage"] = 41.into()),
        ("interval", |t| {
            t["weapons"]["1"]["66"]["rof_ticks"] = 16.into();
        }),
        ("burst", |t| t["tables"]["bursts"]["3"]["64"] = 4.into()),
        ("area", |t| {
            t["tables"]["blasts"]["8"]["64"]["radius"] = 512.into();
        }),
        ("target", |t| {
            t["tables"]["target_rules"]["2"]["slots"]["64"] = "Both".into();
        }),
        ("limit", |t| {
            t["tables"]["minimum_ranges"] = serde_json::json!(
                {"0": {"primary": 256, "secondary": 0, "occupant": 0, "numbered": {}}}
            );
        }),
        ("missile", |t| {
            t["tables"]["launchers"]["4"]["delay"] = 9.into();
        }),
    ];
    for (name, edit) in valid {
        let changed = try_with(edit);
        assert_ne!(changed.state_hash(), hash, "{name}");
        assert!(changed.save_bytes().is_ok(), "{name}");
    }
    let damaged: [(&str, Edit); 15] = [
        ("a kind with no slots", |t| {
            t["weapons"]["0"] = serde_json::json!({});
        }),
        ("a kind that is never elite", |t| {
            t["weapons"]["11"] = t["weapons"]["0"].clone();
        }),
        ("tables for a kind without a weapon", |t| {
            t["weapons"].as_object_mut().unwrap().remove("3");
        }),
        ("tables alone", |t| t["weapons"] = serde_json::json!({})),
        ("a slot past the last", |t| {
            t["weapons"]["0"]["67"] = t["weapons"]["0"]["64"].clone();
        }),
        ("a passenger slot the carrier lacks", |t| {
            t["weapons"]["5"]["3"] = t["weapons"]["5"]["0"].clone();
        }),
        ("a passenger slot on a tank", |t| {
            t["weapons"]["0"]["0"] = t["weapons"]["0"]["64"].clone();
        }),
        ("a window for a tank", |t| {
            t["weapons"]["0"]["66"] = t["weapons"]["0"]["64"].clone();
        }),
        ("a window without a reload", |t| {
            t["weapons"]["1"]["66"]["rof_ticks"] = 0.into();
        }),
        ("a stance without damage", |t| {
            t["weapons"]["1"]["65"]["damage"] = 0.into();
        }),
        ("an unbounded range", |t| {
            t["weapons"]["0"]["64"]["range"] = i32::MAX.into();
        }),
        ("a burst of one", |t| {
            t["tables"]["bursts"]["3"]["64"] = 1.into();
        }),
        ("an area without its ranked one", |t| {
            t["tables"]["blasts"]["2"]
                .as_object_mut()
                .unwrap()
                .remove("192");
        }),
        ("a ranked area for a kind without FIREPOWER", |t| {
            t["tables"]["blasts"]["8"]["192"] = t["tables"]["blasts"]["8"]["64"].clone();
        }),
        ("a missile with no speed", |t| {
            t["tables"]["launchers"]["4"]["weapon"]["projectile_speed"] = 0.into();
        }),
    ];
    for (name, edit) in damaged {
        assert!(try_with(edit).save_bytes().is_err(), "{name}");
    }
    let mut unranked = sim.clone();
    unranked.veterancy = Default::default();
    for u in &mut unranked.units {
        u.experience = 0;
    }
    assert!(
        unranked.save_bytes().is_err(),
        "elite weapons without ranks"
    );
}

/// Accept a shot only if that unit can have fired it.
#[test]
fn a_shot_must_come_from_a_weapon_the_unit_can_have_had() {
    // A shell or missile of an elite whose shooter is alive and is not one.
    for kind in [PLAIN, RACK] {
        let (sim, gun, _) = airborne(kind, Elite);
        for rank in RANKS {
            let mut changed = sim.clone();
            give(&mut changed, gun, rank);
            assert_eq!(
                changed.validate_save().is_ok(),
                rank == Elite,
                "{kind} {rank:?}"
            );
        }
        let mut lost = sim.clone();
        lost.units.retain(|u| u.id != gun);
        assert!(lost.validate_save().is_ok());
    }
    // A missile that claims the other set, and one with a damage that no
    // rank of that set has. TestDamage=70 is 77 with FIREPOWER.
    let (sim, _, _) = airborne(RACK, Elite);
    type Edit = fn(&mut crate::Projectile);
    let edits: [(&str, Edit); 4] = [
        ("the ordinary set", |p| {
            p.launch.as_mut().unwrap().elite = false;
        }),
        ("a rookie's damage", |p| {
            p.origin.as_mut().unwrap().damage = 70;
        }),
        ("an unmarked area", |p| p.blast = None),
        // The first slot of the elite set without the bonus, 256 + 64. The
        // area and both damages agree, and still no elite fires them.
        ("a rookie's damage and area", |p| {
            p.origin.as_mut().unwrap().damage = 70;
            p.damage = 35;
            p.blast = serde_json::from_value(serde_json::json!([4, 320])).unwrap();
        }),
    ];
    for (name, edit) in edits {
        let mut changed = sim.clone();
        edit(&mut changed.projectiles[0]);
        assert!(changed.validate_save().is_err(), "{name}");
    }

    // The second missile of a pair waits with the interval of the rank that
    // fired the first. ROF=40 is 24 for a veteran, and 20 is 12 for an elite.
    let mut sim = with("");
    let enemy = dummy(&mut sim, (13, 5));
    let rack = soldier(&mut sim, RACK, (28, 20), Rookie);
    let u = find(&mut sim, rack);
    (u.x, u.y) = (centre(5), centre(5));
    step(&mut sim, &[attack(rack, enemy)]);
    for (rank, accepted) in [
        (Rookie, &[40][..]),
        (Veteran, &[24, 40]),
        (Elite, &[12, 24, 40]),
    ] {
        give(&mut sim, rack, rank);
        for cooldown in 0..50 {
            let mut changed = sim.clone();
            find(&mut changed, rack).cooldown = cooldown;
            let ok = accepted.contains(&cooldown);
            assert_eq!(changed.validate_save().is_ok(), ok, "{rank:?} {cooldown}");
        }
    }

    // A pending burst has the interval of the weapon and rank that began it:
    // 30 for a rookie or a veteran and 12 for an elite.
    let mut sim = with("");
    let enemy = dummy(&mut sim, (13, 5));
    let gun = soldier(&mut sim, VOLLEY, (28, 20), Rookie);
    let u = find(&mut sim, gun);
    (u.x, u.y) = (centre(5), centre(5));
    step(&mut sim, &[attack(gun, enemy)]);
    for (rank, accepted) in [(Rookie, &[30][..]), (Veteran, &[30]), (Elite, &[12, 30])] {
        give(&mut sim, gun, rank);
        for cooldown in 0..40 {
            let mut changed = sim.clone();
            find(&mut changed, gun).cooldown = cooldown;
            let ok = accepted.contains(&cooldown);
            assert_eq!(changed.validate_save().is_ok(), ok, "{rank:?} {cooldown}");
        }
    }
    // Three rounds of the ordinary weapon or five of the elite one, less the
    // last. Four fired rounds need the elite interval.
    for fired in 1..=5u8 {
        for (cooldown, limit) in [(30, 2), (12, 4)] {
            let mut json = serde_json::to_value(&sim).unwrap();
            let u = &mut json["units"][1];
            assert_eq!(u["id"], gun);
            (u["burst"]["fired"], u["shots"]) = (fired.into(), fired.into());
            u["cooldown"] = cooldown.into();
            let changed: Sim = serde_json::from_value(json).unwrap();
            assert_eq!(changed.validate_save().is_ok(), fired <= limit, "{fired}");
        }
    }
}

/// Health a target loses in 300 ticks from a tank whose rounds take time to
/// arrive, with the shape of an ordinary and an elite cannon.
const CANNON: &str = "[Tank]
ElitePrimary=CannonE
VeteranAbilities=none
EliteAbilities=none
[Gun]
Damage=65
ROF=60
Range=5
Speed=64
Projectile=Shell
Warhead=Hit
[CannonE]
Damage=65
ROF=50
Burst=2
Range=6
Speed=64
Projectile=Shell
Warhead=Through
[Through]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

/// `cargo test -p yr-sim --lib elite_weapon_table -- --nocapture`
#[test]
fn elite_weapon_table() {
    let measure = |rank| {
        let mut sim = range(CANNON);
        let tank = soldier(&mut sim, TANK, (5, 5), rank);
        find(&mut sim, tank).weapon = WeaponSpec::trigger(&load(CANNON), "Gun");
        sim.drain_events();
        let enemy = dummy(&mut sim, (9, 5));
        let cells = held(&sim, tank).range.to_int_floor();
        let (mut fired, mut hits) = (Vec::new(), BTreeSet::new());
        // Count from the first shot.
        loop {
            for e in sim.drain_events() {
                match e {
                    Event::Fired { shooter, .. } if shooter == tank => fired.push(sim.tick()),
                    Event::Hit { target, damage, .. } if target == enemy => {
                        hits.insert(damage);
                    }
                    _ => {}
                }
            }
            if fired.first().is_some_and(|t| sim.tick() == t + 300) {
                break;
            }
            assert!(sim.tick() < 900);
            sim.step(&[]);
        }
        assert_eq!(hits.len(), 1, "every hit is the same");
        let gaps: Vec<_> = fired.windows(2).map(|w| w[1] - w[0]).collect();
        let interval = *gaps.iter().max().unwrap();
        let burst = 1 + gaps.iter().take_while(|&&g| g < interval).count() as i64;
        [
            hits.into_iter().next().unwrap(),
            burst,
            interval as i64,
            cells.into(),
            10_000 - hp(&sim, enemy),
        ]
    };
    let rows = [
        ("Damage per shot", [58, 65]),
        ("Shots per burst", [1, 2]),
        ("Ticks between bursts", [60, 50]),
        ("Range in cells", [5, 6]),
        // Five bursts land in the window, or six of two rounds. The last
        // ordinary one leaves on tick 300 and is still in the air.
        ("Health removed in 300 ticks", [290, 780]),
    ];
    let (normal, elite) = (measure(Rookie), measure(Elite));
    println!("| Tank | Normal | Elite |\n| --- | ---: | ---: |");
    for (i, (name, expected)) in rows.into_iter().enumerate() {
        println!("| {name} | {} | {} |", normal[i], elite[i]);
        assert_eq!([normal[i], elite[i]], expected, "{name}");
    }
}
