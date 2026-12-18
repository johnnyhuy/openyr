use super::*;

const SIZE: (u32, u32) = (800, 600);
const HOST: u32 = 1;

pub(super) fn burst(pal: &mut [u8]) -> Vec<u8> {
    // A bright core spreads out into a fading ring of sparks.
    pal[15..30].copy_from_slice(&[63, 63, 48, 63, 48, 12, 60, 20, 4, 38, 30, 25, 22, 23, 26]);
    let mut sheet = super::super::sidebar_overrides::shp(41, 61, 12, 0);
    let frames = &mut sheet[8 + 24 * 12..];
    let mut rng = yr_sim::Rng::new(71);
    for (i, frame) in frames.as_chunks_mut::<2501>().0.iter_mut().enumerate() {
        let r = [3, 7, 11, 14, 16, 17, 17, 16, 15, 14, 11, 8][i];
        for (index, pixel) in frame.iter_mut().enumerate() {
            let x = (index % 41) as i32 - 20;
            let y = (index / 41) as i32 - 30 + i as i32;
            let d = x * x + y * y;
            let flicker = rng.below(13) as usize;
            let edge = r * r + (x * y).abs() % 31;
            let smoke = [(-7, -2), (0, -8), (8, -1), (-1, 6)]
                .iter()
                .any(|(dx, dy)| (x - dx) * (x - dx) + (y - dy) * (y - dy) <= r * r / 3);
            *pixel = match i {
                0..=3 if d <= r * r / 2 => 5,
                0..=6 if d <= edge && (i <= 3 || flicker > i - 4) => {
                    6 + u8::from(d >= r * r / 2 || i >= 5)
                }
                4.. if smoke && flicker + 7 > i => 8 + u8::from(y > 0 || flicker < i / 2),
                2..=7 if d < edge + 90 && flicker == 1 => 6,
                _ => 0,
            };
        }
    }
    sheet
}

fn make() -> App {
    let mut s = session_with_rules(
        "[Structures]\n0=Neutral,GAPOWR,256,19,18,0\n",
        "[E1]\nOccupier=yes\nSight=5\nOccupyWeapon=Inside\n\
         [GAPOWR]\nTechLevel=-1\nSight=6\nCanBeOccupied=yes\nMaxNumberOccupants=2\nCanOccupyFire=yes\nLeaveRubble=yes\n\
         [Inside]\nDamage=10\nROF=15\nRange=5\nWarhead=Test\n\
         [Test]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n");
    s.sim.set_ai(None);
    let (mut app, _, _) = scene(SIZE);
    boarding::prepare_scene(&mut app);
    app.view.zoom = 5.;
    app.center_world_at((19.5, 18.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.selected.clear();
    app.pointer_moved((20., 30.));
    app.sprites = Some(std::cell::RefCell::new(house_scene(None, true)));
    app.install_session(s);
    app
}

fn frame(app: &App) -> Vec<u8> {
    let mut bytes = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut bytes, SIZE.0, SIZE.1);
    bytes
}

#[test]
fn garrison_blast_keeps_the_last_window_flash_and_rubble_through_reload() {
    let mut app = make();
    let s = app.session.as_mut().unwrap();
    let id = spawn(s, "E1", 18, 18, Loco::Foot);
    spawn(s, "E1", 22, 19, Loco::Foot);
    let target = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: s.sim.buildings()[0].kind,
        x: 22,
        y: 18,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: yr_sim::OWNER_ENEMY,
        role: yr_sim::Role::Combat,
    }]);
    s.sim.drain_events();
    capture(&app, "empty");
    app.pending
        .push(Command::EnterBuilding { id, building: HOST });
    app.tick_session();
    assert_eq!(app.session.as_ref().unwrap().sim.occupants(HOST).len(), 1);
    capture(&app, "occupied");
    app.pending.push(Command::Attack { id: HOST, target });
    app.tick_session();
    assert!(app.effects.active.iter().any(|fx| fx.window.is_some()));
    capture(&app, "shot");
    let s = app.session.as_ref().unwrap();
    let attacker = s.sim.next_id_peek();
    let [mut source, _] = armed_scout(s.sim.occupants(HOST)[0].kind, attacker);
    if let Command::Spawn {
        x,
        y,
        weapon: Some(hit),
        ..
    } = &mut source
    {
        *x = Fix::from_int(16);
        *y = Fix::from_int(18);
        hit.damage = 200;
        hit.rof_ticks = 120;
        hit.range = Fix::from_int(6);
    }
    app.pending.extend([
        source,
        Command::AssignOwner {
            id: attacker,
            owner: yr_sim::OWNER_ENEMY,
        },
        Command::Attack {
            id: attacker,
            target: HOST,
        },
    ]);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.occupants(HOST).is_empty());
    assert!(s.sim.buildings().iter().all(|b| b.id != HOST));
    assert!(s.sight().cell(19, 18));
    assert!(s.cleared_civilian_sites().any(|(_, cell)| cell == (19, 18)));
    let saved = snapshot::encode(s).unwrap();
    let mut loaded = make();
    let mut restored = loaded.session.take().unwrap();
    snapshot::restore(&mut restored, &saved).unwrap();
    loaded.install_session(restored);
    assert!(loaded.effects.active.iter().any(|fx| fx.window.is_some()));
    assert!(loaded.effects.active.iter().any(|fx| fx.name == "BURST"));
    let mut different = 0;
    for age in 0..=30 {
        let a = app.session.as_ref().unwrap();
        let b = loaded.session.as_ref().unwrap();
        assert!(b.sim.buildings().iter().all(|host| host.id != HOST));
        assert!(b.sim.occupants(HOST).is_empty());
        assert!(b.sight().cell(19, 18), "lost sight at age {age}");
        assert_eq!(a.sim.state_hash(), b.sim.state_hash());
        assert!(snapshot::encode(a).unwrap() == snapshot::encode(b).unwrap());
        let pixels = frame(&loaded);
        assert!(frame(&app) == pixels, "destruction differs at age {age}");
        capture(&loaded, &format!("blast-{age:02}"));
        if age == 6 {
            capture(&app, "continuous");
            let effects = std::mem::take(&mut loaded.effects);
            capture(&loaded, "cleared");
            different = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(frame(&loaded).as_chunks::<4>().0.iter())
                .filter(|(a, b)| a != b)
                .count();
            loaded.effects = effects;
        }
        app.tick_session();
        loaded.tick_session();
    }
    assert!(different > 0);
    assert!(loaded.effects.active.is_empty());
    println!("Occupied site matched 31 frames, {different} changed pixels at age 6");
}
