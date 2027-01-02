use super::*;

fn battlefield(projectile_flags: &str, warhead_flags: &str) -> (Sim, Rules) {
    let verses = ["100%"; 11].join(",");
    let rules = Rules::load(
        &IniFile::parse(&format!(
            "[BuildingTypes]\n0=STONE\n[VehicleTypes]\n0=GUN\n[Warheads]\n0=AP\n\
             [STONE]\nWall=yes\nStrength=300\nArmor=concrete\n\
             [GUN]\nPrimary=Gun\n\
             [Gun]\nDamage=100\nROF=20\nRange=9\nSpeed=180\nProjectile=Shell\nWarhead=AP\n\
             [Shell]\n{projectile_flags}\n\
             [AP]\n{warhead_flags}\nVerses={verses}\n",
        )),
        &IniFile::default(),
    );
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 18));
    let kinds = ["STONE".into(), "GUN".into()];
    sim.configure_walls(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    for cell in [(7, 8), (9, 8)] {
        sim.place_map_wall(cell.0, cell.1, 0, 0);
    }
    (sim, rules)
}

fn fire(sim: &mut Sim, rules: &Rules) -> (u32, u32) {
    let unit = crate::UnitSpec {
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 500,
        armor: Armor::Light.index() as u8,
        role: Role::Combat,
        weapon: None,
    };
    let target = sim.spawn_owned(1, &unit, (11, 8), OWNER_ENEMY);
    let gun = crate::UnitSpec {
        weapon: WeaponSpec::from_rules(rules, "Gun"),
        ..unit
    };
    let id = sim.spawn_owned(1, &gun, (3, 8), OWNER_PLAYER);
    sim.step(&[Command::Attack { id, target }]);
    (id, target)
}

#[test]
fn travelling_shell_hits_the_first_wall_after_a_reload() {
    let (mut sim, rules) = battlefield("SubjectToWalls=yes", "Wall=yes");
    let setup = sim.setup_fingerprint_bytes().unwrap();
    sim.configure_wall_interception(&rules);
    assert_eq!(sim.setup_fingerprint_bytes().unwrap(), setup);
    let (id, target) = fire(&mut sim, &rules);
    assert_eq!(sim.tick(), 1);
    assert_eq!(sim.projectiles().len(), 1);
    let shell = sim.projectiles()[0];
    assert_eq!(shell.x.raw(), 1616);
    assert_eq!(
        sim.projectile_motion(&shell),
        Some((Fix::from_raw(176), Fix::ZERO))
    );
    eprintln!("tick 1: shell at x=1616 leptons, before both walls");
    assert_eq!(sim.wall_at((7, 8)).unwrap().hp, 300);
    assert!(sim.drain_events().iter().any(|e| matches!(
        e, Event::Fired { shooter, target: victim, .. } if *shooter == id && *victim == target
    )));
    let saved = sim.save_bytes().unwrap();
    let mut restored = Sim::from_save_bytes(&saved).unwrap();
    assert_eq!(restored.save_bytes().unwrap(), saved);
    let mut retreating = restored.clone();
    retreating.step(&[Command::Move {
        id: target,
        x: Fix::from_int(14),
        y: centre((11, 8)).1,
    }]);
    assert!(retreating.ground_unit(target).unwrap().x > centre((11, 8)).0);
    assert_eq!(retreating.wall_at((7, 8)).unwrap().hp, 200);
    for world in [&mut sim, &mut restored] {
        world.step(&[]);
        assert_eq!(world.tick(), 2);
        assert_eq!(
            world.wall_at((7, 8)).unwrap().hp,
            200,
            "tick 2 missed the first wall",
        );
        assert_eq!(world.wall_at((9, 8)).unwrap().hp, 300);
        assert_eq!(world.ground_unit(target).unwrap().hp, 500);
        assert!(world.projectiles().is_empty());
    }
    assert_eq!(restored.state_hash(), sim.state_hash());
    let events = sim.drain_events();
    assert_eq!(restored.drain_events(), events);
    assert!(events.iter().any(|e| matches!(e,
        Event::Impact { target: 0, x, origin: Some(crate::ShotOrigin { shooter, .. }), .. }
            if x.raw() == 1792 && *shooter == id
    )));
    eprintln!("tick 2: contact at x=1792, first wall HP 300 -> 200");
    eprintln!("second wall HP 300, target HP 500, same impact after reload and during retreat");
}

#[test]
fn wall_interception_damages_the_wall_outside_the_splash_radius() {
    let (mut sim, rules) = battlefield(
        "SubjectToWalls=yes\nArcing=yes",
        "Wall=yes\nCellSpread=0.25",
    );
    sim.configure_wall_interception(&rules);
    let (_, target) = fire(&mut sim, &rules);
    assert!(sim.projectiles()[0].blast.is_some());
    sim.step(&[]);
    assert_eq!(sim.wall_at((7, 8)).unwrap().hp, 200);
    assert_eq!(sim.wall_at((9, 8)).unwrap().hp, 300);
    assert_eq!(sim.ground_unit(target).unwrap().hp, 500);
    eprintln!("flagged arcing shell deals direct wall damage outside its splash radius");
}

#[test]
fn wall_interception_keeps_prior_and_unflagged_flight() {
    for (enabled, flags, warhead) in [
        (false, "SubjectToWalls=yes\nArcing=yes", "Wall=yes"),
        (true, "Arcing=yes", "Wall=yes"),
        (true, "SubjectToWalls=no", "Wall=yes"),
        (true, "SubjectToWalls=yes\nInviso=yes", "Wall=yes"),
        (true, "SubjectToWalls=yes", "Wood=yes"),
    ] {
        let (mut sim, rules) = battlefield(flags, warhead);
        if enabled {
            sim.configure_wall_interception(&rules);
        }
        assert!(!sim.has_wall_interception());
        let (_, target) = fire(&mut sim, &rules);
        let saved = sim.save_bytes().unwrap();
        assert!(!String::from_utf8_lossy(&saved).contains("intercepting"));
        let hash = sim.state_hash();
        let mut restored = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(restored.save_bytes().unwrap(), saved);
        assert_eq!(restored.state_hash(), hash);
        while !restored.projectiles().is_empty() {
            assert!(restored.tick() < 5);
            restored.step(&[]);
        }
        assert_eq!(restored.wall_at((7, 8)).unwrap().hp, 300);
        assert_eq!(restored.wall_at((9, 8)).unwrap().hp, 300);
        assert_eq!(restored.ground_unit(target).unwrap().hp, 400);
    }
    eprintln!("older save, unflagged shell and instant shot reach target with walls intact");
}
