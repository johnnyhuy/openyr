//! Build, fire, deploy, radiate, heal, crush-check, mind-control, IFV-board
//! and draw ground glow for the Desolator (`DESO`, roster 10) and verify
//! Demolition Truck (`DTRUCK`) radiation in new matches vs older saves
//! (#1853, #1799).
use super::super::*;
use super::{beside, infantry::build_infantry, resume, slot, start, unit, MAP};
use yr_app::{
    effects::EffectScene,
    match_config::{Country, MatchConfig},
    radiation as rad_draw,
    session::{self, MatchRules, SetupMode, StartOptions},
    snapshot,
};
use yr_assets::{AssetFs, Theater};
use yr_render::sprites::{
    screen_octant, InfantryAnimation, SpriteBank, UnitAppearance, SHADOW_ALPHA,
};
use yr_render::{BeamStyle, RenderedMap};
use yr_sim::{
    terrain::Loco, Command, Event, Fix, InfantryPhase, Rank, Role, WeaponSpec, LEPTONS_PER_CELL,
    OWNER_ENEMY, OWNER_PLAYER,
};

#[allow(clippy::too_many_arguments)]
fn spawn_unit(
    s: &mut Session,
    kind_name: &str,
    owner: u8,
    pos: (Fix, Fix),
    loco: Loco,
    hp: i64,
    armor: u8,
    weapon: Option<WeaponSpec>,
) -> u32 {
    let id = s.sim.next_id_peek();
    let kind = s
        .kinds
        .iter()
        .position(|k| k == kind_name)
        .unwrap_or_else(|| panic!("no kind {kind_name}")) as u16;
    s.step(&[
        Command::Spawn {
            kind,
            x: pos.0,
            y: pos.1,
            loco,
            speed: Fix::ZERO,
            hp,
            armor,
            weapon,
        },
        Command::AssignOwner { id, owner },
    ]);
    s.sim.drain_events();
    id
}

fn cell_center(x: i32, y: i32) -> (Fix, Fix) {
    let half = Fix::from_raw(128);
    (Fix::from_int(x) + half, Fix::from_int(y) + half)
}

#[test]
fn retail_desolator_is_trained_by_iraq_fires_beam_deploys_radiates_heals_and_boards_ifv() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Temperate);
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    let art_ini = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&rules_ini, &art_ini);

    // Non-Iraq countries do not receive DESO in roster 10.
    for other in [
        Country::Russia,
        Country::Cuba,
        Country::Libya,
        Country::America,
        Country::Yuri,
    ] {
        let s = start(root, other);
        assert!(
            s.buildables.iter().all(|b| b.id != "DESO"),
            "{other:?} must not offer DESO"
        );
    }

    // Train DESO as Iraq (NAHAND + RADAR, cost 600, no build limit).
    let (mut s, deso, mut audio, capture) =
        build_infantry(root, Country::Iraq, "DESO", "NARADR", false);
    let deso_slot = slot(&s, "DESO");
    assert_eq!(s.buildables[deso_slot].cost, 600);
    assert!(s.buildables[deso_slot]
        .cameo
        .as_ref()
        .is_some_and(|(_, _, rgba)| rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0)));
    audio.select(&s, [deso]);

    // Walk onto clear ground.
    let (mx, my) = beside(&s, deso, 3);
    let move_cmd = Command::Move {
        id: deso,
        x: mx,
        y: my,
    };
    audio.commands(&s, std::slice::from_ref(&move_cmd));
    s.step(&[move_cmd]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    for _ in 0..250 {
        if unit(&s, deso).target.is_none() {
            break;
        }
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }

    // Verify DESO.SHP frames for Deploy (299,15,0), Deployed (298,1,0),
    // DeployedFire (292,7,0) and Undeploy (0,1,1) match source SHP canvases.
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    {
        let shp = yr_formats::ShpFile::parse(fs.read("DESO.SHP").unwrap()).unwrap();
        let half = shp.frames.len() / 2;
        let remap = bank.house_color("Arabs");
        let check_canvas = |sprite: &yr_render::sprites::Sprite, frame: usize, label: &str| {
            let body = shp.decode_frame_canvas(frame).unwrap();
            let shadow = shp.decode_frame_canvas(frame + half).unwrap();
            assert_eq!(body.len() * 4, sprite.rgba.len(), "DESO {label}");
            for (p, &index) in body.iter().enumerate() {
                let alpha = if index != 0 {
                    255
                } else if shadow[p] != 0 {
                    SHADOW_ALPHA
                } else {
                    0
                };
                assert_eq!(sprite.rgba[p * 4 + 3], alpha, "DESO {label} px {p}");
            }
        };
        for phase in 0..15u8 {
            let spr = bank
                .get_animated(
                    "DESO",
                    0,
                    remap,
                    InfantryAnimation {
                        stance: Some(InfantryPhase::Deploying(phase)),
                        moving: false,
                        elapsed: 0,
                        since_shot: None,
                        since_cheer: None,
                    },
                )
                .unwrap();
            check_canvas(spr, 299 + usize::from(phase), "deploy");
        }
        let deployed = bank
            .get_animated(
                "DESO",
                0,
                remap,
                InfantryAnimation {
                    stance: Some(InfantryPhase::Deployed),
                    moving: false,
                    elapsed: 0,
                    since_shot: None,
                    since_cheer: None,
                },
            )
            .unwrap();
        check_canvas(deployed, 298, "deployed");
        for phase in 0..7u64 {
            let fire = bank
                .get_animated(
                    "DESO",
                    0,
                    remap,
                    InfantryAnimation {
                        stance: Some(InfantryPhase::Deployed),
                        moving: false,
                        elapsed: 0,
                        since_shot: Some(phase),
                        since_cheer: None,
                    },
                )
                .unwrap();
            check_canvas(fire, 292 + phase as usize, "deployed_fire");
        }
        for facing in (0..=224u8).step_by(32) {
            let dir_idx = usize::from((8 - screen_octant(facing)) % 8);
            let pack = bank
                .get_animated(
                    "DESO",
                    facing,
                    remap,
                    InfantryAnimation {
                        stance: Some(InfantryPhase::Packing(0)),
                        moving: false,
                        elapsed: 0,
                        since_shot: None,
                        since_cheer: None,
                    },
                )
                .unwrap();
            check_canvas(pack, dir_idx, "undeploy");
        }
    }

    // Primary RadBeamWeapon: 125 dmg vs E2 (none armor), BeamStyle::RadBeam,
    // NUKEDIE melt death (InfDeath=7), and 0 dmg vs ImmuneToRadiation=yes HARV.
    let beam_pos = beside(&s, deso, 3);
    let mut effects = EffectScene::default();
    effects.remember(&s);
    let enemy_e1 = s.sim.next_id_peek();
    let e2_kind = s.kinds.iter().position(|k| k == "E2").unwrap() as u16;
    let attack = Command::Attack {
        id: deso,
        target: enemy_e1,
    };
    audio.commands(&s, std::slice::from_ref(&attack));
    s.step(&[
        Command::Spawn {
            kind: e2_kind,
            x: beam_pos.0,
            y: beam_pos.1,
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 500,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: enemy_e1,
            owner: OWNER_ENEMY,
        },
        attack,
    ]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    effects.update(&s, &events, &mut bank);
    let mut saw_rad_beam = effects
        .beams
        .iter()
        .any(|b| matches!(b.style, BeamStyle::RadBeam { .. }));
    for _ in 0..80 {
        if unit(&s, enemy_e1).hp < 500 {
            break;
        }
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        effects.update(&s, &events, &mut bank);
        if effects
            .beams
            .iter()
            .any(|b| matches!(b.style, BeamStyle::RadBeam { .. }))
        {
            saw_rad_beam = true;
        }
    }
    assert!(saw_rad_beam, "RadBeamWeapon must draw BeamStyle::RadBeam");
    assert_eq!(unit(&s, enemy_e1).hp, 500 - 125);
    s.step(&[Command::Destroy { id: enemy_e1 }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    // Wait out ROF=50, then fire at ImmuneToRadiation=yes HARV -> 0 damage.
    for _ in 0..55 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let harv = s.sim.next_id_peek();
    let harv_kind = s.kinds.iter().position(|k| k == "HARV").unwrap() as u16;
    s.step(&[
        Command::Spawn {
            kind: harv_kind,
            x: beam_pos.0,
            y: beam_pos.1,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: harv,
            owner: OWNER_ENEMY,
        },
        Command::Attack {
            id: deso,
            target: harv,
        },
    ]);
    let mut shot_harv = false;
    for _ in 0..20 {
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        if events
            .iter()
            .any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == deso))
        {
            shot_harv = true;
            break;
        }
        s.step(&[]);
    }
    assert!(shot_harv, "DESO can still fire RadBeamWeapon at HARV");
    assert_eq!(
        unit(&s, harv).hp,
        1000,
        "ImmuneToRadiation=yes HARV takes 0 damage from RadBeamWeapon"
    );
    s.step(&[Command::Destroy { id: harv }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    // Deploy DESO -> pulses RadEruptionWeapon repeatedly every ROF=60,
    // paints ground glow in RadColor, kills E2 with InfDeath=7 without rank,
    // hurts HTNK, spares HARV and buildings, and saves/reloads mid-deploy and deployed.
    for _ in 0..55 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let deso_cell = (
        unit(&s, deso).x.to_int_floor(),
        unit(&s, deso).y.to_int_floor(),
    );
    let deploy_cmd = s.deploy(deso).expect("DESO must deploy");
    s.step(&[deploy_cmd]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert!(matches!(
        unit(&s, deso).infantry_phase(),
        Some(InfantryPhase::Deploying(_))
    ));
    let rad_e2 = spawn_unit(
        &mut s,
        "E2",
        OWNER_ENEMY,
        cell_center(deso_cell.0 + 1, deso_cell.1),
        Loco::Foot,
        100,
        0,
        None,
    );
    let rad_tank = spawn_unit(
        &mut s,
        "HTNK",
        OWNER_ENEMY,
        cell_center(deso_cell.0 + 2, deso_cell.1),
        Loco::Track,
        500,
        5,
        None,
    );
    let rad_harv = spawn_unit(
        &mut s,
        "HARV",
        OWNER_ENEMY,
        cell_center(deso_cell.0, deso_cell.1 + 1),
        Loco::Track,
        1000,
        5,
        None,
    );
    let bldg_kind = s.kinds.iter().position(|k| k == "NAPOWR").unwrap() as u16;
    let rad_bldg = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: bldg_kind,
        x: (deso_cell.0 + 2) as u16,
        y: (deso_cell.1 + 2) as u16,
        w: 2,
        h: 2,
        hp: 750,
        armor: 6,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    // Mid-deploy save/reload matches hash across 20 ticks (covers finishing deploy + first pulse).
    resume(root, Country::Iraq, &mut s);
    let mut erupted_ticks = Vec::new();
    for _ in 0..80 {
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        for e in &events {
            if let Event::Fired {
                shooter,
                secondary: true,
                ..
            } = *e
            {
                if shooter == deso {
                    erupted_ticks.push(s.sim.tick());
                }
            }
        }
        if !erupted_ticks.is_empty() && s.sim.units().iter().all(|u| u.id != rad_e2) {
            break;
        }
        s.step(&[]);
    }
    assert!(
        !s.sim.radiation_sites().is_empty(),
        "deployed DESO must leave radiation"
    );
    assert_eq!(
        unit(&s, deso).infantry_phase(),
        Some(InfantryPhase::Deployed)
    );
    assert!(
        s.sim.units().iter().all(|u| u.id != rad_e2),
        "radiation must melt enemy E2"
    );
    assert_eq!(
        s.sim.rank(unit(&s, deso)),
        Rank::Rookie,
        "radiation kills grant no veterancy"
    );
    assert!(
        unit(&s, rad_tank).hp < 500,
        "radiation must damage enemy tank"
    );
    assert_eq!(
        unit(&s, rad_harv).hp,
        1000,
        "radiation must spare ImmuneToRadiation=yes HARV"
    );
    assert_eq!(
        s.sim
            .buildings()
            .iter()
            .find(|b| b.id == rad_bldg)
            .unwrap()
            .hp,
        750,
        "radiation must spare buildings"
    );
    let rad_source = rules.rad_site_source_id().unwrap();
    assert_eq!(bank.infantry_death_sequence("E2", rad_source), Some(7));

    // Ground glow renders green at the deployed cell.
    let render_glow = |s: &Session| -> [u8; 4] {
        let display = s.sim.radiation_display().unwrap();
        let sites = s.sim.radiation_sites();
        let map = RenderedMap {
            width: 800,
            height: 600,
            rgba: Vec::new(),
            terrain_coverage: None,
            lighting: None,
            summary: String::new(),
            origin_x: 0,
            origin_y: 0,
            scale: 1,
        };
        let project = |cx: f32, cy: f32| {
            let rx = cx - deso_cell.0 as f32;
            let ry = cy - deso_cell.1 as f32;
            (
                400.0 + f64::from(rx - ry) * 30.0,
                300.0 + f64::from(rx + ry) * 15.0,
            )
        };
        let mut frame = vec![0u8; 800 * 600 * 4];
        for px in frame.as_chunks_mut::<4>().0 {
            *px = [80, 80, 80, 255];
        }
        rad_draw::draw(
            &mut frame,
            display,
            &sites,
            rad_draw::View {
                size: (800, 600),
                viewport_width: 800,
                cell_half: 30.0,
                map: &map,
                shroud: None,
            },
            project,
            |_, _| true,
        );
        let (px, py) = project(deso_cell.0 as f32 + 0.5, deso_cell.1 as f32 + 0.5);
        let i = (py as usize * 800 + px as usize) * 4;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    };
    let glow_full = render_glow(&s);
    assert!(
        glow_full[1] > 140 && glow_full[0] < 80 && glow_full[2] < 80,
        "deployed ground glow must tint RadColor green: {glow_full:?}"
    );

    // Stay deployed through ROF=60 to confirm repeating pulses, then undeploy.
    let shots_before = unit(&s, deso).shots;
    resume(root, Country::Iraq, &mut s);
    for _ in 0..65 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    assert!(
        unit(&s, deso).shots > shots_before,
        "deployed DESO must keep pulsing RadEruptionWeapon every ROF=60"
    );
    let undeploy_cmd = s.deploy(deso).expect("deployed DESO must undeploy");
    s.step(&[undeploy_cmd]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    for _ in 0..10 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    assert_eq!(unit(&s, deso).infantry_phase(), None);
    // Advance 95 ticks (> RadLightDelay=90) and confirm ground glow fades.
    for _ in 0..95 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let glow_faded = render_glow(&s);
    assert!(
        glow_faded[1] < glow_full[1] && glow_faded[1] > 80,
        "ground glow must fade after undeploy: full={glow_full:?} faded={glow_faded:?}"
    );
    s.step(&[
        Command::Destroy { id: rad_tank },
        Command::Destroy { id: rad_harv },
        Command::Destroy { id: rad_bldg },
    ]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    // Promote DESO to Elite by destroying weak high-value enemy HTNKs (Cost=900,
    // 4 kills = 3600 = 6 * 600), then verify RadBeamWeaponE (200 * 1.1 = 220 dmg, range 8).
    let promo_pos = beside(&s, deso, 3);
    let htnk_kind = s.kinds.iter().position(|k| k == "HTNK").unwrap() as u16;
    for kill in 0..5 {
        for _ in 0..55 {
            s.step(&[]);
            let events = s.sim.drain_events();
            audio.update(&s, &events);
        }
        let shots_before = unit(&s, deso).shots;
        let prey = s.sim.next_id_peek();
        s.step(&[
            Command::Spawn {
                kind: htnk_kind,
                x: promo_pos.0,
                y: promo_pos.1,
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 5,
                armor: 5,
                weapon: None,
            },
            Command::AssignOwner {
                id: prey,
                owner: OWNER_ENEMY,
            },
            Command::Attack {
                id: deso,
                target: prey,
            },
        ]);
        for _ in 0..15 {
            let events = s.sim.drain_events();
            audio.update(&s, &events);
            if s.sim.units().iter().all(|u| u.id != prey) {
                break;
            }
            s.step(&[]);
        }
        let du = unit(&s, deso);
        assert!(
            du.shots > shots_before,
            "DESO did not fire on promotion kill {kill} (rank={:?}, prey_alive={}, attack={:?}, cooldown={}, stance={:?}, can_attack={})",
            s.sim.rank(du),
            s.sim.units().iter().any(|u| u.id == prey),
            du.attack,
            du.cooldown,
            du.infantry_phase(),
            s.sim.can_attack_target(du, prey),
        );
        if s.sim.rank(unit(&s, deso)) == Rank::Elite {
            break;
        }
    }
    assert_eq!(s.sim.rank(unit(&s, deso)), Rank::Elite);
    for _ in 0..55 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let pos_before_elite = (unit(&s, deso).x, unit(&s, deso).y);
    let far_pos = (pos_before_elite.0 + Fix::from_int(7), pos_before_elite.1);
    let far_e2 = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: e2_kind,
            x: far_pos.0,
            y: far_pos.1,
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: far_e2,
            owner: OWNER_ENEMY,
        },
        Command::Attack {
            id: deso,
            target: far_e2,
        },
    ]);
    for _ in 0..20 {
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        if unit(&s, far_e2).hp < 1000 {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(
        (unit(&s, deso).x, unit(&s, deso).y),
        pos_before_elite,
        "elite RadBeamWeaponE reaches 7 cells without walking"
    );
    assert_eq!(
        1000 - unit(&s, far_e2).hp,
        220,
        "elite RadBeamWeaponE (200 * 1.1 FIREPOWER) deals 220 vs none armor"
    );
    s.step(&[Command::Destroy { id: far_e2 }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);

    // SelfHealing=yes on rookie DESO: heals 1 HP every 15 ticks on field.
    {
        let mut hs = start(root, Country::Iraq);
        let base = hs
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == OWNER_PLAYER)
            .unwrap()
            .cell;
        let hurt_deso = spawn_unit(
            &mut hs,
            "DESO",
            OWNER_PLAYER,
            cell_center(i32::from(base.0), i32::from(base.1 + 5)),
            Loco::Foot,
            150,
            2,
            None,
        );
        let sniper = spawn_unit(
            &mut hs,
            "E2",
            OWNER_ENEMY,
            cell_center(i32::from(base.0 + 2), i32::from(base.1 + 5)),
            Loco::Foot,
            100,
            0,
            WeaponSpec::trigger(&rules, "M1Carbine"),
        );
        hs.step(&[Command::Attack {
            id: sniper,
            target: hurt_deso,
        }]);
        for _ in 0..30 {
            hs.step(&[]);
            if unit(&hs, hurt_deso).hp < 150 {
                break;
            }
        }
        hs.step(&[Command::Destroy { id: sniper }]);
        let hp_damaged = unit(&hs, hurt_deso).hp;
        assert!(hp_damaged < 150);
        for _ in 0..30 {
            hs.step(&[]);
        }
        assert_eq!(
            unit(&hs, hurt_deso).hp,
            (hp_damaged + 2).min(150),
            "rookie DESO with SelfHealing=yes heals 1 HP per 15 ticks"
        );
    }

    // Crushable=no: enemy heavy tank driving over DESO cannot crush him.
    {
        let mut cs = start(root, Country::Iraq);
        let grid = cs.sim.terrain().unwrap();
        let (lx, ly) = (10..120u16)
            .flat_map(|y| (10..120u16).map(move |x| (x, y)))
            .find(|&(x, y)| {
                (0..6).all(|dx| {
                    grid.passable(Loco::Track, x + dx, y)
                        && cs.sim.buildings().iter().all(|b| {
                            (i32::from(b.cell.0) - i32::from(x + dx)).abs() > 4
                                || (i32::from(b.cell.1) - i32::from(y)).abs() > 4
                        })
                })
            })
            .unwrap();
        let victim = spawn_unit(
            &mut cs,
            "DESO",
            OWNER_PLAYER,
            cell_center(i32::from(lx + 2), i32::from(ly)),
            Loco::Foot,
            150,
            2,
            None,
        );
        let crusher_k = cs.kinds.iter().position(|k| k == "HTNK").unwrap() as u16;
        let crusher = cs.sim.next_id_peek();
        let from = cell_center(i32::from(lx), i32::from(ly));
        let to = cell_center(i32::from(lx + 4), i32::from(ly));
        cs.step(&[
            Command::Spawn {
                kind: crusher_k,
                x: from.0,
                y: from.1,
                loco: Loco::Track,
                speed: Fix::from_raw(32),
                hp: 500,
                armor: 5,
                weapon: None,
            },
            Command::AssignOwner {
                id: crusher,
                owner: OWNER_ENEMY,
            },
            Command::Move {
                id: crusher,
                x: to.0,
                y: to.1,
            },
        ]);
        for _ in 0..160 {
            cs.step(&[]);
        }
        assert!(
            cs.sim.units().iter().any(|u| u.id == victim),
            "DESO has Crushable=no and must survive tank pass"
        );
    }

    // ImmuneToPsionics=no: enemy Yuri Clone can mind-control DESO.
    {
        let mut ms = start(root, Country::Iraq);
        let base = ms
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == OWNER_PLAYER)
            .unwrap()
            .cell;
        let d_id = spawn_unit(
            &mut ms,
            "DESO",
            OWNER_PLAYER,
            cell_center(i32::from(base.0), i32::from(base.1 + 5)),
            Loco::Foot,
            150,
            2,
            None,
        );
        let yuri = spawn_unit(
            &mut ms,
            "YURI",
            OWNER_ENEMY,
            cell_center(i32::from(base.0 + 2), i32::from(base.1 + 5)),
            Loco::Foot,
            100,
            0,
            WeaponSpec::trigger(&rules, "MindControl"),
        );
        ms.step(&[Command::Attack {
            id: yuri,
            target: d_id,
        }]);
        for _ in 0..40 {
            ms.step(&[]);
            if unit(&ms, d_id).owner == OWNER_ENEMY {
                break;
            }
        }
        assert_eq!(
            unit(&ms, d_id).owner,
            OWNER_ENEMY,
            "DESO has ImmuneToPsionics=no and can be mind-controlled"
        );
    }

    // Allied IFV (FV) passenger mode: IFVMode=9 -> CRRadBeamWeapon (175 dmg, ROF 30,
    // range 7) and RadCannonTurretIndex=3 (FVTUR3).
    {
        let mut cfg = MatchConfig::default();
        cfg.players[0].country = Country::America;
        cfg.players[1].country = Country::Iraq;
        let mut mixed = session::load_with_config(
            root,
            MAP,
            42,
            StartOptions {
                units: Some(0),
                ..Default::default()
            },
            cfg,
        )
        .unwrap();
        mixed.sim.set_ai(None);
        let base = mixed
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == OWNER_PLAYER)
            .unwrap()
            .cell;
        let fv_pos = cell_center(i32::from(base.0), i32::from(base.1 + 4));
        let fv_k = mixed.kinds.iter().position(|k| k == "FV").unwrap() as u16;
        let fv_id = mixed.sim.next_id_peek();
        mixed.step(&[
            Command::Spawn {
                kind: fv_k,
                x: fv_pos.0,
                y: fv_pos.1,
                loco: Loco::Track,
                speed: Fix::from_raw(40),
                hp: 200,
                armor: 3,
                weapon: WeaponSpec::trigger(&rules, "HoverMissile"),
            },
            Command::AssignOwner {
                id: fv_id,
                owner: OWNER_PLAYER,
            },
        ]);
        let deso_k = mixed.kinds.iter().position(|k| k == "DESO").unwrap() as u16;
        let rider = mixed.sim.next_id_peek();
        mixed.step(&[
            Command::Spawn {
                kind: deso_k,
                x: fv_pos.0 + Fix::ONE,
                y: fv_pos.1,
                loco: Loco::Foot,
                speed: Fix::from_raw(24),
                hp: 150,
                armor: 2,
                weapon: None,
            },
            Command::AssignOwner {
                id: rider,
                owner: OWNER_PLAYER,
            },
        ]);
        mixed.step(&[Command::Board {
            id: rider,
            carrier: fv_id,
        }]);
        for _ in 0..80 {
            if !mixed.sim.passengers(fv_id).is_empty() {
                break;
            }
            mixed.step(&[]);
        }
        assert_eq!(mixed.sim.passengers(fv_id).len(), 1);
        let gun = mixed.sim.unit_weapon(unit(&mixed, fv_id)).unwrap();
        assert_eq!(gun.damage_against(0), 175);
        assert_eq!(gun.rof_ticks, 30);
        assert_eq!(gun.range, Fix::from_int(7));
        let expected = WeaponSpec::from_rules(&rules, "CRRadBeamWeapon").unwrap();
        assert_eq!(gun.source, expected.source);
        let mut look = |passenger| {
            bank.get_unit_in_cell(
                UnitAppearance {
                    kind: "FV",
                    passenger,
                    empty_rack: false,
                    tilt: [0; 2],
                    shadow_tilt: [0; 2],
                    turret: Some(0),
                    charge: None,
                },
                0,
                [200, 30, 30],
                Default::default(),
                0,
                None,
            )
            .unwrap()
            .rgba
            .clone()
        };
        assert!(look(Some("DESO")) == look(Some("SHK")));
        assert!(look(Some("DESO")) != look(None));
        mixed.step(&[Command::Unload { id: fv_id }]);
        for _ in 0..80 {
            if mixed.sim.passengers(fv_id).is_empty() {
                break;
            }
            mixed.step(&[]);
        }
        assert!(mixed.sim.passengers(fv_id).is_empty());
        assert!(mixed.sim.units().iter().any(|u| u.id == rider));
    }

    // Destroy DESO for DieSound and verify every configured DESO audio cue.
    s.step(&[Command::Destroy { id: deso }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for (section, key) in [
        ("DESO", "VoiceSelect"),
        ("DESO", "VoiceMove"),
        ("DESO", "VoiceAttack"),
        ("DESO", "DieSound"),
        ("RadBeamWeapon", "Report"),
        ("RadEruptionWeapon", "Report"),
    ] {
        let name = rules_ini
            .value(section, key)
            .unwrap_or_else(|| panic!("{section} {key}"));
        let name = name.split(',').next().unwrap();
        assert!(
            cues.contains(&format!("\t{name}\t")),
            "DESO missing {key} {name}\n{cues}"
        );
    }
}

#[test]
fn retail_demo_truck_leaves_radiation_in_new_matches_and_not_in_older_saves() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );

    let load_libya = |mode: SetupMode, roster: u8| -> Session {
        let mut config = MatchConfig {
            roster,
            ..MatchConfig::default()
        };
        for (index, player) in config.players.iter_mut().enumerate() {
            player.start = Some(1 - index as u8);
            player.country = Country::Libya;
        }
        let mut s = session::load_with_map_and_rules(
            root,
            MAP,
            42,
            StartOptions {
                units: Some(0),
                ..Default::default()
            },
            config,
            mode,
            &|| false,
        )
        .unwrap()
        .session;
        s.sim.set_ai(None);
        s
    };

    // 1. New match (radiation enabled): both suicide Demobomb and shot-down
    // DeathWeapon leave RadLevel=100, CellSpread=8 radiation that hurts
    // surviving ground units after RadApplicationDelay=16 and spares HARV.
    let mut new_s = load_libya(
        MatchRules::Current.into(),
        yr_app::match_config::CURRENT_ROSTER,
    );
    let base = new_s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER)
        .unwrap()
        .cell;
    let origin = (i32::from(base.0), i32::from(base.1 + 5));
    let truck1 = spawn_unit(
        &mut new_s,
        "DTRUCK",
        OWNER_PLAYER,
        cell_center(origin.0, origin.1),
        Loco::Track,
        150,
        3,
        WeaponSpec::trigger(&rules, "Demobomb"),
    );
    let target = spawn_unit(
        &mut new_s,
        "HTNK",
        OWNER_ENEMY,
        cell_center(origin.0 + 1, origin.1),
        Loco::Track,
        5000,
        5,
        None,
    );
    let dron = spawn_unit(
        &mut new_s,
        "DRON",
        OWNER_ENEMY,
        cell_center(origin.0, origin.1 + 1),
        Loco::Track,
        5000,
        5,
        None,
    );
    let harv = spawn_unit(
        &mut new_s,
        "HARV",
        OWNER_ENEMY,
        cell_center(origin.0 - 1, origin.1),
        Loco::Track,
        5000,
        5,
        None,
    );
    new_s.step(&[Command::Attack { id: truck1, target }]);
    for _ in 0..20 {
        if new_s.sim.units().iter().all(|u| u.id != truck1) {
            break;
        }
        new_s.step(&[]);
    }
    assert!(new_s.sim.units().iter().all(|u| u.id != truck1));
    assert_eq!(new_s.sim.radiation_sites().len(), 1);
    let site = new_s.sim.radiation_sites()[0];
    assert_eq!(site.level, 100);
    assert_eq!(site.spread_leptons, 8 * LEPTONS_PER_CELL);
    let hp_after_blast = unit(&new_s, target).hp;
    let dron_after_blast = unit(&new_s, dron).hp;
    let harv_after_blast = unit(&new_s, harv).hp;
    // Save and reload mid-radiation, then step past RadApplicationDelay=16.
    resume(root, Country::Libya, &mut new_s);
    assert!(
        unit(&new_s, target).hp < hp_after_blast,
        "Demobomb radiation must hurt surviving tank after RadApplicationDelay=16"
    );
    assert_eq!(
        unit(&new_s, dron).hp,
        dron_after_blast,
        "Demobomb radiation must spare ImmuneToRadiation=yes DRON"
    );
    assert!(
        unit(&new_s, harv).hp >= harv_after_blast,
        "Demobomb radiation must spare ImmuneToRadiation=yes HARV (which also self-heals)"
    );

    // Shot-down Demo Truck (DeathWeapon=Demobomb) also leaves radiation.
    let truck2 = spawn_unit(
        &mut new_s,
        "DTRUCK",
        OWNER_PLAYER,
        cell_center(origin.0 + 3, origin.1),
        Loco::Track,
        150,
        3,
        WeaponSpec::trigger(&rules, "Demobomb"),
    );
    new_s.step(&[Command::Destroy { id: truck2 }]);
    assert_eq!(
        new_s.sim.radiation_sites().len(),
        2,
        "shot-down DTRUCK DeathWeapon must leave a second radiation site"
    );

    // 2. Older match (radiation: false, roster 9): neither suicide nor shot-down
    // Demo Truck leaves any radiation, and restart keeps radiation off.
    let old_mode = SetupMode::from(MatchRules::Current).without_radiation();
    let mut old_s = load_libya(old_mode, 9);
    assert!(!old_s.sim.uses_radiation());
    let old_t1 = spawn_unit(
        &mut old_s,
        "DTRUCK",
        OWNER_PLAYER,
        cell_center(origin.0, origin.1),
        Loco::Track,
        150,
        3,
        WeaponSpec::trigger(&rules, "Demobomb"),
    );
    let old_target = spawn_unit(
        &mut old_s,
        "HTNK",
        OWNER_ENEMY,
        cell_center(origin.0 + 1, origin.1),
        Loco::Track,
        5000,
        5,
        None,
    );
    old_s.step(&[Command::Attack {
        id: old_t1,
        target: old_target,
    }]);
    for _ in 0..20 {
        if old_s.sim.units().iter().all(|u| u.id != old_t1) {
            break;
        }
        old_s.step(&[]);
    }
    assert!(old_s.sim.radiation_sites().is_empty());
    let old_t2 = spawn_unit(
        &mut old_s,
        "DTRUCK",
        OWNER_PLAYER,
        cell_center(origin.0 + 2, origin.1),
        Loco::Track,
        150,
        3,
        WeaponSpec::trigger(&rules, "Demobomb"),
    );
    old_s.step(&[Command::Destroy { id: old_t2 }]);
    assert!(old_s.sim.radiation_sites().is_empty());

    // Save/restore and restart_mode keep radiation disabled.
    let saved = snapshot::encode(&old_s).unwrap();
    let mut copy = load_libya(old_mode, 9);
    snapshot::restore(&mut copy, &saved).unwrap();
    let restarted = load_libya(copy.restart_mode(), 9);
    assert!(!restarted.sim.uses_radiation());
}
