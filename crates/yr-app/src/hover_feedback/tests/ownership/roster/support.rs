//! Support buildings through the sidebar and the sound capture (#1847).
use super::*;

#[test]
fn plant_owner_pays_the_discount_once_and_cancels_for_what_was_drawn() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, Country::Russia);
    own(&mut s, "NAINDP");
    let tank = slot(&s, "HTNK");
    let base = s.buildables[tank].cost;
    let discounted = s
        .sim
        .support_cost(OWNER_PLAYER, yr_sim::Factory::Vehicle, base);
    assert!(discounted < base, "the retail plant discounts vehicles");
    let order = s.produce(tank).unwrap();
    let Command::Produce { cost, .. } = order else {
        panic!("sidebar queues a build");
    };
    assert_eq!(cost, base, "the sidebar sends the base price");
    let before = s.sim.credits();
    s.step(&[order]);
    assert_eq!(
        s.slot_head(tank).unwrap().cost,
        discounted,
        "the simulation applies the discount once"
    );
    for _ in 0..40 {
        s.step(&[]);
    }
    let head = *s.slot_head(tank).unwrap();
    assert!(head.paid > 0 && head.paid < discounted);
    assert_eq!(s.sim.credits(), before - head.paid);
    s.step(&[Command::CancelProduce {
        factory: yr_sim::Factory::Vehicle,
        kind: tank as u16,
    }]);
    assert_eq!(s.sim.credits(), before, "cancelling refunds what was drawn");
    assert!(s.sim.production().is_empty());
}

#[test]
fn grinding_plays_the_audio_visual_grinder_sound() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    let wanted = rules_ini
        .value("AudioVisual", "EnterGrinderSound")
        .unwrap()
        .to_string();
    assert!(!wanted.is_empty());
    let mut s = start(root, Country::Yuri);
    own(&mut s, "YAGRND");
    let grinder = s
        .sim
        .buildings()
        .iter()
        .find(|b| s.kinds[usize::from(b.kind)] == "YAGRND")
        .unwrap()
        .id;
    let tank = slot(&s, "LTNK");
    let order = s.produce(tank).unwrap();
    s.step(&[order]);
    let mut vehicle = None;
    for _ in 0..4000 {
        s.step(&[]);
        vehicle = s
            .sim
            .units()
            .iter()
            .find(|u| usize::from(u.kind) == tank)
            .map(|u| u.id);
        if vehicle.is_some() {
            break;
        }
    }
    let vehicle = vehicle.expect("the tank left the war factory");
    // Stand it beside the grinder, then send it in under audio capture.
    let host = s.sim.buildings().iter().find(|b| b.id == grinder).unwrap();
    let (gx, gy) = (host.cell.0, host.cell.1);
    s.step(&[Command::Move {
        id: vehicle,
        x: yr_sim::Fix::from_int(i32::from(gx) - 1) + yr_sim::Fix::from_raw(128),
        y: yr_sim::Fix::from_int(i32::from(gy)) + yr_sim::Fix::from_raw(128),
    }]);
    for _ in 0..600 {
        s.step(&[]);
        if s.sim
            .units()
            .iter()
            .find(|u| u.id == vehicle)
            .unwrap()
            .target
            .is_none()
        {
            break;
        }
    }
    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();
    let enter = Command::EnterBuilding {
        id: vehicle,
        building: grinder,
    };
    audio.commands(&s, std::slice::from_ref(&enter));
    s.step(&[enter]);
    for _ in 0..120 {
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        if s.sim.units().iter().all(|u| u.id != vehicle) {
            break;
        }
        s.step(&[]);
    }
    assert!(
        s.sim.units().iter().all(|u| u.id != vehicle),
        "the tank was ground"
    );
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    assert!(
        cues.contains(&format!("\t{wanted}\t")),
        "the grinder sound {wanted} played\n{cues}"
    );
}
