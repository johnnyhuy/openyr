use super::{find_site, StuckBuilds};
use crate::{
    ai::{
        defences::{BasePlan, Line, GIVE_UP, MOST_RESTS, REST, RETRY},
        AiBuild, AttackTeam, SkirmishAi,
    },
    save::MAX_STAT,
    terrain::{Loco, Overlay},
    BuildingSpec, Command, Factory, Product, Role, Sim, TerrainGrid, UnitSpec, OWNER_ENEMY,
    OWNER_PLAYER,
};
use std::collections::BTreeMap;
use yr_formats::IniFile;
use yr_rules::Rules;

const P: u8 = OWNER_PLAYER;
const E: u8 = OWNER_ENEMY;
const YARD: u16 = 0;
const BIG: u16 = 1;
const SMALL: u16 = 2;
const MEDIUM: u16 = 3;
const DEF_BIG: u16 = 4;
const DEF_SMALL: u16 = 5;
const TANK: u16 = 6;
const PREREQ: u16 = 7;

fn spec(w: u16, h: u16, role: Role, power: i64) -> BuildingSpec {
    BuildingSpec {
        w,
        h,
        hp: 1000,
        armor: 0,
        power,
        role,
        adjacent: 2,
        base_normal: true,
        free_unit: None,
        slaves: None,
        water_bound: false,
    }
}

fn place_cmd(kind: u16, x: u16, y: u16, w: u16, h: u16, owner: u8, role: Role) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w,
        h,
        hp: 1000,
        armor: 0,
        power: 0,
        owner,
        role,
    }
}

fn build_with(
    factory: Factory,
    kind: u16,
    size: (u16, u16),
    cost_ticks: (i64, u32),
    role: Role,
    power: i64,
    prerequisites: Vec<Vec<u16>>,
) -> AiBuild {
    AiBuild {
        factory,
        kind,
        product: Product::Building(spec(size.0, size.1, role, power)),
        cost: cost_ticks.0,
        ticks: cost_ticks.1,
        prerequisites,
        unit_prerequisites: BTreeMap::new(),
    }
}

fn build(kind: u16, w: u16, h: u16, cost: i64, ticks: u32, role: Role) -> AiBuild {
    build_with(
        Factory::Building,
        kind,
        (w, h),
        (cost, ticks),
        role,
        0,
        vec![vec![YARD]],
    )
}

fn tank_spec() -> UnitSpec {
    UnitSpec {
        hp: 300,
        armor: 0,
        speed: crate::Fix::from_raw(32),
        loco: Loco::Track,
        weapon: None,
        role: Role::Combat,
    }
}

fn wall_bands(sim: &mut Sim, open_rows: u16, walled: bool) {
    let mut grid = sim.terrain().unwrap().clone();
    let step = usize::from(open_rows) + 1;
    for y in (0..grid.height() as u16).step_by(step) {
        for x in 0..grid.width() as u16 {
            if !grid.cell(x, y).unwrap().building {
                grid.set_overlay(x, y, if walled { Overlay::Wall } else { Overlay::None });
            }
        }
    }
    sim.set_terrain(grid);
}

fn wall_all(sim: &mut Sim, walled: bool) {
    let mut grid = sim.terrain().unwrap().clone();
    for y in 0..grid.height() as u16 {
        for x in 0..grid.width() as u16 {
            if !grid.cell(x, y).unwrap().building {
                grid.set_overlay(x, y, if walled { Overlay::Wall } else { Overlay::None });
            }
        }
    }
    sim.set_terrain(grid);
}

fn run(sim: &mut Sim, ticks: u64) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

fn owns_kind(sim: &Sim, kind: u16) -> bool {
    sim.buildings()
        .iter()
        .any(|b| b.owner == E && b.kind == kind)
}

fn issue_1821_sim(enabled: bool) -> Sim {
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(
        E,
        P,
        vec![
            build(BIG, 4, 4, 500, 120, Role::Combat),
            build(SMALL, 2, 2, 300, 90, Role::Barracks),
        ],
    );
    ai.set_stuck_structures(enabled);
    sim.set_ai(Some(ai));
    wall_bands(&mut sim, 3, true);
    sim
}

#[test]
fn stuck_4x4_gives_up_refunds_builds_2x2_and_retries_later() {
    // Flag off preserves legacy stuck behaviour.
    let mut old = issue_1821_sim(false);
    run(&mut old, 20_000);
    assert!(!owns_kind(&old, SMALL));
    assert_eq!(old.production_of(E).len(), 1);
    assert_eq!(old.production_of(E)[0].kind, BIG);
    assert_eq!(old.credits_of(E), 49_500);

    // Flag on gives up 4x4, refunds 500, builds 2x2, and does not loop.
    let mut sim = issue_1821_sim(true);
    let baseline_rng = Sim::new(7).next_random();
    run(&mut sim, 20_000);
    assert!(
        owns_kind(&sim, SMALL),
        "2x2 should be built while 4x4 rests"
    );
    assert!(!owns_kind(&sim, BIG));
    assert!(sim.production_of(E).is_empty());
    assert_eq!(sim.credits_of(E), 49_700);
    // Still walled: never pays and cancels in a loop.
    for _ in 0..20_000 {
        sim.step(&[]);
        assert!(sim.production_of(E).is_empty());
        assert_eq!(sim.credits_of(E), 49_700);
    }
    // Remove walls: 4x4 is tried again after its rest and placed.
    wall_bands(&mut sim, 3, false);
    run(&mut sim, REST * u64::from(MOST_RESTS) + 600);
    assert!(
        owns_kind(&sim, BIG),
        "4x4 should be built once room appears"
    );
    assert_eq!(sim.credits_of(E), 49_200);
    assert!(sim
        .ai()
        .unwrap()
        .stuck_builds
        .as_ref()
        .unwrap()
        .lines
        .is_empty());
    // No random numbers were drawn.
    assert_eq!(sim.next_random(), baseline_rng);
}

#[test]
fn brief_block_keeps_the_same_order_without_refund() {
    let mut sim = issue_1821_sim(true);
    run(&mut sim, 900);
    assert_eq!(sim.production_of(E)[0].kind, BIG);
    assert!(sim.production_of(E)[0].done());
    assert_eq!(sim.credits_of(E), 49_500);
    wall_bands(&mut sim, 3, false);
    while !owns_kind(&sim, BIG) {
        assert_eq!(sim.credits_of(E), 49_500, "kept, not refunded");
        sim.step(&[]);
        assert!(sim.tick() < 2000);
    }
}

#[test]
fn order_list_skips_resting_structures_and_keeps_priority() {
    let mut sim = Sim::new(11);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(
        E,
        P,
        vec![
            build(BIG, 4, 4, 500, 120, Role::Refinery),
            build(MEDIUM, 3, 3, 400, 100, Role::WarFactory),
            build(SMALL, 2, 2, 300, 90, Role::Barracks),
        ],
    );
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));
    // 3 open rows fit 3x3 and 2x2, not 4x4: MEDIUM must be built before SMALL.
    wall_bands(&mut sim, 3, true);
    let mut order = Vec::new();
    for _ in 0..4000 {
        sim.step(&[]);
        for k in [MEDIUM, SMALL] {
            if owns_kind(&sim, k) && !order.contains(&k) {
                order.push(k);
            }
        }
    }
    assert_eq!(order, vec![MEDIUM, SMALL]);
}

#[test]
fn repeated_failures_grow_rest_up_to_cap() {
    let mut sim = Sim::new(13);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(E, P, vec![build(BIG, 4, 4, 500, 90, Role::Refinery)]);
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));

    // Room when ordering, walls while building -> gives up repeatedly.
    let mut give_ups = Vec::new();
    let mut walled = false;
    while sim.tick() < 55_000 {
        let ordered = !sim.production_of(E).is_empty();
        if ordered != walled {
            wall_bands(&mut sim, 3, ordered);
            walled = ordered;
        }
        sim.step(&[]);
        if walled && sim.production_of(E).is_empty() {
            assert_eq!(sim.credits_of(E), 50_000);
            give_ups.push(sim.tick());
        }
    }
    assert!(!owns_kind(&sim, BIG));
    assert!(give_ups.len() >= 5, "{give_ups:?}");
    let gaps: Vec<_> = give_ups.windows(2).map(|w| w[1] - w[0]).collect();
    // Each gap grows by REST (2700) until capped at MOST_RESTS * REST (10800).
    assert!(gaps[1] > gaps[0] + 2000, "{gaps:?}");
    assert!(gaps[2] > gaps[1] + 2000, "{gaps:?}");
    assert!(gaps[3] > gaps[2] + 2000, "{gaps:?}");
    assert_eq!(
        gaps[4], gaps[3],
        "rest should cap at MOST_RESTS * REST: {gaps:?}"
    );
}

#[test]
fn essential_prerequisite_structure_is_retried_and_unlocks_dependents() {
    let mut sim = Sim::new(17);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(
        E,
        P,
        vec![
            build(BIG, 4, 4, 500, 120, Role::Refinery),
            build_with(
                Factory::Building,
                MEDIUM,
                (2, 2),
                (400, 90),
                Role::WarFactory,
                0,
                vec![vec![BIG]],
            ),
            build(SMALL, 2, 2, 300, 90, Role::Barracks),
        ],
    );
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));
    wall_bands(&mut sim, 3, true);
    run(&mut sim, 4000);
    assert!(owns_kind(&sim, SMALL));
    assert!(!owns_kind(&sim, BIG) && !owns_kind(&sim, MEDIUM));

    // Free room: refinery (BIG) is retried, placed, and unlocks war factory (MEDIUM).
    wall_bands(&mut sim, 3, false);
    run(&mut sim, REST + 1200);
    assert!(
        owns_kind(&sim, BIG),
        "refinery should be retried and placed"
    );
    assert!(
        owns_kind(&sim, MEDIUM),
        "war factory unlocked by refinery should follow"
    );
}

#[test]
fn losing_yard_while_structure_waits_does_not_give_up_and_resumes_when_yard_returns() {
    let mut sim = Sim::new(19);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
        place_cmd(SMALL, 34, 30, 2, 2, E, Role::Barracks),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(E, P, vec![build(BIG, 4, 4, 500, 90, Role::Refinery)]);
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));
    wall_bands(&mut sim, 3, true);
    run(&mut sim, 600);
    assert!(sim.production_of(E)[0].done());
    assert!(sim.ai().unwrap().stuck_builds.as_ref().unwrap().lines[&BIG]
        .stuck
        .is_some());

    // Destroy the construction yard while another building (SMALL) still stands.
    let yard_id = sim
        .buildings()
        .iter()
        .find(|b| b.owner == E && b.kind == YARD)
        .unwrap()
        .id;
    sim.step(&[Command::Destroy { id: yard_id }]);
    sim.save_bytes().unwrap();

    // Even if walls are removed, without a yard the structure must stay queued
    // and NOT be falsely given up or refunded.
    wall_bands(&mut sim, 3, false);
    run(&mut sim, GIVE_UP + 1200);
    assert_eq!(sim.production_of(E).len(), 1);
    assert_eq!(sim.production_of(E)[0].kind, BIG);
    assert_eq!(sim.credits_of(E), 49_500);
    sim.save_bytes().unwrap();

    // Bring a construction yard back: the waiting structure places right away.
    sim.step(&[place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard)]);
    run(&mut sim, 60);
    assert!(owns_kind(&sim, BIG));
    assert!(sim.production_of(E).is_empty());
    sim.save_bytes().unwrap();
}

#[test]
fn construction_yard_itself_stuck_and_packing_yard_does_not_give_up() {
    // A second yard kind offered in builds gives up cleanly when blocked, and
    // a packing host yard pauses placement rather than giving up.
    let mut sim = Sim::new(23);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(
        E,
        P,
        vec![
            build(BIG, 4, 4, 500, 90, Role::ConstructionYard),
            build(SMALL, 2, 2, 300, 90, Role::Barracks),
        ],
    );
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));
    wall_bands(&mut sim, 3, true);
    run(&mut sim, 3000);
    assert!(owns_kind(&sim, SMALL));
    assert!(!owns_kind(&sim, BIG));
    assert_eq!(sim.credits_of(E), 49_700);

    // Yard-only base that loses its sole yard stops building cleanly and saves.
    let mut solo = issue_1821_sim(true);
    run(&mut solo, 600);
    let yard_id = solo
        .buildings()
        .iter()
        .find(|b| b.owner == E && b.kind == YARD)
        .unwrap()
        .id;
    solo.step(&[Command::Destroy { id: yard_id }]);
    run(&mut solo, GIVE_UP + 600);
    assert_eq!(solo.production_of(E).len(), 1);
    assert_eq!(solo.credits_of(E), 49_500);
    solo.save_bytes().unwrap();

    // A packing yard cannot place structures, so it must not falsely give up.
    let mut packing = issue_1821_sim(true);
    run(&mut packing, 600);
    let idx = packing
        .buildings
        .iter()
        .position(|b| b.owner == E && b.kind == YARD)
        .unwrap();
    packing.buildings[idx].packing = Some(Box::new(crate::building::YardPacking {
        last_tick: packing.tick() + 50,
        vehicle_kind: TANK,
        vehicle: tank_spec(),
        destination: None,
    }));
    run(&mut packing, 30);
    assert_eq!(packing.production_of(E).len(), 1);
    assert!(packing
        .ai()
        .unwrap()
        .stuck_builds
        .as_ref()
        .unwrap()
        .lines
        .is_empty());
}

#[test]
fn refund_at_max_credits_clamps_and_saves() {
    // Only BIG is offered so no subsequent order spends the clamped refund.
    let mut sim = Sim::new(25);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(E, P, vec![build(BIG, 4, 4, 500, 120, Role::Combat)]);
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));
    wall_bands(&mut sim, 3, true);
    run(&mut sim, 600);
    assert!(sim.production_of(E)[0].done());
    sim.set_credits_of(E, MAX_STAT - 100);
    run(&mut sim, GIVE_UP + 300);
    assert!(sim.production_of(E).is_empty());
    assert_eq!(sim.credits_of(E), MAX_STAT);
    sim.save_bytes().unwrap();
}

#[test]
fn disallowed_type_gives_up_does_not_reorder_until_allowed_again() {
    let mut sim = Sim::new(29);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
        place_cmd(PREREQ, 34, 30, 2, 2, E, Role::Combat),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(
        E,
        P,
        vec![
            build_with(
                Factory::Building,
                BIG,
                (4, 4),
                (500, 90),
                Role::Combat,
                0,
                vec![vec![PREREQ]],
            ),
            build(SMALL, 2, 2, 300, 90, Role::Barracks),
        ],
    );
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));
    wall_bands(&mut sim, 3, true);
    run(&mut sim, 600);
    assert!(sim.production_of(E)[0].done());

    // Destroy PREREQ while BIG is finished and waiting.
    let prereq_id = sim
        .buildings()
        .iter()
        .find(|b| b.owner == E && b.kind == PREREQ)
        .unwrap()
        .id;
    sim.step(&[Command::Destroy { id: prereq_id }]);
    run(&mut sim, GIVE_UP + 600);
    assert!(owns_kind(&sim, SMALL));
    assert!(sim.production_of(E).is_empty());
    assert_eq!(sim.credits_of(E), 49_700);

    // Open room: BIG is still disallowed because PREREQ is gone, so it must NOT reorder.
    wall_bands(&mut sim, 3, false);
    run(&mut sim, REST + 1200);
    assert!(!owns_kind(&sim, BIG));
    assert!(sim.production_of(E).is_empty());

    // Restore PREREQ: BIG is now allowed and ordered again.
    sim.step(&[place_cmd(PREREQ, 34, 30, 2, 2, E, Role::Combat)]);
    run(&mut sim, REST + 1200);
    assert!(owns_kind(&sim, BIG));
}

#[test]
fn build_limit_structure_gives_up_saves_and_builds_when_room_opens() {
    let mut sim = issue_1821_sim(true);
    let kinds: Vec<String> = ["Yard", "Big", "Small"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let rules = Rules::load(
        &IniFile::parse(
            "[BuildingTypes]\n0=Yard\n1=Big\n2=Small\n[Big]\nBuildLimit=-1\n[Small]\nBuildLimit=1\n",
        ),
        &IniFile::default(),
    );
    sim.configure_build_limits(&kinds, &rules);
    assert!(sim.within_build_limit(P, BIG));
    run(&mut sim, 4000);
    assert!(owns_kind(&sim, SMALL));
    assert!(!owns_kind(&sim, BIG));
    assert!(sim.within_build_limit(P, BIG));
    sim.save_bytes().unwrap();

    wall_bands(&mut sim, 3, false);
    run(&mut sim, REST + 1200);
    assert!(owns_kind(&sim, BIG));
    assert!(sim.within_build_limit(P, BIG));
    sim.save_bytes().unwrap();
}

#[test]
fn structure_that_attack_team_waits_for_is_retried_and_forms_team() {
    const GENERIC: u16 = 8;
    let mut sim = Sim::new(31);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
        place_cmd(MEDIUM, 34, 30, 2, 2, E, Role::WarFactory),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(
        E,
        P,
        vec![
            build(BIG, 4, 4, 500, 90, Role::Combat),
            build(SMALL, 2, 2, 300, 90, Role::Barracks),
            AiBuild {
                factory: Factory::Vehicle,
                kind: GENERIC,
                product: Product::Unit(tank_spec()),
                cost: 300,
                ticks: 60,
                prerequisites: vec![vec![MEDIUM]],
                unit_prerequisites: BTreeMap::new(),
            },
            AiBuild {
                factory: Factory::Vehicle,
                kind: TANK,
                product: Product::Unit(tank_spec()),
                cost: 400,
                ticks: 60,
                prerequisites: vec![vec![MEDIUM], vec![BIG]],
                unit_prerequisites: BTreeMap::new(),
            },
        ],
    );
    let team = AttackTeam::try_new(&[(TANK, 2)], 1, &[(54, 0), (0, 2)], &[], 12).unwrap();
    ai.set_attack_team(team);
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));
    wall_bands(&mut sim, 3, true);

    run(&mut sim, 4000);
    assert!(
        owns_kind(&sim, SMALL),
        "smaller structure builds while team lab rests"
    );
    assert!(!owns_kind(&sim, BIG));
    assert_eq!(
        sim.units()
            .iter()
            .filter(|u| u.owner == E && matches!(u.kind, TANK | GENERIC))
            .count(),
        0,
        "war factory holds for the attack team while its lab rests"
    );

    // Open room: team's prerequisite BIG is retried and placed, unlocking TANK for the team.
    wall_bands(&mut sim, 3, false);
    run(&mut sim, REST + 1200);
    assert!(owns_kind(&sim, BIG));
    assert_eq!(
        sim.units()
            .iter()
            .filter(|u| u.owner == E && u.kind == TANK)
            .count(),
        2,
        "war factory builds both attack team units once the lab is placed"
    );
    assert_eq!(sim.ai().unwrap().attack_team().unwrap().formed, 1);
    assert!(
        sim.units()
            .iter()
            .any(|u| u.owner == E && u.kind == GENERIC),
        "war factory returns to generic vehicles once the team forms"
    );
}

#[test]
fn base_plan_defences_and_plan_structures_are_not_handled_twice() {
    let rules = Rules::load(
        &IniFile::parse(
            "[BuildingTypes]\n0=Yard\n1=Plant\n2=Small\n3=Radar\n4=Pill\n\
             [Pill]\nPrimary=Gun\nAntiArmorValue=20\n\
             [Gun]\nDamage=20\nROF=15\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=AP\n\
             [Shell]\nAG=yes\n[AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [AI]\nAlliedBaseDefenses=Pill\n[General]\nAlliedBaseDefenseCounts=6,6,6\nPowerSurplus=50\n",
        ),
        &IniFile::default(),
    );
    let kinds: Vec<String> = ["Yard", "Plant", "Small", "Radar", "Pill"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut sim = Sim::new(37);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_defences(&kinds, &rules);
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
        // Plant already owned, so any further plant is handled by BasePlan::support.
        Command::PlaceBuilding {
            kind: 1,
            x: 34,
            y: 30,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 100,
            owner: E,
            role: Role::Combat,
        },
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(
        E,
        P,
        vec![
            build_with(
                Factory::Building,
                1,
                (2, 2),
                (300, 60),
                Role::Combat,
                100,
                vec![vec![YARD]],
            ),
            build_with(
                Factory::Building,
                2,
                (2, 2),
                (300, 60),
                Role::Barracks,
                0,
                vec![vec![YARD]],
            ),
            build_with(
                Factory::Building,
                3,
                (4, 4),
                (500, 60),
                Role::Combat,
                -20,
                vec![vec![YARD]],
            ),
            build_with(
                Factory::Defence,
                4,
                (2, 2),
                (400, 60),
                Role::Combat,
                -20,
                vec![vec![YARD]],
            ),
        ],
    );
    let plan = BasePlan::load(
        &sim,
        &ai,
        &kinds,
        &rules,
        &rules.globals.base_defences.allied,
        1,
    )
    .unwrap()
    .unlock_with([3]);
    ai.set_base_plan(Some(plan));
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));

    // Wait until Small (2) is built and BasePlan orders Radar (3, plan unlock),
    // then wall off all room while Radar is building.
    while !sim.production_of(E).iter().any(|o| o.kind == 3) {
        sim.step(&[]);
        assert!(sim.tick() < 1200, "BasePlan should order unlock Radar");
    }
    assert!(owns_kind(&sim, 2));
    wall_all(&mut sim, true);
    run(&mut sim, 600);
    assert!(
        sim.production_of(E).iter().any(|o| o.kind == 3 && o.done()),
        "Radar should be finished and waiting on BasePlan::support"
    );
    assert!(
        sim.ai()
            .unwrap()
            .stuck_builds
            .as_ref()
            .unwrap()
            .lines
            .is_empty(),
        "plan-owned Radar must not enter stuck_builds while waiting"
    );
    run(&mut sim, GIVE_UP + 600);
    assert!(
        !sim.production_of(E).iter().any(|o| o.kind == 3),
        "BasePlan::support should give up the blocked Radar"
    );
    let lines = &sim.ai().unwrap().stuck_builds.as_ref().unwrap().lines;
    assert!(
        lines.is_empty(),
        "plan-owned structures must stay out of stuck_builds: {lines:?}"
    );
}

#[test]
fn without_base_plan_defence_queue_also_gives_up() {
    let mut sim = Sim::new(41);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.step(&[
        place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
        place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
    ]);
    sim.set_credits_of(E, 50_000);
    let mut ai = SkirmishAi::new(
        E,
        P,
        vec![
            build_with(
                Factory::Defence,
                DEF_BIG,
                (4, 4),
                (500, 90),
                Role::Combat,
                0,
                vec![vec![YARD]],
            ),
            build_with(
                Factory::Defence,
                DEF_SMALL,
                (2, 2),
                (300, 90),
                Role::Combat,
                0,
                vec![vec![YARD]],
            ),
        ],
    );
    ai.set_stuck_structures(true);
    sim.set_ai(Some(ai));
    wall_bands(&mut sim, 3, true);
    run(&mut sim, 4000);
    assert!(owns_kind(&sim, DEF_SMALL));
    assert!(!owns_kind(&sim, DEF_BIG));
    assert_eq!(sim.credits_of(E), 49_700);
}

#[test]
fn save_on_any_tick_continues_identically_and_hashes_every_field() {
    let mut sim = issue_1821_sim(true);
    let checkpoints = [30, 150, 300, 900, 2100, 2400, 4800, 5200];
    for &target in &checkpoints {
        while sim.tick() < target {
            sim.step(&[]);
        }
        let saved = sim.save_bytes().unwrap();
        let mut resumed = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(resumed.state_hash(), sim.state_hash(), "tick {target}");
        assert_eq!(resumed.save_bytes().unwrap(), saved, "tick {target}");
        let mut probe = sim.clone();
        run(&mut probe, 400);
        run(&mut resumed, 400);
        assert_eq!(resumed.state_hash(), probe.state_hash(), "after {target}");
        assert_eq!(resumed.save_bytes().unwrap(), probe.save_bytes().unwrap());
    }

    // Hash changes with enabled flag and every StuckBuilds field.
    let off = issue_1821_sim(false);
    let mut on = issue_1821_sim(true);
    assert_ne!(off.state_hash(), on.state_hash());
    assert!(!String::from_utf8_lossy(&off.save_bytes().unwrap()).contains("stuck_builds"));

    run(&mut on, 600);
    let base_hash = on.state_hash();
    let ai = on.ai().unwrap().clone();
    let edits: [fn(&mut StuckBuilds); 4] = [
        |sb| sb.lines.get_mut(&BIG).unwrap().next += 1,
        |sb| sb.lines.get_mut(&BIG).unwrap().stuck = Some(1),
        |sb| sb.lines.get_mut(&BIG).unwrap().given_up += 1,
        |sb| {
            sb.lines.insert(
                SMALL,
                Line {
                    next: 100,
                    stuck: None,
                    given_up: 1,
                },
            );
        },
    ];
    for (i, edit) in edits.into_iter().enumerate() {
        let mut other = ai.clone();
        edit(other.stuck_builds.as_mut().unwrap());
        on.set_ai(Some(other));
        assert_ne!(on.state_hash(), base_hash, "{i}");
    }
}

#[test]
fn hostile_stuck_build_saves_are_refused() {
    let mut sim = issue_1821_sim(true);
    run(&mut sim, 600);
    let tick = sim.tick();
    let ai = sim.ai().unwrap().clone();
    sim.save_bytes().unwrap();

    let bad: Vec<(&str, BTreeMap<u16, Line>)> = vec![
        (
            "unknown kind",
            BTreeMap::from([(
                99,
                Line {
                    next: tick,
                    stuck: None,
                    given_up: 1,
                },
            )]),
        ),
        (
            "idle entry with neither stuck nor given_up",
            BTreeMap::from([(
                BIG,
                Line {
                    next: tick,
                    stuck: None,
                    given_up: 0,
                },
            )]),
        ),
        (
            "stuck in the future",
            BTreeMap::from([(
                BIG,
                Line {
                    next: tick,
                    stuck: Some(tick + 1),
                    given_up: 0,
                },
            )]),
        ),
        (
            "given_up above cap",
            BTreeMap::from([(
                BIG,
                Line {
                    next: tick,
                    stuck: None,
                    given_up: MOST_RESTS + 1,
                },
            )]),
        ),
        (
            "stuck next beyond retry",
            BTreeMap::from([(
                BIG,
                Line {
                    next: tick + RETRY + 1,
                    stuck: Some(tick),
                    given_up: 0,
                },
            )]),
        ),
        (
            "rest next beyond given_up * REST",
            BTreeMap::from([(
                BIG,
                Line {
                    next: tick + REST + 1,
                    stuck: None,
                    given_up: 1,
                },
            )]),
        ),
        (
            "u64::MAX next",
            BTreeMap::from([(
                BIG,
                Line {
                    next: u64::MAX,
                    stuck: None,
                    given_up: MOST_RESTS,
                },
            )]),
        ),
    ];
    for (name, lines) in bad {
        let mut other = ai.clone();
        other.stuck_builds = Some(Box::new(StuckBuilds { lines }));
        sim.set_ai(Some(other));
        assert!(sim.save_bytes().is_err(), "should reject: {name}");
    }

    // Boundary values at exact limits are accepted.
    let mut at_limit = ai.clone();
    at_limit.stuck_builds = Some(Box::new(StuckBuilds {
        lines: BTreeMap::from([
            (
                BIG,
                Line {
                    next: tick + RETRY,
                    stuck: Some(tick),
                    given_up: 0,
                },
            ),
            (
                SMALL,
                Line {
                    next: tick + REST * u64::from(MOST_RESTS),
                    stuck: None,
                    given_up: MOST_RESTS,
                },
            ),
        ]),
    }));
    sim.set_ai(Some(at_limit));
    sim.save_bytes().unwrap();
}

/// A computer stops deciding when no enemy is left, so a finished structure
/// can wait for longer than it otherwise would. The match must still save.
#[test]
fn a_wait_that_outlives_the_last_enemy_can_be_saved() {
    let mut sim = issue_1821_sim(true);
    let waits = |sim: &Sim| {
        let lines = &sim.ai().unwrap().stuck_builds.as_ref().unwrap().lines;
        lines.get(&BIG).and_then(|line| line.stuck)
    };
    while waits(&sim).is_none() {
        run(&mut sim, 1);
    }
    let since = waits(&sim).unwrap();
    let last = sim.buildings.iter().find(|b| b.owner == P).unwrap().id;
    sim.step(&[Command::Destroy { id: last }]);
    run(&mut sim, 2 * GIVE_UP);
    assert_eq!(waits(&sim), Some(since));
    let saved = sim.save_bytes().unwrap();
    let mut loaded = Sim::from_save_bytes(&saved).unwrap();
    assert_eq!(loaded.state_hash(), sim.state_hash());
    loaded.step(&[]);
}

/// The search as it was before it skipped cells it had already tested.
fn ring_search(sim: &Sim, candidate: &BuildingSpec) -> Option<(u16, u16)> {
    let bases: Vec<_> = sim
        .buildings
        .iter()
        .filter(|b| b.owner == E && b.base_normal)
        .map(|b| b.cell)
        .collect();
    let mut found = None;
    'sites: for (bx, by) in bases {
        for r in 1..=16i32 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let (Ok(x), Ok(y)) = (
                        u16::try_from(i32::from(bx) + dx),
                        u16::try_from(i32::from(by) + dy),
                    ) else {
                        continue;
                    };
                    if sim.can_place(E, candidate, x, y) {
                        found = Some((x, y));
                        break 'sites;
                    }
                }
            }
        }
    }
    found
}

#[test]
fn find_site_matches_naive_ring_search() {
    let mut sim = Sim::new(43);
    sim.set_terrain(TerrainGrid::new(0, 0, 48, 48));
    sim.step(&[
        place_cmd(YARD, 10, 10, 3, 3, E, Role::ConstructionYard),
        place_cmd(SMALL, 15, 10, 2, 2, E, Role::Barracks),
        place_cmd(SMALL, 10, 15, 2, 2, E, Role::Barracks),
    ]);
    wall_bands(&mut sim, 2, true);
    let candidate = spec(2, 2, Role::Combat, 0);
    let site = find_site(&sim, E, &candidate);
    assert!(site.is_some());
    assert_eq!(site, ring_search(&sim, &candidate));
}

/// A map's first cell need not be (0, 0).
#[test]
fn find_site_matches_the_ring_search_on_a_map_that_starts_elsewhere() {
    let candidate = spec(2, 2, Role::Combat, 0);
    for (x0, y0) in [(0, 0), (10, 10), (30, 3), (3, 30)] {
        for (dx, dy) in [(1, 1), (8, 8), (14, 14), (16, 2), (2, 16)] {
            let mut sim = Sim::new(43);
            sim.set_terrain(TerrainGrid::new(x0, y0, 20, 20));
            let (x, y) = (x0 as u16 + dx, y0 as u16 + dy);
            sim.step(&[place_cmd(YARD, x, y, 3, 3, E, Role::ConstructionYard)]);
            let site = find_site(&sim, E, &candidate);
            assert!(site.is_some(), "map from ({x0}, {y0}), yard at ({x}, {y})");
            assert_eq!(site, ring_search(&sim, &candidate));
        }
    }
}

#[test]
fn computer_that_always_finds_room_plays_tick_for_tick_identically() {
    let make = |enabled| {
        let mut sim = Sim::new(47);
        sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
        sim.step(&[
            place_cmd(YARD, 4, 4, 3, 3, P, Role::ConstructionYard),
            place_cmd(YARD, 30, 30, 3, 3, E, Role::ConstructionYard),
        ]);
        sim.set_credits_of(E, 50_000);
        let mut ai = SkirmishAi::new(
            E,
            P,
            vec![
                build(BIG, 4, 4, 500, 120, Role::Refinery),
                build(MEDIUM, 3, 3, 400, 100, Role::WarFactory),
                build(SMALL, 2, 2, 300, 90, Role::Barracks),
            ],
        );
        ai.set_stuck_structures(enabled);
        sim.set_ai(Some(ai));
        sim
    };
    let mut off = make(false);
    let mut on = make(true);
    for _ in 0..3000 {
        off.step(&[]);
        on.step(&[]);
        assert_eq!(off.buildings(), on.buildings());
        assert_eq!(off.units(), on.units());
        assert_eq!(off.credits_of(E), on.credits_of(E));
        assert_eq!(off.production_of(E), on.production_of(E));
        assert_eq!(off.drain_events(), on.drain_events());
    }
    assert!(owns_kind(&on, BIG) && owns_kind(&on, MEDIUM) && owns_kind(&on, SMALL));
}
