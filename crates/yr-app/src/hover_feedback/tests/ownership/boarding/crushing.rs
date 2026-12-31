use super::appearance::{paint, van_bank};
use super::*;
use yr_sim::{Event, Fix, INFANTRY_OFFSETS, OWNER_ENEMY};

const LANE: i32 = 16;

fn centre(cell: i32) -> Fix {
    Fix::from_int(cell) + Fix::from_raw(128)
}

/// A van at the west end of a lane, a trio and a lone walker in its way.
fn lane(crushing: bool) -> (App, u32, Vec<u32>) {
    let mut s = session_with_rules("", "[MTNK]\nROT=5\nCrusher=yes\n");
    s.sim.set_ai(None);
    assert!(s.sim.crushes_infantry());
    if !crushing {
        // A match from before #1783 has no table.
        s.sim.configure_crushing(&[], &Default::default());
    }
    let mut place = |name: &str, x: Fix, y: Fix, loco, owner| {
        let kind = s.kinds.iter().position(|k| k == name).unwrap() as u16;
        let id = s.sim.next_id_peek();
        s.sim.step(&[
            Command::Spawn {
                kind,
                x,
                y,
                loco,
                speed: Fix::from_raw(179),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner { id, owner },
            Command::SetMapUnitFacing { id, facing: 64 },
        ]);
        id
    };
    let van = place("MTNK", centre(12), centre(LANE), Loco::Track, OWNER_PLAYER);
    let mut people: Vec<_> = INFANTRY_OFFSETS
        .iter()
        .map(|&(dx, dy)| {
            let (x, y) = (centre(15), centre(LANE));
            let (x, y) = (x + Fix::from_raw(dx), y + Fix::from_raw(dy));
            place("E1", x, y, Loco::Foot, OWNER_ENEMY)
        })
        .collect();
    people.push(place(
        "E1",
        centre(17),
        centre(LANE),
        Loco::Foot,
        OWNER_ENEMY,
    ));
    s.sim.drain_events();

    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(van_bank()));
    app.session = Some(s);
    app.center_world_at((16., 16.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    (app, van, people)
}

fn drawn(app: &App, id: u32) -> usize {
    paint(app);
    let hits = app.object_hits.borrow();
    hits.ids().iter().filter(|&&unit| unit == id).count()
}

#[test]
fn a_van_drives_through_a_squad_and_leaves_nothing_to_select() {
    for (name, crushing) in [("before", false), ("after", true)] {
        let (mut app, van, people) = lane(crushing);
        for &id in &people {
            assert!(drawn(&app, id) > 0);
        }
        app.selected = [people[0]].into();
        app.pending.push(Command::Move {
            id: van,
            x: centre(20),
            y: centre(LANE),
        });
        capture(&app, &format!("{name}-000"));
        let mut deaths = Vec::new();
        for tick in 1..=80 {
            let step = app.pending.clone();
            let mut probe = app.session.as_ref().unwrap().sim.clone();
            probe.step(&step);
            deaths.extend(probe.drain_events().into_iter().filter_map(|e| match e {
                Event::Crushed { id, .. } => Some((tick, id)),
                _ => None,
            }));
            app.tick_session();
            if tick % 8 == 0 {
                capture(&app, &format!("{name}-{tick:03}"));
            }
        }
        let u = app.session.as_ref().unwrap().sim.units();
        let hull = u.iter().find(|u| u.id == van).unwrap().x;
        println!("{name}: contacts {deaths:?}, hull at {}", hull.raw());
        if crushing {
            // 29 leptons a tick along eight tiles with no pause.
            assert_eq!(hull, centre(20));
            let at = |cell: i32| ((cell * 256 - centre(12).raw()) as u32).div_ceil(29);
            let trio = people[..3].iter().map(|&id| (at(15), id));
            assert_eq!(
                deaths,
                trio.chain([(at(17), people[3])]).collect::<Vec<_>>()
            );
            assert!(app.selected.is_empty());
        } else {
            assert_eq!(deaths, []);
            assert_eq!(app.selected, [people[0]].into());
        }
        for &id in &people {
            assert_eq!(drawn(&app, id) == 0, crushing);
        }
    }
}
