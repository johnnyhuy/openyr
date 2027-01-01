//! Water shipyards and first naval ships for all three sides (#1850).
use super::*;
use yr_sim::{terrain::Ground, Factory, TerrainGrid};

/// Retail map with open water and shipyards enabled.
const WATER_MAP: &str = "AMAZON.MMX";
/// The Alamo disables shipyards in its map rules and has no water.
const DRY_MAP: &str = "XMP29U2.MAP";

fn water_match(root: &str, country: Country) -> Session {
    let mut config = MatchConfig::default();
    config.players[0].country = country;
    config.players[1].country = match country.side() {
        yr_app::match_config::Side::Allied => Country::Russia,
        _ => Country::America,
    };
    let options = session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let mut s = session::load_with_config(root, WATER_MAP, 42, options, config).unwrap();
    s.sim.set_ai(None);
    s.sim.set_credits(50_000);
    s
}

fn slot_in_sidebar(s: &Session, category: sidebar::Category, slot: usize) -> bool {
    sidebar::entries(s, category).any(|e| e == sidebar::Entry::Slot(slot))
}

fn find_water_site(s: &Session, slot: usize) -> Option<(u16, u16)> {
    let grid = s.sim.terrain()?;
    let (ox, oy) = grid.origin();
    for ly in 0..grid.height() {
        for lx in 0..grid.width() {
            let x = (ox + lx as i32) as u16;
            let y = (oy + ly as i32) as u16;
            if s.can_place(slot, (x, y)) {
                return Some((x, y));
            }
        }
    }
    None
}

fn ensure_water_site(s: &mut Session, yard_slot: usize) -> (u16, u16) {
    if let Some(pos) = find_water_site(s, yard_slot) {
        return pos;
    }
    // Extend a base-normal power plant close to the nearest 4x4 water site if
    // the default start is farther than Adjacent=12 from the shore.
    let grid = s.sim.terrain().unwrap().clone();
    let (ox, oy) = grid.origin();
    let mut water_spot = None;
    'outer: for ly in 0..grid.height() {
        for lx in 0..grid.width() {
            let x = (ox + lx as i32) as u16;
            let y = (oy + ly as i32) as u16;
            if grid.supports_water_foundation(x, y, 4, 4) {
                water_spot = Some((x, y));
                break 'outer;
            }
        }
    }
    let (wx, wy) = water_spot.expect("water map must have a 4x4 water foundation");
    let power_id = s.match_config.players[0].country.side().buildings()[1];
    let power_kind = s.kinds.iter().position(|k| k == power_id).unwrap() as u16;
    let reach = 12i32;
    let anchor = (-reach..=reach)
        .flat_map(|dy| (-reach..=reach).map(move |dx| (i32::from(wx) + dx, i32::from(wy) + dy)))
        .filter_map(|(x, y)| Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?)))
        .find(|&(x, y)| grid.supports_foundation(x, y, 2, 2))
        .expect("land cell within yard adjacency of water");
    s.step(&[Command::PlaceBuilding {
        kind: power_kind,
        x: anchor.0,
        y: anchor.1,
        w: 2,
        h: 2,
        hp: 750,
        armor: 0,
        power: 200,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    assert!(s.can_place(yard_slot, (wx, wy)));
    (wx, wy)
}

fn save_and_reload(root: &str, map: &str, s: &Session) -> Session {
    let path = std::env::temp_dir().join(format!(
        "openyr-naval-{}-{}.oyrsave",
        std::process::id(),
        s.sim.tick()
    ));
    snapshot::save(s, &path).unwrap();
    let loaded = snapshot::load(root, map, &path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(s.sim.state_hash(), loaded.sim.state_hash());
    assert_eq!(
        snapshot::encode(s).unwrap(),
        snapshot::encode(&loaded).unwrap()
    );
    loaded
}

fn build_yard_and_ship(
    root: &str,
    country: Country,
    yard_id: &str,
    ship_id: &str,
    extra_prereq: Option<&str>,
) {
    let mut s = water_match(root, country);
    let yard_slot = slot(&s, yard_id);
    let ship_slot = slot(&s, ship_id);
    assert!(
        s.buildables[yard_slot].cameo.is_some(),
        "{yard_id} cameo should load"
    );
    assert!(
        s.buildables[ship_slot].cameo.is_some(),
        "{ship_id} cameo should load"
    );
    assert!(
        slot_in_sidebar(&s, sidebar::Category::Structures, yard_slot),
        "{yard_id} visible on water map"
    );
    assert!(
        s.slot_available(yard_slot),
        "{yard_id} available on water map"
    );
    assert!(
        !s.slot_available(ship_slot),
        "{ship_id} must wait for {yard_id}"
    );

    if let Some(prereq) = extra_prereq {
        own(&mut s, prereq);
    }

    let order = s.produce(yard_slot).expect("queue yard");
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(yard_slot) {
            break;
        }
        s.step(&[]);
    }
    assert!(s.slot_ready(yard_slot), "{yard_id} should finish building");
    let site = ensure_water_site(&mut s, yard_slot);
    s = save_and_reload(root, WATER_MAP, &s);
    s.step(&[Command::PlaceProduced {
        kind: yard_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::Shipyard)
        .expect("shipyard placed")
        .clone();
    assert_eq!(s.kinds[usize::from(yard.kind)], yard_id);
    assert!(yard.accepts_rally());
    s = save_and_reload(root, WATER_MAP, &s);

    // Queue and produce the side's ship.
    assert!(
        s.slot_available(ship_slot),
        "{ship_id} unlocked by {yard_id}"
    );
    let order = s.produce(ship_slot).expect("queue ship");
    assert!(matches!(
        order,
        Command::Produce {
            factory: Factory::Naval,
            ..
        }
    ));
    s.step(&[order]);
    let mut ship_uid = None;
    let limit = (s.buildables[ship_slot].ticks as usize) * 2 + 10;
    for _ in 0..limit {
        s.step(&[]);
        for event in s.sim.drain_events() {
            if let Event::Produced { id, kind } = event {
                if usize::from(kind) == ship_slot {
                    ship_uid = Some(id);
                }
            }
        }
        if ship_uid.is_some() {
            break;
        }
    }
    let ship_uid = ship_uid.expect("ship produced from shipyard");
    let ship = s
        .sim
        .units()
        .iter()
        .find(|u| u.id == ship_uid)
        .expect("ship unit present");
    assert_eq!(ship.loco, Loco::Ship);
    assert_eq!(s.kinds[usize::from(ship.kind)], ship_id);
    let (cx, cy) = (ship.x.to_int_floor() as u16, ship.y.to_int_floor() as u16);
    assert_eq!(
        s.sim.terrain().unwrap().cell(cx, cy).unwrap().ground,
        Ground::Water
    );
    let _ = save_and_reload(root, WATER_MAP, &s);
}

#[test]
fn retail_allied_shipyard_and_destroyer_build_on_water() {
    let Some(dir) = retail_directory() else {
        return;
    };
    build_yard_and_ship(
        dir.to_str().unwrap(),
        Country::America,
        "GAYARD",
        "DEST",
        None,
    );
}

#[test]
fn retail_soviet_shipyard_and_typhoon_sub_build_on_water() {
    let Some(dir) = retail_directory() else {
        return;
    };
    build_yard_and_ship(
        dir.to_str().unwrap(),
        Country::Russia,
        "NAYARD",
        "SUB",
        None,
    );
}

#[test]
fn retail_yuri_submarine_pen_and_boomer_build_on_water() {
    let Some(dir) = retail_directory() else {
        return;
    };
    build_yard_and_ship(
        dir.to_str().unwrap(),
        Country::Yuri,
        "YAYARD",
        "BSUB",
        Some("NAPSIS"),
    );
}

#[test]
fn retail_dry_map_and_replaced_dry_terrain_do_not_offer_shipyard() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    // XMP29U2.MAP disables all three yards via TechLevel=-1 / 11 in its map rules.
    for (country, yard_id) in [
        (Country::America, "GAYARD"),
        (Country::Russia, "NAYARD"),
        (Country::Yuri, "YAYARD"),
    ] {
        let mut config = MatchConfig::default();
        config.players[0].country = country;
        let s = session::load_with_config(root, DRY_MAP, 42, Default::default(), config).unwrap();
        assert!(
            s.buildables.iter().all(|b| b.id != yard_id),
            "{DRY_MAP} disables {yard_id} in map rules"
        );
    }

    // Even when map rules keep the shipyard enabled, a terrain with no water
    // footprint must hide and refuse it.
    let mut s = water_match(root, Country::America);
    let yard_slot = slot(&s, "GAYARD");
    assert!(slot_in_sidebar(
        &s,
        sidebar::Category::Structures,
        yard_slot
    ));
    assert!(s.produce(yard_slot).is_some());
    s.sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
    assert!(
        !slot_in_sidebar(&s, sidebar::Category::Structures, yard_slot),
        "shipyard must stay hidden when the map has no water"
    );
    assert!(!s.slot_available(yard_slot));
    assert!(s.produce(yard_slot).is_none());
}

fn find_shore_pair(s: &Session) -> ((u16, u16), (u16, u16)) {
    let grid = s.sim.terrain().unwrap();
    let (ox, oy) = grid.origin();
    for ly in 2..grid.height().saturating_sub(2) {
        for lx in 2..grid.width().saturating_sub(14) {
            let x = (ox + lx as i32) as u16;
            let y = (oy + ly as i32) as u16;
            if grid.cell(x, y).is_some_and(|c| c.ground == Ground::Water)
                && grid.passable(Loco::Ship, x, y)
                && grid.passable(Loco::Ship, x + 2, y)
                && grid.passable(Loco::Track, x + 4, y)
            {
                return ((x, y), (x + 4, y));
            }
            if grid
                .cell(x + 4, y)
                .is_some_and(|c| c.ground == Ground::Water)
                && grid.passable(Loco::Ship, x + 4, y)
                && grid.passable(Loco::Ship, x + 2, y)
                && grid.passable(Loco::Track, x, y)
            {
                return ((x + 4, y), (x, y));
            }
        }
    }
    panic!("expected shoreline with water and land cells on {WATER_MAP}");
}

fn spawn_kind(
    s: &mut Session,
    id: &str,
    cell: (u16, u16),
    loco: Loco,
    owner: u8,
    weapon: Option<yr_sim::WeaponSpec>,
) -> u32 {
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let uid = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_int(i32::from(cell.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(cell.1)) + Fix::from_raw(128),
            loco,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon,
        },
        Command::AssignOwner { id: uid, owner },
    ]);
    uid
}

#[test]
fn retail_sub_destroyer_and_boomer_obey_naval_and_land_targeting() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();

    // Soviet SUB vs land tank (refused) and enemy ship on water (allowed).
    let mut sov = water_match(root, Country::Russia);
    assert!(sov.sim.uses_naval_rules());
    let ((wx, wy), (lx, ly)) = find_shore_pair(&sov);
    let sub_slot = slot(&sov, "SUB");
    let sub_w = match sov.produce(sub_slot) {
        Some(Command::Produce {
            product: yr_sim::Product::Unit(u),
            ..
        }) => u.weapon,
        _ => None,
    };
    // Build a quick yard or spawn directly using the catalog weapon spec.
    let sub_id = spawn_kind(&mut sov, "SUB", (wx, wy), Loco::Ship, OWNER_PLAYER, sub_w);
    // Load weapon via retail rules directly when SUB is gated by NAYARD.
    let sub_unit = sov.sim.units().iter().find(|u| u.id == sub_id).unwrap();
    if sub_unit.weapon.is_none() {
        // Place NAYARD so produce(sub_slot) succeeds and yields SUB's real WeaponSpec.
        let yard_kind = slot(&sov, "NAYARD") as u16;
        sov.step(&[Command::PlaceBuilding {
            kind: yard_kind,
            x: wx,
            y: wy,
            w: 1,
            h: 1,
            hp: 1500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Shipyard,
        }]);
        let Command::Produce {
            product: yr_sim::Product::Unit(spec),
            ..
        } = sov.produce(sub_slot).unwrap()
        else {
            panic!("expected SUB unit product");
        };
        let sub2 = spawn_kind(
            &mut sov,
            "SUB",
            (wx, wy),
            Loco::Ship,
            OWNER_PLAYER,
            spec.weapon,
        );
        let land_tank = spawn_kind(&mut sov, "MTNK", (lx, ly), Loco::Track, OWNER_ENEMY, None);
        let water_ship = spawn_kind(
            &mut sov,
            "DEST",
            (if wx > lx { wx - 2 } else { wx + 2 }, wy),
            Loco::Ship,
            OWNER_ENEMY,
            None,
        );
        let u_sub = sov.sim.units().iter().find(|u| u.id == sub2).unwrap();
        assert!(
            !sov.sim.can_attack_target(u_sub, land_tank),
            "retail SUB must refuse land MTNK"
        );
        assert!(
            sov.sim.can_attack_target(u_sub, water_ship),
            "retail SUB must attack enemy DEST on water"
        );
        let _ = save_and_reload(root, WATER_MAP, &sov);
    }

    // Allied DEST vs land tank (allowed), surface ship (allowed), underwater SUB (refused).
    let mut ally = water_match(root, Country::America);
    let ((wx, wy), (lx, ly)) = find_shore_pair(&ally);
    let yard_kind = slot(&ally, "GAYARD") as u16;
    ally.step(&[Command::PlaceBuilding {
        kind: yard_kind,
        x: wx,
        y: wy,
        w: 1,
        h: 1,
        hp: 1500,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Shipyard,
    }]);
    let dest_slot = slot(&ally, "DEST");
    let Command::Produce {
        product: yr_sim::Product::Unit(dest_spec),
        ..
    } = ally.produce(dest_slot).unwrap()
    else {
        panic!("expected DEST unit product");
    };
    let dest_id = spawn_kind(
        &mut ally,
        "DEST",
        (wx, wy),
        Loco::Ship,
        OWNER_PLAYER,
        dest_spec.weapon,
    );
    let land_tank = spawn_kind(&mut ally, "HTNK", (lx, ly), Loco::Track, OWNER_ENEMY, None);
    let water_cell = (if wx > lx { wx - 2 } else { wx + 2 }, wy);
    let enemy_sub = spawn_kind(&mut ally, "SUB", water_cell, Loco::Ship, OWNER_ENEMY, None);
    let enemy_dest = spawn_kind(&mut ally, "DEST", water_cell, Loco::Ship, OWNER_ENEMY, None);
    let u_dest = ally.sim.units().iter().find(|u| u.id == dest_id).unwrap();
    assert!(ally.sim.can_attack_target(u_dest, land_tank));
    assert!(ally.sim.can_attack_target(u_dest, enemy_dest));
    assert!(
        !ally.sim.can_attack_target(u_dest, enemy_sub),
        "retail DEST 155mm gun must refuse underwater SUB"
    );
    let _ = save_and_reload(root, WATER_MAP, &ally);

    // Yuri BSUB vs water ship (primary torpedo) and distant land building (secondary cruise missile).
    let mut yuri = water_match(root, Country::Yuri);
    let ((wx, wy), _) = find_shore_pair(&yuri);
    own(&mut yuri, "NAPSIS");
    let yard_kind = slot(&yuri, "YAYARD") as u16;
    yuri.step(&[Command::PlaceBuilding {
        kind: yard_kind,
        x: wx,
        y: wy,
        w: 1,
        h: 1,
        hp: 1500,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Shipyard,
    }]);
    let bsub_slot = slot(&yuri, "BSUB");
    let Command::Produce {
        product: yr_sim::Product::Unit(bsub_spec),
        ..
    } = yuri.produce(bsub_slot).unwrap()
    else {
        panic!("expected BSUB unit product");
    };
    let bsub_id = spawn_kind(
        &mut yuri,
        "BSUB",
        (wx, wy),
        Loco::Ship,
        OWNER_PLAYER,
        bsub_spec.weapon,
    );
    let grid = yuri.sim.terrain().unwrap().clone();
    let (ox, oy) = grid.origin();
    // Find a water cell within torpedo range (<= 6) and a land cell beyond MinimumRange=8 (10..=18).
    let mut near_water = None;
    let mut far_land = None;
    for ly in 0..grid.height() {
        for lx in 0..grid.width() {
            let x = (ox + lx as i32) as u16;
            let y = (oy + ly as i32) as u16;
            let dx = i32::from(x.abs_diff(wx));
            let dy = i32::from(y.abs_diff(wy));
            let dist2 = dx * dx + dy * dy;
            if near_water.is_none()
                && (4..=25).contains(&dist2)
                && grid.cell(x, y).is_some_and(|c| c.ground == Ground::Water)
            {
                near_water = Some((x, y));
            }
            if far_land.is_none()
                && (100..=256).contains(&dist2)
                && grid.supports_foundation(x, y, 2, 2)
            {
                far_land = Some((x, y));
            }
        }
    }
    let ship_target = spawn_kind(
        &mut yuri,
        "DEST",
        near_water.expect("nearby water cell"),
        Loco::Ship,
        OWNER_ENEMY,
        None,
    );
    let (bx, by) = far_land.expect("land cell 10..=16 away");
    let bldg_kind = yuri.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16;
    let bldg_id = yuri.sim.next_id_peek();
    yuri.step(&[Command::PlaceBuilding {
        kind: bldg_kind,
        x: bx,
        y: by,
        w: 2,
        h: 2,
        hp: 750,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    let u_bsub = yuri.sim.units().iter().find(|u| u.id == bsub_id).unwrap();
    assert!(yuri.sim.can_attack_target(u_bsub, ship_target));
    assert!(!yuri.sim.attack_uses_secondary(bsub_id, ship_target));
    assert!(yuri.sim.can_attack_target(u_bsub, bldg_id));
    assert!(yuri.sim.attack_uses_secondary(bsub_id, bldg_id));
    // Fire CruiseLauncher at the land building and verify save/load mid-flight.
    yuri.step(&[Command::Attack {
        id: bsub_id,
        target: bldg_id,
    }]);
    let mut fired_missile = false;
    for _ in 0..30 {
        yuri.step(&[]);
        for e in yuri.sim.drain_events() {
            if matches!(
                e,
                Event::Fired {
                    shooter,
                    secondary: true,
                    ..
                } if shooter == bsub_id
            ) {
                fired_missile = true;
            }
        }
        if fired_missile {
            let _ = save_and_reload(root, WATER_MAP, &yuri);
            break;
        }
    }
    assert!(
        fired_missile,
        "retail BSUB should fire CruiseLauncher at land"
    );
}
