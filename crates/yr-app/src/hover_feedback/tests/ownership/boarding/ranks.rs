use super::appearance::{paint, van_bank};
use super::*;
use yr_sim::{Fix, Rank, WeaponSpec, OWNER_ENEMY};

const ROW: i32 = 16;
const GOLD: [u8; 4] = [255, 222, 83, 255];

fn centre(cell: i32) -> Fix {
    Fix::from_int(cell) + Fix::from_raw(128)
}

fn spawn(app: &mut App, name: &str, owner: u8, x: i32, weapon: Option<WeaponSpec>) -> u32 {
    let s = app.session.as_mut().unwrap();
    let id = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == name).unwrap() as u16;
    s.sim.step(&[
        Command::Spawn {
            kind,
            x: centre(x),
            y: centre(ROW),
            loco: if name == "E1" {
                Loco::Foot
            } else {
                Loco::Track
            },
            speed: Fix::from_raw(100),
            hp: 100,
            armor: 0,
            weapon,
        },
        Command::AssignOwner { id, owner },
        Command::SetMapUnitFacing { id, facing: 64 },
    ]);
    id
}

/// Every type in this fixture costs 100 and a level needs more than three
/// times that, so the fourth kill makes a veteran and the seventh an elite.
fn yard(ranks: bool) -> App {
    let general = if ranks {
        "[General]\nVeteranRatio=3.0\nVeteranCap=2\n[GAREFN]\nTrainable=yes\n"
    } else {
        ""
    };
    let mut s = session_with_rules("", general);
    s.sim.set_ai(None);
    assert_eq!(s.sim.promotes_units(), ranks);
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(van_bank()));
    app.session = Some(s);
    app.center_world_at((14., 16.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    app
}

fn gun() -> Option<WeaponSpec> {
    Some(WeaponSpec {
        source: None,
        damage: 100,
        rof_ticks: 6,
        range: Fix::from_int(5),
        projectile_speed: Fix::ZERO,
        verses: [yr_rules::Decimal::ONE; 11],
    })
}

/// Marker pixels and their bounds, from the authored chevrons.
fn chevrons(app: &App) -> (usize, Option<[usize; 4]>) {
    let frame = paint(app);
    let mut found = (0, None);
    for (i, p) in frame.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % SIZE.0 as usize, i / SIZE.0 as usize);
        if *p == GOLD && x < (SIZE.0 - SIDEBAR_W) as usize {
            let [l, t, r, b] = found.1.unwrap_or([x, y, x, y]);
            found = (found.0 + 1, Some([l.min(x), t.min(y), r.max(x), b.max(y)]));
        }
    }
    found
}

fn rank(app: &App, id: u32) -> Rank {
    let sim = &app.session.as_ref().unwrap().sim;
    sim.rank(sim.units().iter().find(|u| u.id == id).unwrap())
}

#[test]
fn a_van_gains_one_chevron_and_then_three() {
    for (label, ranks) in [("without", false), ("with", true)] {
        let mut app = yard(ranks);
        let van = spawn(&mut app, "MTNK", OWNER_PLAYER, 13, gun());
        let mut marks = vec![chevrons(&app)];
        capture(&app, &format!("{label}-kills-0"));
        for kill in 1..=7 {
            let victim = spawn(&mut app, "E1", OWNER_ENEMY, 16, None);
            for _ in 0..20 {
                app.tick_session();
            }
            let sim = &app.session.as_ref().unwrap().sim;
            assert!(sim.units().iter().all(|u| u.id != victim));
            marks.push(chevrons(&app));
            if [3, 4, 7].contains(&kill) {
                capture(&app, &format!("{label}-kills-{kill}"));
            }
        }
        println!("{label}: {marks:?}");
        if !ranks {
            assert!(marks.iter().all(|m| m.0 == 0));
            continue;
        }
        assert_eq!(rank(&app, van), Rank::Elite);
        assert_eq!(
            marks.iter().map(|m| m.0).collect::<Vec<_>>(),
            [0, 0, 0, 0, 14, 14, 14, 42]
        );
        // The marker grows upwards from the same baseline.
        let (one, three) = (marks[4].1.unwrap(), marks[7].1.unwrap());
        assert_eq!((one[0], one[2], one[3]), (three[0], three[2], three[3]));
        assert_eq!((one[3] - one[1], three[3] - three[1]), (4, 12));

        // A selection keeps it, and a rookie beside it has none.
        app.selected = [van].into();
        assert_eq!(chevrons(&app).0, 42);
        spawn(&mut app, "MTNK", OWNER_PLAYER, 10, None);
        assert_eq!(chevrons(&app).0, 42);
        // Nothing is left behind once the van is off the screen.
        app.center_world_at((40., -20.), (SIZE.0 - SIDEBAR_W, SIZE.1));
        assert_eq!(chevrons(&app).0, 0);
    }
}

#[test]
fn an_enemy_rank_shows_only_while_the_unit_is_in_sight() {
    let mut app = yard(true);
    let foe = spawn(&mut app, "MTNK", OWNER_ENEMY, 13, gun());
    for _ in 0..4 {
        spawn(&mut app, "E1", OWNER_PLAYER, 16, None);
        for _ in 0..20 {
            app.tick_session();
        }
    }
    assert_eq!(rank(&app, foe), Rank::Veteran);
    assert_eq!(chevrons(&app).0, 14);
    let s = app.session.as_mut().unwrap();
    let sight = s.kinds.iter().map(|_| 0).collect();
    s.sim.enable_exploration(sight);
    s.sim.step(&[]);
    assert!(!s
        .sight()
        .unit(s.sim.units().iter().find(|u| u.id == foe).unwrap()));
    assert_eq!(chevrons(&app).0, 0);
}

#[test]
fn infantry_and_deployed_vehicles_carry_the_same_marker() {
    let mut app = yard(true);
    let earn = |app: &mut App, name: &str| {
        let id = spawn(app, name, OWNER_PLAYER, 13, gun());
        for _ in 0..4 {
            spawn(app, "E1", OWNER_ENEMY, 16, None);
            for _ in 0..20 {
                app.tick_session();
            }
        }
        assert_eq!(rank(app, id), Rank::Veteran);
        let (count, bounds) = chevrons(app);
        assert_eq!(count, 14);
        (id, bounds.unwrap())
    };
    let (soldier, near) = earn(&mut app, "E1");
    app.session
        .as_mut()
        .unwrap()
        .sim
        .step(&[Command::Remove { id: soldier }]);
    let (van, far) = earn(&mut app, "MTNK");
    // The wider body pushes the marker out at this zoom.
    assert_eq!(far[0] - near[0], 24);

    let s = app.session.as_mut().unwrap();
    let kind = |name: &str| s.kinds.iter().position(|k| k == name).unwrap() as u16;
    let deploy = Command::Deploy {
        id: van,
        vehicle_kind: kind("MTNK"),
        building_kind: kind("GAREFN"),
        building: yr_sim::BuildingSpec {
            w: 2,
            h: 2,
            hp: 100,
            armor: 0,
            power: 0,
            role: yr_sim::Role::Refinery,
            adjacent: 0,
            base_normal: false,
            free_unit: None,
            slaves: None,
            water_bound: false,
        },
    };
    s.sim.step(&[deploy]);
    assert!(s.sim.units().iter().all(|u| u.id != van));
    let site = s.sim.buildings().last().unwrap();
    assert_eq!(s.sim.building_rank(site), Rank::Veteran);
    assert_eq!(chevrons(&app).0, 14);
}
