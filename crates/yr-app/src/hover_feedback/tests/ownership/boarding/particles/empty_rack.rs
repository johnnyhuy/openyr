use super::*;
use map_unit_lifetime::voxel_part;

fn truck(loaded: bool) -> Vec<u8> {
    voxel_part([36, 16, 24], [-18., -8., 0.], |x, y, z| {
        let edge = y.min(15 - y);
        let wheel = x.abs_diff(6).min(x.abs_diff(28)) + z.abs_diff(3);
        let radius = y.abs_diff(8) + z.abs_diff(18);
        match z {
            _ if z <= 6 && edge < 3 && wheel <= 4 => {
                if wheel < 2 {
                    8
                } else {
                    1
                }
            }
            3..=5 if edge > 0 => 1,
            6..=8 if edge > 0 => 10,
            9..=12 if (24..34).contains(&x) && edge > 0 => 3,
            13..=14 if (24..34).contains(&x) && edge > 1 => 10,
            9..=12 if (4..20).contains(&x) && edge >= 4 => 8,
            13 if x <= 23 && edge >= 2 => 6,
            _ if loaded && x <= 4 && (y == 8 || z == 18) && radius <= 5 => 12,
            _ if loaded && x < 23 && radius <= 3 => {
                if x == 8 {
                    6
                } else {
                    14
                }
            }
            _ if loaded && (23..30).contains(&x) && radius <= (30 - x) / 2 => 12,
            _ => 0,
        }
    })
}

fn scene_with_rack(rules: &str, enabled: bool) -> App {
    let mut app = rocket_with_art(false, "[MTNK]\nPrimaryFireFLH=0,0,160\n", rules);
    let mut files = rocket_files();
    files.push(("TRAY.VXL".into(), truck(true)));
    files.push(("TRAYWO.VXL".into(), truck(false)));
    let flag = if enabled { "yes" } else { "no" };
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank_with_art(
        &format!("{rules}\n[MTNK]\nImage=TRAY\nNoSpawnAlt={flag}\n"),
        "[TRAY]\nVoxel=yes\n",
        files,
    )));
    app
}

#[test]
fn empty_rack_changes_only_the_firing_body_until_the_slot_returns() {
    let rules = SPAWNED.replace(
        "Spawns=Parcel",
        "Spawns=Parcel\nSpawnsNumber=1\nSpawnRegenRate=32",
    );
    let mut live = scene_with_rack(&rules, true);
    let mut control = scene_with_rack(&rules, false);
    let mut restored = scene_with_rack(&rules, true);
    assert_eq!(fire(&mut live, &rules), fire(&mut control, &rules));
    let proof = std::env::var_os("OPENYR_EMPTY_RACK_PROOF");
    let mut changed = Vec::new();
    for index in 0..45 {
        live.tick_session();
        control.tick_session();
        let s = live.session.as_ref().unwrap();
        let frame = appearance::paint(&live);
        if frame != appearance::paint(&control) {
            changed.push(index);
        }
        assert_eq!(
            s.sim.state_hash(),
            control.session.as_ref().unwrap().sim.state_hash()
        );
        if let Some(dir) = &proof {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
        }
        if index == 9 {
            let mut saved = restored.session.take().unwrap();
            snapshot::restore(&mut saved, &snapshot::encode(s).unwrap()).unwrap();
            restored.install_session(saved);
        } else if index > 9 {
            restored.tick_session();
        }
        if index >= 9 {
            assert!(
                appearance::paint(&restored) == frame,
                "reloaded frame {index}"
            );
        }
    }
    assert_eq!(changed, (0..32).collect::<Vec<_>>());
}
