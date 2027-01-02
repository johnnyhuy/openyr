use super::*;
use crate::retail_support::install_dir;
use std::collections::BTreeSet;
use yr_sim::terrain::Loco;
use yr_sim::{Command, Fix, Sim, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};

const REMAP: [u8; 3] = [70, 130, 240];

const TANK_RULES: &str = "\
[VehicleTypes]\n0=TANK\n[TANK]\nStrength=100\nTurretCount=4\nIsChargeTurret=yes\n";
const TANK_ART: &str = "[TANK]\nVoxel=yes\n";

fn box_vxl(min: [f32; 3], max: [f32; 3], size: [u8; 3], colour: u8) -> Vec<u8> {
    let columns = usize::from(size[0]) * usize::from(size[1]);
    let (mut starts, mut ends, mut spans) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..columns {
        starts.extend((spans.len() as i32).to_le_bytes());
        spans.extend([0, size[2]]);
        for _ in 0..size[2] {
            spans.extend([colour, 0]);
        }
        spans.push(size[2]);
        ends.extend(((spans.len() - 1) as i32).to_le_bytes());
    }
    let mut body = starts;
    body.extend(ends);
    body.extend(spans);
    let mut bytes = b"Voxel Animation\0".to_vec();
    for v in [1u32, 1, 1, body.len() as u32] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend([16, 31]);
    bytes.extend([0; 768]);
    bytes.extend(b"turret\0\0\0\0\0\0\0\0\0\0");
    bytes.extend([0; 12]);
    bytes.extend(body);
    for v in [0u32, (columns * 4) as u32, (columns * 8) as u32] {
        bytes.extend(v.to_le_bytes());
    }
    for v in [
        1f32, 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., min[0], min[1], min[2], max[0],
        max[1], max[2],
    ] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend(size);
    bytes.push(4);
    assert!(yr_formats::VxlFile::parse(&bytes).is_ok());
    bytes
}

fn bar_vxl(x_start: f32, length: u8, z: f32, colour: u8) -> Vec<u8> {
    box_vxl(
        [x_start, -1.5, z],
        [x_start + f32::from(length), 1.5, z + 3.],
        [length, 3, 3],
        colour,
    )
}

fn bank_with(rules: &str, art: &str, files: Vec<(&str, Vec<u8>)>) -> SpriteBank {
    let rules_ini = IniFile::parse(rules);
    let art_ini = IniFile::parse(art);
    let mut palette = vec![0u8; 768];
    for i in 16..=31 {
        palette[i * 3] = 63 - 3 * (i - 16) as u8;
    }
    palette[42 * 3..42 * 3 + 3].copy_from_slice(&[20, 40, 50]);
    palette[50 * 3..50 * 3 + 3].copy_from_slice(&[55, 55, 10]);
    palette[51 * 3..51 * 3 + 3].copy_from_slice(&[35, 35, 10]);
    let rules = Rules::load(&rules_ini, &art_ini);
    let charge_art = charge::ChargeArt::load(&rules, &rules_ini, &|| false).unwrap();
    let passenger_art = passenger::PassengerArt::load(&rules, &rules_ini, &|| false).unwrap();
    SpriteBank {
        vfs: AssetFs::from_files(
            files
                .into_iter()
                .map(|(name, data)| (name.to_string(), data))
                .collect(),
        ),
        rules,
        rules_ini,
        art_ini,
        theater: Theater::Temperate,
        lights: Default::default(),
        houses: Default::default(),
        unit_pal: Palette::parse(&palette).unwrap(),
        ground_pal: Palette::parse(&palette).unwrap(),
        infantry: Default::default(),
        passenger_art,
        charge_art,
        cache: Default::default(),
        voxels: Default::default(),
        buildings: Default::default(),
        building_order: Default::default(),
        wall_files: Default::default(),
        map_structures: Default::default(),
        map_unit_kinds: Default::default(),
        layers: Default::default(),
        turrets: Default::default(),
        effects: Default::default(),
        projectiles: Default::default(),
    }
}

type Shot = (u32, u32, i32, i32, Vec<u8>);

fn signature(bank: &mut SpriteBank, look: UnitAppearance<'_>, facing: u8, remap: [u8; 3]) -> Shot {
    let sprite = bank
        .get_unit_in_cell(look, facing, remap, Default::default(), 0, None)
        .unwrap();
    (
        sprite.w,
        sprite.h,
        sprite.ax,
        sprite.ay,
        sprite.rgba.clone(),
    )
}

fn render(bank: &mut SpriteBank, kind: &str, charge: Option<ChargeReload>, facing: u8) -> Shot {
    signature(
        bank,
        UnitAppearance {
            kind,
            empty_rack: false,
            passenger: None,
            tilt: [0; 2],
            shadow_tilt: [0; 2],
            turret: None,
            charge,
        },
        facing,
        REMAP,
    )
}

fn opaque_count(sprite: &Shot) -> usize {
    sprite
        .4
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] != 0 && p[3] != SHADOW_ALPHA)
        .count()
}

fn shadow(sprite: &Shot) -> Vec<(u32, u32)> {
    sprite
        .4
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, p)| p[3] == SHADOW_ALPHA)
        .map(|(i, _)| ((i as u32) % sprite.0, (i as u32) / sprite.0))
        .collect()
}

fn tank_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("TANK.VXL", bar_vxl(-6., 12, 0., 16)),
        ("TANKTUR.VXL", bar_vxl(0., 4, 4., 17)),
        ("TANKTUR1.VXL", bar_vxl(0., 7, 4., 18)),
        ("TANKTUR2.VXL", bar_vxl(0., 10, 4., 19)),
        ("TANKTUR3.VXL", bar_vxl(0., 13, 4., 20)),
    ]
}

#[test]
fn charge_turret_steps_through_numbered_models_in_reverse_over_its_reload() {
    let mut bank = bank_with(TANK_RULES, TANK_ART, tank_files());
    let state = |left| Some(ChargeReload { left, reload: 100 });
    for (left, step) in [
        (100, 3),
        (99, 3),
        (76, 3),
        (75, 2),
        (51, 2),
        (50, 1),
        (26, 1),
        (25, 0),
        (1, 0),
        (0, 0),
    ] {
        assert_eq!(
            bank.charge_art.variant("TANK", state(left)),
            Some(step),
            "{left}"
        );
    }
    assert_eq!(bank.charge_art.variant("tank", state(100)), Some(3));
    assert_eq!(bank.charge_art.variant("TANK", None), Some(0));
    assert_eq!(
        bank.charge_art.variant(
            "TANK",
            Some(ChargeReload {
                left: 50,
                reload: 0
            })
        ),
        Some(0)
    );

    let plain = render(&mut bank, "TANK", None, 64);
    let steps: Vec<_> = [100, 75, 50, 25]
        .into_iter()
        .map(|left| render(&mut bank, "TANK", state(left), 64))
        .collect();
    for i in 0..steps.len() - 1 {
        assert_ne!(steps[i], plain, "step {i} must differ from ready");
        for j in i + 1..steps.len() {
            assert_ne!(steps[i], steps[j], "steps {i} and {j}");
        }
    }
    assert_eq!(steps[3], plain, "the fourth step is the plain model");
    assert_eq!(render(&mut bank, "TANK", state(0), 64), plain);
    assert_eq!(render(&mut bank, "TANK", state(99), 64), steps[0]);
    assert_eq!(render(&mut bank, "TANK", state(76), 64), steps[0]);
    assert_eq!(render(&mut bank, "TANK", state(51), 64), steps[1]);
}

#[test]
fn charge_turret_spreads_steps_when_the_reload_does_not_divide_by_four() {
    let mut bank = bank_with(TANK_RULES, TANK_ART, tank_files());
    let steps = |reload| {
        (1..=reload)
            .rev()
            .map(|left| {
                bank.charge_art
                    .variant("TANK", Some(ChargeReload { left, reload }))
                    .unwrap()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        steps(10),
        [3, 3, 3, 2, 2, 1, 1, 1, 0, 0],
        "ten ticks split 3, 2, 3, 2"
    );
    assert_eq!(steps(13), [3, 3, 3, 3, 2, 2, 2, 1, 1, 1, 0, 0, 0]);
    let plain = render(&mut bank, "TANK", None, 64);
    let shots: Vec<_> = [10, 7, 5, 2]
        .into_iter()
        .map(|left| {
            render(
                &mut bank,
                "TANK",
                Some(ChargeReload { left, reload: 10 }),
                64,
            )
        })
        .collect();
    for i in 0..shots.len() - 1 {
        assert_ne!(shots[i], plain, "step {i}");
        for j in i + 1..shots.len() {
            assert_ne!(shots[i], shots[j], "steps {i} and {j}");
        }
    }
    assert_eq!(shots[3], plain);
}

#[test]
fn charge_turret_shot_last_tick_before_first_and_promotion_choose_a_model() {
    let mut bank = bank_with(TANK_RULES, TANK_ART, tank_files());
    let plain = render(&mut bank, "TANK", None, 64);
    let shot = render(
        &mut bank,
        "TANK",
        Some(ChargeReload {
            left: 100,
            reload: 100,
        }),
        64,
    );
    assert_ne!(shot, plain, "the shot tick shows the last numbered model");
    let last = render(
        &mut bank,
        "TANK",
        Some(ChargeReload {
            left: 1,
            reload: 100,
        }),
        64,
    );
    assert_eq!(last, plain, "the last tick returns to the ready model");
    let before = render(
        &mut bank,
        "TANK",
        Some(ChargeReload {
            left: 0,
            reload: 100,
        }),
        64,
    );
    assert_eq!(before, plain, "before the first shot the ready model shows");

    // A promotion can shorten the current reload below the shot's wait.
    let promoted = |left| Some(ChargeReload { left, reload: 60 });
    assert_eq!(bank.charge_art.variant("TANK", promoted(100)), Some(3));
    assert_eq!(bank.charge_art.variant("TANK", promoted(60)), Some(3));
    assert_eq!(bank.charge_art.variant("TANK", promoted(45)), Some(2));
    assert_eq!(bank.charge_art.variant("TANK", promoted(1)), Some(0));
    let held = render(&mut bank, "TANK", promoted(100), 64);
    assert_eq!(held, render(&mut bank, "TANK", promoted(60), 64));
}

#[test]
fn charge_turret_keys_apply_to_any_type_and_leave_gunners_and_other_units_alone() {
    const RULES: &str = "\
[VehicleTypes]\n0=BOLT\n1=FV\n2=PLAIN\n[InfantryTypes]\n0=E1\n1=TECH\n\
[BOLT]\nStrength=100\nTurretCount=3\nIsChargeTurret=yes\n\
[FV]\nStrength=100\nGunner=yes\nTurretCount=4\nNormalTurretIndex=0\n\
RepairTurretIndex=2\nRepairTurretWeapon=1\n\
[PLAIN]\nStrength=100\nTurretCount=4\n\
[E1]\nStrength=100\nIFVMode=1\n[TECH]\nStrength=100\nIFVMode=2\n";
    const ART: &str = "[BOLT]\nVoxel=yes\n[FV]\nVoxel=yes\n[PLAIN]\nVoxel=yes\n";
    let files = vec![
        ("BOLT.VXL", bar_vxl(-6., 12, 0., 16)),
        ("BOLTTUR.VXL", bar_vxl(0., 4, 4., 17)),
        ("BOLTTUR1.VXL", bar_vxl(0., 7, 4., 18)),
        ("BOLTTUR2.VXL", bar_vxl(0., 10, 4., 19)),
        ("FV.VXL", bar_vxl(-6., 12, 0., 16)),
        ("FVTUR.VXL", bar_vxl(0., 4, 4., 17)),
        ("FVTUR1.VXL", bar_vxl(0., 7, 4., 18)),
        ("FVTUR2.VXL", bar_vxl(0., 10, 4., 19)),
        ("PLAIN.VXL", bar_vxl(-6., 12, 0., 16)),
        ("PLAINTUR.VXL", bar_vxl(0., 4, 4., 17)),
        ("PLAINTUR1.VXL", bar_vxl(0., 7, 4., 18)),
        ("PLAINTUR2.VXL", bar_vxl(0., 10, 4., 19)),
        ("PLAINTUR3.VXL", bar_vxl(0., 13, 4., 20)),
    ];
    let mut bank = bank_with(RULES, ART, files);
    let state = |left, reload| Some(ChargeReload { left, reload });
    assert_eq!(bank.charge_art.variant("BOLT", state(30, 30)), Some(2));
    assert_eq!(bank.charge_art.variant("BOLT", state(15, 30)), Some(1));
    assert_eq!(bank.charge_art.variant("BOLT", state(1, 30)), Some(0));
    let bolt_plain = render(&mut bank, "BOLT", None, 64);
    let bolts: Vec<_> = [30, 15, 1]
        .into_iter()
        .map(|left| render(&mut bank, "BOLT", state(left, 30), 64))
        .collect();
    assert_ne!(bolts[0], bolts[1]);
    assert_ne!(bolts[0], bolt_plain);
    assert_ne!(bolts[1], bolt_plain);
    assert_eq!(bolts[2], bolt_plain);

    assert_eq!(bank.charge_art.variant("FV", state(30, 60)), None);
    assert_eq!(bank.passenger_art.variant("FV", Some("E1")), 2);
    let look = |passenger, charge| UnitAppearance {
        kind: "FV",
        empty_rack: false,
        passenger,
        tilt: [0; 2],
        shadow_tilt: [0; 2],
        turret: None,
        charge,
    };
    let empty = signature(&mut bank, look(None, None), 64, REMAP);
    assert_eq!(signed(&mut bank, look(None, state(30, 60)), 64), empty);
    let e1 = signed(&mut bank, look(Some("E1"), None), 64);
    assert_eq!(signed(&mut bank, look(Some("E1"), state(30, 60)), 64), e1);
    assert_ne!(e1, empty);

    assert_eq!(bank.charge_art.variant("PLAIN", state(50, 100)), None);
    let plain_ready = render(&mut bank, "PLAIN", None, 64);
    assert_eq!(render(&mut bank, "PLAIN", state(50, 100), 64), plain_ready);
}

fn signed(bank: &mut SpriteBank, look: UnitAppearance<'_>, facing: u8) -> Shot {
    signature(bank, look, facing, REMAP)
}

#[test]
fn charge_turret_missing_or_hostile_count_falls_back_to_plain_art() {
    const RULES: &str = "\
[VehicleTypes]\n0=HOLE\n1=NEG\n2=ZERO\n3=HUGE\n4=ONE\n\
[HOLE]\nStrength=100\nTurretCount=4\nIsChargeTurret=yes\n\
[NEG]\nStrength=100\nTurretCount=-2\nIsChargeTurret=yes\n\
[ZERO]\nStrength=100\nTurretCount=0\nIsChargeTurret=yes\n\
[HUGE]\nStrength=100\nTurretCount=4000\nIsChargeTurret=yes\n\
[ONE]\nStrength=100\nTurretCount=1\nIsChargeTurret=yes\n";
    const ART: &str = "\
[HOLE]\nVoxel=yes\n[NEG]\nVoxel=yes\n[ZERO]\nVoxel=yes\n\
[HUGE]\nVoxel=yes\n[ONE]\nVoxel=yes\n";
    let files = vec![
        ("HOLE.VXL", bar_vxl(-6., 12, 0., 16)),
        ("HOLETUR.VXL", bar_vxl(0., 4, 4., 17)),
        ("HOLETUR1.VXL", bar_vxl(0., 7, 4., 18)),
        ("HOLETUR3.VXL", bar_vxl(0., 13, 4., 20)),
        ("NEG.VXL", bar_vxl(-6., 12, 0., 16)),
        ("NEGTUR.VXL", bar_vxl(0., 4, 4., 17)),
        ("ZERO.VXL", bar_vxl(-6., 12, 0., 16)),
        ("ZEROTUR.VXL", bar_vxl(0., 4, 4., 17)),
        ("HUGE.VXL", bar_vxl(-6., 12, 0., 16)),
        ("HUGETUR.VXL", bar_vxl(0., 4, 4., 17)),
        ("ONE.VXL", bar_vxl(-6., 12, 0., 16)),
        ("ONETUR.VXL", bar_vxl(0., 4, 4., 17)),
    ];
    let mut bank = bank_with(RULES, ART, files);
    let plain = render(&mut bank, "HOLE", None, 64);
    let step1 = render(
        &mut bank,
        "HOLE",
        Some(ChargeReload {
            left: 50,
            reload: 100,
        }),
        64,
    );
    assert_ne!(step1, plain);
    let missing = render(
        &mut bank,
        "HOLE",
        Some(ChargeReload {
            left: 75,
            reload: 100,
        }),
        64,
    );
    assert_eq!(
        missing, plain,
        "missing numbered file uses the plain turret"
    );
    let step3 = render(
        &mut bank,
        "HOLE",
        Some(ChargeReload {
            left: 100,
            reload: 100,
        }),
        64,
    );
    assert_ne!(step3, plain);

    for id in ["NEG", "ZERO", "HUGE", "ONE"] {
        assert_eq!(
            bank.charge_art.variant(
                id,
                Some(ChargeReload {
                    left: 50,
                    reload: 100
                })
            ),
            None,
            "{id}"
        );
        let plain = render(&mut bank, id, None, 64);
        let charged = render(
            &mut bank,
            id,
            Some(ChargeReload {
                left: 50,
                reload: 100,
            }),
            64,
        );
        assert_eq!(charged, plain, "{id}");
    }
}

#[test]
fn charge_turret_barrels_follow_their_turret_and_shadow_uses_the_same_model() {
    const RULES: &str = "\
[VehicleTypes]\n0=GUN\n[GUN]\nStrength=100\nTurretCount=4\nIsChargeTurret=yes\n";
    const ART: &str = "[GUN]\nVoxel=yes\n";
    let make = |with_plain_barl: bool, with_numbered_barl: bool| {
        let mut files = vec![
            ("GUN.VXL", bar_vxl(-6., 12, 0., 16)),
            ("GUNTUR.VXL", bar_vxl(0., 4, 4., 17)),
            ("GUNTUR1.VXL", bar_vxl(0., 7, 4., 18)),
            ("GUNTUR2.VXL", bar_vxl(0., 10, 4., 19)),
            ("GUNTUR3.VXL", bar_vxl(0., 13, 4., 20)),
        ];
        if with_plain_barl {
            files.push(("GUNBARL.VXL", bar_vxl(6., 4, 4., 42)));
        }
        if with_numbered_barl {
            files.push(("GUNBARL1.VXL", bar_vxl(7., 8, 4., 50)));
        }
        bank_with(RULES, ART, files)
    };
    let mut full = make(true, true);
    let mut plain_barl = make(true, false);
    let mut no_barl = make(false, false);

    let plain = render(&mut full, "GUN", None, 64);
    let plain_barl_shot = render(&mut plain_barl, "GUN", None, 64);
    let plain_bare = render(&mut no_barl, "GUN", None, 64);
    assert_eq!(
        plain, plain_barl_shot,
        "plain turret does not use numbered barrel"
    );
    assert!(opaque_count(&plain) > opaque_count(&plain_bare));

    let step1 = render(
        &mut full,
        "GUN",
        Some(ChargeReload {
            left: 50,
            reload: 100,
        }),
        64,
    );
    let step1_plain_barl = render(
        &mut plain_barl,
        "GUN",
        Some(ChargeReload {
            left: 50,
            reload: 100,
        }),
        64,
    );
    let step1_bare = render(
        &mut no_barl,
        "GUN",
        Some(ChargeReload {
            left: 50,
            reload: 100,
        }),
        64,
    );
    assert_ne!(
        step1, step1_plain_barl,
        "numbered barrel follows its turret"
    );
    assert!(
        opaque_count(&step1) > opaque_count(&step1_plain_barl),
        "the numbered barrel is longer than the plain one"
    );
    assert!(opaque_count(&step1_plain_barl) > opaque_count(&step1_bare));

    let shadows = shadow(&plain);
    assert!(!shadows.is_empty());
    for left in [100, 75, 50, 25] {
        let shot = render(
            &mut full,
            "GUN",
            Some(ChargeReload { left, reload: 100 }),
            64,
        );
        assert_eq!(shadow(&shot), shadows, "shadow at {left}");
    }

    let tilted = signature(
        &mut full,
        UnitAppearance {
            kind: "GUN",
            empty_rack: false,
            passenger: None,
            tilt: [8, 0],
            shadow_tilt: [0; 2],
            turret: None,
            charge: Some(ChargeReload {
                left: 50,
                reload: 100,
            }),
        },
        64,
        REMAP,
    );
    assert_ne!(tilted, step1);
    let red = signature(
        &mut full,
        UnitAppearance {
            kind: "GUN",
            empty_rack: false,
            passenger: None,
            tilt: [0; 2],
            shadow_tilt: [0; 2],
            turret: None,
            charge: Some(ChargeReload {
                left: 50,
                reload: 100,
            }),
        },
        64,
        [220, 30, 30],
    );
    let blue = signature(
        &mut full,
        UnitAppearance {
            kind: "GUN",
            empty_rack: false,
            passenger: None,
            tilt: [0; 2],
            shadow_tilt: [0; 2],
            turret: None,
            charge: Some(ChargeReload {
                left: 50,
                reload: 100,
            }),
        },
        64,
        [30, 80, 230],
    );
    assert_ne!(red, blue);
    assert!(!shadow(&red).is_empty());
}

#[test]
fn charge_turret_reuses_one_model_and_one_picture_per_step() {
    let mut bank = bank_with(TANK_RULES, TANK_ART, tank_files());
    let mut seen = BTreeSet::new();
    for left in (1..=100).rev() {
        let look = ChargeReload { left, reload: 100 };
        let first = render(&mut bank, "TANK", Some(look), 64);
        let again = render(&mut bank, "TANK", Some(look), 64);
        assert_eq!(first, again);
        seen.insert(first);
    }
    assert_eq!(seen.len(), 4);
    assert_eq!(bank.voxels.len(), 4);
    assert_eq!(bank.cache.len(), 4);
    let (models, model_bytes, _) = bank.voxels.stats();
    let (pictures, picture_bytes, _) = bank.cache.stats();
    println!(
        "charge turret keeps {models} models in {model_bytes} retained bytes and {pictures} pictures in {picture_bytes} RGBA capacity bytes"
    );
}

#[test]
fn charge_turret_reload_accessor_step_survives_save_and_older_matches_stay_plain() {
    const RULES: &str = "\
[General]\nVeteranRatio=3.0\nVeteranCap=2\n\
[VehicleTypes]\n0=TANK\n1=Target\n\
[TANK]\nCost=100\nStrength=150\nTurret=yes\nTurretCount=4\nWeaponCount=1\n\
Weapon1=Comet\nEliteWeapon1=SuperComet\nIsChargeTurret=true\n\
[Target]\nCost=100000\nStrength=1000\n\
[Comet]\nDamage=100\nROF=100\nRange=10\nProjectile=LargeCometP\nSpeed=40\n\
Report=PrismTankAttack\nWarhead=CometWH\nIsLaser=true\n\
[SuperComet]\nDamage=150\nROF=100\nRange=10\nProjectile=SuperCometP\nSpeed=10\n\
Report=PrismTankAttack\nWarhead=CometWH\nIsLaser=true\n\
[LargeCometP]\nInviso=yes\nImage=none\n[SuperCometP]\nInviso=yes\nImage=none\n\
[CometWH]\nVerses=100%,100%,100%,75%,50%,50%,200%,200%,200%,100%,100%\n";
    let mut bank = bank_with(RULES, TANK_ART, tank_files());
    let kinds = ["TANK", "Target"].map(str::to_string);
    let spawn = |sim: &mut Sim| {
        let first = sim.next_id_peek();
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(5),
                y: Fix::from_int(5),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 150,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: first,
                owner: OWNER_PLAYER,
            },
            Command::Spawn {
                kind: 1,
                x: Fix::from_int(12),
                y: Fix::from_int(5),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 1000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: first + 1,
                owner: OWNER_ENEMY,
            },
        ]);
    };
    let configure = |rules: &Rules, charge: bool| {
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 40, 24));
        sim.configure_minimum_ranges(&kinds, rules);
        sim.configure_bursts(&kinds, rules);
        sim.configure_target_rules(&kinds, rules);
        sim.configure_veterancy(&kinds, rules);
        sim.configure_blasts(&kinds, rules);
        sim.configure_elite_weapons(&kinds, rules);
        if charge {
            sim.configure_charge_turrets(&kinds, rules);
        }
        sim
    };

    let mut sim = configure(&bank.rules, true);
    spawn(&mut sim);
    for _ in 0..25 {
        sim.step(&[]);
    }
    let tank = sim.units().iter().find(|u| u.kind == 0).unwrap();
    assert_eq!(tank.cooldown, 75);
    assert_eq!(sim.unit_reload(tank), Some(100));
    let saved = sim.save_bytes().unwrap();
    let restored = Sim::from_save_bytes(&saved).unwrap();
    let restored_tank = restored.units().iter().find(|u| u.kind == 0).unwrap();
    assert_eq!(restored_tank.cooldown, 75);
    assert_eq!(restored.unit_reload(restored_tank), Some(100));
    assert_eq!(restored.state_hash(), sim.state_hash());
    let before = render(
        &mut bank,
        "TANK",
        Some(ChargeReload {
            left: tank.cooldown,
            reload: sim.unit_reload(tank).unwrap(),
        }),
        64,
    );
    let after = render(
        &mut bank,
        "TANK",
        Some(ChargeReload {
            left: restored_tank.cooldown,
            reload: restored.unit_reload(restored_tank).unwrap(),
        }),
        64,
    );
    assert_eq!(before, after);
    assert_eq!(
        before,
        render(
            &mut bank,
            "TANK",
            Some(ChargeReload {
                left: 75,
                reload: 100
            }),
            64
        )
    );

    let mut older = configure(&bank.rules, false);
    spawn(&mut older);
    let old_tank = older.units().iter().find(|u| u.kind == 0).unwrap();
    assert_eq!(old_tank.cooldown, 0);
    assert_eq!(older.unit_reload(old_tank), None);
    let old_charged = older.unit_reload(old_tank).map(|reload| ChargeReload {
        left: old_tank.cooldown,
        reload,
    });
    let plain = render(&mut bank, "TANK", None, 64);
    assert_eq!(render(&mut bank, "TANK", old_charged, 64), plain);
}

#[test]
fn retail_prism_tank_uses_four_turret_models_and_no_numbered_barrels() {
    let Some(dir) = install_dir() else {
        return;
    };
    let bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let state = |left| Some(ChargeReload { left, reload: 100 });
    assert_eq!(bank.charge_art.variant("SREF", state(100)), Some(3));
    assert_eq!(bank.charge_art.variant("SREF", state(75)), Some(2));
    assert_eq!(bank.charge_art.variant("SREF", state(50)), Some(1));
    assert_eq!(bank.charge_art.variant("SREF", state(25)), Some(0));
    for name in [
        "SREF.VXL",
        "SREFTUR.VXL",
        "SREFTUR1.VXL",
        "SREFTUR2.VXL",
        "SREFTUR3.VXL",
    ] {
        assert!(bank.vfs.locate(name).is_some(), "{name}");
    }
    for name in [
        "SREFTUR4.VXL",
        "SREFBARL.VXL",
        "SREFBARL1.VXL",
        "SREFBARL2.VXL",
        "SREFBARL3.VXL",
    ] {
        assert!(bank.vfs.locate(name).is_none(), "{name}");
    }
    assert_eq!(bank.charge_art.variant("FV", state(100)), None);
    assert_eq!(bank.charge_art.variant("HTK", state(100)), None);
}
