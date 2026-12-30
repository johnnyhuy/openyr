use super::*;
use yr_app::{
    match_config::{Country, MatchConfig},
    snapshot,
};
use yr_sim::{terrain::Loco, EngineerAction, Role, OWNER_NEUTRAL, OWNER_PLAYER};

mod group;
mod recovery;
mod sound;

fn fixture(capturable: &str) -> Session {
    session_with_rules(
        "[Structures]\n0=Neutral,GAPOWR,96,19,18,0,None,1,0,1,0,0,None,None,None,0,0\n",
        &format!("[Colors]\nGold=34,220,255\n[E1]\nEngineer=yes\nSight=6\n[GAPOWR]\nCapturable={capturable}\nClickRepairable=no\nCanBeOccupied=yes\nMaxNumberOccupants=2\nTechLevel=-1\nPower=200\nFactory=InfantryType\n"),
    )
}

#[test]
fn individual_engineer_clicks_capture_then_repair_with_a_tank_selected() {
    let size = (800, 600);
    let mut s = fixture("yes");
    s.sim.set_ai(None);
    let [first, second, third] =
        [18, 19, 17].map(|y| garrison::spawn(&mut s, "E1", 18, y, Loco::Foot));
    let other = garrison::spawn(&mut s, "MTNK", 17, 16, Loco::Track);
    let (mut app, _, _) = scene(size);
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(garrison::house_bank()));
    let hp = s.sim.buildings()[0].hp;
    assert!(hp < 100);
    app.session = Some(s);
    app.selected = [first, other].into();
    point_at(&mut app, 1, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    capture(&app, "engineer-1");
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::Engineer {
            id: first,
            building: 1,
            action: EngineerAction::Capture
        }]
    );
    app.tick_session();
    assert_eq!(app.selected, [other].into());
    let s = app.session.as_ref().unwrap();
    let b = &s.sim.buildings()[0];
    assert_eq!((b.owner, b.role, b.hp), (OWNER_PLAYER, Role::Barracks, hp));
    let credits = s.sim.credits();
    let bytes = snapshot::encode(s).unwrap();
    assert!(snapshot::restore(&mut fixture("no"), &bytes).is_err());
    let mut loaded = fixture("yes");
    snapshot::restore(&mut loaded, &bytes).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), bytes);
    app.session = Some(loaded);
    app.selected.insert(second);
    assert_eq!(app.cursor_kind(size), Kind::EngineerRepair);
    capture(&app, "engineer-2");
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::Engineer {
            id: second,
            building: 1,
            action: EngineerAction::Repair
        }]
    );
    app.tick_session();
    assert_eq!(app.selected, [other].into());
    app.selected.insert(third);
    let s = app.session.as_ref().unwrap();
    let b = &s.sim.buildings()[0];
    assert_eq!(b.hp, b.max_hp);
    assert_eq!(s.sim.credits(), credits);
    assert_eq!(app.cursor_kind(size), Kind::NoRepair);
    capture(&app, "engineer-3");
    click(&mut app);
    assert!(app.pending.is_empty());
}

#[test]
fn engineer_repairs_a_neutral_house_without_taking_it() {
    let mut s = fixture("no");
    let id = garrison::spawn(&mut s, "E1", 18, 18, Loco::Foot);
    let extra = garrison::spawn(&mut s, "E1", 14, 18, Loco::Foot);
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    app.session = Some(s);
    app.selected = [id, extra].into();
    point_at(&mut app, 1, size);
    assert_eq!(app.cursor_kind(size), Kind::EngineerRepair);
    click(&mut app);
    assert_eq!(
        app.pending,
        [id, extra].map(|id| Command::Engineer {
            id,
            building: 1,
            action: EngineerAction::Repair,
        })
    );
    app.tick_session();
    let b = &app.session.as_ref().unwrap().sim.buildings()[0];
    assert_eq!((b.hp, b.owner), (b.max_hp, OWNER_NEUTRAL));
    assert_eq!(app.selected, [extra].into());
}

#[test]
fn engineer_repairs_a_scouted_house_after_reload_only_with_fog_off() {
    use yr_sim::CellKnowledge::{Explored, Unexplored};
    let size = (800, 600);
    let mut s = fixture("no");
    s.sim.set_ai(None);
    s.explored_terrain_fog = false;
    let id = garrison::spawn(&mut s, "E1", 10, 18, Loco::Foot);
    assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 19, 18), Some(Unexplored));
    let (mut app, _, _) = scene(size);
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(garrison::house_bank()));
    app.session = Some(s);
    app.selected = [id].into();
    point_at(&mut app, 1, size);
    assert_eq!(app.cursor_kind(size), Kind::Move);
    assert!(app.hover_target(size).is_none());
    capture(&app, "engineer-unseen");

    let s = app.session.as_mut().unwrap();
    let scout = garrison::spawn(s, "E1", 18, 18, Loco::Foot);
    s.step(&[Command::Remove { id: scout }]);
    assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 19, 18), Some(Explored));
    s.explored_terrain_fog = true;
    assert_eq!(app.cursor_kind(size), Kind::Move);
    assert!(app.hover_target(size).is_none());
    capture(&app, "engineer-fog");
    app.session.as_mut().unwrap().explored_terrain_fog = false;
    assert_eq!(app.cursor_kind(size), Kind::EngineerRepair);
    capture(&app, "engineer-scouted");
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::Engineer {
            id,
            building: 1,
            action: EngineerAction::Repair
        }]
    );
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 19, 18), Some(Explored));
    assert!(s
        .sim
        .units()
        .iter()
        .any(|u| u.id == id && u.target.is_some()));
    let saved = snapshot::encode(s).unwrap();
    let mut restored = fixture("no");
    restored.explored_terrain_fog = false;
    snapshot::restore(&mut restored, &saved).unwrap();
    app.session = Some(restored);
    for _ in 0..48 {
        if !app.selected.contains(&id) {
            break;
        }
        app.tick_session();
    }
    let s = app.session.as_ref().unwrap();
    let b = &s.sim.buildings()[0];
    assert_eq!((b.hp, b.owner), (b.max_hp, OWNER_NEUTRAL));
    assert!(s.sim.units().iter().all(|u| u.id != id));
    capture(&app, "engineer-restored");
}

const MAP: &str = "XMP29U2.MAP";
fn skirmish(gamedir: &str, country: Country) -> Session {
    let mut config = MatchConfig::default();
    config.players[0].country = country;
    config.players[0].start = Some(1);
    config.players[1].start = Some(0);
    yr_app::session::load_with_config(gamedir, MAP, 42, Default::default(), config).unwrap()
}

#[test]
fn retail_engineer_production_for_each_side() {
    let Some(dir) = retail_directory() else {
        return;
    };
    for (country, kind) in [
        (Country::America, "ENGINEER"),
        (Country::Russia, "SENGINEER"),
        (Country::Yuri, "YENGINEER"),
    ] {
        let mut s = skirmish(dir.to_str().unwrap(), country);
        s.sim.set_ai(None);
        let mut slots = s
            .buildables
            .iter()
            .enumerate()
            .filter(|(_, b)| b.id.ends_with("ENGINEER"));
        let (slot, entry) = slots.next().expect("no engineer");
        assert_eq!(entry.id, kind);
        assert!(slots.next().is_none());
        assert!(s.slot_available(slot), "{kind}");
        let order = s.produce(slot).unwrap();
        s.step(&[order]);
        for _ in 0..3000 {
            if s.sim.units().iter().any(|u| s.sim.is_engineer(u)) {
                break;
            }
            s.step(&[]);
        }
        let u = s.sim.units().iter().find(|u| s.sim.is_engineer(u)).unwrap();
        assert_eq!(s.kinds[usize::from(u.kind)], kind);
        if country == Country::America {
            capture_oil(dir.to_str().unwrap(), u, false);
            capture_oil(dir.to_str().unwrap(), u, true);
            group::damaged_derrick(dir.to_str().unwrap(), u);
        }
        sound::repair_base(dir.to_str().unwrap(), u.id, kind, &mut s);
    }
}

fn oil_site(s: &Session) -> yr_sim::Building {
    s.sim
        .buildings()
        .iter()
        .find(|b| s.kinds[usize::from(b.kind)] == "CAOILD" && b.owner == OWNER_NEUTRAL)
        .unwrap()
        .clone()
}

// Stage an engineer with the trained unit's stats near a neutral oil derrick.
fn stage_engineer(
    s: &mut Session,
    trained: &yr_sim::Unit,
    b: &yr_sim::Building,
    distance: u16,
) -> u32 {
    let (x, y) = b.cell;
    let (x, y) = [
        (x - distance, y + 1),
        (x + 1, y - distance),
        (x + distance + 1, y),
        (x, y + distance + 1),
    ]
    .into_iter()
    .find(|&(x, y)| s.sim.terrain().unwrap().passable(Loco::Foot, x, y))
    .unwrap();
    let id = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: trained.kind,
            x: Fix::from_int(x.into()),
            y: Fix::from_int(y.into()),
            loco: trained.loco,
            speed: trained.speed,
            hp: trained.hp,
            armor: trained.armor,
            weapon: trained.weapon,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    id
}

fn capture_oil(gamedir: &str, trained: &yr_sim::Unit, scouted: bool) {
    let mut s = skirmish(gamedir, Country::America);
    let b = oil_site(&s);
    let id = stage_engineer(&mut s, trained, &b, if scouted { 7 } else { 3 });
    if scouted {
        assert!(!s.explored_terrain_fog);
        assert!(!s.sight().building(&b));
        let scout = garrison::spawn(
            &mut s,
            "ENGINEER",
            i32::from(b.cell.0) - 1,
            i32::from(b.cell.1),
            Loco::Foot,
        );
        s.step(&[Command::Remove { id: scout }]);
        assert_eq!(
            s.sim.cell_knowledge(OWNER_PLAYER, b.cell.0, b.cell.1),
            Some(yr_sim::CellKnowledge::Explored)
        );
        assert!(s.sight().building(&b));
    }
    let output = if scouted {
        "OPENYR_SCOUT_PRIVATE"
    } else {
        "OPENYR_ENGINEER_PRIVATE"
    };
    let proof = std::env::var_os(output).map(PathBuf::from);
    let mut app = new_app(gamedir.to_owned(), MAP.into(), 1);
    let size = app.frame_size;
    app.map = Some(yr_render::render_map_background(gamedir, MAP, 1).unwrap());
    app.sprites = load_sprites(gamedir, MAP);
    if let Some(out) = &proof {
        std::fs::create_dir_all(out).unwrap();
        app.audio = Some(
            yr_app::audio::AudioScene::capture(gamedir, MAP, &s, out.to_str().unwrap()).unwrap(),
        );
        app.boundary_masks = yr_render::load_boundary_masks(gamedir);
    }
    let money = s.sim.credits();
    app.session = Some(s);
    app.selected.insert(id);
    point_at(&mut app, b.id, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::Engineer {
            id,
            building: b.id,
            action: EngineerAction::Capture
        }]
    );
    let mut arrival = None;
    for i in 0..180 {
        if i == 8 {
            app.pointer_moved((380., 290.));
        }
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        if let Some(out) = &proof {
            if i == 1 {
                snapshot::save(s, &out.join("start.oyrsave")).unwrap();
            }
            let (w, h) = size;
            let mut pixels = vec![0; (w * h * 4) as usize];
            app.compose(&mut pixels, w, h);
            std::fs::write(
                out.join(format!("tick-{tick:05}.png")),
                yr_render::png::encode_rgba(w, h, &pixels),
            )
            .unwrap();
        }
        let site = s.sim.buildings().iter().find(|v| v.id == b.id).unwrap();
        if site.owner == OWNER_PLAYER {
            if let Some(t) = arrival {
                if tick >= t + 48 {
                    break;
                }
            } else {
                assert_eq!(site.hp, b.hp);
                assert_eq!(s.sim.credits(), money + 1000);
                assert!(app.selected.is_empty());
                assert!(!s.sim.units().iter().any(|u| u.id == id));
                arrival = Some(tick);
                eprintln!(
                    "Capture on tick {tick} at {} ticks per second",
                    s.match_config.speed.ticks_per_second()
                );
                if let Some(out) = &proof {
                    snapshot::save(s, &out.join("held.oyrsave")).unwrap();
                }
            }
        }
        app.tick_session();
    }
    let arrival = arrival.expect("engineer never arrived");
    if let Some(out) = &proof {
        app.audio.take().unwrap().finish().unwrap();
        let cues = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
        assert!(cues.contains("\tResponse\tEngAllAttackCommand\t"), "{cues}");
        assert!(
            cues.contains(&format!("{arrival}\tEva\tEVA_OilRefineryCaptured\t")),
            "{cues}"
        );
    }
    let s = app.session.as_mut().unwrap();
    while s.sim.tick() < arrival + 99 {
        s.step(&[]);
    }
    assert_eq!(s.sim.credits(), money + 1000);
    s.step(&[]);
    assert_eq!(s.sim.credits(), money + 1050);
}

// Restore through the save validator after staging a damaged building.
pub(super) fn damage(s: &mut Session, id: u32) {
    let bytes = s.sim.save_bytes().unwrap();
    let mut state: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    let b = state["buildings"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|b| b["id"] == id)
        .unwrap();
    b["hp"] = (b["max_hp"].as_i64().unwrap() / 2).into();
    let mut bytes = bytes[..12].to_vec();
    bytes.extend(serde_json::to_vec(&state).unwrap());
    s.sim = yr_sim::Sim::from_save_bytes(&bytes).unwrap();
}
