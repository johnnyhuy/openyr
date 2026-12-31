use super::appearance::{paint, van_bank_with_art};
use super::*;
use yr_sim::{
    terrain::Loco, Command, Fix, Role, WeaponSpec, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
};

const LANE: i32 = 16;

fn centre(cell: i32) -> Fix {
    Fix::from_int(cell) + Fix::from_raw(128)
}

fn barrel_sheet() -> Vec<u8> {
    let mut shp = Vec::new();
    for v in [0u16, 8, 8, 1, 0, 0, 8, 8] {
        shp.extend(v.to_le_bytes());
    }
    shp.extend(1u32.to_le_bytes());
    shp.extend([0; 8]);
    shp.extend(32u32.to_le_bytes());
    shp.extend([12u8; 64]);
    shp
}

fn shot() -> WeaponSpec {
    WeaponSpec {
        source: None,
        damage: 20,
        rof_ticks: 10,
        range: Fix::from_int(6),
        projectile_speed: Fix::ZERO,
        verses: [yr_rules::Decimal::ONE; 11],
    }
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
            owner: OWNER_NEUTRAL,
            role: Role::Combat,
        }]);
        barrels.push(id);
    }
    let spawn = |s: &mut Session, name: &str, x: i32, owner, hp, loco, weapon| {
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
        ]);
        id
    };
    let rifle = spawn(&mut s, "E1", 17, OWNER_ENEMY, 400, Loco::Foot, None);
    let tank = spawn(
        &mut s,
        "MTNK",
        10,
        OWNER_PLAYER,
        400,
        Loco::Track,
        Some(shot()),
    );
    s.sim.drain_events();

    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(van_bank_with_art(
        "",
        "[GAPOWR]\nFoundation=1x1\n",
        vec![("GAPOWR.SHP".into(), barrel_sheet())],
    )));
    app.session = Some(s);
    app.center_world_at((16., 16.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    (app, tank, barrels, rifle)
}

#[test]
fn a_row_of_barrels_beside_a_rifle_shows_the_chain() {
    for (name, armed) in [("before", false), ("after", true)] {
        let (mut app, tank, barrels, rifle) = lane(armed);
        paint(&app);
        capture(&app, &format!("{name}-000"));
        app.pending.push(Command::Attack {
            id: tank,
            target: barrels[0],
        });
        for tick in 1..=12 {
            app.tick_session();
            if tick % 2 == 0 {
                paint(&app);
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
            assert!(hp.is_some_and(|h| h < 400));
        } else {
            assert_eq!(left, 2);
            assert_eq!(hp, Some(400));
        }
        let _ = paint(&app);
    }
}
