use super::appearance::{paint, van_bank_with_art};
use super::*;
use yr_sim::{terrain::Loco, Command, Fix, Role, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER};

const LANE: i32 = 16;
const RULES: &str = "[GAPOWR]\nStrength=5\nExplodes=yes\nDeathWeapon=Burst\n\
    [Burst]\nDamage=80\nWarhead=Boom\n[Boom]\nCellSpread=2\nPercentAtMax=.5\n\
    Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

fn centre(cell: i32) -> Fix {
    Fix::from_int(cell) + Fix::from_raw(128)
}

/// An authored oil drum, a banded cylinder with a lit left side.
fn drum() -> Vec<u8> {
    let mut sheet = sidebar_overrides::shp(55, 55, 2, 0);
    for y in 0..55i32 {
        for x in -27..=27i32 {
            // The rim curves with the same ellipse at the top and bottom.
            let sag = ((81 - (x * x).min(81)) as f64).sqrt() as i32 / 3;
            let colour = match x.abs() {
                0..=9 if (y - 20).abs() <= sag => 9,
                0..=9 if (20..=42 + sag).contains(&y) => match (y - sag - 20) % 8 {
                    0 => 1,
                    _ if x < -3 => 12,
                    _ => 13,
                },
                _ => 0,
            };
            sheet[56 + (y * 55 + x + 27) as usize] = colour;
        }
    }
    sheet
}

/// Drums on every second tile with a soldier between each pair.
fn lane(armed: bool) -> (App, u32, Vec<u32>, Vec<u32>) {
    let mut s = session_with_rules("", RULES);
    s.sim.set_ai(None);
    assert!(s.sim.explodes_on_death());
    if !armed {
        // A match from before #1788 has no table.
        s.sim.configure_explosions(&[], &Default::default());
    }
    let kind = |s: &Session, name: &str| s.kinds.iter().position(|k| k == name).unwrap() as u16;
    let mut unit = |name: &str, x: i32, loco, owner, hp, weapon| {
        let (id, kind) = (s.sim.next_id_peek(), kind(&s, name));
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
    let gun = WeaponSpec {
        source: None,
        damage: 20,
        rof_ticks: 10,
        range: Fix::from_int(4),
        projectile_speed: Fix::ZERO,
        verses: [yr_rules::Decimal::ONE; 11],
    };
    let tank = unit("MTNK", 11, Loco::Track, OWNER_PLAYER, 400, Some(gun));
    let people = [15, 17].map(|x| unit("E1", x, Loco::Foot, OWNER_ENEMY, 60, None));
    let barrel = kind(&s, "GAPOWR");
    let barrels = [14, 16, 18].map(|x| {
        let id = s.sim.next_id_peek();
        s.sim.step(&[Command::PlaceBuilding {
            kind: barrel,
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
        id
    });
    s.sim.drain_events();

    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(van_bank_with_art(
        &format!("[BuildingTypes]\n0=GAPOWR\n{RULES}"),
        "[GAPOWR]\nFoundation=1x1\n",
        vec![("GAPOWR.SHP".into(), drum())],
    )));
    app.session = Some(s);
    app.center_world_at((15., 16.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    (app, tank, barrels.into(), people.into())
}

#[test]
fn a_row_of_barrels_goes_off_and_takes_the_soldiers_between_them() {
    for (name, armed) in [("before", false), ("after", true)] {
        let (mut app, tank, barrels, people) = lane(armed);
        capture(&app, &format!("{name}-000"));
        app.pending.push(Command::Attack {
            id: tank,
            target: barrels[0],
        });
        let mut last = Vec::new();
        for tick in 1..=16 {
            app.tick_session();
            capture(&app, &format!("{name}-{tick:03}"));
            paint(&app);
            let hits = app.object_hits.borrow();
            let drawn = |ids: &[u32]| ids.iter().filter(|id| hits.ids().contains(id)).count();
            let left = (drawn(&barrels), drawn(&people));
            if last.last() != Some(&left) {
                println!("{name} tick {tick}: {left:?} barrels and soldiers left");
                last.push(left);
            }
        }
        let expected: &[_] = if armed {
            // Each blast takes the next soldier and the next drum, which
            // goes off a tick later.
            &[(3, 2), (1, 1), (0, 0)]
        } else {
            &[(3, 2), (2, 2)]
        };
        assert_eq!(last, expected);
        let units = app.session.as_ref().unwrap().sim.units();
        let shooter = units.iter().find(|u| u.id == tank).unwrap();
        assert_eq!(shooter.hp, 400);
    }
}
