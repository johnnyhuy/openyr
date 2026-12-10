use std::{
    fs,
    path::{Path, PathBuf},
};
use yr_app::{
    match_config::{Country, MatchConfig},
    session::{self, Session, StartOptions},
    snapshot,
};
use yr_sim::{Command, Event, OWNER_ENEMY, OWNER_PLAYER};

#[path = "../examples/addon_support/mod.rs"]
mod addon_support;
#[path = "../examples/patchcrawler/pack.rs"]
mod pack;
mod retail_support;
#[path = "../examples/tideline/pack.rs"]
mod tideline;

const MAP: &str = "EB1.MMX";
const SEED: u64 = 42;
const DAMAGE: i64 = 73;

struct ScratchInstall {
    root: PathBuf,
    keep: bool,
}

impl Drop for ScratchInstall {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

impl ScratchInstall {
    fn stage(retail: &Path, proof_env: &str) -> Self {
        let output = std::env::var_os(proof_env).map(PathBuf::from);
        let root = output.clone().unwrap_or_else(|| {
            std::env::temp_dir().join(format!("openyr-addon-{proof_env}-{}", std::process::id()))
        });
        fs::create_dir(&root).expect("scratch install needs a fresh directory");
        let fixture = Self {
            root,
            keep: output.is_some(),
        };
        fs::create_dir(fixture.game()).unwrap();
        for entry in retail.read_dir().unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            let is_archive = Path::new(&name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mix"));
            if !is_archive && !name.eq_ignore_ascii_case(MAP) {
                continue;
            }
            let source = entry.path().canonicalize().unwrap();
            let dest = fixture.game().join(name);
            fs::hard_link(&source, &dest)
                .or_else(|_| fs::copy(&source, &dest).map(|_| ()))
                .unwrap();
        }
        fixture
    }

    fn game(&self) -> PathBuf {
        self.root.join("game")
    }
}

fn legacy_save(gamedir: &Path, path: &Path) -> u64 {
    let mut fs = yr_assets::AssetFs::open(gamedir).unwrap();
    let map = fs.read(MAP).unwrap();
    let map = yr_formats::MapFile::parse(&String::from_utf8_lossy(map)).unwrap();
    let mut rules = fs.read_ini("rulesmd.ini").unwrap();
    rules.merge_from(&map.ini);
    let overlays = yr_render::type_list(&rules, "OverlayTypes");
    let rules = yr_rules::Rules::load(&rules, &fs.read_ini("artmd.ini").unwrap());
    let session = session::setup(&mut fs, &map, &rules, &overlays, SEED).unwrap();
    assert!(!session.kinds.iter().any(|id| id == pack::VEHICLE));
    snapshot::save(&session, path).unwrap();
    session.sim.state_hash()
}

fn run_combat(session: &mut Session, directory: &Path, save_proof: bool) {
    let slot = session
        .buildables
        .iter()
        .position(|item| item.id == pack::VEHICLE)
        .unwrap();
    let (width, height, pixels) = session.buildables[slot]
        .cameo
        .as_ref()
        .expect("Patchcrawler has a visible Vehicles tab icon");
    assert_eq!((*width, *height), (60, 48));
    let (rgba, remainder) = pixels.as_chunks::<4>();
    assert!(remainder.is_empty());
    assert_eq!(rgba.len(), 60 * 48);
    assert!(rgba.iter().any(|pixel| *pixel != rgba[0]));
    let queue = session
        .produce(slot)
        .expect("the American war factory can produce Patchcrawler");
    session.step(&[queue]);
    println!("Queued Patchcrawler at tick {}", session.sim.tick());
    let mut unit = None;
    for _ in 0..=session.buildables[slot].ticks {
        if let Some(spawned) = session
            .sim
            .units()
            .iter()
            .find(|u| usize::from(u.kind) == slot)
        {
            unit = Some(spawned.id);
            assert_eq!(spawned.owner, OWNER_PLAYER);
            assert_eq!(spawned.weapon.unwrap().damage, DAMAGE);
            break;
        }
        session.step(&[]);
    }
    let id = unit.expect("the production queue spawned the pack vehicle");
    println!("Produced Patchcrawler {id} at tick {}", session.sim.tick());
    let point = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_ENEMY && b.role == yr_sim::Role::ConstructionYard)
        .unwrap()
        .centre();
    session.step(&[Command::AttackMove {
        id,
        x: point.0,
        y: point.1,
    }]);

    let mut fired = false;
    for _ in 0..1_500 {
        let tick = session.sim.tick();
        let events = session.sim.drain_events();
        if !fired
            && events
                .iter()
                .any(|event| matches!(event, Event::Fired { shooter, .. } if *shooter == id))
        {
            fired = true;
            println!("Patchcrawler {id} fired at tick {tick}");
            if save_proof {
                snapshot::save(session, &directory.join("flight.oyrsave")).unwrap();
            }
        }
        let impact = events.iter().find_map(|event| match event {
            Event::Impact {
                target,
                origin: Some(origin),
                ..
            } if origin.shooter == id => Some((*target, *origin)),
            _ => None,
        });
        if let Some((target, origin)) = impact {
            assert!(fired);
            assert!(origin.weapon.is_some());
            assert_eq!(origin.damage, DAMAGE);
            assert!(events.iter().any(|event| matches!(event, Event::Hit { target: hit, damage, .. } if *hit == target && *damage == DAMAGE)));
            println!("Patchcrawler {id} hit target {target} for {DAMAGE} at tick {tick}");
            return;
        }
        session.step(&[]);
    }
    panic!("the pack vehicle never landed its authored weapon");
}

#[test]
fn patchcrawler_uses_the_sandbox_production_and_combat_paths() {
    let Some(retail) = retail_support::retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fixture = ScratchInstall::stage(&retail, "OPENYR_ADDON_PROOF");
    let game = fixture.game();
    let gamedir = game.to_str().unwrap();
    let options = StartOptions {
        units: Some(0),
        ..StartOptions::default()
    };
    let load = || session::load_with_options(gamedir, MAP, SEED, options).unwrap();
    let digest = |session: &Session| snapshot::encode(session).unwrap();
    let baseline = digest(&load());
    let path = pack::install(&game).unwrap();
    assert!(
        pack::install(&game).is_err(),
        "leave an existing pack intact"
    );

    let legacy_path = fixture.root.join("legacy.oyrsave");
    let legacy = legacy_save(&game, &legacy_path);
    let legacy_restored = snapshot::load(gamedir, MAP, &legacy_path).unwrap();
    assert_eq!(legacy_restored.sim.state_hash(), legacy);
    assert!(!legacy_restored.kinds.iter().any(|id| id == pack::VEHICLE));

    let mut session = load();
    let mut sprites = yr_render::sprites::SpriteBank::open(gamedir, MAP).unwrap();
    assert!((0..=224)
        .step_by(32)
        .all(|facing| sprites.get(pack::VEHICLE, facing, [120, 200, 80]).is_some()));
    run_combat(&mut session, &fixture.root, fixture.keep);
    let save_path = fixture.root.join("combat.oyrsave");
    snapshot::save(&session, &save_path).unwrap();
    let mut restored = snapshot::load(gamedir, MAP, &save_path).unwrap();
    assert_eq!(digest(&session), digest(&restored));
    for _ in 0..60 {
        session.step(&[]);
        restored.step(&[]);
        assert_eq!(session.sim.state_hash(), restored.sim.state_hash());
    }

    let mut enemy_config = MatchConfig::default();
    enemy_config.players[0].country = Country::Russia;
    let enemy = session::load_with_config(gamedir, MAP, SEED, options, enemy_config).unwrap();
    assert!(!enemy.buildables.iter().any(|item| item.id == pack::VEHICLE));

    let disabled = fixture.root.join("disabled-pack");
    fs::rename(&path, &disabled).unwrap();
    assert_eq!(
        digest(&load()),
        baseline,
        "removal restores the exact vanilla setup"
    );
    assert!(snapshot::load(gamedir, MAP, &save_path).is_err());
    println!("Legacy save restored, combat save replayed for 60 ticks, and pack removal restored the vanilla save bytes");
    if fixture.keep {
        fs::rename(disabled, path).unwrap();
    }
}

#[test]
fn tideline_generates_distinct_vehicle_facings_and_shadows() {
    let root = std::env::temp_dir().join(format!("openyr-tideline-art-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = ScratchInstall { root, keep: false };
    let path = tideline::install(&fixture.root).unwrap();
    let read = |id| fs::read(path.join("assets").join(format!("{id}.SHP"))).unwrap();
    let skimmer = read(tideline::SKIMMER);
    let levee = read(tideline::LEVEE);
    let skimmer = yr_formats::shp::ShpFile::parse(&skimmer).unwrap();
    let levee = yr_formats::shp::ShpFile::parse(&levee).unwrap();
    for sprite in [&skimmer, &levee] {
        assert_eq!(sprite.frames.len(), 16);
        for facing in 0..8 {
            let body = sprite.decode_frame(facing).unwrap();
            let shadow = sprite.decode_frame(facing + 8).unwrap();
            assert!(body.iter().any(|pixel| *pixel > 1));
            assert!(body
                .iter()
                .zip(shadow)
                .all(|(&pixel, shadow)| shadow == u8::from(pixel != 0)));
        }
    }
    for facing in 0..8 {
        assert_ne!(
            skimmer.decode_frame(facing).unwrap(),
            levee.decode_frame(facing).unwrap()
        );
    }
    assert!(tideline::install(&fixture.root).is_err());
}

fn build_vehicle(session: &mut Session, id: &str) -> yr_sim::Unit {
    let slot = session
        .buildables
        .iter()
        .position(|item| item.id == id)
        .unwrap_or_else(|| panic!("{id} is missing from the Vehicles tab"));
    let buildable = &session.buildables[slot];
    let (width, height, _) = buildable.cameo.as_ref().expect("vehicle has a cameo");
    assert_eq!((*width, *height), (60, 48));
    let deadline = buildable.ticks * 2;
    let queue = session.produce(slot).expect("War Factory accepts vehicle");
    session.step(&[queue]);
    for _ in 0..deadline {
        if let Some(unit) = session
            .sim
            .units()
            .iter()
            .find(|unit| usize::from(unit.kind) == slot && unit.owner == OWNER_PLAYER)
        {
            println!(
                "Produced {id} as unit {} at tick {}",
                unit.id,
                session.sim.tick()
            );
            return unit.clone();
        }
        session.step(&[]);
    }
    panic!("{id} did not finish production");
}

#[test]
fn tideline_fights_alongside_a_stock_tank_in_the_sandbox() {
    let Some(retail) = retail_support::retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fixture = ScratchInstall::stage(&retail, "OPENYR_TIDELINE_PROOF");
    let game = fixture.game();
    let gamedir = game.to_str().unwrap();
    let options = StartOptions {
        units: Some(0),
        ..StartOptions::default()
    };
    let load = || session::load_with_options(gamedir, MAP, SEED, options).unwrap();
    let baseline = snapshot::encode(&load()).unwrap();
    let path = tideline::install(&game).unwrap();
    let mut session = load();
    let skimmer = build_vehicle(&mut session, tideline::SKIMMER);
    let tank = build_vehicle(&mut session, "MTNK");
    let levee = build_vehicle(&mut session, tideline::LEVEE);

    let [skim_cost, tank_cost, levee_cost] =
        [&skimmer, &tank, &levee].map(|unit| session.buildables[usize::from(unit.kind)].cost);
    assert!(skim_cost < tank_cost && tank_cost < levee_cost);
    assert!(skimmer.speed > tank.speed && tank.speed > levee.speed);
    assert!(skimmer.max_hp < tank.max_hp && tank.max_hp < levee.max_hp);
    let [skim_weapon, tank_weapon, levee_weapon] =
        [&skimmer, &tank, &levee].map(|unit| unit.weapon.unwrap());
    assert_eq!((skim_weapon.damage, levee_weapon.damage), (32, 95));
    assert!(skim_weapon.range < tank_weapon.range && tank_weapon.range < levee_weapon.range);
    let mut sprites = yr_render::sprites::SpriteBank::open(gamedir, MAP).unwrap();
    for (id, weapon) in [
        (tideline::SKIMMER, skim_weapon),
        (tideline::LEVEE, levee_weapon),
    ] {
        assert!(sprites.get(id, 0, [120, 200, 80]).is_some());
        assert!(sprites.get_projectile(weapon.source.unwrap()).is_some());
    }

    let (x, y) = session
        .sim
        .buildings()
        .iter()
        .find(|building| {
            building.owner == OWNER_ENEMY && building.role == yr_sim::Role::ConstructionYard
        })
        .unwrap()
        .centre();
    let ids = [skimmer.id, tank.id, levee.id];
    let orders = ids.map(|id| Command::AttackMove { id, x, y });
    session.step(&orders);
    let mut fired = [false; 3];
    let mut landed = [false; 3];
    let mut saved = false;
    for _ in 0..1_800 {
        let tick = session.sim.tick();
        for event in session.sim.drain_events() {
            match event {
                Event::Fired { shooter, .. } => {
                    if let Some(index) = ids
                        .iter()
                        .position(|&id| id == shooter)
                        .filter(|&index| !fired[index])
                    {
                        fired[index] = true;
                        println!("Unit {shooter} first fired at tick {tick}");
                    }
                }
                Event::Impact {
                    origin: Some(origin),
                    target,
                    ..
                } => {
                    if let Some(index) = ids
                        .iter()
                        .position(|&id| id == origin.shooter)
                        .filter(|&index| !landed[index])
                    {
                        landed[index] = true;
                        println!(
                            "Unit {} first hit target {target} at tick {tick}",
                            origin.shooter
                        );
                    }
                }
                _ => {}
            }
        }
        if !saved && fired.iter().any(|&seen| seen) {
            let save = fixture.root.join("engagement.oyrsave");
            snapshot::save(&session, &save).unwrap();
            let restored = snapshot::load(gamedir, MAP, &save).unwrap();
            assert_eq!(session.sim.state_hash(), restored.sim.state_hash());
            saved = true;
            println!("Saved the live engagement at tick {tick}");
        }
        if fired == [true; 3] && landed == [true; 3] {
            break;
        }
        session.step(&[]);
    }
    assert_eq!(fired, [true; 3], "all vehicles fired during the battle");
    assert_eq!(landed, [true; 3], "all vehicles landed a shot");

    let disabled = fixture.root.join("disabled-tideline");
    fs::rename(&path, &disabled).unwrap();
    assert_eq!(snapshot::encode(&load()).unwrap(), baseline);
    if fixture.keep {
        fs::rename(disabled, path).unwrap();
    }
}
