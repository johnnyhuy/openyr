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
