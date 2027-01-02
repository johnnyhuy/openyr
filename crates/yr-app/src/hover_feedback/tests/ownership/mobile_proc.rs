use super::*;
use yr_app::snapshot;
use yr_sim::{OWNER_ENEMY, OWNER_PLAYER};

fn fixture() -> Session {
    session_with_rules(
        "[Units]\n0=Neutral,SMIN,256,20,20,0\n",
        "[VehicleTypes]\n3=SMIN\n[SMIN]\nStrength=100\n\
         [General]\nPrerequisiteProc=GAREFN\nPrerequisiteProcAlternate=smin\nPrerequisitePower=SMIN\n\
         [GAWEAP]\nPrerequisite=GACNST,PROC\n[GAPOWR]\nPrerequisite=GACNST,POWER\n",
    )
}

#[test]
fn owned_mobile_proc_alternate_unlocks_player_production_and_survives_restore() {
    let mut session = fixture();
    let kind = |session: &Session, name| {
        session.kinds.iter().position(|kind| kind == name).unwrap() as u16
    };
    let war_factory = usize::from(kind(&session, "GAWEAP"));
    let power = usize::from(kind(&session, "GAPOWR"));
    let miner_kind = kind(&session, "SMIN");
    let refinery_kind = kind(&session, "GAREFN");
    let miner = session
        .sim
        .units()
        .iter()
        .find(|u| u.kind == miner_kind)
        .unwrap()
        .id;
    let refinery = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.kind == refinery_kind)
        .unwrap()
        .id;

    assert!(
        session.slot_available(war_factory),
        "the owned refinery satisfies PROC"
    );
    session.step(&[Command::Destroy { id: refinery }]);
    assert!(
        !session.slot_available(war_factory),
        "the neutral alternate supplies no prerequisite"
    );
    session.step(&[Command::AssignOwner {
        id: miner,
        owner: OWNER_ENEMY,
    }]);
    assert!(
        session.produce(war_factory).is_none(),
        "an enemy alternate supplies no prerequisite"
    );
    session.step(&[Command::AssignOwner {
        id: miner,
        owner: OWNER_PLAYER,
    }]);
    assert!(
        session.slot_available(war_factory),
        "the live owned mobile alternate satisfies PROC"
    );
    assert!(
        session.produce(power).is_none(),
        "POWER still checks buildings"
    );
    println!("The player refinery satisfies PROC. After its loss only the owned mobile alternate restores availability.");

    let bytes = snapshot::encode(&session).unwrap();
    let mut restored = fixture();
    snapshot::restore(&mut restored, &bytes).unwrap();
    assert_eq!(snapshot::encode(&restored).unwrap(), bytes);
    assert!(restored.slot_available(war_factory));
    let queued = restored
        .produce(war_factory)
        .expect("the restored alternate permits a queue order");
    restored.step(&[queued]);
    assert!(restored
        .sim
        .production()
        .iter()
        .any(|order| usize::from(order.kind) == war_factory));
    session.step(&[Command::Destroy { id: miner }]);
    assert!(
        session.produce(war_factory).is_none(),
        "destroying the alternate closes the gate"
    );
    println!("Save bytes round-trip. Restored production starts, and losing the last alternate closes the gate.");
}

/// The pinned hashes are from before new matches offered the `AMCV` (#1814),
/// so these rules withdraw it.
fn computer_fixture() -> Session {
    session_with_rules(
        "[Waypoints]\n0=10010\n1=25025\n[Units]\n0=Neutral,SMIN,256,20,20,0\n",
        "[VehicleTypes]\n3=SMIN\n[SMIN]\nStrength=100\n\
         [General]\nBuildSpeed=0.1\nPrerequisiteProc=GAREFN\nPrerequisiteProcAlternate=smin\nPrerequisitePower=SMIN\n\
         [GAWEAP]\nFactory=UnitType\n[GAPILE]\nFactory=InfantryType\n[MTNK]\nPrerequisite=GAWEAP,PROC\n[E1]\nPrerequisite=GAPILE,POWER\n[AMCV]\nTechLevel=-1\n[ORCA]\nTechLevel=-1\n",
    )
}

#[test]
fn computer_vehicle_queue_checks_mobile_proc_alternates() {
    use yr_sim::Factory;

    let initial = computer_fixture();
    let owned_building = |name| {
        initial
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == OWNER_ENEMY && initial.kinds[usize::from(b.kind)] == name)
            .unwrap()
            .id
    };
    let refinery = owned_building("GAREFN");
    let factory = owned_building("GAWEAP");
    let miner = initial
        .sim
        .units()
        .iter()
        .find(|u| initial.kinds[usize::from(u.kind)] == "SMIN")
        .unwrap()
        .id;
    let queued = |s: &Session, factory| {
        s.sim
            .production_of(OWNER_ENEMY)
            .iter()
            .any(|o| o.factory == factory)
    };
    let step_to_decision = |s: &mut Session| {
        while s.sim.tick() < 31 {
            s.step(&[]);
        }
    };
    let initial_bytes = snapshot::encode(&initial).unwrap();
    let scenario = |commands: &[Command]| {
        let mut s = computer_fixture();
        snapshot::restore(&mut s, &initial_bytes).unwrap();
        s.step(commands);
        step_to_decision(&mut s);
        s
    };

    assert!(queued(&scenario(&[]), Factory::Vehicle));
    for owner in [yr_sim::OWNER_NEUTRAL, OWNER_PLAYER] {
        let s = scenario(&[
            Command::Destroy { id: refinery },
            Command::AssignOwner { id: miner, owner },
        ]);
        assert!(!queued(&s, Factory::Vehicle));
    }
    println!("Computer queues with its refinery. A neutral or opposing miner grants no access.");

    let mut mobile = computer_fixture();
    mobile.step(&[
        Command::Destroy { id: refinery },
        Command::AssignOwner {
            id: miner,
            owner: OWNER_ENEMY,
        },
    ]);
    let save = snapshot::encode(&mobile).unwrap();
    let mut restored = computer_fixture();
    snapshot::restore(&mut restored, &save).unwrap();
    assert_eq!(snapshot::encode(&restored).unwrap(), save);
    step_to_decision(&mut mobile);
    step_to_decision(&mut restored);
    assert_eq!(
        snapshot::encode(&restored).unwrap(),
        snapshot::encode(&mobile).unwrap()
    );
    assert!(
        queued(&restored, Factory::Vehicle),
        "the owned mobile alternate unlocks MTNK"
    );
    assert!(
        !queued(&restored, Factory::Infantry),
        "a mobile unit cannot satisfy POWER"
    );
    for id in [miner, factory] {
        let s = scenario(&[
            Command::Destroy { id: refinery },
            Command::AssignOwner {
                id: miner,
                owner: OWNER_ENEMY,
            },
            Command::Destroy { id },
        ]);
        assert!(!queued(&s, Factory::Vehicle));
    }
    println!("An owned live miner unlocks the vehicle queue across save/load. POWER, a destroyed miner and a lost War Factory stay gated.");
}

#[test]
fn legacy_computer_choices_restore_with_their_original_gate() {
    let mut legacy = computer_fixture();
    // This authored setup has no sight, provenance or pending events.
    // Its compatibility projection also omits the mobile prerequisite choices.
    let projected = legacy.sim.setup_fingerprint_bytes().unwrap();
    legacy.sim = yr_sim::Sim::from_save_bytes(&projected).unwrap();
    let save = snapshot::encode(&legacy).unwrap();
    // Setup and state hashes for this fixture, including the retail random tables.
    assert_eq!(&save[20..28], &0x9c40_1550_c263_157au64.to_le_bytes());
    assert_eq!(legacy.sim.state_hash(), 0xef37_ca3c_57e8_2515);
    let mut restored = computer_fixture();
    snapshot::restore(&mut restored, &save).unwrap();
    assert_eq!(snapshot::encode(&restored).unwrap(), save);
    let miner = restored
        .sim
        .units()
        .iter()
        .find(|u| restored.kinds[usize::from(u.kind)] == "SMIN")
        .unwrap()
        .id;
    let refinery = restored
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_ENEMY && restored.kinds[usize::from(b.kind)] == "GAREFN")
        .unwrap()
        .id;
    restored.step(&[
        Command::Destroy { id: refinery },
        Command::AssignOwner {
            id: miner,
            owner: OWNER_ENEMY,
        },
    ]);
    while restored.sim.tick() < 31 {
        restored.step(&[]);
    }
    assert!(restored
        .sim
        .production_of(OWNER_ENEMY)
        .iter()
        .all(|o| o.factory != yr_sim::Factory::Vehicle));
    println!(
        "The pinned setup and state hashes match. Reload preserves the saved building-only gate."
    );
}
