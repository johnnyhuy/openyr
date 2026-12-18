use super::*;
use crate::{session::save_tests::fresh, snapshot};
use yr_sim::{terrain::Loco, Command, ShotOrigin, Sim, TerrainGrid, OWNER_PLAYER};

fn sources() -> Sources {
    Sources {
        trails: [(
            99,
            LineTrail {
                color: [80, 20, 5],
                decrement: 20,
            },
        )]
        .into(),
        ..Default::default()
    }
}

fn flight(to: Point) -> Event {
    Event::ProjectileMoved {
        from: (Fix::ONE, Fix::ONE),
        to,
        origin: Some(ShotOrigin {
            shooter: 1,
            weapon: Some(99),
            damage: 15,
        }),
    }
}

#[test]
fn particles_require_sight_at_both_ends_and_do_not_return_from_fog() {
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 15, 15));
    sim.enable_exploration(vec![3]);
    sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::ONE,
            y: Fix::ONE,
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
    ]);
    let mut particles = Particles::default();
    let rules = sources();
    let far = Fix::from_int(10);
    let sight = Sight::new(&sim, true);
    let events = [flight((Fix::from_int(2), Fix::ONE)), flight((far, far))];
    particles.update(&rules, sight, &events);
    particles.update(&rules, sight, &events);
    assert_eq!(particles.trails.len(), 1);
    let bytes = particles.encode(sight).unwrap();
    assert!(!bytes.is_empty());
    sim.step(&[Command::Remove { id: 1 }]);
    let fog = Sight::new(&sim, true);
    particles.update(&rules, fog, &[]);
    assert!(particles.trails.is_empty());
    assert!(Particles::decode(&bytes, &rules, fog, 1)
        .unwrap()
        .trails
        .is_empty());
    let explored = Sight::new(&sim, false);
    let mut loaded = Particles::decode(&bytes, &rules, explored, 1).unwrap();
    assert_eq!(loaded.trails[0].color(sim.tick()), Some([60, 0, 0]));
    for _ in 0..3 {
        sim.step(&[]);
    }
    loaded.update(&rules, Sight::new(&sim, false), &[]);
    assert!(loaded.trails.is_empty());
}

#[test]
fn particles_reject_bad_blocks_before_replacing_the_live_session() {
    let mut s = fresh("Scout", 100, None);
    s.step(&[]);
    let old = snapshot::encode(&s).unwrap();
    s.particle_sources = sources();
    s.particles = Particles::default();
    s.particles.update(
        &s.particle_sources,
        Sight::new(&s.sim, false),
        &[flight((Fix::ONE, Fix::from_int(2)))],
    );
    let good = snapshot::encode(&s).unwrap();
    assert_eq!(&good[8..12], &13u32.to_le_bytes());
    let block = s.particles.encode(s.sight()).unwrap();
    let start = good
        .windows(block.len())
        .position(|slice| slice == block)
        .unwrap();
    let replace = |body: &[u8]| {
        let mut bytes = good[..start - 2].to_vec();
        bytes.extend(u16::try_from(body.len()).unwrap().to_le_bytes());
        bytes.extend(body);
        bytes.extend(&good[start + block.len()..]);
        bytes
    };
    let mut truncated = good.clone();
    truncated[start - 2..start].copy_from_slice(&u16::MAX.to_le_bytes());
    for bad in [
        truncated,
        good[..start - 1].to_vec(),
        replace(&[]),
        replace(b"[[],[]]"),
        replace(b"[[[1,0,0,[0,0]]],[]]"),
        replace(b"[[],[[2,99,[0,0],[256,0]]]]"),
        replace(b"[[],[[1,99,[0,0],[0,0]]]]"),
        replace(b"[[],[[1,99,[-1,0],[0,1]]]]"),
        replace(
            &serde_json::to_vec(&serde_json::json!([
                [],
                vec![(1, 99, [0, 0], [0, 1]); MAX_TRAILS + 1]
            ]))
            .unwrap(),
        ),
        replace(
            &serde_json::to_vec(&serde_json::json!([
                vec![(1, 1, 0, [0, 0]); MAX_SMOKE + 1],
                []
            ]))
            .unwrap(),
        ),
    ] {
        assert!(snapshot::restore(&mut s, &bad).is_err());
        assert_eq!(snapshot::encode(&s).unwrap(), good);
    }
    snapshot::restore(&mut s, &old).unwrap();
    assert!(s.particles.trails.is_empty());
    assert_eq!(snapshot::encode(&s).unwrap(), old);
    snapshot::restore(&mut s, &good).unwrap();
    assert_eq!(snapshot::encode(&s).unwrap(), good);
}

#[test]
fn particles_at_both_caps_fit_in_the_history_length() {
    let end = (Fix::from_raw(0xffffff), Fix::from_raw(0xffffff));
    let smoke = (0..MAX_SMOKE)
        .map(|_| Puff(u64::MAX, u32::MAX, u16::MAX, end))
        .collect();
    let trails = (0..MAX_TRAILS)
        .map(|_| Segment(u64::MAX, u64::MAX, end, end))
        .collect();
    let bytes = serde_json::to_vec(&Saved(smoke, trails)).unwrap();
    assert!(u16::try_from(bytes.len()).is_ok());
}
