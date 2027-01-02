use super::*;
use yr_formats::{
    audio::{decode_wav, encode_wav, Pcm},
    IniFile,
};
use yr_sim::OWNER_ENEMY;

fn constant(level: i16) -> Vec<u8> {
    encode_wav(&Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![level; 4410],
    })
    .unwrap()
}

fn gun_bank() -> SoundBank {
    let fs = AssetFs::from_files(vec![
        (
            "RULESMD.INI".into(),
            b"[AudioVisual]\nCloakSound=Bubble\n[Shooter]\nPrimary=GunA\nSecondary=GunB\nVoiceMove=Reply\n[GunA]\nReport=ShotA\n[GunB]\nReport=ShotB"
                .to_vec(),
        ),
        (
            "SOUNDMD.INI".into(),
            b"[ShotA]\nSounds=shot\n[ShotB]\nSounds=shot\n[Reply]\nSounds=voice\n[Bubble]\nSounds=shot"
                .to_vec(),
        ),
        (
            "EVAMD.INI".into(),
            b"[EVA_UnitReady]\nAllied=ready".to_vec(),
        ),
        ("shot.wav".into(), constant(2000)),
        ("voice.wav".into(), constant(2000)),
        ("ready.wav".into(), constant(2000)),
    ]);
    SoundBank::new(fs, "", Side::Allied)
}

/// The app camera balance for a 1344-wide field, clamped at the edges.
/// `camera::field_pan` in the binary applies the same measured 0.78 law.
fn field_balance(x: f32) -> f32 {
    (2.0 * x / 1344.0 - 1.0).clamp(-1.0, 1.0) * 0.78
}

fn fired(secondary: bool, follow_up: bool) -> Event {
    Event::Fired {
        follow_up,
        elite: false,
        secondary,
        shooter: 1,
        target: 1,
        mode: None,
    }
}

/// Peak stereo levels of the rendered capture and its cue log.
fn peaks(dir: &CaptureDir, scene: AudioScene) -> ([i16; 2], String) {
    scene.finish().unwrap();
    let wav = decode_wav(&std::fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
    let mut levels = [0i16; 2];
    for frame in wav.samples.as_chunks::<2>().0 {
        for (level, sample) in levels.iter_mut().zip(frame) {
            *level = (*level).max(sample.abs());
        }
    }
    let cues = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    (levels, cues)
}

fn assert_levels(actual: [i16; 2], expected: [i16; 2]) {
    for (level, target) in actual.iter().zip(expected) {
        assert!(level.abs_diff(target) <= 2, "{actual:?} != {expected:?}");
    }
}

/// Fire one shot after priming the scene, with the camera balance taken
/// from `screen_x` on a 1344-wide field. `None` means no camera.
fn record_shot(screen_x: Option<f32>, event: Event) -> ([i16; 2], String) {
    let session = drive_session("Shooter");
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        gun_bank(),
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    scene.set_volumes([0, 10, 0]);
    let pan = |_: u32, _: Option<u8>| field_balance(screen_x.unwrap_or(672.0));
    match screen_x {
        Some(_) => {
            scene.update_with_pan(&session, &[], pan);
            scene.update_with_pan(&session, &[event], pan);
        }
        None => {
            scene.update(&session, &[]);
            scene.update(&session, &[event]);
        }
    }
    peaks(&dir, scene)
}

#[test]
fn unit_gunfire_follows_its_place_on_the_screen() {
    // Centre, both edges and past both edges keep the measured clamp.
    for (x, expected) in [
        (672.0, [1000, 1000]),
        (0.0, [1000, 220]),
        (1344.0, [220, 1000]),
        (-400.0, [1000, 220]),
        (2000.0, [220, 1000]),
    ] {
        let (levels, cues) = record_shot(Some(x), fired(false, false));
        assert_levels(levels, expected);
        assert!(cues.contains("\tEffect\tShotA\tshot"), "x={x} {cues}");
    }
    // Without a camera the shot stays centred.
    let (levels, cues) = record_shot(None, fired(false, false));
    assert_levels(levels, [1000, 1000]);
    assert!(cues.contains("\tEffect\tShotA\tshot"), "{cues}");
}

#[test]
fn unit_gunfire_pans_for_the_secondary_slot_and_burst_follow_ups() {
    let (levels, cues) = record_shot(Some(0.0), fired(true, false));
    assert_levels(levels, [1000, 220]);
    assert!(cues.contains("\tEffect\tShotB\tshot"), "{cues}");

    let (levels, cues) = record_shot(Some(1344.0), fired(false, true));
    assert_levels(levels, [220, 1000]);
    assert!(cues.contains("\tEffect\tShotA\tshot"), "{cues}");
}

#[test]
fn unit_gunfire_keeps_the_firing_position_when_the_shooter_dies() {
    let mut session = drive_session("Shooter");
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        gun_bank(),
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    scene.set_volumes([0, 10, 0]);
    // The first tick after a load has no earlier update to rely on.
    let fired_from = session.sim.target_pos(1).unwrap();
    session.sim.step(&[Command::Destroy { id: 1 }]);
    session.sim.drain_events();
    assert!(session.sim.target_pos(1).is_none());
    // Like the app camera, centre a host that has gone. The last position
    // is at the left edge of the view on the tick it fires.
    scene.update_spatial(
        &session,
        &[fired(false, false)],
        |_, _| 0.0,
        |_, x, y| {
            assert_eq!((x, y), fired_from);
            field_balance(0.0)
        },
    );
    let (levels, cues) = peaks(&dir, scene);
    assert_levels(levels, [1000, 220]);
    assert!(cues.contains("\tEffect\tShotA\tshot"), "{cues}");
}

#[test]
fn unit_gunfire_uses_the_position_on_the_firing_tick() {
    use yr_sim::Fix;
    let mut session = drive_session("Shooter");
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        gun_bank(),
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    scene.set_volumes([0, 10, 0]);
    scene.update(&session, &[]);
    let start = session.sim.target_pos(1).unwrap();
    let route = Command::Move {
        id: 1,
        x: start.0 + Fix::from_int(3),
        y: start.1,
    };
    session.sim.step(&[route]);
    for _ in 0..200 {
        session.sim.step(&[]);
    }
    session.sim.drain_events();
    let now = session.sim.target_pos(1).unwrap();
    assert_ne!(now, start);
    let calls = std::cell::Cell::new(0);
    scene.update_spatial(
        &session,
        &[fired(false, false)],
        |_, _| 0.0,
        |id, x, y| {
            calls.set(calls.get() + 1);
            assert_eq!((id, (x, y)), (1, now));
            field_balance(1344.0)
        },
    );
    // Only the shot needs a balance, however many units are in the match.
    assert_eq!(calls.get(), 1);
    let (levels, _) = peaks(&dir, scene);
    assert_levels(levels, [220, 1000]);
}

#[test]
fn unit_gunfire_stays_silent_when_the_shooter_is_hidden_by_fog() {
    use yr_sim::{terrain::Loco, Fix};
    let mut session = drive_session("Shooter");
    session
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 40, 40));
    let enemy = session.sim.next_id_peek();
    session.sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(30),
            y: Fix::from_int(30),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: enemy,
            owner: OWNER_ENEMY,
        },
    ]);
    session.sim.enable_exploration(vec![2; session.kinds.len()]);
    session.sim.step(&[]);
    session.sim.drain_events();
    let unit = session.sim.units().iter().find(|u| u.id == enemy).unwrap();
    assert!(!session.sight().unit(unit), "enemy unexpectedly visible");

    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        gun_bank(),
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    scene.set_volumes([0, 10, 0]);
    let event = Event::Fired {
        follow_up: false,
        elite: false,
        secondary: false,
        shooter: enemy,
        target: 1,
        mode: None,
    };
    scene.update_with_pan(&session, &[event], |_, _| field_balance(0.0));
    let (levels, cues) = peaks(&dir, scene);
    assert_levels(levels, [0, 0]);
    assert!(!cues.contains("ShotA"), "{cues}");
}

#[test]
fn replies_and_announcements_stay_centred_with_a_camera() {
    // Order reply on the Sound bus.
    let session = drive_session("Shooter");
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        gun_bank(),
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    scene.set_volumes([0, 10, 0]);
    scene.commands(
        &session,
        &[Command::Move {
            id: 1,
            x: yr_sim::Fix::from_int(5),
            y: yr_sim::Fix::ZERO,
        }],
    );
    scene.update_with_pan(&session, &[], |_, _| field_balance(0.0));
    let (levels, cues) = peaks(&dir, scene);
    assert_levels(levels, [1600, 1600]);
    assert!(cues.contains("\tResponse\tReply\tvoice"), "{cues}");

    // Announcement on the Voice bus.
    let session = drive_session("Shooter");
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        gun_bank(),
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    scene.set_volumes([0, 0, 10]);
    scene.event(session.sim.tick(), "EVA_UnitReady", Bus::Eva, 0);
    scene.update_with_pan(&session, &[], |_, _| field_balance(0.0));
    let (levels, cues) = peaks(&dir, scene);
    assert_levels(levels, [1600, 1600]);
    assert!(cues.contains("\tEva\tEVA_UnitReady\tready"), "{cues}");
}

#[test]
fn a_charge_turret_shot_plays_the_report_of_its_numbered_weapon() {
    const RULES: &str = "[VehicleTypes]\n0=SREF\n[SREF]\nWeaponCount=1\n\
        Weapon1=Comet\nEliteWeapon1=SuperComet\nIsChargeTurret=yes\n\
        [Comet]\nDamage=100\nROF=100\nRange=10\nWarhead=AP\n\
        Report=PrismTankAttack\n\
        [SuperComet]\nDamage=150\nROF=100\nRange=10\nWarhead=AP\n\
        Report=SuperCometAttack\n[AP]\n";
    let rules = yr_rules::Rules::load(&IniFile::parse(RULES), &IniFile::default());
    let named = "[PrismTankAttack]\nSounds=shot\n[SuperCometAttack]\nSounds=shot\n";
    let shot = |elite| Event::Fired {
        follow_up: false,
        secondary: false,
        elite,
        shooter: 1,
        target: 1,
        mode: Some(0),
    };
    for (elite, expected) in [(false, "PrismTankAttack"), (true, "SuperCometAttack")] {
        let mut session = drive_session("SREF");
        let t = rules.techno("SREF").unwrap();
        session
            .particle_sources
            .muzzles
            .register(0, t, &rules, &IniFile::default());
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), RULES.into()),
            ("SOUNDMD.INI".into(), named.into()),
            ("shot.wav".into(), constant(2000)),
        ]);
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        scene.set_volumes([0, 10, 0]);
        scene.update(&session, &[]);
        scene.update(&session, &[shot(elite)]);
        let (_, cues) = peaks(&dir, scene);
        let heard: Vec<_> = ["PrismTankAttack", "SuperCometAttack"]
            .into_iter()
            .filter(|s| cues.contains(&format!("\tEffect\t{s}\tshot")))
            .collect();
        assert_eq!(heard, [expected], "elite={elite}");
    }
}

#[test]
fn an_elite_shot_plays_the_report_of_the_elite_weapon() {
    const RULES: &str = "[General]\nVeteranRatio=3.0\nVeteranCap=2\n\
        [VehicleTypes]\n0=VAN\n[InfantryTypes]\n0=GI\n\
        [VAN]\nPrimary=Gun\nElitePrimary=GunE\nSecondary=Side\nWeaponCount=3\nWeapon1=Gun\n\
        Weapon3=Tool\nEliteWeapon3=ToolE\n\
        [GI]\nPrimary=Side\nOccupyWeapon=Gun\nEliteOccupyWeapon=ToolE\n\
        [Gun]\nDamage=10\nROF=20\nRange=5\nWarhead=AP\nReport=GunSound\n\
        [GunE]\nDamage=20\nROF=20\nRange=5\nWarhead=AP\nReport=GunESound\n\
        [Side]\nDamage=5\nROF=20\nRange=5\nWarhead=AP\nReport=SideSound\n\
        [Tool]\nDamage=5\nROF=20\nRange=5\nWarhead=AP\nReport=ToolSound\n\
        [ToolE]\nDamage=9\nROF=20\nRange=5\nWarhead=AP\nReport=ToolESound\n[AP]\n";
    let rules = yr_rules::Rules::load(&IniFile::parse(RULES), &IniFile::default());
    let sounds = [
        "GunSound",
        "GunESound",
        "SideSound",
        "ToolSound",
        "ToolESound",
    ];
    let named: String = sounds.map(|s| format!("[{s}]\nSounds=shot\n")).concat();
    let shot = |mode, secondary, elite| Event::Fired {
        follow_up: false,
        secondary,
        elite,
        shooter: 1,
        target: 1,
        mode,
    };
    let window = |elite| Event::GarrisonFired {
        building: 1,
        shooter: 2,
        slot: 0,
        kind: 1,
        elite,
        target: 1,
    };
    for (event, expected) in [
        (shot(None, false, false), "GunSound"),
        (shot(None, false, true), "GunESound"),
        // Neither slot has an elite name.
        (shot(None, true, true), "SideSound"),
        (shot(Some(0), false, true), "GunSound"),
        (shot(Some(2), false, false), "ToolSound"),
        (shot(Some(2), false, true), "ToolESound"),
        (window(false), "GunSound"),
        (window(true), "ToolESound"),
    ] {
        let mut session = drive_session("VAN");
        session.kinds.push("GI".into());
        for (kind, id) in [(0, "VAN"), (1, "GI")] {
            let t = rules.techno(id).unwrap();
            (session.particle_sources.muzzles).register(kind, t, &rules, &IniFile::default());
        }
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), RULES.into()),
            ("SOUNDMD.INI".into(), named.clone().into()),
            ("shot.wav".into(), constant(2000)),
        ]);
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        scene.set_volumes([0, 10, 0]);
        scene.update(&session, &[]);
        scene.update(&session, &[event]);
        let (_, cues) = peaks(&dir, scene);
        let heard: Vec<_> = (sounds.into_iter())
            .filter(|s| cues.contains(&format!("\tEffect\t{s}\tshot")))
            .collect();
        assert_eq!(heard, [expected], "{event:?}");
    }
}

#[test]
fn a_gattling_plays_the_report_of_the_stage_that_fired() {
    use yr_sim::{terrain::Loco, Fix, WeaponSpec};
    // Three ticks a stage, one shot a tick, and an elite name for stage 3.
    const RULES: &str = "[General]\nVeteranRatio=3.0\nVeteranCap=2\n[VehicleTypes]\n0=VAN\n\
        [VAN]\nCost=100\nPrimary=G1\nIsGattling=yes\nWeaponCount=6\nWeaponStages=3\n\
        Weapon1=G1\nWeapon2=A1\nWeapon3=G2\nWeapon4=A2\nWeapon5=G3\nWeapon6=A3\n\
        EliteWeapon5=E3\nStage1=3\nStage2=6\nStage3=9\nRateUp=1\nRateDown=1\n\
        [G1]\nDamage=1\nROF=1\nRange=5\nProjectile=Low\nWarhead=AP\nReport=Low1\n\
        [G2]\nDamage=1\nROF=1\nRange=5\nProjectile=Low\nWarhead=AP\nReport=Low2\n\
        [G3]\nDamage=1\nROF=1\nRange=5\nProjectile=Low\nWarhead=AP\nReport=Low3\n\
        [E3]\nDamage=1\nROF=1\nRange=5\nProjectile=Low\nWarhead=AP\nReport=Best3\n\
        [A1]\nDamage=1\nROF=1\nRange=5\nProjectile=High\nWarhead=AP\nReport=High1\n\
        [A2]\nDamage=1\nROF=1\nRange=5\nProjectile=High\nWarhead=AP\nReport=High2\n\
        [A3]\nDamage=1\nROF=1\nRange=5\nProjectile=High\nWarhead=AP\nReport=High3\n\
        [Low]\nInviso=yes\n[High]\nInviso=yes\nAA=yes\nAG=no\n[AP]\nBullets=yes\n";
    let rules = yr_rules::Rules::load(&IniFile::parse(RULES), &IniFile::default());
    for (loco, names) in [
        (Loco::Track, ["Low1", "Low2", "Low3"]),
        (Loco::Fly, ["High1", "High2", "High3"]),
    ] {
        let mut session = drive_session("VAN");
        let kinds = ["VAN".to_string()];
        session.sim.configure_target_rules(&kinds, &rules);
        session.sim.configure_gattlings(&kinds, &rules);
        let t = rules.techno("VAN").unwrap();
        (session.particle_sources.muzzles).register(0, t, &rules, &IniFile::default());
        let named: String = (["Best3"].iter().chain(&names))
            .map(|s| format!("[{s}]\nSounds=shot\n"))
            .collect();
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), RULES.into()),
            ("SOUNDMD.INI".into(), named.into()),
            ("shot.wav".into(), constant(2000)),
        ]);
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        let spawn = |x, loco, weapon| Command::Spawn {
            kind: 0,
            x: Fix::from_int(x),
            y: Fix::from_int(1),
            loco,
            speed: Fix::ZERO,
            hp: 1_000,
            armor: 0,
            weapon,
        };
        let id = session.sim.next_id_peek();
        session.sim.step(&[
            spawn(4, Loco::Track, WeaponSpec::trigger(&rules, "G1")),
            spawn(6, loco, None),
        ]);
        session.sim.drain_events();
        scene.update(&session, &[]);
        let attack = Command::Attack { id, target: id + 1 };
        for tick in 0..9 {
            let order = std::slice::from_ref(&attack);
            session.sim.step(if tick == 0 { order } else { &[] });
            let events = session.sim.drain_events();
            scene.update(&session, &events);
        }
        let (_, cues) = peaks(&dir, scene);
        let heard: Vec<_> = (cues.lines())
            .filter_map(|line| line.split("\tEffect\t").nth(1)?.split('\t').next())
            .collect();
        let expected: Vec<_> = names.iter().flat_map(|name| [*name; 3]).collect();
        assert_eq!(heard, expected, "{cues}");
        // The same slot names the elite weapon once the shot is an elite one.
        let gun = |elite| Gun {
            mode: Some(4),
            secondary: false,
            elite,
        };
        let muzzles = &session.particle_sources.muzzles;
        assert_eq!(muzzles.elite_weapon(0, gun(true)), Some("E3"));
        assert_eq!(muzzles.elite_weapon(0, gun(false)), None);
    }
}

#[test]
fn a_gattling_cannon_plays_the_report_of_the_stage_that_fired() {
    use yr_sim::{terrain::Loco, Fix, Role, TerrainGrid};
    // Three ticks a stage and one shot a tick, on the ground and in the air.
    const RULES: &str = "[BuildingTypes]\n0=Cannon\n1=Plant\n\
        [Cannon]\nPowered=yes\nIsGattling=yes\nWeaponCount=6\nWeaponStages=3\n\
        Weapon1=G1\nWeapon2=A1\nWeapon3=G2\nWeapon4=A2\nWeapon5=G3\nWeapon6=A3\n\
        Stage1=3\nStage2=6\nStage3=9\nRateUp=1\nRateDown=1\n\
        [Plant]\n\
        [G1]\nDamage=1\nROF=1\nRange=6\nProjectile=Low\nWarhead=AP\nReport=Low1\n\
        [G2]\nDamage=1\nROF=1\nRange=6\nProjectile=Low\nWarhead=AP\nReport=Low2\n\
        [G3]\nDamage=1\nROF=1\nRange=6\nProjectile=Low\nWarhead=AP\nReport=Low3\n\
        [A1]\nDamage=1\nROF=1\nRange=9\nProjectile=High\nWarhead=AP\nReport=High1\n\
        [A2]\nDamage=1\nROF=1\nRange=9\nProjectile=High\nWarhead=AP\nReport=High2\n\
        [A3]\nDamage=1\nROF=1\nRange=9\nProjectile=High\nWarhead=AP\nReport=High3\n\
        [Low]\nInviso=yes\n[High]\nInviso=yes\nAA=yes\nAG=no\n[AP]\nBullets=yes\n";
    let rules = yr_rules::Rules::load(&IniFile::parse(RULES), &IniFile::default());
    for (loco, names) in [
        (Loco::Track, ["Low1", "Low2", "Low3"]),
        (Loco::Fly, ["High1", "High2", "High3"]),
    ] {
        let mut session = drive_session("Cannon");
        session.kinds = ["Cannon", "Plant", "Target"].map(str::to_owned).to_vec();
        session.sim.set_terrain(TerrainGrid::new(0, 0, 32, 32));
        let kinds: Vec<String> = session.kinds.clone();
        session.sim.configure_target_rules(&kinds, &rules);
        session.sim.configure_minimum_ranges(&kinds, &rules);
        session.sim.configure_bursts(&kinds, &rules);
        session.sim.configure_defences(&kinds, &rules);
        session.sim.configure_gattlings(&kinds, &rules);
        session.sim.configure_defence_gattlings(&kinds, &rules);
        let t = rules.techno("Cannon").unwrap();
        (session.particle_sources.muzzles).register(0, t, &rules, &IniFile::default());
        let named: String = (names.iter())
            .map(|s| format!("[{s}]\nSounds=shot\n"))
            .collect();
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), RULES.into()),
            ("SOUNDMD.INI".into(), named.into()),
            ("shot.wav".into(), constant(2000)),
        ]);
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        let site = |kind, x, power| Command::PlaceBuilding {
            kind,
            x,
            y: 8,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power,
            owner: yr_sim::OWNER_PLAYER,
            role: Role::Combat,
        };
        session.sim.step(&[site(0, 8, -50), site(1, 2, 50)]);
        let target = session.sim.next_id_peek();
        session.sim.step(&[Command::Spawn {
            kind: 2,
            x: Fix::from_int(14),
            y: Fix::from_int(9),
            loco,
            speed: Fix::ZERO,
            hp: 1_000,
            armor: 0,
            weapon: None,
        }]);
        session.sim.drain_events();
        scene.update(&session, &[]);
        for tick in 0..9 {
            let activate = [Command::AssignOwner {
                id: target,
                owner: OWNER_ENEMY,
            }];
            session.sim.step(if tick == 0 { &activate } else { &[] });
            let events = session.sim.drain_events();
            scene.update(&session, &events);
        }
        let (_, cues) = peaks(&dir, scene);
        let heard: Vec<_> = (cues.lines())
            .filter_map(|line| line.split("\tEffect\t").nth(1)?.split('\t').next())
            .collect();
        let expected: Vec<_> = names.iter().flat_map(|name| [*name; 3]).collect();
        assert_eq!(heard, expected, "{cues}");
    }
}

#[test]
fn wind_up_plays_special_anim_report_once_with_damaged_variant_sight_and_pan() {
    use yr_sim::{terrain::Loco, Fix, Role, TerrainGrid};
    const RULES: &str = "[BuildingTypes]\n0=Tower\n1=Plant\n\
        [VehicleTypes]\n0=Target\n\
        [Tower]\nPrimary=Beam\nPowered=yes\n\
        [Plant]\n\
        [Target]\nPrimary=Beam\n\
        [Beam]\nDamage=100\nROF=45\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsLaser=yes\nReport=ShotCue\n\
        [BeamP]\nInviso=yes\n\
        [BeamWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";
    const ART: &str = "[Tower]\nIsAnimDelayedFire=yes\nDelayedFireDelay=5\n\
        SpecialAnim=Charge\nSpecialAnimDamaged=ChargeD\n\
        [Charge]\nReport=PowerUpNormal\n\
        [ChargeD]\nReport=PowerUpDamaged\n";
    let rules_ini = IniFile::parse(RULES);
    let art_ini = IniFile::parse(ART);
    let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
    for (damaged_case, expected_cue, screen_x) in [
        (false, "PowerUpNormal", 0.0),
        (true, "PowerUpDamaged", 1344.0),
    ] {
        let tower_owner = if damaged_case {
            OWNER_ENEMY
        } else {
            yr_sim::OWNER_PLAYER
        };
        let target_owner = if damaged_case {
            yr_sim::OWNER_PLAYER
        } else {
            OWNER_ENEMY
        };
        let mut session = drive_session("Tower");
        session.kinds = ["Tower", "Plant", "Target"].map(str::to_owned).to_vec();
        session.sim.set_terrain(TerrainGrid::new(0, 0, 32, 32));
        let kinds = session.kinds.clone();
        session.sim.configure_target_rules(&kinds, &rules);
        session.sim.configure_defences(&kinds, &rules);
        session.sim.configure_defence_wind_ups(&kinds, &rules);
        session.particle_sources.register_wind_up_report(
            0,
            rules.techno("Tower").unwrap(),
            &art_ini,
        );
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), RULES.into()),
            (
                "SOUNDMD.INI".into(),
                b"[PowerUpNormal]\nSounds=shot\n[PowerUpDamaged]\nSounds=shot\n[ShotCue]\nSounds=shot\n"
                    .to_vec(),
            ),
            ("shot.wav".into(), constant(2000)),
        ]);
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        scene.set_volumes([0, 10, 0]);
        let tower_id = session.sim.next_id_peek();
        session.sim.step(&[
            Command::PlaceBuilding {
                kind: 0,
                x: 8,
                y: 8,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: -50,
                owner: tower_owner,
                role: Role::Combat,
            },
            Command::PlaceBuilding {
                kind: 1,
                x: 2,
                y: 2,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: 200,
                owner: tower_owner,
                role: Role::Combat,
            },
        ]);
        if damaged_case {
            // Damage the enemy tower to half health with one player hit, then remove the attacker.
            let attacker = session.sim.next_id_peek();
            let hit = yr_sim::WeaponSpec {
                source: None,
                damage: 250,
                rof_ticks: 100,
                range: Fix::from_int(6),
                projectile_speed: Fix::ZERO,
                verses: [yr_rules::Decimal::ONE; yr_sim::combat::ARMOR_COUNT],
            };
            session.sim.step(&[
                Command::Spawn {
                    kind: 2,
                    x: Fix::from_int(12),
                    y: Fix::from_int(9),
                    loco: Loco::Track,
                    speed: Fix::ZERO,
                    hp: 100,
                    armor: 0,
                    weapon: Some(hit),
                },
                Command::AssignOwner {
                    id: attacker,
                    owner: yr_sim::OWNER_PLAYER,
                },
                Command::Attack {
                    id: attacker,
                    target: tower_id,
                },
            ]);
            session.sim.step(&[Command::Destroy { id: attacker }]);
            assert_eq!(session.sim.buildings()[0].hp, 250);
        }
        session.sim.drain_events();
        let pan = |_: u32, _: Option<u8>| field_balance(screen_x);
        scene.update_with_pan(&session, &[], pan);
        let target = session.sim.next_id_peek();
        let spawn = [
            Command::Spawn {
                kind: 2,
                x: Fix::from_int(14),
                y: Fix::from_int(9),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 1000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: target,
                owner: target_owner,
            },
        ];
        for tick in 0..=5 {
            session.sim.step(if tick == 0 { &spawn } else { &[] });
            let events = session.sim.drain_events();
            scene.update_with_pan(&session, &events, pan);
        }
        let (levels, cues) = peaks(&dir, scene);
        let heard: Vec<_> = cues
            .lines()
            .filter_map(|line| line.split("\tEffect\t").nth(1)?.split('\t').next())
            .collect();
        assert_eq!(heard, [expected_cue, "ShotCue"], "{cues}");
        let expected_levels = if screen_x == 0.0 {
            [1000, 220]
        } else {
            [220, 1000]
        };
        assert_levels(levels, expected_levels);
    }

    // A winding-up building hidden in shroud plays no wind-up report.
    let mut session = drive_session("Tower");
    session.kinds = ["Tower", "Plant", "Target"].map(str::to_owned).to_vec();
    session.sim.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    session.sim.enable_exploration(vec![0, 0, 0]);
    let kinds = session.kinds.clone();
    session.sim.configure_target_rules(&kinds, &rules);
    session.sim.configure_defences(&kinds, &rules);
    session.sim.configure_defence_wind_ups(&kinds, &rules);
    session
        .particle_sources
        .register_wind_up_report(0, rules.techno("Tower").unwrap(), &art_ini);
    let fs = AssetFs::from_files(vec![
        ("RULESMD.INI".into(), RULES.into()),
        (
            "SOUNDMD.INI".into(),
            b"[PowerUpNormal]\nSounds=shot\n[ShotCue]\nSounds=shot\n".to_vec(),
        ),
        ("shot.wav".into(), constant(2000)),
    ]);
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        SoundBank::new(fs, "", Side::Allied),
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    let hidden_tower = session.sim.next_id_peek();
    session.sim.step(&[
        Command::PlaceBuilding {
            kind: 0,
            x: 20,
            y: 20,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power: -50,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: 1,
            x: 25,
            y: 20,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power: 200,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
    ]);
    session.sim.drain_events();
    scene.update(&session, &[]);
    scene.update(
        &session,
        &[Event::DefenceWindUp {
            shooter: hidden_tower,
            target: 1,
        }],
    );
    let (_, cues) = peaks(&dir, scene);
    assert!(
        !cues.contains("PowerUpNormal"),
        "hidden building stays silent: {cues}"
    );
}

/// What the player hears of `events` in `session`, as the cue log.
fn heard(session: &Session, events: &[Event]) -> String {
    let dir = CaptureDir::new();
    let output = Output::Capture(Recorder::new(&dir.0).unwrap());
    let mut scene = AudioScene::for_match(gun_bank(), session, output);
    scene.set_volumes([0, 10, 0]);
    scene.update_with_pan(session, events, |_, _| field_balance(0.0));
    peaks(&dir, scene).1
}

#[test]
fn a_hidden_submarine_is_not_heard_firing_and_diving_is_heard_in_sight() {
    use yr_sim::{terrain::Loco, Fix};
    let rules = yr_rules::Rules::load(
        &IniFile::parse(
            "[General]\nCloakDelay=.001\nCloakingStages=1\n[VehicleTypes]\n0=Shooter\n\
             [Shooter]\nUnderwater=yes\nCloakable=yes\n",
        ),
        &IniFile::default(),
    );
    let mut session = drive_session("Shooter");
    let mut sea = yr_sim::TerrainGrid::new(0, 0, 40, 40);
    for (x, y) in (0..40).flat_map(|y| (0..40).map(move |x| (x, y))) {
        sea.cell_mut(x, y).unwrap().ground = yr_sim::terrain::Ground::Water;
    }
    session.sim.set_terrain(sea);
    session.sim.configure_diving(&session.kinds, &rules);
    let enemy = session.sim.next_id_peek();
    let at = (Fix::from_int(30), Fix::from_int(30));
    session.sim.step(&[
        Command::Spawn {
            kind: 0,
            x: at.0,
            y: at.1,
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: enemy,
            owner: OWNER_ENEMY,
        },
    ]);
    for _ in 0..5 {
        session.sim.step(&[]);
    }
    session.sim.drain_events();
    assert!(session.sim.submerged(enemy) && session.sim.submerged(1));

    let shot = |shooter| Event::Fired {
        follow_up: false,
        elite: false,
        secondary: false,
        shooter,
        target: 1,
        mode: None,
    };
    assert!(!heard(&session, &[shot(enemy)]).contains("ShotA"));
    // Its owner keeps hearing it.
    assert!(heard(&session, &[shot(1)]).contains("ShotA"));

    let (x, y) = at;
    for turn in [
        Event::Submerging { id: enemy, x, y },
        Event::Surfacing { id: enemy, x, y },
    ] {
        assert!(heard(&session, std::slice::from_ref(&turn)).contains("Bubble"));
    }
    // Not on ground that the player does not see.
    session.sim.enable_exploration(vec![2; session.kinds.len()]);
    session.sim.step(&[]);
    session.sim.drain_events();
    let turn = Event::Surfacing { id: enemy, x, y };
    assert!(!heard(&session, &[turn]).contains("Bubble"));
}
