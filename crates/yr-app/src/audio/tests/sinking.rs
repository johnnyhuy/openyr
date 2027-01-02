use super::*;
use yr_formats::audio::{encode_wav, Pcm};
use yr_sim::{
    terrain::{Ground, Loco},
    Fix,
};

#[test]
fn only_a_heavy_ship_that_sinks_on_water_uses_the_sinking_sound() {
    const SHIP: &str = "Locomotor={2BEA74E1-7CCA-11d3-BE14-00104B62A16C}";
    const DRIVE: &str = "Locomotor={4A582741-9839-11d1-B709-00A024DDAFD1}";
    const HOVER: &str = "Locomotor={4A582742-9839-11d1-B709-00A024DDAFD1}";
    let own = "DieSound=Groan\nSinkingSound=Gurgle";
    let rules = format!(
        "[General]\nShipSinkingWeight=3.0\n[AudioVisual]\nSinkingSound=Shared\n\
         [Own]\nNaval=yes\nWeight=4\n{SHIP}\n{own}\n\
         [Plain]\nNaval=yes\nWeight=4\n{SHIP}\nDieSound=Groan\n\
         [Limit]\nNaval=yes\nWeight=3\n{SHIP}\n{own}\n\
         [Light]\nNaval=yes\nWeight=2.9\n{SHIP}\n{own}\n\
         [Wheels]\nNaval=yes\nWeight=4\n{DRIVE}\n{own}\n\
         [Hover]\nNaval=yes\nWeight=4\n{HOVER}\n{own}\n\
         [Sub]\nNaval=yes\nWeight=4\n{SHIP}\nUnderwater=yes\n{own}\n\
         [Beast]\nNaval=yes\nWeight=4\n{SHIP}\nOrganic=yes\n{own}\n\
         [Tank]\nWeight=4\n{DRIVE}\n{own}\n"
    );
    for (kind, water, seen, cue) in [
        ("Own", true, true, Some("Gurgle\tgurgle")),
        ("Limit", true, true, Some("Gurgle\tgurgle")),
        ("Wheels", true, true, Some("Gurgle\tgurgle")),
        ("Hover", true, true, Some("Groan\tgroan")),
        ("Plain", true, true, Some("Shared\tshared")),
        ("Own", false, true, Some("Groan\tgroan")),
        ("Light", true, true, Some("Groan\tgroan")),
        ("Sub", true, true, Some("Groan\tgroan")),
        ("Beast", true, true, Some("Groan\tgroan")),
        ("Tank", true, true, Some("Groan\tgroan")),
        ("Own", true, false, None),
    ] {
        let sample = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![8000; 4410],
        })
        .unwrap();
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), rules.as_bytes().to_vec()),
            (
                "SOUNDMD.INI".into(),
                b"[Gurgle]\nSounds=gurgle\n[Groan]\nSounds=groan\n[Shared]\nSounds=shared".to_vec(),
            ),
            ("gurgle.wav".into(), sample.clone()),
            ("groan.wav".into(), sample.clone()),
            ("shared.wav".into(), sample),
        ]);
        let mut session = drive_session(kind);
        let mut grid = yr_sim::TerrainGrid::new(0, 0, 8, 4);
        if water {
            for y in 0..4 {
                for x in 0..8 {
                    grid.cell_mut(x, y).unwrap().ground = Ground::Water;
                }
            }
        }
        session.sim.set_terrain(grid);
        session.sim.step(&[Command::Spawn {
            kind: 0,
            x: Fix::from_int(2),
            y: Fix::ONE,
            loco: if water { Loco::Ship } else { Loco::Track },
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        }]);
        let id = session.sim.units().last().unwrap().id;
        session.sim.drain_events();
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        scene.entities.get_mut(&id).unwrap().in_sight = seen;
        session.sim.step(&[Command::Destroy { id }]);
        let events = session.sim.drain_events();
        scene.update_spatial(&session, &events, |_, _| 0.0, |_, _, _| 0.0);
        scene.finish().unwrap();
        let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let effects: Vec<_> = (log.lines())
            .filter_map(|line| line.split_once("\tEffect\t"))
            .map(|(_, cue)| cue)
            .collect();
        assert_eq!(
            effects,
            cue.into_iter().collect::<Vec<_>>(),
            "{kind} water {water} seen {seen}"
        );
    }
}
