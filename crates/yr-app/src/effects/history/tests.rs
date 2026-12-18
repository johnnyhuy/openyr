use super::*;
use crate::{session::save_tests::fresh, snapshot};
use yr_sim::TerrainGrid;

fn unit(tick: u64) -> Cue {
    Cue {
        born: tick,
        x: Fix::ONE,
        y: Fix::ONE,
        source: Source::Unit {
            kind: 0,
            facing: 16,
            mode: None,
        },
    }
}

#[test]
fn malformed_effect_history_does_not_replace_a_live_session() {
    let make = || fresh("Scout", 100, None);
    let mut s = make();
    s.step(&[]);
    s.step(&[]);
    let original = snapshot::encode(&s).unwrap();
    assert_ne!(&original[8..12], &9u32.to_le_bytes());
    s.effect_history.0.push_back(unit(2));
    let save = snapshot::encode(&s).unwrap();
    assert_eq!(&save[8..12], &9u32.to_le_bytes());
    let mut loaded = make();
    snapshot::restore(&mut loaded, &save).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), save);
    let cues = s.effect_history.encode(&s.sim).unwrap();
    let start = save.windows(cues.len()).position(|b| b == cues).unwrap();
    let replacement = |data: &[u8]| {
        let mut bad = save[..start - 2].to_vec();
        bad.extend(u16::try_from(data.len()).unwrap().to_le_bytes());
        bad.extend(data);
        bad.extend(&save[start + cues.len()..]);
        bad
    };
    let mut oversized = save.clone();
    oversized[start - 2..start].copy_from_slice(&u16::MAX.to_le_bytes());
    let bad_row = |text: &str| replacement(text.as_bytes());
    let rows = std::str::from_utf8(&cues).unwrap();
    for corrupt in [
        oversized,
        save[..start - 1].to_vec(),
        replacement(&[]),
        bad_row("[]"),
        bad_row(&rows.replace("\"born\":2", "\"born\":3")),
        bad_row(&rows.replace("\"kind\":0", "\"kind\":1")),
        bad_row(&rows.replace("\"x\":256", "\"x\":-1")),
        bad_row(&rows.replace("\"facing\":16", "\"other\":16")),
        replacement(&serde_json::to_vec(&[unit(2), unit(1)]).unwrap()),
        replacement(
            &serde_json::to_vec(&(0..=MAX_EFFECTS).map(|_| unit(1)).collect::<Vec<_>>()).unwrap(),
        ),
    ] {
        assert!(snapshot::restore(&mut loaded, &corrupt).is_err());
        assert_eq!(snapshot::encode(&loaded).unwrap(), save);
    }
    snapshot::restore(&mut loaded, &original).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), original);
}

#[test]
fn history_expires_without_a_renderer() {
    let mut s = fresh("Scout", 100, None);
    s.step(&[]);
    let mut history = History::default();
    for _ in 0..MAX_EFFECTS {
        history.0.push_back(unit(1));
    }
    s.effect_history = history;
    let bytes = snapshot::encode(&s).unwrap();
    let mut resumed = fresh("Scout", 100, None);
    snapshot::restore(&mut resumed, &bytes).unwrap();
    assert_eq!(snapshot::encode(&resumed).unwrap(), bytes);
    for _ in 1..HISTORY_TICKS {
        resumed.step(&[]);
    }
    assert_eq!(resumed.effect_history.0.len(), MAX_EFFECTS);
    resumed.step(&[]);
    assert!(resumed.effect_history.0.is_empty());
    let bytes = snapshot::encode(&resumed).unwrap();
    assert_ne!(&bytes[8..12], &9u32.to_le_bytes());
    assert!(History::decode(&serde_json::to_vec(&[unit(1)]).unwrap(), &resumed.sim, 1).is_err());
}

#[test]
fn unobserved_activity_never_enters_history() {
    let mut s = fresh("Scout", 100, None);
    s.sim.set_terrain(TerrainGrid::new(0, 0, 12, 12));
    s.sim.enable_exploration(vec![2]);
    s.step(&[yr_sim::Command::Spawn {
        kind: 0,
        x: Fix::from_int(8),
        y: Fix::from_int(9),
        hp: 100,
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ONE,
        armor: 0,
        weapon: None,
    }]);
    let event = Event::Fired {
        mode: None,
        shooter: s.sim.units()[0].id,
        target: 2,
    };
    let cue = Cue::observe(&s.sim, &s.animations, &event).unwrap();
    assert!(!s.sight().point(cue.x, cue.y));
    let mut history = History::default();
    history.observe(s.sight(), &s.animations, s.kinds.len(), &event);
    assert!(history.0.is_empty());
}

#[test]
fn visible_cues_evict_the_oldest_before_writing_a_save() {
    let mut s = fresh("Scout", 100, None);
    s.step(&[yr_sim::Command::Spawn {
        kind: 0,
        x: Fix::ONE,
        y: Fix::ONE,
        hp: 100,
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ONE,
        armor: 0,
        weapon: None,
    }]);
    let mut history = History::default();
    let target = s.sim.units()[0].id;
    for i in 0..=MAX_EFFECTS {
        let event = Event::Impact {
            target,
            x: Fix::ONE,
            y: Fix::ONE,
            origin: Some(yr_sim::ShotOrigin {
                shooter: target,
                weapon: Some(u64::MAX - i as u64),
                damage: i64::MAX,
            }),
        };
        history.observe(s.sight(), &s.animations, s.kinds.len(), &event);
    }
    assert_eq!(history.0.len(), MAX_EFFECTS);
    assert!(matches!(history.0[0].source, Source::Impact { weapon, .. } if weapon == u64::MAX - 1));
    s.effect_history = history;
    let saved = snapshot::encode(&s).unwrap();
    let mut restored = fresh("Scout", 100, None);
    snapshot::restore(&mut restored, &saved).unwrap();
    assert_eq!(snapshot::encode(&restored).unwrap(), saved);
}

#[test]
fn gunner_flash_keeps_the_launch_mode_across_reload() {
    let mut s = fresh("Scout", 100, None);
    s.step(&[]);
    let mut cue = unit(1);
    let Source::Unit { ref mut mode, .. } = cue.source else {
        unreachable!()
    };
    *mode = Some(16);
    s.effect_history.0.push_back(cue);
    let saved = snapshot::encode(&s).unwrap();
    let mut copy = fresh("Scout", 100, None);
    snapshot::restore(&mut copy, &saved).unwrap();
    assert!(matches!(
        copy.effect_history.0[0].source,
        Source::Unit { mode: Some(16), .. }
    ));
    let invalid = serde_json::to_vec(&[serde_json::json!({"born":1,"x":256,"y":256,
        "source":{"Unit":{"kind":0,"facing":16,"mode":64}}})])
    .unwrap();
    assert!(History::decode(&invalid, &copy.sim, 1).is_err());
}

#[test]
fn particles_keep_a_visible_vehicle_blast_without_restoring_the_unit() {
    let mut s = fresh("Scout", 100, None);
    s.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    s.sim.enable_exploration(vec![4]);
    let spawn = |n| yr_sim::Command::Spawn {
        kind: 0,
        x: Fix::from_int(n),
        y: Fix::from_int(n),
        hp: 50,
        loco: yr_sim::terrain::Loco::Track,
        speed: Fix::ONE,
        armor: 0,
        weapon: None,
    };
    s.step(&[
        spawn(1),
        yr_sim::Command::AssignOwner {
            id: 1,
            owner: yr_sim::OWNER_PLAYER,
        },
        spawn(3),
        spawn(12),
    ]);
    assert!(s.sight().unit(&s.sim.units()[1]));
    assert!(!s.sight().unit(&s.sim.units()[2]));
    s.step(&[
        yr_sim::Command::Destroy { id: 2 },
        yr_sim::Command::Destroy { id: 3 },
    ]);
    assert_eq!(s.effect_history.0.len(), 1);
    let mut loaded = fresh("Scout", 100, None);
    let save = snapshot::encode(&s).unwrap();
    assert_eq!(&save[8..12], &13u32.to_le_bytes());
    snapshot::restore(&mut loaded, &save).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), save);
    let cue = &loaded.effect_history.0[0];
    assert!(matches!(cue.source, Source::VehicleDestroyed { kind: 0 }));
    assert_eq!(
        (cue.x, cue.y, cue.born),
        (Fix::from_int(3), Fix::from_int(3), 2)
    );
    assert_eq!(loaded.sim.units().len(), 1);
    assert_eq!(loaded.sim.events(), s.sim.events());
}
