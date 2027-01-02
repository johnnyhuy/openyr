use super::*;
use crate::{
    garrison::centre, terrain::Loco, Command, Power, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER,
};
use yr_formats::IniFile;

const KINDS: [&str; 17] = [
    "BFRT", "GI", "GGI", "FLAKT", "TANY", "YURI", "ENG", "DOG", "TERROR", "IVAN", "BRUTE", "JUMP",
    "TARGET", "JET", "GRIND", "WALL", "ICLAB",
];

const K_BFRT: u16 = 0;
const K_GI: u16 = 1;
const K_GGI: u16 = 2;
const K_FLAKT: u16 = 3;
const K_TANY: u16 = 4;
const K_YURI: u16 = 5;
const K_ENG: u16 = 6;
const K_DOG: u16 = 7;
const K_TERROR: u16 = 8;
const K_IVAN: u16 = 9;
const K_BRUTE: u16 = 10;
const K_JUMP: u16 = 11;
const K_TARGET: u16 = 12;
const K_JET: u16 = 13;
const K_GRIND: u16 = 14;
const K_WALL: u16 = 15;
const K_ICLAB: u16 = 16;

fn rules() -> Rules {
    Rules::load(
        &IniFile::parse(
            "[General]\n\
             VeteranRatio=1.0\n\
             VeteranCap=2\n\
             VeteranCombat=1.2\n\
             VeteranROF=0.5\n\
             VeteranArmor=1.2\n\
             VeteranSpeed=1.2\n\
             RefundPercent=50%\n\
             [CombatDamage]\n\
             OpenToppedRangeBonus=2\n\
             OpenToppedDamageMultiplier=1.2\n\
             IronCurtainDuration=50\n\
             [SuperWeaponTypes]\n0=IC\n\
             [IC]\nType=IronCurtain\nRechargeTime=0.01\nRange=2\n\
             [BuildingTypes]\n0=GRIND\n1=WALL\n2=ICLAB\n\
             [GRIND]\nGrinding=yes\nStrength=500\nArmor=steel\nCost=600\n\
             [WALL]\nWall=yes\nStrength=100\nArmor=concrete\nCost=100\n\
             [ICLAB]\nSuperWeapon=IC\nStrength=500\nArmor=steel\nCost=2000\n\
             [VehicleTypes]\n0=BFRT\n1=TARGET\n\
             [BFRT]\nTrainable=no\nPrimary=BFGun\nStrength=600\nArmor=heavy\nCost=2000\nSoylent=2000\n\
             Speed=4\nROT=5\nPassengers=5\nSizeLimit=2\nOpenTopped=yes\nSize=6\n\
             [TARGET]\nPrimary=EnemyGun\nStrength=1000\nArmor=heavy\nCost=250\nSpeed=4\nROT=5\n\
             [AircraftTypes]\n0=JET\n\
             [JET]\nStrength=200\nArmor=light\nCost=1000\n\
             [InfantryTypes]\n0=GI\n1=GGI\n2=FLAKT\n3=TANY\n4=YURI\n5=ENG\n6=DOG\n7=TERROR\n8=IVAN\n9=BRUTE\n10=JUMP\n\
             [GI]\nSize=1\nCost=200\nStrength=100\nArmor=none\nSpeed=4\n\
             Primary=Rifle\nSecondary=Para\nElitePrimary=RifleE\nEliteSecondary=ParaE\n\
             OpenTransportWeapon=1\nVeteranAbilities=FIREPOWER,ROF\nEliteAbilities=FIREPOWER,ROF\n\
             [GGI]\nSize=1\nCost=400\nStrength=120\nArmor=none\nSpeed=4\n\
             Primary=Rifle\nSecondary=Rocket\nEliteSecondary=RocketE\n\
             OpenTransportWeapon=1\n\
             [FLAKT]\nSize=1\nCost=300\nStrength=100\nArmor=flak\nSpeed=4\n\
             Primary=FlakGround\nSecondary=FlakAir\n\
             [TANY]\nSize=1\nCost=1000\nStrength=125\nArmor=none\nSpeed=5\n\
             Primary=Pistols\nSecondary=C4Sapper\nOpenTransportWeapon=0\nC4=yes\n\
             [YURI]\nSize=1\nCost=800\nStrength=100\nArmor=none\nSpeed=4\n\
             Primary=MindRay\nSecondary=PsiWave\n\
             [ENG]\nSize=1\nCost=500\nStrength=75\nArmor=none\nSpeed=4\n\
             Primary=DefuseKit\nSecondary=VirtualScanner\nEngineer=yes\n\
             [DOG]\nSize=1\nCost=200\nStrength=100\nArmor=none\nSpeed=8\n\
             Primary=DogBite\nSecondary=VirtualScanner\n\
             [TERROR]\nSize=1\nCost=200\nStrength=100\nArmor=none\nSpeed=6\n\
             Primary=TerrorBomb\n\
             [IVAN]\nSize=1\nCost=600\nStrength=100\nArmor=none\nSpeed=4\n\
             Primary=IvanBomb\nIvan=yes\n\
             [BRUTE]\nSize=2\nCost=500\nStrength=300\nArmor=none\nSpeed=5\n\
             Primary=BrutePunch\nSecondary=BruteSmash\n\
             [JUMP]\nSize=1\nCost=600\nStrength=125\nArmor=none\nSpeed=6\n\
             Primary=Rifle\nConsideredAircraft=yes\n\
             [BFGun]\nDamage=30\nROF=20\nRange=5\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [EnemyGun]\nDamage=50\nROF=10\nRange=6\nProjectile=SplashShell\nWarhead=SplashWH\nSpeed=50\n\
             [Rifle]\nDamage=15\nROF=10\nRange=4\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [RifleE]\nDamage=20\nROF=10\nRange=4\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [Para]\nDamage=25\nROF=15\nRange=5\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [ParaE]\nDamage=30\nROF=12\nRange=6\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [Rocket]\nDamage=40\nROF=20\nRange=8\nMinimumRange=2\nProjectile=BothMissile\nWarhead=AP\nSpeed=40\n\
             [RocketE]\nDamage=50\nROF=10\nRange=8\nMinimumRange=2\nProjectile=BothMissile\nWarhead=AP\nSpeed=40\n\
             [FlakGround]\nDamage=20\nROF=15\nRange=5\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [FlakAir]\nDamage=25\nROF=15\nRange=7\nProjectile=AirOnly\nWarhead=AP\nSpeed=100\n\
             [Pistols]\nDamage=35\nROF=10\nRange=5\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [C4Sapper]\nDamage=2500\nROF=100\nRange=1.5\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [MindRay]\nDamage=1\nROF=40\nRange=7\nProjectile=InvGround\nWarhead=MindWH\nSpeed=100\n\
             [PsiWave]\nDamage=250\nROF=50\nRange=2\nAreaFire=yes\nProjectile=InvGround\nWarhead=PsiWH\nSpeed=100\n\
             [DefuseKit]\nDamage=1\nROF=20\nRange=1.5\nProjectile=InvGround\nWarhead=DisarmWH\nFireInTransport=no\nSpeed=100\n\
             [VirtualScanner]\nDamage=1\nRange=5\nNeverUse=yes\nProjectile=InvGround\nWarhead=AP\nSpeed=100\n\
             [DogBite]\nDamage=100\nROF=10\nRange=1.5\nLimboLaunch=yes\nProjectile=BothMissile\nWarhead=DogWH\nFireInTransport=no\nSpeed=30\n\
             [TerrorBomb]\nDamage=200\nROF=10\nRange=1.5\nSuicide=yes\nProjectile=InvGround\nWarhead=AP\nFireInTransport=no\nSpeed=100\n\
             [IvanBomb]\nDamage=1\nROF=30\nRange=1.5\nProjectile=InvGround\nWarhead=IvanWH\nFireInTransport=no\nSpeed=100\n\
             [BrutePunch]\nDamage=75\nROF=30\nRange=1.5\nProjectile=InvGround\nWarhead=AP\nFireInTransport=no\nSpeed=100\n\
             [BruteSmash]\nDamage=75\nROF=30\nRange=1.5\nProjectile=InvGround\nWarhead=AP\nFireInTransport=no\nSpeed=100\n\
             [InvGround]\nInviso=yes\nAG=yes\nAA=no\nSubjectToWalls=yes\n\
             [BothMissile]\nInviso=no\nAG=yes\nAA=yes\nSubjectToWalls=yes\n\
             [AirOnly]\nInviso=yes\nAG=no\nAA=yes\n\
             [SplashShell]\nInviso=no\nAG=yes\nAA=no\n\
             [AP]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [SplashWH]\nCellSpread=3\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [MindWH]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [PsiWH]\nPsychicDamage=yes\nCellSpread=2\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [DisarmWH]\nBombDisarm=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [DogWH]\nParasite=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [IvanWH]\nIvanBomb=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
        ),
        &IniFile::default(),
    )
}

fn scene(enable_open_topped: bool) -> (Sim, Rules, Vec<String>) {
    let r = rules();
    let kinds: Vec<String> = KINDS.iter().map(|s| (*s).to_string()).collect();
    let mut s = Sim::new(7);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.set_field_timing(vec![5; kinds.len()]);
    s.configure_transports(&kinds, &r);
    s.configure_veterancy(&kinds, &r);
    s.configure_rank_bonuses(&kinds, &r);
    s.configure_elite_weapons(&kinds, &r);
    s.configure_target_rules(&kinds, &r);
    s.configure_minimum_ranges(&kinds, &r);
    s.configure_blasts(&kinds, &r);
    s.configure_mind_control(&kinds, &r);
    s.configure_support(&kinds, &r);
    s.configure_walls(&kinds, &r);
    s.configure_wall_shots(&r);
    s.configure_powers(&kinds, &r, true);
    s.enable_ground_fire();
    if enable_open_topped {
        s.configure_open_topped(&kinds, &r);
    }
    (s, r, kinds)
}

fn step_checked(s: &mut Sim, cmds: &[Command]) -> Vec<Event> {
    let saved = s.save_bytes().expect("save before step");
    let mut copy = Sim::from_save_bytes(&saved).expect("load before step");
    assert_eq!(copy.state_hash(), s.state_hash());
    s.step(cmds);
    copy.step(cmds);
    assert_eq!(copy.state_hash(), s.state_hash());
    let events = s.drain_events();
    assert_eq!(events, copy.drain_events());
    let after = s.save_bytes().expect("save after step");
    let reloaded = Sim::from_save_bytes(&after).expect("load after step");
    assert_eq!(reloaded.state_hash(), s.state_hash());
    events
}

fn spawn(s: &mut Sim, r: &Rules, kind: u16, at: (u16, u16), owner: u8, loco: Loco, hp: i64) -> u32 {
    let id = s.next_id_peek();
    let t = r.techno(KINDS[usize::from(kind)]).unwrap();
    let weapon = t
        .primary
        .as_deref()
        .and_then(|w| WeaponSpec::from_rules(r, w));
    let (x, y) = centre(at);
    let speed = if loco == Loco::Fly {
        Fix::from_raw(64)
    } else {
        Fix::from_raw(32)
    };
    let armor = if loco == Loco::Track { 5 } else { 0 };
    step_checked(
        s,
        &[
            Command::Spawn {
                kind,
                x,
                y,
                loco,
                speed,
                hp,
                armor,
                weapon,
            },
            Command::AssignOwner { id, owner },
        ],
    );
    id
}

#[test]
fn passenger_boards_reloads_fires_promotes_and_exits_with_same_reload() {
    let (mut s, r, _) = scene(true);
    let bf = spawn(&mut s, &r, K_BFRT, (10, 10), OWNER_PLAYER, Loco::Track, 600);
    let gi = spawn(&mut s, &r, K_GI, (10, 11), OWNER_PLAYER, Loco::Foot, 100);
    // Start GI with a reload in progress before boarding.
    s.units.iter_mut().find(|u| u.id == gi).unwrap().cooldown = 5;
    step_checked(
        &mut s,
        &[Command::Board {
            id: gi,
            carrier: bf,
        }],
    );
    assert_eq!(s.passengers(bf).len(), 1);
    assert_eq!(s.passengers(bf)[0].cooldown, 4);

    // Place a weak enemy at distance 7 (within Para 5 + OpenToppedRangeBonus 2 = 7,
    // outside BFRT's own gun range 5).
    let foe = spawn(&mut s, &r, K_TARGET, (17, 10), OWNER_ENEMY, Loco::Track, 30);
    // Tick down remaining 4 cooldown ticks while riding; GI fires on tick 5.
    let mut fired = false;
    for _ in 0..5 {
        let evs = step_checked(&mut s, &[]);
        if evs.iter().any(|e| {
            matches!(
                e,
                Event::OpenToppedFired {
                    carrier,
                    shooter,
                    secondary: true,
                    target,
                    ..
                } if *carrier == bf && *shooter == gi && *target == foe
            )
        }) {
            fired = true;
            break;
        }
    }
    assert!(
        fired,
        "GI should finish reloading inside and fire Para at range 7"
    );
    // Damage was 25 * 1.2 = 30, killing the 30 HP target worth 200 credits -> Veteran!
    assert!(s.ground_unit(foe).is_none());
    assert_eq!(s.rank(&s.passengers(bf)[0]), Rank::Veteran);
    // Para ROF 15 * VeteranROF 0.5 = 7 (wait: shot fired as Rookie, so cooldown = 15!).
    assert_eq!(s.passengers(bf)[0].cooldown, 15);

    // Spawn a second target at range 7 to push GI to Elite (200 more credits) with Veteran bonuses.
    let foe2 = spawn(&mut s, &r, K_TARGET, (17, 10), OWNER_ENEMY, Loco::Track, 36);
    for _ in 0..16 {
        step_checked(&mut s, &[]);
    }
    // Veteran GI fires Para: 25 * 1.2 (FIREPOWER) = 30, * 1.2 (OpenTopped) = 36 -> lethal!
    assert!(s.ground_unit(foe2).is_none());
    assert_eq!(s.rank(&s.passengers(bf)[0]), Rank::Elite);
    // Veteran ROF = 15 * 0.5 = 7 ticks!
    let cd_before_unload = s.passengers(bf)[0].cooldown;
    assert!(cd_before_unload > 0);

    // Unload: passenger keeps its rank and reload when stepping back onto the field.
    step_checked(&mut s, &[Command::Unload { id: bf }]);
    for _ in 0..10 {
        if s.ground_unit(gi).is_some() {
            break;
        }
        step_checked(&mut s, &[]);
    }
    let out = s.ground_unit(gi).expect("GI exited Fortress");
    assert_eq!(s.rank(out), Rank::Elite);
    assert!(out.cooldown < cd_before_unload);
}

#[test]
fn fortress_keeps_own_gun_and_passengers_fire_while_turning_driving_and_curtained() {
    let (mut s, r, _) = scene(true);
    let bf = spawn(&mut s, &r, K_BFRT, (8, 10), OWNER_PLAYER, Loco::Track, 600);
    let gi = spawn(&mut s, &r, K_GI, (8, 11), OWNER_PLAYER, Loco::Foot, 100);
    step_checked(
        &mut s,
        &[Command::Board {
            id: gi,
            carrier: bf,
        }],
    );
    // Enemy at (12, 10): within BFRT's own 5-cell gun AND GI's 7-cell Para.
    // Both fire on the tick the enemy appears (auto-acquire) or on attack order.
    let foe = spawn(
        &mut s,
        &r,
        K_TARGET,
        (12, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    // Reset cooldowns to observe both firing on the same explicit Attack tick.
    s.units.iter_mut().find(|u| u.id == bf).unwrap().cooldown = 0;
    s.transports.inside.get_mut(&bf).unwrap()[0].cooldown = 0;
    let hp_before_attack = s.ground_unit(foe).unwrap().hp;
    let evs = step_checked(
        &mut s,
        &[Command::Attack {
            id: bf,
            target: foe,
        }],
    );
    assert!(evs
        .iter()
        .any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == bf)));
    assert!(evs
        .iter()
        .any(|e| matches!(e, Event::OpenToppedFired { shooter, .. } if *shooter == gi)));
    // HP reduced by 30 (BFGun) + 30 (Para * 1.2) = 60.
    assert_eq!(s.ground_unit(foe).unwrap().hp, hp_before_attack - 60);

    // Stop clears the Fortress's explicit attack order on a target outside passive range.
    step_checked(&mut s, &[Command::Destroy { id: foe }]);
    let far_foe = spawn(
        &mut s,
        &r,
        K_TARGET,
        (24, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    step_checked(
        &mut s,
        &[Command::Attack {
            id: bf,
            target: far_foe,
        }],
    );
    assert_eq!(s.ground_unit(bf).unwrap().attack, Some(far_foe));
    step_checked(&mut s, &[Command::Stop { id: bf }]);
    assert_eq!(s.ground_unit(bf).unwrap().attack, None);
    let (gx, gy) = centre((15, 10));
    s.transports.inside.get_mut(&bf).unwrap()[0].cooldown = 0;
    let evs = step_checked(
        &mut s,
        &[Command::AttackGround {
            id: bf,
            x: gx,
            y: gy,
        }],
    );
    assert!(evs.iter().any(|e| matches!(
        e,
        Event::OpenToppedFired { shooter, target: 0, .. } if *shooter == gi
    )));
    step_checked(&mut s, &[Command::Stop { id: bf }]);
    assert_eq!(s.ground_unit(bf).unwrap().attack_ground, None);
    step_checked(&mut s, &[Command::Destroy { id: far_foe }]);
    // Re-spawn foe for the driving & Iron Curtain checks.
    let _foe2 = spawn(
        &mut s,
        &r,
        K_TARGET,
        (12, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );

    // Move Fortress (turning + driving): GI continues to fire while BF drives past.
    let (dx, dy) = centre((2, 10));
    let mut fired_while_moving = false;
    step_checked(
        &mut s,
        &[Command::Move {
            id: bf,
            x: dx,
            y: dy,
        }],
    );
    for _ in 0..25 {
        let evs = step_checked(&mut s, &[]);
        if evs
            .iter()
            .any(|e| matches!(e, Event::OpenToppedFired { shooter, .. } if *shooter == gi))
        {
            fired_while_moving = true;
            break;
        }
    }
    assert!(
        fired_while_moving,
        "passenger must fire while Fortress turns and drives"
    );

    // Iron Curtain on the Fortress: Fortress is invulnerable, passenger stays alive and keeps firing!
    step_checked(
        &mut s,
        &[Command::PlaceBuilding {
            kind: K_ICLAB,
            x: 1,
            y: 1,
            w: 1,
            h: 1,
            hp: 500,
            armor: 7,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        }],
    );
    // Charge Iron Curtain and verify Iron Curtain covers BFRT and keeps passengers alive and firing.
    let mut fired_under_curtain = false;
    while !s.power_ready(OWNER_PLAYER, Power::Curtain) {
        s.step(&[]);
        s.drain_events();
    }
    let (bx, by) = crate::garrison::cell(s.ground_unit(bf).unwrap());
    step_checked(
        &mut s,
        &[Command::FirePower {
            owner: OWNER_PLAYER,
            power: Power::Curtain,
            x: bx,
            y: by,
        }],
    );
    assert!(s.curtain_ticks(bf) > 0);
    assert_eq!(s.passengers(bf).len(), 1);
    let hp_before = s.ground_unit(bf).unwrap().hp;
    let close_foe = spawn(
        &mut s,
        &r,
        K_TARGET,
        (bx + 4, by),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    step_checked(
        &mut s,
        &[Command::Attack {
            id: close_foe,
            target: bf,
        }],
    );
    for _ in 0..20 {
        let evs = step_checked(&mut s, &[]);
        if evs
            .iter()
            .any(|e| matches!(e, Event::OpenToppedFired { shooter, .. } if *shooter == gi))
        {
            fired_under_curtain = true;
        }
    }
    assert_eq!(s.ground_unit(bf).unwrap().hp, hp_before);
    assert!(
        fired_under_curtain,
        "passenger keeps firing under Iron Curtain"
    );
}

#[test]
fn fortress_iron_curtain_mind_control_grinder_destruction_and_area_protection() {
    let (mut s, r, _) = scene(true);
    let bf = spawn(&mut s, &r, K_BFRT, (10, 10), OWNER_PLAYER, Loco::Track, 600);
    let mut riders = Vec::new();
    for (x, y) in [(10, 9), (10, 11), (9, 10), (11, 10), (9, 9)] {
        riders.push(spawn(
            &mut s,
            &r,
            K_GI,
            (x, y),
            OWNER_PLAYER,
            Loco::Foot,
            100,
        ));
    }
    let cmds: Vec<_> = riders
        .iter()
        .map(|&id| Command::Board { id, carrier: bf })
        .collect();
    step_checked(&mut s, &cmds);
    assert_eq!(s.passengers(bf).len(), 5);

    // Enemy splash shell hits the Fortress: hull takes damage, all 5 passengers stay at full 100 HP.
    let enemy = spawn(
        &mut s,
        &r,
        K_TARGET,
        (14, 10),
        OWNER_ENEMY,
        Loco::Track,
        1000,
    );
    step_checked(
        &mut s,
        &[Command::Attack {
            id: enemy,
            target: bf,
        }],
    );
    for _ in 0..8 {
        step_checked(&mut s, &[]);
    }
    assert!(s.ground_unit(bf).unwrap().hp < 600);
    assert!(s.passengers(bf).iter().all(|p| p.hp == 100));

    // Mind-controlled Fortress: passengers stay on OWNER_PLAYER, shoot for controller's side (OWNER_ENEMY).
    let mut mc = s.clone();
    let ally = spawn(
        &mut mc,
        &r,
        K_TARGET,
        (5, 10),
        OWNER_PLAYER,
        Loco::Track,
        500,
    );
    let enemy_yuri = spawn(&mut mc, &r, K_YURI, (10, 15), OWNER_ENEMY, Loco::Foot, 100);
    step_checked(
        &mut mc,
        &[Command::Attack {
            id: enemy_yuri,
            target: bf,
        }],
    );
    assert_eq!(mc.ground_unit(bf).unwrap().owner, OWNER_ENEMY);
    assert!(mc.passengers(bf).iter().all(|p| p.owner == OWNER_PLAYER));
    // Passengers now fire at `ally` (enemy of the mind-controlled Fortress!).
    let mut hit_ally = false;
    for _ in 0..20 {
        step_checked(&mut mc, &[]);
        if mc.ground_unit(ally).unwrap().hp < 500 {
            hit_ally = true;
            break;
        }
    }
    assert!(
        hit_ally,
        "passengers inside mind-controlled Fortress shoot for new controller"
    );

    // Grinder ("sold"): Fortress + 5 passengers all ground and credited!
    let mut gr = s.clone();
    step_checked(
        &mut gr,
        &[Command::PlaceBuilding {
            kind: K_GRIND,
            x: 10,
            y: 12,
            w: 2,
            h: 2,
            hp: 500,
            armor: 7,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        }],
    );
    let grinder_id = gr.buildings().last().unwrap().id;
    step_checked(
        &mut gr,
        &[Command::EnterBuilding {
            id: bf,
            building: grinder_id,
        }],
    );
    for _ in 0..100 {
        step_checked(&mut gr, &[]);
        if gr.ground_unit(bf).is_none() {
            break;
        }
    }
    assert!(gr.ground_unit(bf).is_none());
    assert!(gr.passengers(bf).is_empty());

    // Destroyed on open ground with 5 inside: all 5 escape onto free tiles.
    let mut open_death = s.clone();
    step_checked(&mut open_death, &[Command::Destroy { id: bf }]);
    assert!(open_death.ground_unit(bf).is_none());
    for id in &riders {
        assert!(open_death.ground_unit(*id).is_some(), "rider {id} escaped");
    }

    // Destroyed on sealed ground with 5 inside: no room -> all 5 die inside.
    let mut sealed = s.clone();
    let grid = sealed.terrain.as_mut().unwrap();
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            if dx != 0 || dy != 0 {
                grid.set_building((10 + dx) as u16, (10 + dy) as u16, 1, 1, true);
            }
        }
    }
    let evs = step_checked(&mut sealed, &[Command::Destroy { id: bf }]);
    for id in &riders {
        assert!(sealed.ground_unit(*id).is_none());
        assert!(evs.contains(&Event::Died { id: *id }));
    }
}

#[test]
fn every_soldier_uses_its_own_weapon_and_fire_in_transport_no_stays_quiet() {
    let (s, r, _) = scene(true);
    // Quiet soldiers: ENG, DOG, TERROR, IVAN, BRUTE.
    for quiet_kind in [K_ENG, K_DOG, K_TERROR, K_IVAN, K_BRUTE] {
        let mut q = s.clone();
        let bf = spawn(&mut q, &r, K_BFRT, (10, 10), OWNER_PLAYER, Loco::Track, 600);
        let u = spawn(
            &mut q,
            &r,
            quiet_kind,
            (10, 11),
            OWNER_PLAYER,
            Loco::Foot,
            100,
        );
        step_checked(&mut q, &[Command::Board { id: u, carrier: bf }]);
        assert_eq!(q.passengers(bf).len(), 1, "kind {quiet_kind} should board");
        let foe = spawn(
            &mut q,
            &r,
            K_TARGET,
            (11, 10),
            OWNER_ENEMY,
            Loco::Track,
            500,
        );
        assert_eq!(
            q.passengers(bf)[0].cooldown,
            0,
            "FireInTransport=no kind {quiet_kind} must not fire on enemy arrival"
        );
        let evs = step_checked(
            &mut q,
            &[Command::Attack {
                id: bf,
                target: foe,
            }],
        );
        assert!(
            !evs.iter()
                .any(|e| matches!(e, Event::OpenToppedFired { shooter, .. } if *shooter == u)),
            "FireInTransport=no kind {quiet_kind} must stay quiet"
        );
        // Terrorist must NOT suicide-destroy the Fortress!
        assert!(q.ground_unit(bf).is_some());
    }

    // Rocketeer (Loco::Fly) cannot board at all.
    let mut jp = s.clone();
    let bf = spawn(
        &mut jp,
        &r,
        K_BFRT,
        (10, 10),
        OWNER_PLAYER,
        Loco::Track,
        600,
    );
    let rocketeer = spawn(&mut jp, &r, K_JUMP, (10, 11), OWNER_PLAYER, Loco::Fly, 125);
    step_checked(
        &mut jp,
        &[Command::Board {
            id: rocketeer,
            carrier: bf,
        }],
    );
    assert!(jp.passengers(bf).is_empty());

    // Guardian GI: uses Secondary (Rocket, range 8 + 2 = 10, MinimumRange = 2, hits ground AND air).
    let mut ggi_sim = s.clone();
    let bf = spawn(
        &mut ggi_sim,
        &r,
        K_BFRT,
        (10, 10),
        OWNER_PLAYER,
        Loco::Track,
        600,
    );
    let ggi = spawn(
        &mut ggi_sim,
        &r,
        K_GGI,
        (10, 11),
        OWNER_PLAYER,
        Loco::Foot,
        120,
    );
    step_checked(
        &mut ggi_sim,
        &[Command::Board {
            id: ggi,
            carrier: bf,
        }],
    );
    // Target within MinimumRange=2 (1 cell away) -> GGI refuses to fire!
    let too_close = spawn(
        &mut ggi_sim,
        &r,
        K_TARGET,
        (11, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    let evs = step_checked(&mut ggi_sim, &[]);
    assert!(!evs
        .iter()
        .any(|e| matches!(e, Event::OpenToppedFired { shooter, .. } if *shooter == ggi)));
    step_checked(&mut ggi_sim, &[Command::Destroy { id: too_close }]);
    // Air target at range 10 -> GGI fires Secondary Rocket (either on spawn tick or next tick)!
    let jet = ggi_sim.next_id_peek();
    let (jx, jy) = centre((20, 10));
    let evs = step_checked(
        &mut ggi_sim,
        &[
            Command::Spawn {
                kind: K_JET,
                x: jx,
                y: jy,
                loco: Loco::Fly,
                speed: Fix::from_raw(64),
                hp: 200,
                armor: 3,
                weapon: None,
            },
            Command::AssignOwner {
                id: jet,
                owner: OWNER_ENEMY,
            },
        ],
    );
    assert!(evs.iter().any(|e| matches!(
        e,
        Event::OpenToppedFired { shooter, secondary: true, target, .. }
            if *shooter == ggi && *target == jet
    )));

    // Flak Trooper: ground weapon vs ground, dedicated AA secondary vs air!
    let mut fk = s.clone();
    let bf = spawn(
        &mut fk,
        &r,
        K_BFRT,
        (10, 10),
        OWNER_PLAYER,
        Loco::Track,
        600,
    );
    let flakt = spawn(
        &mut fk,
        &r,
        K_FLAKT,
        (10, 11),
        OWNER_PLAYER,
        Loco::Foot,
        100,
    );
    step_checked(
        &mut fk,
        &[Command::Board {
            id: flakt,
            carrier: bf,
        }],
    );
    let jet = fk.next_id_peek();
    let (jx, jy) = centre((19, 10));
    let evs = step_checked(
        &mut fk,
        &[
            Command::Spawn {
                kind: K_JET,
                x: jx,
                y: jy,
                loco: Loco::Fly,
                speed: Fix::from_raw(64),
                hp: 200,
                armor: 3,
                weapon: None,
            },
            Command::AssignOwner {
                id: jet,
                owner: OWNER_ENEMY,
            },
        ],
    );
    assert!(evs.iter().any(|e| matches!(
        e,
        Event::OpenToppedFired { shooter, secondary: true, target, .. }
            if *shooter == flakt && *target == jet
    )));

    // Tanya: OpenTransportWeapon=0 -> uses Pistols (35 * 1.2 = 42), NEVER C4Sapper (2500)!
    let mut tn = s.clone();
    let bf = spawn(
        &mut tn,
        &r,
        K_BFRT,
        (10, 10),
        OWNER_PLAYER,
        Loco::Track,
        600,
    );
    let tanya = spawn(&mut tn, &r, K_TANY, (10, 11), OWNER_PLAYER, Loco::Foot, 125);
    step_checked(
        &mut tn,
        &[Command::Board {
            id: tanya,
            carrier: bf,
        }],
    );
    // Clear BF's own gun before spawning foe (5 cells away, outside foe's splash) so only Tanya hits.
    tn.units.iter_mut().find(|u| u.id == bf).unwrap().weapon = None;
    let foe = spawn(
        &mut tn,
        &r,
        K_TARGET,
        (15, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    tn.transports.inside.get_mut(&bf).unwrap()[0].cooldown = 0;
    let hp_before = tn.ground_unit(foe).unwrap().hp;
    let evs = step_checked(
        &mut tn,
        &[Command::Attack {
            id: bf,
            target: foe,
        }],
    );
    assert!(evs.iter().any(|e| matches!(
        e,
        Event::OpenToppedFired { shooter, secondary: false, .. } if *shooter == tanya
    )));
    assert_eq!(tn.ground_unit(foe).unwrap().hp, hp_before - 42);
}

#[test]
fn yuri_controls_at_extended_range_inside_fortress_and_death_handles_victim() {
    let (mut s, r, _) = scene(true);
    let bf = spawn(&mut s, &r, K_BFRT, (10, 10), OWNER_PLAYER, Loco::Track, 600);
    let yuri = spawn(&mut s, &r, K_YURI, (10, 11), OWNER_PLAYER, Loco::Foot, 100);
    step_checked(
        &mut s,
        &[Command::Board {
            id: yuri,
            carrier: bf,
        }],
    );
    // Enemy at distance 10 (outside 7 + 2 = 9): out of range.
    let far = spawn(
        &mut s,
        &r,
        K_TARGET,
        (20, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    step_checked(&mut s, &[]);
    assert_eq!(s.ground_unit(far).unwrap().owner, OWNER_ENEMY);
    // Enemy at distance 9 (7 + OpenToppedRangeBonus 2 = 9): controlled!
    let victim = spawn(
        &mut s,
        &r,
        K_TARGET,
        (19, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    step_checked(&mut s, &[]);
    assert_eq!(s.ground_unit(victim).unwrap().owner, OWNER_PLAYER);
    assert_eq!(s.mind_controller(victim), Some(yuri));

    // When Fortress dies on open ground, Yuri escapes -> victim STAYS controlled!
    let mut open = s.clone();
    step_checked(&mut open, &[Command::Destroy { id: bf }]);
    assert!(open.ground_unit(yuri).is_some());
    assert_eq!(open.ground_unit(victim).unwrap().owner, OWNER_PLAYER);
    assert_eq!(open.mind_controller(victim), Some(yuri));

    // When Fortress dies on sealed ground, Yuri dies inside -> victim is RELEASED back to OWNER_ENEMY!
    let mut sealed = s.clone();
    let grid = sealed.terrain.as_mut().unwrap();
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            if dx != 0 || dy != 0 {
                grid.set_building((10 + dx) as u16, (10 + dy) as u16, 1, 1, true);
            }
        }
    }
    step_checked(&mut sealed, &[Command::Destroy { id: bf }]);
    assert!(sealed.ground_unit(yuri).is_none());
    assert_eq!(sealed.ground_unit(victim).unwrap().owner, OWNER_ENEMY);
    assert_eq!(sealed.mind_controller(victim), None);
}

#[test]
fn walls_block_passenger_shots_and_older_matches_keep_open_topped_disabled() {
    // Older match: without configure_open_topped, passengers stay silent and saves omit table.
    let (mut old, r, _) = scene(false);
    assert!(!old.uses_open_topped());
    let bf = spawn(
        &mut old,
        &r,
        K_BFRT,
        (10, 10),
        OWNER_PLAYER,
        Loco::Track,
        600,
    );
    let gi = spawn(&mut old, &r, K_GI, (10, 11), OWNER_PLAYER, Loco::Foot, 100);
    let foe = spawn(
        &mut old,
        &r,
        K_TARGET,
        (17, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    step_checked(
        &mut old,
        &[Command::Board {
            id: gi,
            carrier: bf,
        }],
    );
    let evs = step_checked(&mut old, &[]);
    assert!(!evs
        .iter()
        .any(|e| matches!(e, Event::OpenToppedFired { .. })));
    assert_eq!(old.ground_unit(foe).unwrap().hp, 500);

    // Wall between Fortress and target blocks passenger shot (#1888).
    let (mut s, r, _) = scene(true);
    let bf = spawn(&mut s, &r, K_BFRT, (10, 10), OWNER_PLAYER, Loco::Track, 600);
    let gi = spawn(&mut s, &r, K_GI, (10, 11), OWNER_PLAYER, Loco::Foot, 100);
    step_checked(
        &mut s,
        &[Command::Board {
            id: gi,
            carrier: bf,
        }],
    );
    // Place a wall at (13, 10) on the line to (16, 10).
    s.place_wall_produced(K_WALL, 13, 10);
    let foe = spawn(
        &mut s,
        &r,
        K_TARGET,
        (16, 10),
        OWNER_ENEMY,
        Loco::Track,
        500,
    );
    let evs = step_checked(&mut s, &[]);
    assert!(
        !evs.iter()
            .any(|e| matches!(e, Event::OpenToppedFired { shooter, .. } if *shooter == gi)),
        "wall must block SubjectToWalls passenger shot"
    );
    assert_eq!(s.ground_unit(foe).unwrap().hp, 500);
    // Remove the wall: GI immediately fires through!
    s.walls.cells.remove(&(13, 10));
    let evs = step_checked(&mut s, &[]);
    assert!(
        evs.iter()
            .any(|e| matches!(e, Event::OpenToppedFired { shooter, .. } if *shooter == gi)),
        "once wall is gone, passenger fires"
    );
    assert_eq!(s.ground_unit(foe).unwrap().hp, 470);
}

const PAIR: &str = "[General]\nVeteranRatio=1.0\nVeteranCap=2\n[CombatDamage]\nOpenToppedRangeBonus=2\nOpenToppedDamageMultiplier=1.2\n\
    [VehicleTypes]\n0=BFRT\n1=TARGET\n[InfantryTypes]\n0=PAIR\n\
    [BFRT]\nStrength=600\nArmor=heavy\nCost=2000\nPassengers=5\nSizeLimit=2\nOpenTopped=yes\nSpeed=4\nROT=5\n\
    [TARGET]\nStrength=1000\nArmor=heavy\nCost=2500\n\
    [PAIR]\nSize=1\nCost=200\nStrength=100\nArmor=none\nSpeed=4\nPrimary=Two\n\
    [Two]\nDamage=15\nROF=10\nRange=5\nBurst=2\nProjectile=Flak\nWarhead=AP\nSpeed=100\n\
    [Flak]\nAG=yes\nAA=no\n\
    [AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

/// A transport at (10, 10) with one passenger, whose weapon fires two rounds.
fn pair_inside(extra: &str) -> (Sim, u32, u32) {
    let r = Rules::load(
        &IniFile::parse(&format!("{PAIR}{extra}")),
        &IniFile::default(),
    );
    let kinds = ["BFRT", "TARGET", "PAIR"].map(str::to_owned);
    let mut s = Sim::new(7);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.set_field_timing(vec![5; kinds.len()]);
    s.configure_transports(&kinds, &r);
    s.configure_veterancy(&kinds, &r);
    s.configure_target_rules(&kinds, &r);
    s.configure_bursts(&kinds, &r);
    s.enable_ground_fire();
    s.configure_open_topped(&kinds, &r);
    let carrier = place(&mut s, 0, (10, 10), OWNER_PLAYER, 600, None);
    let gun = WeaponSpec::from_rules(&r, "Two");
    let id = place(&mut s, 2, (10, 11), OWNER_PLAYER, 100, gun);
    step_checked(&mut s, &[Command::Board { id, carrier }]);
    assert_eq!(s.passengers(carrier).len(), 1);
    (s, carrier, id)
}

fn place(
    s: &mut Sim,
    kind: u16,
    at: (u16, u16),
    owner: u8,
    hp: i64,
    weapon: Option<WeaponSpec>,
) -> u32 {
    let id = s.next_id_peek();
    let (x, y) = centre(at);
    let foot = kind == 2;
    let spawn = Command::Spawn {
        kind,
        x,
        y,
        loco: if foot { Loco::Foot } else { Loco::Track },
        speed: Fix::from_raw(256),
        hp,
        armor: if foot { 0 } else { 5 },
        weapon,
    };
    step_checked(s, &[spawn, Command::AssignOwner { id, owner }]);
    id
}

/// Who a passenger fires at on each of the next ticks, zero for the ground.
fn rounds(s: &mut Sim, ticks: usize) -> Vec<Option<u32>> {
    (0..ticks)
        .map(|_| {
            step_checked(s, &[]).iter().find_map(|e| match e {
                Event::OpenToppedFired { target, .. } => Some(*target),
                _ => None,
            })
        })
        .collect()
}

#[test]
fn a_passenger_fires_its_whole_burst_and_then_reloads() {
    let (mut s, carrier, id) = pair_inside("");
    let first = place(&mut s, 1, (14, 10), OWNER_ENEMY, 1000, None);
    // It has fired on the tick that put the target down. The second round
    // follows at once and the next pair ten ticks after it.
    let mut expected = vec![None; 12];
    expected[0] = Some(first);
    expected[10] = Some(first);
    expected[11] = Some(first);
    assert_eq!(rounds(&mut s, 12), expected);

    // A target that is gone leaves the rest of the burst unfired, although
    // another stands beside it.
    let second = place(&mut s, 1, (15, 11), OWNER_ENEMY, 1000, None);
    assert_eq!(rounds(&mut s, 9)[7..], [None, Some(first)]);
    step_checked(&mut s, &[Command::Destroy { id: first }]);
    let mut expected = vec![None; 9];
    expected[8] = Some(second);
    assert_eq!(rounds(&mut s, 9), expected);

    // Whoever leaves between two rounds takes only the reload along.
    assert!(s.passengers(carrier)[0].burst.is_some());
    step_checked(&mut s, &[Command::Unload { id: carrier }]);
    let out = s.ground_unit(id).unwrap();
    assert!(out.burst.is_none() && out.cooldown > 0);
}

#[test]
fn a_passenger_fires_its_whole_burst_at_the_ground() {
    let (mut s, carrier, _) = pair_inside("");
    let (x, y) = centre((14, 10));
    let gun = s.passengers(carrier)[0].weapon;
    s.units[0].weapon = gun;
    let order = Command::AttackGround { id: carrier, x, y };
    step_checked(&mut s, &[order]);
    let seen = rounds(&mut s, 22);
    assert_eq!(seen.iter().flatten().count(), 4, "{seen:?}");
    assert!(seen.windows(2).any(|w| w == [Some(0), Some(0)]));
}

/// The transport learns from what its passengers destroy. They learn
/// themselves when its type cannot be promoted, and when they have left.
#[test]
fn a_kill_from_inside_counts_for_the_transport() {
    for (extra, trained) in [("", true), ("[BFRT]\nTrainable=no\n", false)] {
        let (mut s, carrier, id) = pair_inside(extra);
        let foe = place(&mut s, 1, (14, 10), OWNER_ENEMY, 30, None);
        rounds(&mut s, 3);
        assert!(s.ground_unit(foe).is_none());
        let host = s.ground_unit(carrier).unwrap().experience;
        let rider = s.passengers(carrier)[0].experience;
        assert_eq!((host > 0, rider > 0), (trained, !trained));
        assert_eq!(
            s.rank(s.ground_unit(carrier).unwrap()) > Rank::Rookie,
            trained
        );

        step_checked(&mut s, &[Command::Unload { id: carrier }]);
        for _ in 0..20 {
            step_checked(&mut s, &[]);
        }
        let before = s.ground_unit(id).unwrap().experience;
        place(&mut s, 1, (12, 10), OWNER_ENEMY, 15, None);
        for _ in 0..40 {
            step_checked(&mut s, &[]);
        }
        assert_eq!(s.ground_unit(carrier).unwrap().experience, host);
        assert!(s.ground_unit(id).unwrap().experience > before || !trained);
    }
}

/// A transport whose passenger has fired the first of two rounds.
fn between_rounds() -> (Sim, u32, u32) {
    let (mut s, carrier, id) = pair_inside("");
    place(&mut s, 1, (14, 10), OWNER_ENEMY, 1000, None);
    assert!(s.passengers(carrier)[0].burst.is_some());
    (s, carrier, id)
}

#[test]
fn a_save_with_a_burst_no_passenger_could_fire_is_refused() {
    let (s, carrier, id) = between_rounds();
    assert!(s.save_bytes().is_ok());
    for (key, value) in [
        ("target", s.next_id),
        ("target", id),
        ("target", 0),
        ("slot", SECONDARY.into()),
        ("fired", 0),
        ("fired", 2),
    ] {
        let mut bad = s.clone();
        bad.ground_fire = false;
        let guest = &mut bad.transports.inside.get_mut(&carrier).unwrap()[0];
        let mut burst = serde_json::to_value(guest.burst).unwrap();
        burst[key] = value.into();
        guest.burst = serde_json::from_value(burst).unwrap();
        assert!(bad.save_bytes().is_err(), "{key} {value}");
    }
    let mut late = s.clone();
    late.transports.inside.get_mut(&carrier).unwrap()[0].cooldown -= 1;
    assert!(late.save_bytes().is_err());
    let mut fresh = s;
    fresh.transports.inside.get_mut(&carrier).unwrap()[0].shots = 0;
    assert!(fresh.save_bytes().is_err());
}

#[test]
fn a_passenger_thrown_out_between_two_rounds_forgets_the_burst() {
    let (mut s, carrier, id) = pair_inside("");
    // The enemy shoots the transport on the tick of the first round.
    let mut gun = s.passengers(carrier)[0].weapon.unwrap();
    gun.damage = 900;
    gun.projectile_speed = Fix::ZERO;
    let foe = place(&mut s, 1, (14, 10), OWNER_ENEMY, 1000, Some(gun));
    assert!(s.ground_unit(carrier).is_none());
    assert!(s.ground_unit(foe).unwrap().hp < 1000 || !s.projectiles().is_empty());
    let out = s.ground_unit(id).unwrap();
    assert!(out.burst.is_none() && out.cooldown > 0);
}
