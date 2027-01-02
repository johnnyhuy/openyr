use super::*;
use std::collections::BTreeSet;

fn row(kind: u16) -> Sim {
    row_of(kind, Loco::Track)
}

fn row_of(kind: u16, loco: Loco) -> Sim {
    let mut sim = Sim::new(1);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.step(&[128, 256, 257].map(|dx| Command::Spawn {
        kind,
        x: Fix::from_raw(10 * 256 + dx),
        y: Fix::from_int(10),
        loco,
        speed: Fix::ZERO,
        hp: 300,
        armor: 3,
        weapon: None,
    }));
    sim
}

fn hit(key: u64) -> Event {
    Event::Impact {
        target: 4,
        x: Fix::from_int(10),
        y: Fix::from_int(10),
        origin: Some(ShotOrigin {
            shooter: 5,
            weapon: Some(key),
            damage: 64,
        }),
        flight_from: None,
    }
}

fn loss(kind: u16) -> Event {
    Event::FatalHit {
        target: 4,
        kind,
        owner: OWNER_PLAYER,
        facing: 0,
        x: Fix::from_int(10),
        y: Fix::from_int(10),
        origin: None,
    }
}

fn response(sim: &Sim, sources: &Sources, events: &[Event]) -> [i8; 3] {
    let mut particles = Particles::default();
    particles.update(sources, Sight::new(sim, true), events);
    [1, 2, 3].map(|id| particles.rocks.get(&id).map_or(0, |r| r.tilt[0]))
}

fn config(edge: &str, owner: &str, radius: u8) -> (Sources, u64) {
    let ini = IniFile::parse(&format!(
        "[VehicleTypes]\n0=Van\n[Van]\nPrimary=Shot\nDeathWeapon=Pulse\n{owner}\n\
        [Shot]\nWarhead=Blast\n[Pulse]\nWarhead=Blast\nDamage=128\n\
        [Blast]\nRocker=yes\nCellSpread={radius}\nPercentAtMax={edge}"
    ));
    let art = IniFile::parse("[Van]\nVoxel=yes\n");
    let rules = Rules::load(&ini, &art);
    let key = rules.weapons.get("Shot").unwrap().source_id();
    let sources = Sources::load(
        &AssetFs::from_files(vec![]),
        &rules,
        &ini,
        &art,
        &["Van".into()],
        &|| false,
    )
    .unwrap();
    (sources, key)
}

#[test]
fn nearby_response_stops_one_lepton_past_the_configured_edge() {
    let sim = row(0);
    for (edge, expected) in [
        ("25%", [30, 12, 0]),
        (".5", [36, 24, 0]),
        ("2", [48, 48, 0]),
        ("-1", [24, 0, 0]),
        ("", [24, 0, 0]),
        ("bad", [24, 0, 0]),
    ] {
        let (sources, key) = config(edge, "", 1);
        assert_eq!(response(&sim, &sources, &[hit(key)]), expected, "{edge}");
    }
    let (sources, key) = config("100%", "", 0);
    assert_eq!(response(&sim, &sources, &[hit(key)]), [0; 3]);
}

#[test]
fn ships_rock_and_planes_do_not() {
    let (sources, key) = config("25%", "", 1);
    for (loco, expected) in [(Loco::Ship, [30, 12, 0]), (Loco::Fly, [0; 3])] {
        let sim = row_of(0, loco);
        assert_eq!(sim.units().len(), 3);
        assert_eq!(response(&sim, &sources, &[hit(key)]), expected, "{loco:?}");
    }
}

#[test]
fn only_visible_configured_lethal_hits_contribute_a_second_impulse() {
    let mut sim = row(0);
    let (sources, key) = config(".25", "Explodes=yes\nDeathWeaponDamageModifier=.5", 1);
    let sold = Event::Sold {
        id: 4,
        value: 20,
        total: 120,
    };
    assert_eq!(response(&sim, &sources, &[sold]), [0; 3]);
    let died = Event::Died { id: 4 };
    assert_eq!(response(&sim, &sources, &[died]), [0; 3]);
    assert_eq!(response(&sim, &sources, &[loss(0), died]), [30, 12, 0]);
    assert_eq!(response(&sim, &sources, &[hit(key), loss(0)]), [60, 24, 0]);
    for owner in [
        "",
        "Explodes=no",
        "Explodes=yes\nDeathWeaponDamageModifier=0",
        "Explodes=yes\nDeathWeaponDamageModifier=bad",
    ] {
        let (disabled, _) = config(".25", owner, 1);
        assert_eq!(response(&sim, &disabled, &[loss(0)]), [0; 3], "{owner}");
    }
    sim.enable_exploration(vec![0]);
    assert!(!Sight::new(&sim, true).point(Fix::from_int(10), Fix::from_int(10)));
    assert_eq!(response(&sim, &sources, &[loss(0)]), [0; 3]);
}

#[test]
fn retail_payloads_and_destruction_sources_use_their_own_warheads() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let rules = Rules::load(&ini, &art);
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    assert_eq!(kinds.len(), 559);
    assert_eq!(
        rules.technos().filter(|t| t.death_weapon.is_some()).count(),
        12
    );
    let sources = Sources::load(&fs, &rules, &ini, &art, &kinds, &|| false).unwrap();
    let kind = |name| kinds.iter().position(|id| id == name).unwrap() as u16;
    let key = |name| rules.weapons.get(name).unwrap().source_id();
    let sim = row(kind("MTNK"));
    assert_eq!(
        response(&sim, &sources, &[hit(key("V3Launcher"))]),
        [30, 12, 0]
    );
    let v3 = rules.weapons.get("V3Launcher").unwrap();
    assert_eq!(
        response(&sim, &sources, &[hit(v3.source_id_for(true))]),
        [42, 36, 36]
    );
    for name in ["DredLauncher", "CruiseLauncher"] {
        let elite = rules.weapons.get(name).unwrap().source_id_for(true);
        assert_eq!(response(&sim, &sources, &[hit(elite)]), [0; 3], "{name}");
    }
    // Include bombs and collisions that share line art. Only the
    // payload determines whether a nearby vehicle responds.
    let mut users = BTreeSet::new();
    let mut enabled = BTreeSet::new();
    for unit in rules.technos() {
        for name in unit.all_weapons() {
            let weapon = rules.weapons.get(name).unwrap();
            let source = weapon.source_id();
            if weapon.missile.is_some() || sources.trails.contains_key(&source) {
                users.insert(unit.id.as_str());
                if response(&sim, &sources, &[hit(source)]) != [0; 3] {
                    enabled.insert(name);
                }
            }
        }
    }
    assert_eq!(
        users,
        BTreeSet::from([
            "AEGIS", "APOC", "ASW", "BEAG", "BPLN", "BSUB", "CAOUTP", "DRED", "FV", "GGI",
            "HORNET", "NASAM", "ORCA", "PDPLANE", "V3", "VLAD", "WEEDGUY",
        ])
    );
    assert_eq!(
        enabled,
        BTreeSet::from(["HornetBombE", "ParaDropWeapon", "V3Launcher"])
    );
    assert_eq!(sources.destruction.len(), 1);
    assert_eq!(
        sources.destruction[&kind("YAPPPT")],
        (key("BlimpBombEffect"), 2)
    );
    assert_eq!(response(&sim, &sources, &[loss(kind("YAPPPT"))]), [7, 6, 6]);
    for name in ["DISK", "BPLN", "SPYP", "DTRUCK"] {
        assert_eq!(
            response(&sim, &sources, &[loss(kind(name))]),
            [0; 3],
            "{name}"
        );
    }
}
