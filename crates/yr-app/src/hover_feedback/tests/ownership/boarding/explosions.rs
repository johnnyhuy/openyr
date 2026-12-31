use super::appearance::{paint, van_bank};
use super::*;
use yr_sim::{terrain::Loco, Command, Fix, Role, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER};

const LANE: i32 = 16;

fn centre(cell: i32) -> Fix {
    Fix::from_int(cell) + Fix::from_raw(128)
}

fn shot() -> WeaponSpec {
    WeaponSpec {
        source: None,
        damage: 20,
        rof_ticks: 10,
        range: Fix::from_int(4),
        projectile_speed: Fix::ZERO,
        verses: [yr_rules::Decimal::ONE; 11],
    }
}

fn drawn(app: &App, id: u32) -> usize {
    paint(app);
    app.object_hits
        .borrow()
        .ids()
        .iter()
        .filter(|&&who| who == id)
        .count()
}

/// Three power plants used as barrels, a rifle beside them, and a tank.
fn lane(armed: bool) -> (App, u32, Vec<u32>, u32) {
    let mut s = session_with_rules(
        "",
        "[GAPOWR]\nStrength=5\nExplodes=yes\nDeathWeapon=Burst\n\
         [Burst]\nDamage=80\nWarhead=Boom\n\
         [Boom]\nCellSpread=1\nPercentAtMax=.5\n\
         Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
    );
    s.sim.set_ai(None);
    assert!(s.sim.explodes_on_death());
    if !armed {
        s.sim.configure_explosions(&[], &Default::default());
    }
    let mut place_unit = |name: &str, x: i32, loco, owner, hp, weapon| {
        let kind = s.kinds.iter().position(|k| k == name).unwrap() as u16;
        let id = s.sim.next_id_peek();
        s.sim.step(&[
            Command::Spawn {
                kind,
                x: centre(x),
                y: centre(LANE),
                loco,
                speed: Fix::from_raw(179),
                hp,
                armor: 0,
                weapon,
            },
            Command::AssignOwner { id, owner },
            Command::SetMapUnitFacing { id, facing: 64 },
        ]);
        id
    };
    let tank = place_unit("MTNK", 12, Loco::Track, OWNER_PLAYER, 400, Some(shot()));
    let rifle = place_unit("E1", 17, Loco::Foot, OWNER_ENEMY, 400, None);
    let powr = s.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16;
    let mut barrels = Vec::new();
    for x in [14u16, 15, 16] {
        let id = s.sim.next_id_peek();
        s.sim.step(&[Command::PlaceBuilding {
            kind: powr,
            x,
            y: LANE as u16,
            w: 1,
            h: 1,
            hp: 5,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        }]);
        barrels.push(id);
    }
    s.sim.drain_events();

    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(van_bank()));
    app.session = Some(s);
    app.center_world_at((16., 16.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    (app, tank, barrels, rifle)
}

#[test]
fn a_row_of_barrels_beside_a_rifle_shows_the_chain() {
    for (name, armed) in [("before", false), ("after", true)] {
        let (mut app, tank, barrels, rifle) = lane(armed);
        assert!(drawn(&app, tank) > 0, "{name} tank");
        assert!(drawn(&app, rifle) > 0, "{name} rifle");
        capture(&app, &format!("{name}-000"));
        app.pending.push(Command::Attack {
            id: tank,
            target: barrels[0],
        });
        for tick in 1..=16 {
            app.tick_session();
            if tick % 2 == 0 {
                capture(&app, &format!("{name}-{tick:03}"));
            }
        }
        let s = app.session.as_ref().unwrap();
        let left = s
            .sim
            .buildings()
            .iter()
            .filter(|b| barrels.contains(&b.id))
            .count();
        let hp = s.sim.units().iter().find(|u| u.id == rifle).map(|u| u.hp);
        println!("{name}: barrels left {left}, rifle {hp:?}");
        if armed {
            assert_eq!(left, 0);
        } else {
            assert!(left > 0);
            assert_eq!(hp, Some(400));
        }
    }
}
