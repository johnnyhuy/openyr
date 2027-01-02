//! Build, move, fight, rank, board and crush each infantry type that roster 2 adds (#1814).
use super::super::*;
use super::{beside, own, resume, slot, start, unit, MAP};
use yr_app::{
    audio::AudioScene,
    match_config::{Country, MatchConfig, Side, ROSTER_INFANTRY, ROSTER_ROCKETS_AND_BOMBERS},
    session, sidebar,
};
use yr_assets::{AssetFs, Theater};
use yr_render::sprites::{screen_octant, InfantryAnimation, SpriteBank, SHADOW_ALPHA};
use yr_sim::{
    terrain::{Ground, Loco},
    Command, Event, Fix, Role, OWNER_ENEMY, OWNER_PLAYER,
};

/// Order the soldier from the barracks, check its build limit while queued and
/// alive, capture the created sound, and wait until it walks clear.
pub(super) fn build_infantry(
    root: &str,
    country: Country,
    id: &str,
    needs: &str,
    limited: bool,
) -> (Session, u32, AudioScene, crate::menu_flow::Scratch) {
    let mut s = start(root, country);
    let idx = slot(&s, id);
    assert!(s.produce(idx).is_none(), "{id} must wait for {needs}");
    own(&mut s, needs);
    assert!(s.slot_available(idx), "{id} should open with {needs}");

    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();

    let ticks = u64::from(s.buildables[idx].ticks);
    let credits = s.sim.credits();
    let order = s.produce(idx).unwrap();
    audio.commands(&s, std::slice::from_ref(&order));
    s.step(&[order]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    if limited {
        assert!(
            s.produce(idx).is_none(),
            "{id} has BuildLimit=1 and cannot queue twice"
        );
    } else {
        assert!(
            s.produce(idx).is_some(),
            "{id} has no build limit and can queue another"
        );
    }
    let known: Vec<u32> = s.sim.units().iter().map(|u| u.id).collect();
    let ordered = s.sim.tick();
    let born = |s: &Session| {
        s.sim
            .units()
            .iter()
            .find(|u| usize::from(u.kind) == idx && !known.contains(&u.id))
            .map(|u| u.id)
    };
    while s.sim.tick() < ordered + ticks / 2 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    resume(root, country, &mut s);
    while born(&s).is_none() {
        assert!(s.sim.tick() <= ordered + ticks * 2, "{id} never came out");
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let soldier = born(&s).unwrap();
    let left = credits - s.buildables[idx].cost;
    assert!((left..left + 1000).contains(&s.sim.credits()), "{id}");
    if limited {
        assert!(
            s.produce(idx).is_none(),
            "{id} cannot queue another while one lives"
        );
    } else {
        assert!(s.produce(idx).is_some(), "{id} has no limit while alive");
    }
    let mut prev = (unit(&s, soldier).x, unit(&s, soldier).y);
    let mut still = 0u32;
    for _ in 0..120 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        let u = unit(&s, soldier);
        let now = (u.x, u.y);
        if now == prev && u.target.is_none() {
            still += 1;
            if still >= 3 {
                return (s, soldier, audio, capture);
            }
        } else {
            still = 0;
            prev = now;
        }
    }
    panic!("{id} never finished leaving the barracks");
}

struct InfantryCase {
    country: Country,
    id: &'static str,
    needs: &'static str,
    limited: bool,
    weapon: &'static str,
    rof: u64,
    damage_soldier_none: i64,
    damage_tank_heavy: i64,
    damage_building_steel: i64,
    /// Distance in cells reachable only by the elite weapon, if range grows.
    elite_extra_range: Option<i32>,
    elite_rof: u64,
    elite_damage_soldier_none: i64,
    crushable: bool,
    amphibious_rules: bool,
    created_sound: Option<&'static str>,
    ifv_mode: u8,
    ifv_weapon: &'static str,
    ifv_damage_soldier_none: i64,
    ifv_rof: u32,
    ifv_range_cells: i32,
    ifv_turret_variant: u8,
}

fn check_infantry(case: InfantryCase) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let rules = fs.read_ini("RULESMD.INI").unwrap();

    let (mut s, soldier, mut audio, capture) =
        build_infantry(root, case.country, case.id, case.needs, case.limited);
    audio.select(&s, [soldier]);

    // Walk on land.
    let from = (unit(&s, soldier).x, unit(&s, soldier).y);
    let (mx, my) = beside(&s, soldier, 3);
    let move_cmd = Command::Move {
        id: soldier,
        x: mx,
        y: my,
    };
    audio.commands(&s, std::slice::from_ref(&move_cmd));
    s.step(&[move_cmd]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    for _ in 0..250 {
        if unit(&s, soldier).target.is_none() {
            break;
        }
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let u = unit(&s, soldier);
    assert_ne!((u.x, u.y), from, "{} did not walk", case.id);
    assert_eq!(
        (u.x.to_int_floor(), u.y.to_int_floor()),
        (mx.to_int_floor(), my.to_int_floor()),
        "{}",
        case.id
    );

    // Shoot a soldier: check damage, reload ticks and primary weapon only.
    let (tx, ty) = beside(&s, soldier, 3);
    let dummy_kind = case.country.side().force()[3];
    let target_soldier = s.sim.next_id_peek();
    let dkind = s.kinds.iter().position(|k| k == dummy_kind).unwrap() as u16;
    let attack = Command::Attack {
        id: soldier,
        target: target_soldier,
    };
    s.sim.drain_events();
    audio.commands(&s, std::slice::from_ref(&attack));
    s.step(&[
        Command::Spawn {
            kind: dkind,
            x: tx,
            y: ty,
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 50_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: target_soldier,
            owner: OWNER_ENEMY,
        },
        attack,
    ]);
    let mut shot_ticks = Vec::new();
    for _ in 0..320 {
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        for e in &events {
            if let Event::Fired {
                shooter,
                secondary,
                elite,
                ..
            } = *e
            {
                if shooter == soldier {
                    assert!(!secondary, "{} must not fire secondary", case.id);
                    assert!(!elite, "{} is still a rookie", case.id);
                    shot_ticks.push(s.sim.tick());
                }
            }
        }
        if shot_ticks.len() == 2 {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(shot_ticks.len(), 2, "{} did not fire twice", case.id);
    assert_eq!(
        shot_ticks[1] - shot_ticks[0],
        case.rof,
        "{} reload ticks",
        case.id
    );
    assert_eq!(
        50_000 - unit(&s, target_soldier).hp,
        case.damage_soldier_none * 2,
        "{} damage vs soldier",
        case.id
    );
    s.step(&[Command::Destroy { id: target_soldier }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    // Shoot a tank (heavy armor = 5): Tanya/SEAL must never fire Sapper (2500 dmg).
    for _ in 0..=case.rof {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let tank_kind = case.country.side().force()[2];
    let target_tank = s.sim.next_id_peek();
    let tkind = s.kinds.iter().position(|k| k == tank_kind).unwrap() as u16;
    let atk_tank = Command::Attack {
        id: soldier,
        target: target_tank,
    };
    audio.commands(&s, std::slice::from_ref(&atk_tank));
    s.step(&[
        Command::Spawn {
            kind: tkind,
            x: tx,
            y: ty,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 50_000,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: target_tank,
            owner: OWNER_ENEMY,
        },
        atk_tank,
    ]);
    let mut fired_tank = 0i64;
    for _ in 0..60 {
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        for e in &events {
            if let Event::Fired {
                shooter, secondary, ..
            } = *e
            {
                if shooter == soldier {
                    assert!(!secondary, "{} fired secondary at tank", case.id);
                    fired_tank += 1;
                }
            }
        }
        if fired_tank > 0 {
            break;
        }
        s.step(&[]);
    }
    assert!(fired_tank > 0, "{} never fired at tank", case.id);
    assert_eq!(
        50_000 - unit(&s, target_tank).hp,
        case.damage_tank_heavy * fired_tank,
        "{} damage vs heavy tank",
        case.id
    );
    s.step(&[Command::Destroy { id: target_tank }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    // Shoot a building (steel armor = 7): Tanya/SEAL must never fire Sapper,
    // Boris must never fire Flare as a gun.
    for _ in 0..=case.rof {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let bcell = (tx.to_int_floor() as u16, ty.to_int_floor() as u16);
    let target_bldg = s.sim.next_id_peek();
    let bkind = s
        .kinds
        .iter()
        .position(|k| k == case.country.side().buildings()[1])
        .unwrap() as u16;
    let atk_bldg = Command::Attack {
        id: soldier,
        target: target_bldg,
    };
    audio.commands(&s, std::slice::from_ref(&atk_bldg));
    s.step(&[
        Command::PlaceBuilding {
            kind: bkind,
            x: bcell.0,
            y: bcell.1,
            w: 1,
            h: 1,
            hp: 50_000,
            armor: 7,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
        atk_bldg,
    ]);
    let mut fired_bldg = 0i64;
    for _ in 0..60 {
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        for e in &events {
            if let Event::Fired {
                shooter, secondary, ..
            } = *e
            {
                if shooter == soldier {
                    assert!(!secondary, "{} fired secondary at building", case.id);
                    fired_bldg += 1;
                }
            }
        }
        if fired_bldg > 0 {
            break;
        }
        s.step(&[]);
    }
    assert!(fired_bldg > 0, "{} never fired at building", case.id);
    let bldg_hp = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.id == target_bldg)
        .unwrap()
        .hp;
    assert_eq!(
        50_000 - bldg_hp,
        case.damage_building_steel * fired_bldg,
        "{} damage vs steel building",
        case.id
    );
    s.step(&[Command::Destroy { id: target_bldg }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    // Promote to Elite rank by killing high-value enemy yards (Cost 3000+ or MCVs).
    let mcv_kind = s
        .kinds
        .iter()
        .position(|k| k == case.country.side().force()[0])
        .unwrap() as u16;
    // Wait out cooldown and kill 1-HP enemy soldiers/vehicles worth enough to pass 6 * cost.
    // Spawn 1-HP enemy units of the soldier's own kind (so each pays its own cost; 7 kills > 6x).
    let self_kind = slot(&s, case.id) as u16;
    for _ in 0..7 {
        for _ in 0..=case.rof {
            s.step(&[]);
            let events = s.sim.drain_events();
            audio.update(&s, &events);
        }
        let prey = s.sim.next_id_peek();
        s.step(&[
            Command::Spawn {
                kind: self_kind,
                x: tx,
                y: ty,
                loco: Loco::Foot,
                speed: Fix::ZERO,
                hp: 1,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: prey,
                owner: OWNER_ENEMY,
            },
            Command::Attack {
                id: soldier,
                target: prey,
            },
        ]);
        for _ in 0..10 {
            let events = s.sim.drain_events();
            audio.update(&s, &events);
            if !s.sim.units().iter().any(|u| u.id == prey) {
                break;
            }
            s.step(&[]);
        }
        assert!(
            !s.sim.units().iter().any(|u| u.id == prey),
            "{} failed to kill promotion target",
            case.id
        );
    }
    assert_eq!(
        s.sim.rank(unit(&s, soldier)),
        yr_sim::Rank::Elite,
        "{} should reach elite rank",
        case.id
    );
    let _ = mcv_kind;
    // Verify elite weapon damage, reload, and extra range (where applicable).
    for _ in 0..=case.rof {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let elite_target_pos = if let Some(dist) = case.elite_extra_range {
        // Place target at a distance beyond ordinary range but within elite range.
        let u = unit(&s, soldier);
        (u.x + Fix::from_int(dist), u.y)
    } else {
        (tx, ty)
    };
    let elite_target = s.sim.next_id_peek();
    let pos_before_elite = (unit(&s, soldier).x, unit(&s, soldier).y);
    let mut elite_ticks = Vec::new();
    s.step(&[
        Command::Spawn {
            kind: dkind,
            x: elite_target_pos.0,
            y: elite_target_pos.1,
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 50_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: elite_target,
            owner: OWNER_ENEMY,
        },
        Command::Attack {
            id: soldier,
            target: elite_target,
        },
    ]);
    for _ in 0..320 {
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        for e in &events {
            if let Event::Fired {
                shooter,
                secondary,
                elite,
                ..
            } = *e
            {
                if shooter == soldier {
                    assert!(!secondary, "elite {} fired secondary", case.id);
                    assert!(elite, "{} should fire elite weapon", case.id);
                    elite_ticks.push(s.sim.tick());
                }
            }
        }
        if elite_ticks.len() == 2 {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(elite_ticks.len(), 2, "elite {} did not fire twice", case.id);
    assert_eq!(
        (unit(&s, soldier).x, unit(&s, soldier).y),
        pos_before_elite,
        "elite {} should reach without moving",
        case.id
    );
    assert_eq!(
        elite_ticks[1] - elite_ticks[0],
        case.elite_rof,
        "elite {} reload ticks",
        case.id
    );
    assert_eq!(
        50_000 - unit(&s, elite_target).hp,
        case.elite_damage_soldier_none * 2,
        "elite {} damage vs soldier",
        case.id
    );
    s.step(&[Command::Destroy { id: elite_target }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    // Check water edge behavior for Amphibious infantry (Tanya and SEAL):
    // OpenYR has no swimming yet, so a water move stops on dry land without entering water.
    if case.amphibious_rules {
        let mut water_s = start(root, case.country);
        let u = unit(&s, soldier);
        let (ux, uy) = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
        let grid = water_s.sim.terrain().unwrap().clone();
        let mut painted = grid;
        for dy in -3i32..=3 {
            if let Some(cell) = painted.cell_mut(ux + 2, (i32::from(uy) + dy) as u16) {
                cell.ground = Ground::Water;
            }
        }
        water_s.sim.set_terrain(painted);
        let k = slot(&water_s, case.id) as u16;
        let swimmer = water_s.sim.next_id_peek();
        water_s.step(&[
            Command::Spawn {
                kind: k,
                x: Fix::from_int(i32::from(ux)) + Fix::from_raw(128),
                y: Fix::from_int(i32::from(uy)) + Fix::from_raw(128),
                loco: Loco::Foot,
                speed: Fix::from_raw(24),
                hp: 100,
                armor: 1,
                weapon: None,
            },
            Command::AssignOwner {
                id: swimmer,
                owner: OWNER_PLAYER,
            },
        ]);
        water_s.step(&[Command::Move {
            id: swimmer,
            x: Fix::from_int(i32::from(ux + 2)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(uy)) + Fix::from_raw(128),
        }]);
        for _ in 0..80 {
            water_s.step(&[]);
            let w = unit(&water_s, swimmer);
            let cell = water_s
                .sim
                .terrain()
                .unwrap()
                .cell(w.x.to_int_floor() as u16, w.y.to_int_floor() as u16)
                .unwrap();
            assert_ne!(
                cell.ground,
                Ground::Water,
                "{} must not enter water without swimming",
                case.id
            );
        }
    }

    // Check transport boarding (HTK troop carrier) and IFV gunner mode (FV).
    {
        let mut ts = start(root, Country::America);
        own(&mut ts, "GATECH");
        let fv_kind = slot(&ts, "FV") as u16;
        let (fx, fy) = {
            let b = ts
                .sim
                .buildings()
                .iter()
                .find(|b| b.owner == OWNER_PLAYER)
                .unwrap();
            (
                Fix::from_int(i32::from(b.cell.0)) + Fix::from_raw(128),
                Fix::from_int(i32::from(b.cell.1 + 4)) + Fix::from_raw(128),
            )
        };
        let rules_typed = yr_rules::Rules::load(&rules, &fs.read_ini("ARTMD.INI").unwrap());
        let fv_weapon = yr_sim::WeaponSpec::trigger(&rules_typed, "HoverMissile");
        let fv_id = ts.sim.next_id_peek();
        ts.step(&[
            Command::Spawn {
                kind: fv_kind,
                x: fx,
                y: fy,
                loco: Loco::Track,
                speed: Fix::from_raw(40),
                hp: 200,
                armor: 3,
                weapon: fv_weapon,
            },
            Command::AssignOwner {
                id: fv_id,
                owner: OWNER_PLAYER,
            },
        ]);
        // Intern and spawn the infantry in the Allied session to test FV boarding
        // (and use HTK from a Soviet session for non-gunner transport boarding).
        let (ifv_s, rider_id, carrier_id) = if case.country.side() == Side::Allied {
            let rkind = slot(&ts, case.id) as u16;
            let rider = ts.sim.next_id_peek();
            ts.step(&[
                Command::Spawn {
                    kind: rkind,
                    x: fx + Fix::ONE,
                    y: fy,
                    loco: Loco::Foot,
                    speed: Fix::from_raw(24),
                    hp: 200,
                    armor: 1,
                    weapon: yr_sim::WeaponSpec::trigger(&rules_typed, case.weapon),
                },
                Command::AssignOwner {
                    id: rider,
                    owner: OWNER_PLAYER,
                },
            ]);
            (ts, rider, fv_id)
        } else {
            // Two-player session where player is America (has FV) and enemy is Soviet/Yuri
            // (so kinds already holds BORIS or VIRUS and FV!).
            let mut cfg = MatchConfig::default();
            cfg.players[0].country = Country::America;
            cfg.players[1].country = case.country;
            let mut mixed = session::load_with_config(
                root,
                MAP,
                42,
                session::StartOptions {
                    units: Some(0),
                    ..Default::default()
                },
                cfg,
            )
            .unwrap();
            mixed.sim.set_ai(None);
            let fvk = slot(&mixed, "FV") as u16;
            let rk = mixed.kinds.iter().position(|k| k == case.id).unwrap() as u16;
            let (fx, fy) = {
                let b = mixed
                    .sim
                    .buildings()
                    .iter()
                    .find(|b| b.owner == OWNER_PLAYER)
                    .unwrap();
                (
                    Fix::from_int(i32::from(b.cell.0)) + Fix::from_raw(128),
                    Fix::from_int(i32::from(b.cell.1 + 4)) + Fix::from_raw(128),
                )
            };
            let fv = mixed.sim.next_id_peek();
            mixed.step(&[
                Command::Spawn {
                    kind: fvk,
                    x: fx,
                    y: fy,
                    loco: Loco::Track,
                    speed: Fix::from_raw(40),
                    hp: 200,
                    armor: 3,
                    weapon: fv_weapon,
                },
                Command::AssignOwner {
                    id: fv,
                    owner: OWNER_PLAYER,
                },
            ]);
            let rider = mixed.sim.next_id_peek();
            mixed.step(&[
                Command::Spawn {
                    kind: rk,
                    x: fx + Fix::ONE,
                    y: fy,
                    loco: Loco::Foot,
                    speed: Fix::from_raw(24),
                    hp: 200,
                    armor: 1,
                    weapon: None,
                },
                Command::AssignOwner {
                    id: rider,
                    owner: OWNER_PLAYER,
                },
            ]);
            (mixed, rider, fv)
        };
        let mut ifv_s = ifv_s;
        assert!(
            !ifv_s
                .sim
                .boarding_group(
                    unit(&ifv_s, carrier_id),
                    std::iter::once(unit(&ifv_s, rider_id))
                )
                .is_empty(),
            "{} should be able to board FV",
            case.id
        );
        ifv_s.step(&[Command::Board {
            id: rider_id,
            carrier: carrier_id,
        }]);
        for _ in 0..80 {
            if !ifv_s.sim.passengers(carrier_id).is_empty() {
                break;
            }
            ifv_s.step(&[]);
        }
        assert_eq!(
            ifv_s.sim.passengers(carrier_id).len(),
            1,
            "{} never boarded FV",
            case.id
        );
        let gun = ifv_s
            .sim
            .unit_weapon(unit(&ifv_s, carrier_id))
            .expect("IFV gunner weapon");
        assert_eq!(
            gun.damage_against(0),
            case.ifv_damage_soldier_none,
            "{} IFV weapon damage",
            case.id
        );
        assert_eq!(gun.rof_ticks, case.ifv_rof, "{} IFV weapon ROF", case.id);
        assert_eq!(
            gun.range,
            Fix::from_int(case.ifv_range_cells),
            "{} IFV weapon range",
            case.id
        );
        let wanted = yr_sim::WeaponSpec::from_rules(&rules_typed, case.ifv_weapon).unwrap();
        assert!(wanted.source.is_some());
        assert_eq!(gun.source, wanted.source, "{} IFV weapon", case.id);
        // A GI selects turret 1 and a Tesla Trooper turret 3 in the same rules.
        let mut bank = SpriteBank::open(root, MAP).unwrap();
        let mut look = |passenger| {
            let appearance = yr_render::sprites::UnitAppearance {
                kind: "FV",
                passenger,
                empty_rack: false,
                tilt: [0; 2],
                shadow_tilt: [0; 2],
                turret: Some(0),
                charge: None,
            };
            bank.get_unit_in_cell(appearance, 0, [200, 30, 30], Default::default(), 0, None)
                .unwrap()
                .rgba
                .clone()
        };
        let (empty, first, third) = (look(None), look(Some("E1")), look(Some("SHK")));
        assert!(empty != first && empty != third && first != third);
        let expected = match case.ifv_turret_variant {
            1 => first,
            3 => third,
            other => panic!("no sample for turret {other}"),
        };
        assert!(
            look(Some(case.id)) == expected,
            "{} (IFVMode={}) should show turret {}",
            case.id,
            case.ifv_mode,
            case.ifv_turret_variant
        );
        // Unload cleanly.
        ifv_s.step(&[Command::Unload { id: carrier_id }]);
        for _ in 0..80 {
            if ifv_s.sim.passengers(carrier_id).is_empty() {
                break;
            }
            ifv_s.step(&[]);
        }
        assert!(
            ifv_s.sim.passengers(carrier_id).is_empty(),
            "{} never unloaded from FV",
            case.id
        );
        assert!(
            ifv_s.sim.units().iter().any(|u| u.id == rider_id),
            "{} returned to the ground",
            case.id
        );
    }

    // Check ordinary troop transport boarding (HTK Flak Track).
    {
        let mut cfg = MatchConfig::default();
        cfg.players[0].country = Country::Russia;
        cfg.players[1].country = case.country;
        let mut htk_s = session::load_with_config(
            root,
            MAP,
            42,
            session::StartOptions {
                units: Some(0),
                ..Default::default()
            },
            cfg,
        )
        .unwrap();
        htk_s.sim.set_ai(None);
        let htk_k = slot(&htk_s, "HTK") as u16;
        let rk = htk_s.kinds.iter().position(|k| k == case.id).unwrap() as u16;
        let (hx, hy) = {
            let b = htk_s
                .sim
                .buildings()
                .iter()
                .find(|b| b.owner == OWNER_PLAYER)
                .unwrap();
            (
                Fix::from_int(i32::from(b.cell.0)) + Fix::from_raw(128),
                Fix::from_int(i32::from(b.cell.1 + 4)) + Fix::from_raw(128),
            )
        };
        let htk_id = htk_s.sim.next_id_peek();
        htk_s.step(&[
            Command::Spawn {
                kind: htk_k,
                x: hx,
                y: hy,
                loco: Loco::Track,
                speed: Fix::from_raw(32),
                hp: 180,
                armor: 5,
                weapon: None,
            },
            Command::AssignOwner {
                id: htk_id,
                owner: OWNER_PLAYER,
            },
        ]);
        let rider = htk_s.sim.next_id_peek();
        htk_s.step(&[
            Command::Spawn {
                kind: rk,
                x: hx + Fix::ONE,
                y: hy,
                loco: Loco::Foot,
                speed: Fix::from_raw(24),
                hp: 200,
                armor: 1,
                weapon: None,
            },
            Command::AssignOwner {
                id: rider,
                owner: OWNER_PLAYER,
            },
        ]);
        assert!(
            !htk_s
                .sim
                .boarding_group(unit(&htk_s, htk_id), std::iter::once(unit(&htk_s, rider)))
                .is_empty(),
            "{} boards HTK",
            case.id
        );
        htk_s.step(&[Command::Board {
            id: rider,
            carrier: htk_id,
        }]);
        for _ in 0..80 {
            if !htk_s.sim.passengers(htk_id).is_empty() {
                break;
            }
            htk_s.step(&[]);
        }
        assert_eq!(htk_s.sim.passengers(htk_id).len(), 1);
        htk_s.step(&[Command::Unload { id: htk_id }]);
        for _ in 0..80 {
            if htk_s.sim.passengers(htk_id).is_empty() {
                break;
            }
            htk_s.step(&[]);
        }
        assert!(htk_s.sim.passengers(htk_id).is_empty());
        assert!(htk_s.sim.units().iter().any(|u| u.id == rider));
    }

    // Check Crushable=no (Tanya, Boris) vs Crushable=yes/default (SEAL, Virus).
    {
        let mut cs = start(root, case.country);
        let rk = slot(&cs, case.id) as u16;
        let crusher_kind = cs
            .kinds
            .iter()
            .position(|k| k == case.country.side().force()[2])
            .unwrap() as u16;
        // Find a clear horizontal 5-cell lane.
        let grid = cs.sim.terrain().unwrap();
        let (lx, ly) = (10..120u16)
            .flat_map(|y| (10..120u16).map(move |x| (x, y)))
            .find(|&(x, y)| {
                (0..6).all(|dx| {
                    grid.passable(Loco::Track, x + dx, y)
                        && cs.sim.buildings().iter().all(|b| {
                            (i32::from(b.cell.0) - i32::from(x + dx)).abs() > 4
                                || (i32::from(b.cell.1) - i32::from(y)).abs() > 4
                        })
                })
            })
            .unwrap();
        let half = Fix::from_raw(128);
        let target_id = cs.sim.next_id_peek();
        cs.step(&[
            Command::Spawn {
                kind: rk,
                x: Fix::from_int(i32::from(lx + 2)) + half,
                y: Fix::from_int(i32::from(ly)) + half,
                loco: Loco::Foot,
                speed: Fix::ZERO,
                hp: 200,
                armor: 1,
                weapon: None,
            },
            Command::AssignOwner {
                id: target_id,
                owner: OWNER_PLAYER,
            },
        ]);
        let crusher_id = cs.sim.next_id_peek();
        cs.step(&[
            Command::Spawn {
                kind: crusher_kind,
                x: Fix::from_int(i32::from(lx)) + half,
                y: Fix::from_int(i32::from(ly)) + half,
                loco: Loco::Track,
                speed: Fix::from_raw(32),
                hp: 500,
                armor: 5,
                weapon: None,
            },
            Command::AssignOwner {
                id: crusher_id,
                owner: OWNER_ENEMY,
            },
            Command::Move {
                id: crusher_id,
                x: Fix::from_int(i32::from(lx + 4)) + half,
                y: Fix::from_int(i32::from(ly)) + half,
            },
        ]);
        for _ in 0..160 {
            cs.step(&[]);
        }
        let alive = cs.sim.units().iter().any(|u| u.id == target_id);
        assert_eq!(
            alive, !case.crushable,
            "{} crushable={}",
            case.id, case.crushable
        );
    }

    // Kill the soldier to verify DieSound and BuildLimit=1 re-opening after death.
    s.step(&[Command::Destroy { id: soldier }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    if case.limited {
        assert!(
            s.produce(slot(&s, case.id)).is_some(),
            "{} should be buildable again after dying",
            case.id
        );
    }
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for (section, key) in [
        (case.id, "VoiceSelect"),
        (case.id, "VoiceMove"),
        (case.id, "VoiceAttack"),
        (case.id, "DieSound"),
        (case.weapon, "Report"),
    ] {
        let name = rules
            .value(section, key)
            .unwrap_or_else(|| panic!("{section} {key}"));
        let name = name.split(',').next().unwrap();
        assert!(
            cues.contains(&format!("\t{name}\t")),
            "{} missing {key} {name}\n{cues}",
            case.id
        );
    }
    if let Some(created) = case.created_sound {
        assert!(
            cues.contains(&format!("\t{created}\t")),
            "{} missing CreateSound {created}\n{cues}",
            case.id
        );
    }
    if case.id == "BORIS" {
        assert!(
            !cues.contains("\tBorisAirstrikeVoice\t"),
            "Boris must not speak airstrike line without airstrikes\n{cues}"
        );
    }
}

#[test]
fn retail_tanya_is_built_walks_fires_ranks_and_rides() {
    check_infantry(InfantryCase {
        country: Country::France,
        id: "TANY",
        needs: "GATECH",
        limited: true,
        weapon: "DoublePistols",
        rof: 5,
        damage_soldier_none: 125,
        damage_tank_heavy: 0,
        damage_building_steel: 1,
        elite_extra_range: Some(7),
        // DoublePistolsE: ROF 10 * VeteranROF 0.6 = 6; damage 125 * VeteranCombat 1.1 = 137.
        elite_rof: 6,
        elite_damage_soldier_none: 137,
        crushable: false,
        amphibious_rules: true,
        created_sound: Some("TanyaPrimeCreated"),
        ifv_mode: 4,
        ifv_weapon: "CRMP5",
        ifv_damage_soldier_none: 125,
        ifv_rof: 10,
        ifv_range_cells: 7,
        ifv_turret_variant: 1,
    });

    // The rules make Tanya immune to mind control, and the shot does no damage.
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut cfg = MatchConfig::default();
    cfg.players[0].country = Country::America;
    cfg.players[1].country = Country::Yuri;
    let mut s = session::load_with_config(
        root,
        MAP,
        42,
        session::StartOptions {
            units: Some(0),
            ..Default::default()
        },
        cfg,
    )
    .unwrap();
    s.sim.set_ai(None);
    let tany_k = slot(&s, "TANY") as u16;
    let yuri_k = s.kinds.iter().position(|k| k == "YURIPR").unwrap() as u16;
    let (tx, ty) = (Fix::from_int(30), Fix::from_int(30));
    let tanya = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: tany_k,
            x: tx,
            y: ty,
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 200,
            armor: 1,
            weapon: None,
        },
        Command::AssignOwner {
            id: tanya,
            owner: OWNER_PLAYER,
        },
    ]);
    let yuri = s.sim.next_id_peek();
    let fs = AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    s.step(&[
        Command::Spawn {
            kind: yuri_k,
            x: tx + Fix::from_int(3),
            y: ty,
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 150,
            armor: 1,
            weapon: yr_sim::WeaponSpec::trigger(&rules, "SuperMindControl"),
        },
        Command::AssignOwner {
            id: yuri,
            owner: OWNER_ENEMY,
        },
        Command::Attack {
            id: yuri,
            target: tanya,
        },
    ]);
    for _ in 0..20 {
        s.step(&[]);
    }
    let t = unit(&s, tanya);
    assert_eq!((t.owner, t.hp), (OWNER_PLAYER, 200));
}

#[test]
fn retail_seal_is_built_walks_fires_ranks_rides_and_is_crushed() {
    check_infantry(InfantryCase {
        country: Country::Britain,
        id: "GHOST",
        needs: "GAAIRC",
        limited: false,
        weapon: "MP5",
        rof: 10,
        damage_soldier_none: 250,
        damage_tank_heavy: 1,
        damage_building_steel: 1,
        elite_extra_range: None,
        // MP5E: ROF 10 * VeteranROF 0.6 = 6; damage 125 * 1.1 = 137, * 200% none = 274.
        elite_rof: 6,
        elite_damage_soldier_none: 274,
        crushable: true,
        amphibious_rules: true,
        created_sound: Some("SealCreated"),
        ifv_mode: 4,
        ifv_weapon: "CRMP5",
        ifv_damage_soldier_none: 125,
        ifv_rof: 10,
        ifv_range_cells: 7,
        ifv_turret_variant: 1,
    });
}

#[test]
fn retail_boris_is_built_walks_fires_ranks_and_rides() {
    check_infantry(InfantryCase {
        country: Country::Russia,
        id: "BORIS",
        needs: "NATECH",
        limited: true,
        weapon: "AKM",
        rof: 20,
        damage_soldier_none: 130,
        damage_tank_heavy: 32,
        damage_building_steel: 0,
        elite_extra_range: Some(8),
        // AKME: ROF 20 * 0.6 = 12; damage 90 * 1.1 = 99, * 200% none = 198.
        elite_rof: 12,
        elite_damage_soldier_none: 198,
        crushable: false,
        amphibious_rules: false,
        created_sound: Some("BorisCreated"),
        ifv_mode: 4,
        ifv_weapon: "CRMP5",
        ifv_damage_soldier_none: 125,
        ifv_rof: 10,
        ifv_range_cells: 7,
        ifv_turret_variant: 1,
    });
}

#[test]
fn retail_virus_is_built_walks_fires_ranks_and_rides() {
    check_infantry(InfantryCase {
        country: Country::Yuri,
        id: "VIRUS",
        needs: "NAPSIS",
        limited: false,
        weapon: "Virusgun",
        rof: 100,
        damage_soldier_none: 125,
        damage_tank_heavy: 1,
        damage_building_steel: 1,
        elite_extra_range: Some(12),
        // VirusgunE: ROF 80 * 0.6 = 48; damage 125 * 1.1 = 137.
        elite_rof: 48,
        elite_damage_soldier_none: 137,
        crushable: true,
        amphibious_rules: false,
        created_sound: None,
        ifv_mode: 14,
        ifv_weapon: "CRVirusGun",
        ifv_damage_soldier_none: 125,
        ifv_rof: 80,
        ifv_range_cells: 12,
        ifv_turret_variant: 3,
    });

    // Verify lethal Virusgun hit selects InfDeath=8 (VIRUSD).
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let source = rules.weapons.get("Virusgun").unwrap().source_id();
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    assert_eq!(bank.infantry_death_sequence("E1", source), Some(8));
    assert!(bank
        .get_infantry_death("E1", 8, 0, [255, 0, 0], 0)
        .is_some());
}

/// Every sequence OpenYR plays for Tanya, SEAL, Boris and Virus matches the
/// retail SHP body and shadow frames, including Boris's shifted layout.
#[test]
fn retail_infantry_sequences_match_source_canvases() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Temperate);
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    let remap = bank.house_color("Americans");
    for (id, image, idle2_len, die1, die2, fire_up) in [
        ("TANY", "TANY.SHP", 15usize, 134usize, 149usize, 164usize),
        ("GHOST", "SEAL.SHP", 15, 134, 149, 164),
        ("BORIS", "BORIS.SHP", 20, 139, 154, 169),
        ("VIRUS", "VIRUS.SHP", 15, 134, 149, 204),
    ] {
        let shp = yr_formats::ShpFile::parse(fs.read(image).unwrap()).unwrap();
        let half = shp.frames.len() / 2;
        let check_canvas = |sprite: &yr_render::sprites::Sprite, frame: usize, label: &str| {
            let body = shp.decode_frame_canvas(frame).unwrap();
            let shadow = shp.decode_frame_canvas(frame + half).unwrap();
            assert_eq!(body.len() * 4, sprite.rgba.len(), "{id} {label}");
            for (p, &index) in body.iter().enumerate() {
                let alpha = if index != 0 {
                    255
                } else if shadow[p] != 0 {
                    SHADOW_ALPHA
                } else {
                    0
                };
                assert_eq!(sprite.rgba[p * 4 + 3], alpha, "{id} {label} px {p}");
            }
        };
        for facing in (0..=224u8).step_by(32) {
            let dir_idx = usize::from((8 - screen_octant(facing)) % 8);
            // Ready
            let ready = bank
                .get_animated(id, facing, remap, InfantryAnimation::default())
                .unwrap();
            check_canvas(ready, dir_idx, "ready");
            // Walk (6 frames, delay 6)
            for phase in 0..6u64 {
                let walk = bank
                    .get_animated(
                        id,
                        facing,
                        remap,
                        InfantryAnimation {
                            stance: None,
                            moving: true,
                            elapsed: phase * 6,
                            since_shot: None,
                            since_cheer: None,
                        },
                    )
                    .unwrap();
                check_canvas(walk, 8 + dir_idx * 6 + phase as usize, "walk");
            }
            // FireUp (6 frames, delay 3)
            for phase in 0..6u64 {
                let fire = bank
                    .get_animated(
                        id,
                        facing,
                        remap,
                        InfantryAnimation {
                            stance: None,
                            moving: false,
                            elapsed: 0,
                            since_shot: Some(phase * 3),
                            since_cheer: None,
                        },
                    )
                    .unwrap();
                check_canvas(fire, fire_up + dir_idx * 6 + phase as usize, "fire");
            }
        }
        // Idle1 (15 frames, delay 1, cycle 2 = elapsed 180)
        for phase in 0..15u64 {
            let idle1 = bank
                .get_animated(
                    id,
                    0,
                    remap,
                    InfantryAnimation {
                        stance: None,
                        moving: false,
                        elapsed: 180 + phase,
                        since_shot: None,
                        since_cheer: None,
                    },
                )
                .unwrap();
            check_canvas(idle1, 56 + phase as usize, "idle1");
        }
        // Idle2 (15 or 20 frames for Boris, delay 3, cycle 1 = elapsed 90)
        for phase in 0..idle2_len as u64 {
            let idle2 = bank
                .get_animated(
                    id,
                    0,
                    remap,
                    InfantryAnimation {
                        stance: None,
                        moving: false,
                        elapsed: 90 + phase * 3,
                        since_shot: None,
                        since_cheer: None,
                    },
                )
                .unwrap();
            check_canvas(idle2, 71 + phase as usize, "idle2");
        }
        // Die1 (15 frames, delay 3) and Die2 (15 frames, delay 1)
        for (seq, start_frame, delay) in [(1u8, die1, 3u64), (2u8, die2, 1u64)] {
            for phase in 0..15u64 {
                let dead = bank
                    .get_infantry_death(id, seq, 0, remap, phase * delay)
                    .unwrap();
                check_canvas(dead, start_frame + phase as usize, "die");
            }
            assert!(
                bank.get_infantry_death(id, seq, 0, remap, 15 * delay)
                    .is_none(),
                "{id} Die{seq} should expire"
            );
        }
    }
}

/// `Sapper` reaches a cell and a half, so its owner has to stand beside the
/// target for a mistake to show.
#[test]
fn retail_added_infantry_never_use_the_second_weapon_beside_a_target() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for (country, id, needs) in [
        (Country::America, "TANY", "GATECH"),
        (Country::Britain, "GHOST", "GAAIRC"),
        (Country::Russia, "BORIS", "NATECH"),
        (Country::Yuri, "VIRUS", "NAPSIS"),
    ] {
        let mut s = start(root, country);
        let kind = slot(&s, id);
        own(&mut s, needs);
        let Some(Command::Produce {
            product: yr_sim::Product::Unit(spec),
            ..
        }) = s.produce(kind)
        else {
            panic!("{id} cannot be ordered");
        };
        let grid = s.sim.terrain().unwrap();
        let (x, y) = (0..200)
            .flat_map(|y| (0..200).map(move |x| (x, y)))
            .find(|&(x, y)| grid.supports_foundation(x, y, 6, 6))
            .unwrap();
        let soldier = s.sim.next_id_peek();
        s.step(&[
            Command::Spawn {
                kind: kind as u16,
                x: Fix::from_int(i32::from(x) + 2) + Fix::from_raw(128),
                y: Fix::from_int(i32::from(y) + 2) + Fix::from_raw(128),
                loco: spec.loco,
                speed: spec.speed,
                hp: 50_000,
                armor: spec.armor,
                weapon: spec.weapon,
            },
            Command::AssignOwner {
                id: soldier,
                owner: OWNER_PLAYER,
            },
        ]);
        let tank = s
            .kinds
            .iter()
            .position(|k| k == country.side().force()[2])
            .unwrap() as u16;
        for (loco, order) in [
            (Loco::Track, "attack"),
            (Loco::Track, "attack-move"),
            (Loco::Track, "guard"),
            (Loco::Fly, "attack"),
            (Loco::Fly, "guard"),
        ] {
            let (tx, ty) = beside(&s, soldier, 1);
            let target = s.sim.next_id_peek();
            let mut commands = vec![
                Command::Spawn {
                    kind: tank,
                    x: tx,
                    y: ty,
                    loco,
                    speed: Fix::ZERO,
                    hp: 50_000,
                    armor: 5,
                    weapon: None,
                },
                Command::AssignOwner {
                    id: target,
                    owner: OWNER_ENEMY,
                },
            ];
            match order {
                "attack" => commands.push(Command::Attack {
                    id: soldier,
                    target,
                }),
                "attack-move" => commands.push(Command::AttackMove {
                    id: soldier,
                    x: tx,
                    y: ty,
                }),
                _ => {}
            }
            s.sim.drain_events();
            s.step(&commands);
            let mut shots = 0;
            for _ in 0..120 {
                for event in s.sim.drain_events() {
                    if let Event::Fired {
                        shooter, secondary, ..
                    } = event
                    {
                        if shooter == soldier {
                            assert!(!secondary, "{id} {order} {loco:?}");
                            shots += 1;
                        }
                    }
                }
                s.step(&[]);
            }
            if loco == Loco::Fly {
                assert_eq!(shots, 0, "{id} {order} at an aircraft");
            } else if order == "attack" {
                assert!(shots > 0, "{id} never fired");
            }
            s.step(&[
                Command::Destroy { id: target },
                Command::Stop { id: soldier },
            ]);
            for _ in 0..90 {
                s.step(&[]);
            }
        }
    }
}

#[test]
fn retail_infantry_tab_lists_the_added_types_last() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for country in Country::ALL {
        let s = start(root, country);
        let listed: Vec<&str> = sidebar::slots(&s, sidebar::Category::Infantry)
            .map(|i| s.buildables[i].id.as_str())
            .collect();
        let added: Vec<&str> = (s.buildables.iter())
            .filter(|b| b.category == session::BuildCategory::Infantry)
            .map(|b| b.id.as_str())
            .filter(|id| ROSTER_INFANTRY.contains(id) || ROSTER_ROCKETS_AND_BOMBERS.contains(id))
            .collect();
        let expected_added: &[&str] = match country {
            Country::Cuba => &["BORIS", "TERROR"],
            _ => match country.side() {
                Side::Allied => &["TANY", "GHOST"],
                Side::Soviet => &["BORIS"],
                Side::Yuri => &["VIRUS"],
            },
        };
        assert_eq!(added, expected_added, "{country:?}");
        // Roster 10 puts Iraq's Desolator after the dogs of roster 7.
        let end = listed.len() - usize::from(country == Country::Iraq);
        if country == Country::Iraq {
            assert_eq!(listed[end], "DESO", "{country:?}");
        }
        // The dogs of roster 7 follow everything that came before.
        let dogs: &[&str] = match country.side() {
            Side::Allied => &["ADOG"],
            Side::Soviet => &["DOG"],
            Side::Yuri => &["YADOG", "YDOG"],
        };
        let end = end - dogs.len();
        assert_eq!(listed[end..end + dogs.len()], *dogs, "{country:?}");
        // Roster 6 puts the Crazy Ivan after the Yuri Clone.
        let end = end - usize::from(country.side() == Side::Soviet);
        if country.side() == Side::Soviet {
            assert_eq!(listed[end], "IVAN", "{country:?}");
        }
        let clone = end - 1;
        assert_eq!(listed[clone], "YURI", "{country:?}");
        assert_eq!(listed[clone - added.len()..clone], added, "{country:?}");
    }
}
