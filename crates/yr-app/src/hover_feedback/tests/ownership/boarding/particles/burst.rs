use super::*;

#[test]
fn travelling_burst_survives_reload_after_each_release() {
    let rules = ROCKET.replace("ROF=240", "ROF=240\nBurst=2");
    let proof = std::env::var_os("OPENYR_BURST_PROOF");
    let mut results = Vec::new();
    for (name, line) in [("rocket", true), ("shell", false)] {
        let scene = || rocket_with_art(line, "[MTNK]\nPrimaryFireFLH=64,96,90\n", &rules);
        let mut app = scene();
        let target = fire(&mut app, &rules);
        let mut copies = Vec::<App>::new();
        let mut arrivals = Vec::new();
        let mut last_hp = 400;
        let mut count = 0;
        for step in 0..22 {
            app.tick_session();
            for copy in &mut copies {
                copy.tick_session();
            }
            let s = app.session.as_ref().unwrap();
            let health = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
            if health != last_hp {
                arrivals.push((step, health));
                last_hp = health;
            }
            if step < 2 {
                let mut copy = scene();
                let mut loaded = copy.session.take().unwrap();
                snapshot::restore(&mut loaded, &snapshot::encode(s).unwrap()).unwrap();
                copy.install_session(loaded);
                copies.push(copy);
            }
            if step == 2 {
                app.pending.push(Command::Destroy { id: target - 1 });
                for copy in &mut copies {
                    copy.pending.push(Command::Destroy { id: target - 1 });
                }
            }
            let hash = s.sim.state_hash();
            for half in 0..2 {
                let phase = half as f32 * 0.5;
                let s = app.session.as_mut().unwrap();
                s.present_motion(phase);
                let (shots, trails) = s.flight_layer();
                count = count.max(shots.len());
                if shots.len() == 2 {
                    assert!(shots[0].position != shots[1].position);
                    assert!(shots[0].offset != shots[1].offset);
                }
                if !line {
                    assert!(trails.is_empty());
                }
                let frame = appearance::paint(&app);
                for copy in &mut copies {
                    let session = copy.session.as_mut().unwrap();
                    session.present_motion(phase);
                    assert_eq!(session.sim.state_hash(), hash);
                    assert!(
                        frame == appearance::paint(copy),
                        "reload at {name} {step} {half}"
                    );
                }
                if let Some(dir) = &proof {
                    let seq = step * 2 + half;
                    eprintln!("BURST {name} {seq} {} {health} {hash}", shots.len());
                    let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
                    std::fs::write(PathBuf::from(dir).join(format!("{name}-{seq:02}.png")), png)
                        .unwrap();
                }
            }
        }
        results.push((count, arrivals));
    }
    assert_eq!(results, vec![(2, vec![(15, 320), (16, 240)]); 2]);
}
