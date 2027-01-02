//! Build, drive and use each vehicle that a new match adds (#1814).
use super::*;
mod air;
mod bombers;
mod charges;
mod crates;
mod depots;
mod divers;
mod fleet;
mod infantry;
mod inside;
mod minds;
mod naval;
mod orders;
mod parasites;
mod passing;
mod radiation;
mod robot;
mod support;
mod transports;
mod vision;
mod walls;
use yr_app::{
    audio::AudioScene,
    match_config::{
        Country, MatchConfig, Side, ROSTER_NAVAL, ROSTER_ROCKETS_AND_BOMBERS, ROSTER_VEHICLES,
    },
    session, sidebar, snapshot,
};
use yr_sim::{terrain::Loco, Event, Role, OWNER_ENEMY, OWNER_PLAYER};

const MAP: &str = "XMP29U2.MAP";

fn start(root: &str, country: Country) -> Session {
    let mut config = MatchConfig::default();
    for (index, player) in config.players.iter_mut().enumerate() {
        player.start = Some(1 - index as u8);
        player.country = country;
    }
    let units = session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let mut s = session::load_with_config(root, MAP, 42, units, config).unwrap();
    s.sim.set_ai(None);
    s
}

fn slot(s: &Session, id: &str) -> usize {
    (s.buildables.iter().position(|b| b.id == id)).unwrap_or_else(|| panic!("no {id}"))
}

/// Give the player a finished building on the first open ground of the map,
/// far from both bases.
fn own(s: &mut Session, id: &str) {
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let grid = s.sim.terrain().unwrap();
    let (x, y) = (0..200)
        .flat_map(|y| (0..200).map(move |x| (x, y)))
        .find(|&(x, y)| grid.supports_foundation(x, y, 3, 3))
        .unwrap();
    s.step(&[Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 3,
        h: 3,
        hp: 1000,
        armor: 0,
        power: 1000,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
}

fn unit(s: &Session, id: u32) -> &yr_sim::Unit {
    s.sim.units().iter().find(|u| u.id == id).unwrap()
}

/// Save, load into a fresh session, and compare the two for twenty ticks.
fn resume(root: &str, country: Country, s: &mut Session) {
    let saved = snapshot::encode(s).unwrap();
    let mut copy = start(root, country);
    snapshot::restore(&mut copy, &saved).unwrap();
    assert_eq!(snapshot::encode(&copy).unwrap(), saved);
    for _ in 0..20 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(copy.sim.state_hash(), s.sim.state_hash());
    }
}

/// Order the vehicle from its slot and wait for it to leave the factory.
fn build(root: &str, country: Country, id: &str, needs: Option<&str>) -> (Session, u32) {
    let mut s = start(root, country);
    if let Some(needs) = needs {
        assert!(s.produce(slot(&s, id)).is_none());
        own(&mut s, needs);
    }
    let slot = slot(&s, id);
    let ticks = u64::from(s.buildables[slot].ticks);
    let credits = s.sim.credits();
    let order = s.produce(slot).unwrap();
    s.step(&[order]);
    let known: Vec<u32> = s.sim.units().iter().map(|u| u.id).collect();
    let ordered = s.sim.tick();
    let born = |s: &Session| {
        s.sim
            .units()
            .iter()
            .find(|u| usize::from(u.kind) == slot && !known.contains(&u.id))
            .map(|u| u.id)
    };
    while s.sim.tick() < ordered + ticks / 2 {
        s.step(&[]);
    }
    resume(root, country, &mut s);
    while born(&s).is_none() {
        assert!(s.sim.tick() <= ordered + ticks * 2, "{id} never came out");
        s.step(&[]);
    }
    let vehicle = born(&s).unwrap();
    // Yuri's miners can earn a little while the order is paid.
    let left = credits - s.buildables[slot].cost;
    assert!((left..left + 1000).contains(&s.sim.credits()), "{id}");
    assert!(unit(&s, vehicle).rolling_out_of().is_some());
    for _ in 0..8 {
        s.step(&[]);
    }
    resume(root, country, &mut s);
    for _ in 0..200 {
        s.step(&[]);
        let u = unit(&s, vehicle);
        if u.rolling_out_of().is_none() && u.target.is_none() {
            return (s, vehicle);
        }
    }
    panic!("{id} is still in the factory");
}

/// A free cell about `distance` cells from the vehicle, on ground it can reach.
fn beside(s: &Session, id: u32, distance: i32) -> (Fix, Fix) {
    let u = unit(s, id);
    let (x, y) = (u.x.to_int_floor(), u.y.to_int_floor());
    let grid = s.sim.terrain().unwrap();
    let half = Fix::from_raw(128);
    (-distance..=distance)
        .flat_map(|dy| (-distance..=distance).map(move |dx| (dx, dy)))
        .filter(|(dx, dy)| dx.abs().max(dy.abs()) == distance)
        .map(|(dx, dy)| (x + dx, y + dy))
        .find(|&(cx, cy)| {
            (-1..=1).all(|a| {
                (-1..=1).all(|b| grid.passable(Loco::Track, (cx + a) as u16, (cy + b) as u16))
            })
        })
        .map(|(cx, cy)| (Fix::from_int(cx) + half, Fix::from_int(cy) + half))
        .unwrap()
}

struct Tank {
    country: Country,
    id: &'static str,
    needs: Option<&'static str>,
    /// The weapon that opens fire on a vehicle.
    weapon: &'static str,
    turret: bool,
    /// Whether the weapon draws a muzzle clip in the installed rules.
    flash: bool,
}

fn check_tank(tank: Tank) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let Tank {
        country,
        id,
        needs,
        weapon,
        turret,
        flash,
    } = tank;
    assert!(ROSTER_VEHICLES.contains(&id));
    let fs = AssetFs::open(&dir).unwrap();
    let rules = fs.read_ini("RULESMD.INI").unwrap();
    let (mut s, tank) = build(root, country, id, needs);

    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();
    audio.select(&s, [tank]);
    let from = (unit(&s, tank).x, unit(&s, tank).y);
    let (x, y) = beside(&s, tank, 4);
    let mut orders = vec![Command::Move { id: tank, x, y }];
    audio.commands(&s, &orders);
    s.sim.drain_events();
    for _ in 0..300 {
        s.step(&std::mem::take(&mut orders));
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        if unit(&s, tank).target.is_none() {
            break;
        }
    }
    let u = unit(&s, tank);
    assert_ne!((u.x, u.y), from, "{id} did not move");
    assert_eq!(
        (u.x.to_int_floor(), u.y.to_int_floor()),
        (x.to_int_floor(), y.to_int_floor())
    );
    assert_eq!(s.sim.has_turret(u), turret, "{id}");

    // An enemy vehicle in range that can take it and does nothing.
    let (x, y) = beside(&s, tank, 3);
    let target = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == country.side().force()[2]);
    s.step(&[
        Command::Spawn {
            kind: kind.unwrap() as u16,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 100_000,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
    ]);
    s.sim.drain_events();
    let attack = Command::Attack { id: tank, target };
    audio.commands(&s, std::slice::from_ref(&attack));
    let mut orders = vec![attack];
    let (mut shots, mut hits, mut facing) = (0, 0, 0);
    for tick in 0..300 {
        if shots == 1 && tick % 7 == 0 {
            // Reload between the first shot and the next.
            let saved = snapshot::encode(&s).unwrap();
            let mut copy = start(root, country);
            snapshot::restore(&mut copy, &saved).unwrap();
            assert_eq!(snapshot::encode(&copy).unwrap(), saved);
            s = copy;
        }
        s.step(&std::mem::take(&mut orders));
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        for event in &events {
            match event {
                Event::Fired { shooter, .. } if *shooter == tank => {
                    shots += 1;
                    facing = unit(&s, tank).facing;
                }
                Event::Hit { target: hit, .. } if *hit == target => hits += 1,
                _ => {}
            }
        }
        if shots >= 3 && hits >= 3 {
            break;
        }
    }
    assert!(shots >= 3 && hits >= 3, "{id}: {shots} shots, {hits} hits");
    assert!(unit(&s, target).hp < 100_000);
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for (section, key) in [
        (id, "VoiceSelect"),
        (id, "VoiceMove"),
        (id, "MoveSound"),
        (id, "VoiceAttack"),
        (weapon, "Report"),
    ] {
        let name = (rules.value(section, key)).unwrap_or_else(|| panic!("{section} {key}"));
        let name = name.split(',').next().unwrap();
        assert!(
            cues.contains(&format!("\t{name}\t")),
            "{key} {name}\n{cues}"
        );
    }

    let mut sprites = yr_render::sprites::SpriteBank::open(root, MAP).unwrap();
    let clip = sprites.weapon_flash(weapon, facing);
    assert_eq!(clip.is_some(), flash, "{id} {clip:?}");
    if let Some(clip) = clip {
        assert!(sprites.get_effect(&clip, 0).is_some(), "{clip}");
    }
    let mut pose = |hull: u8, turret: Option<u8>| {
        let look = yr_render::sprites::UnitAppearance {
            kind: id,
            passenger: None,
            empty_rack: false,
            tilt: [0; 2],
            shadow_tilt: [0; 2],
            turret,
            charge: None,
        };
        let sprite = sprites
            .get_unit_in_cell(look, hull, [200, 30, 30], Default::default(), 0, None)
            .unwrap();
        assert!(sprite.rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0));
        sprite.rgba.clone()
    };
    assert_ne!(pose(0, None), pose(64, None));
    // The gun of a turreted tank swings over a still hull.
    if turret {
        assert_ne!(pose(0, Some(0)), pose(0, Some(64)));
    }
    if let Some(out) = std::env::var_os("OPENYR_ROSTER_PRIVATE").map(PathBuf::from) {
        let look = sprites.get(id, 32, [200, 30, 30]).unwrap();
        std::fs::write(
            out.join(format!("{id}.png")),
            yr_render::png::encode_rgba(look.w, look.h, &look.rgba),
        )
        .unwrap();
    }
}

#[test]
fn retail_gattling_tank_is_built_for_yuri_and_fires() {
    check_tank(Tank {
        country: Country::Yuri,
        id: "YTNK",
        needs: None,
        weapon: "AGGattling",
        turret: true,
        flash: true,
    });
}

#[test]
fn retail_tank_destroyer_is_built_for_germany_and_fires() {
    check_tank(Tank {
        country: Country::Germany,
        id: "TNKD",
        needs: Some("GAAIRC"),
        weapon: "SABOT",
        turret: false,
        flash: true,
    });
}

#[test]
fn retail_tesla_tank_is_built_for_russia_and_fires() {
    check_tank(Tank {
        country: Country::Russia,
        id: "TTNK",
        needs: Some("NARADR"),
        weapon: "TankBolt",
        turret: true,
        // The installed weapon draws an electric bolt and names no clip.
        flash: false,
    });
}

#[test]
fn retail_mirage_tank_is_built_for_the_allies_and_fires() {
    check_tank(Tank {
        country: Country::Korea,
        id: "MGTK",
        needs: Some("GATECH"),
        weapon: "MirageGun",
        turret: false,
        flash: true,
    });
}

/// A second yard shares the first one's queue, extends where buildings can
/// go, keeps a match alive and packs up on its own.
fn check_second_yard(country: Country, needs: &str) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let [yard, power, ..] = country.side().buildings();
    let id = country.side().force()[0];
    let (mut s, vehicle) = build(root, country, id, Some(needs));
    let yards = |s: &Session| -> Vec<u32> {
        s.sim
            .buildings()
            .iter()
            .filter(|b| b.owner == OWNER_PLAYER && s.kinds[usize::from(b.kind)] == yard)
            .map(|b| b.id)
            .collect()
    };
    let first = yards(&s);
    assert_eq!(first.len(), 1);

    // Drive clear of the base before unfolding.
    let home = (unit(&s, vehicle).x, unit(&s, vehicle).y);
    let grid = s.sim.terrain().unwrap();
    let (hx, hy) = (home.0.to_int_floor(), home.1.to_int_floor());
    let sites: Vec<(i32, i32)> = (12..30i32)
        .flat_map(|r| {
            (-r..=r).flat_map(move |dy| {
                (-r..=r)
                    .filter(move |dx: &i32| dx.abs().max(dy.abs()) == r)
                    .map(move |dx| (hx + dx, hy + dy))
            })
        })
        .filter(|&(x, y)| {
            x > 6 && y > 6 && grid.supports_foundation(x as u16 - 5, y as u16 - 5, 10, 10)
        })
        // Out of reach of every building the player has so far.
        .filter(|&(x, y)| {
            s.sim.buildings().iter().all(|b| {
                let (bx, by) = (i32::from(b.cell.0), i32::from(b.cell.1));
                b.owner != OWNER_PLAYER || (x - bx).abs().max((y - by).abs()) > 14
            })
        })
        // A parked civilian car blocks a foundation too.
        .filter(|&(x, y)| {
            s.sim.units().iter().all(|u| {
                let (ux, uy) = (u.x.to_int_floor(), u.y.to_int_floor());
                (x - ux).abs().max((y - uy).abs()) > 4
            })
        })
        .collect();
    let half = Fix::from_raw(128);
    let mut arrived = false;
    for &(x, y) in sites.iter().step_by(9).take(8) {
        s.step(&[Command::Move {
            id: vehicle,
            x: Fix::from_int(x) + half,
            y: Fix::from_int(y) + half,
        }]);
        for _ in 0..1500 {
            if unit(&s, vehicle).target.is_none() {
                break;
            }
            s.step(&[]);
        }
        let u = unit(&s, vehicle);
        if (u.x.to_int_floor(), u.y.to_int_floor()) == (x, y) {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "{id} could not reach an open site");
    resume(root, country, &mut s);

    let spec_slot = slot(&s, power);
    s.sim.set_credits(20_000);
    let order = s.produce(spec_slot).unwrap();
    s.step(&[order]);
    while !s.slot_ready(spec_slot) {
        s.step(&[]);
    }
    let at = (
        unit(&s, vehicle).x.to_int_floor() as u16,
        unit(&s, vehicle).y.to_int_floor() as u16,
    );
    let near = |s: &Session| {
        (at.1 - 5..at.1 + 6)
            .flat_map(|y| (at.0 - 5..at.0 + 6).map(move |x| (x, y)))
            .find(|&site| s.can_place(spec_slot, site))
    };
    assert_eq!(near(&s), None, "the first yard does not reach this far");

    let deploy = s.deploy(vehicle).expect("open ground");
    s.step(&[deploy]);
    resume(root, country, &mut s);
    for _ in 0..200 {
        if yards(&s).len() == 2 {
            break;
        }
        s.step(&[]);
    }
    let both = yards(&s);
    assert_eq!(both.len(), 2, "{id} did not unfold");
    assert!(!s.sim.units().iter().any(|u| u.id == vehicle));
    let second = *both.iter().find(|id| !first.contains(id)).unwrap();
    // One queue serves both yards. The first stays the primary one.
    assert_eq!(
        s.sim
            .production_host(OWNER_PLAYER, Role::ConstructionYard)
            .map(|b| b.id),
        Some(first[0])
    );
    assert!(s.produce(spec_slot).is_none(), "one building at a time");
    let site = near(&s).expect("the second yard extends the base");
    let place = s.place(spec_slot, site).unwrap();
    s.step(&[place]);
    assert!(s.sim.buildings().iter().any(|b| b.cell == site));

    // The second yard packs up alone, once its construction clip is over.
    resume(root, country, &mut s);
    for _ in 0..200 {
        s.step(&[]);
    }
    let pack = s.undeploy(second).unwrap();
    s.step(&[pack]);
    resume(root, country, &mut s);
    for _ in 0..200 {
        if yards(&s).len() == 1 {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(yards(&s), first);
    let packed = s
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER && s.kinds[usize::from(u.kind)] == id)
        .expect("the vehicle returns")
        .id;
    assert!(s.sim.unit_weapon(unit(&s, packed)).is_none());

    // With nothing else left, a short game goes on until this vehicle dies.
    s.match_config.short_game = true;
    let rest: Vec<Command> = (s.sim.buildings().iter())
        .filter(|b| b.owner == OWNER_PLAYER)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    s.step(&rest);
    assert_eq!(s.outcome, session::Outcome::Ongoing);
    s.step(&[Command::Destroy { id: packed }]);
    assert_eq!(s.outcome, session::Outcome::Lost);
}

#[test]
fn retail_allied_construction_vehicle_makes_a_second_yard() {
    check_second_yard(Country::France, "GADEPT");
}

#[test]
fn retail_soviet_construction_vehicle_makes_a_second_yard() {
    check_second_yard(Country::Iraq, "NADEPT");
}

#[test]
fn retail_yuri_construction_vehicle_makes_a_second_yard() {
    check_second_yard(Country::Yuri, "YAGRND");
}

#[test]
fn retail_vehicle_tab_draws_every_slot_and_its_prerequisites() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for country in Country::ALL {
        let s = start(root, country);
        let listed: Vec<&str> = sidebar::slots(&s, sidebar::Category::Vehicles)
            .map(|i| s.buildables[i].id.as_str())
            .collect();
        let added: Vec<&str> = (s.buildables.iter())
            .filter(|b| b.category == session::BuildCategory::Vehicles)
            .map(|b| b.id.as_str())
            .filter(|id| ROSTER_VEHICLES.contains(id) || ROSTER_ROCKETS_AND_BOMBERS.contains(id))
            .collect();
        let minds: &[&str] = match country {
            Country::Yuri => &["MIND"],
            _ => &[],
        };
        assert_eq!(listed[..4], *country.side().vehicles());
        let ships: Vec<&str> = (listed.iter().copied())
            .filter(|id| ROSTER_NAVAL.contains(id))
            .collect();
        let drone: &[&str] = match country.side() {
            Side::Soviet => &["DRON"],
            _ => &[],
        };
        let plane: &[&str] = match country {
            Country::Korea => &["BEAG"],
            _ if country.side() == Side::Allied => &["ORCA"],
            _ => &[],
        };
        let tanks: &[&str] = match country.side() {
            Side::Allied => &["BFRT", "ROBO"],
            _ => &[],
        };
        assert_eq!(
            listed[4..],
            [&added, minds, &ships, drone, plane, tanks].concat(),
            "{country:?}"
        );
    }
}

fn installed_power(country: Country, building: &str, power: yr_sim::Power) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, country);
    let index = slot(&s, building);
    assert_eq!(s.kinds[index], building);
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let sw = rules
        .superweapons
        .get(
            rules
                .buildings
                .get(building)
                .unwrap()
                .super_weapon
                .as_ref()
                .unwrap(),
        )
        .unwrap();
    assert_eq!(yr_sim::Power::from_rules(sw), Some(power));
    assert!(s.power_cameos[&power]
        .2
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[3] != 0));
    own(&mut s, building);
    let public = sw.show_timer == Some(true);
    assert_eq!(
        s.sim.power_warnings().contains(&(power, OWNER_PLAYER)),
        public
    );
    assert_eq!(
        s.sim
            .public_timers()
            .iter()
            .any(|t| t.owner == OWNER_PLAYER && t.power == power),
        public
    );
    let ticks = (sw.recharge_time.unwrap().units() * 900 / 1_000_000) as u32;
    assert_eq!(s.sim.power_charge(OWNER_PLAYER, power), Some((1, ticks)));
    assert!(sidebar::entries(&s, sidebar::Category::Defences)
        .any(|e| e == sidebar::Entry::Power(power)));
    resume(root, country, &mut s);
}

#[test]
fn retail_psychic_reveal_charges_from_the_sensor() {
    installed_power(Country::Yuri, "NAPSIS", yr_sim::Power::Reveal);
}

#[test]
fn retail_iron_curtain_charges_from_its_device() {
    installed_power(Country::Russia, "NAIRON", yr_sim::Power::Curtain);
}
