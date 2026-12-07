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
