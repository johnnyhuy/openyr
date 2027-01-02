use super::*;
use crate::{
    terrain::Loco, BuildingSpec, Command, EngineerAction, Event, Fix, Role, TerrainGrid,
    WeaponSpec, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
};
use yr_formats::IniFile;

const KINDS: [&str; 19] = [
    "NATBNK", "CAPBNK", "MTNK", "SREF", "FV", "HTK", "E1", "HARV", "BFRT", "ROBO", "NO_GUN",
    "MGTK", "DRON", "IVAN", "YURI", "ORCA", "ENG", "WALL", "TARGET",
];

const K_BNK: u16 = 0;
const K_CAPBNK: u16 = 1;
const K_MTNK: u16 = 2;
const K_SREF: u16 = 3;
const K_FV: u16 = 4;
const K_HTK: u16 = 5;
const K_E1: u16 = 6;
const K_HARV: u16 = 7;
const K_BFRT: u16 = 8;
const K_ROBO: u16 = 9;
const K_NOGUN: u16 = 10;
const K_MGTK: u16 = 11;
const K_DRON: u16 = 12;
const K_IVAN: u16 = 13;
const K_YURI: u16 = 14;
const K_ORCA: u16 = 15;
const K_ENG: u16 = 16;
const K_WALL: u16 = 17;
const K_TARGET: u16 = 18;

fn rules() -> Rules {
    Rules::load(
        &IniFile::parse(
            "[General]\n\
             VeteranRatio=1.0\n\
             VeteranCap=2\n\
             RefundPercent=50%\n\
             [CombatDamage]\n\
             BunkerDamageMultiplier=1.3\n\
             BunkerROFMultiplier=1.3\n\
             BunkerWeaponRangeBonus=2\n\
             IvanWarhead=IvanBlastWH\n\
             IvanDamage=200\n\
             IvanTimedDelay=20\n\
             [BuildingTypes]\n0=NATBNK\n1=CAPBNK\n2=WALL\n\
             [NATBNK]\nBunker=yes\nNumberOfDocks=1\nNumberImpassableRows=0\n\
             Strength=1000\nArmor=steel\nCost=400\nCapturable=false\nImmuneToPsionics=no\n\
             [CAPBNK]\nBunker=yes\nNumberOfDocks=1\nNumberImpassableRows=0\n\
             Strength=1000\nArmor=steel\nCost=400\nCapturable=true\nImmuneToPsionics=no\n\
             [WALL]\nWall=yes\nStrength=100\nArmor=concrete\nCost=100\n\
             [VehicleTypes]\n0=MTNK\n1=SREF\n2=FV\n3=HTK\n4=HARV\n5=BFRT\n6=ROBO\n7=NO_GUN\n8=MGTK\n9=DRON\n10=TARGET\n\
             [MTNK]\nTurret=yes\nPrimary=Cannon\nStrength=300\nArmor=heavy\nCost=700\nSpeed=5\nROT=5\nOpportunityFire=yes\n\
             [SREF]\nTurret=yes\nIsChargeTurret=yes\nWeaponCount=2\nWeapon1=PrismBeam\nWeapon2=PrismBeam\n\
             Strength=200\nArmor=light\nCost=1200\nSpeed=4\nROT=5\n\
             [FV]\nTurret=yes\nGunner=yes\nPassengers=1\nSizeLimit=1\nPrimary=Missile\nWeaponCount=2\nWeapon1=Missile\nWeapon2=IFVGun\n\
             Strength=200\nArmor=light\nCost=600\nSpeed=8\nROT=5\n\
             [HTK]\nTurret=yes\nPassengers=5\nSizeLimit=1\nPrimary=FlakGun\nStrength=250\nArmor=light\nCost=500\nSpeed=7\nROT=5\n\
             [HARV]\nTurret=yes\nBunkerable=no\nHarvester=yes\nPrimary=Cannon\nStrength=800\nArmor=heavy\nCost=1400\nSpeed=4\nROT=5\n\
             [BFRT]\nTurret=no\nPassengers=5\nSizeLimit=2\nOpenTopped=yes\nPrimary=Cannon\nStrength=600\nArmor=heavy\nCost=2000\nSpeed=4\nROT=5\n\
             [ROBO]\nTurret=yes\nSpeedType=Hover\nPrimary=Cannon\nStrength=250\nArmor=light\nCost=600\nSpeed=7\nROT=5\n\
             [NO_GUN]\nTurret=yes\nStrength=200\nArmor=light\nCost=300\nSpeed=5\nROT=5\n\
             [MGTK]\nTurret=no\nPrimary=Cannon\nStrength=200\nArmor=light\nCost=1000\nSpeed=6\nROT=5\n\
             [DRON]\nBunkerable=no\nPrimary=DroneJump\nStrength=100\nArmor=light\nCost=500\nSpeed=10\nROT=10\n\
             [TARGET]\nTurret=yes\nPrimary=Cannon\nStrength=500\nArmor=heavy\nCost=700\nSpeed=5\nROT=5\n\
             [AircraftTypes]\n0=ORCA\n\
             [ORCA]\nPrimary=BunkerBuster\nStrength=150\nArmor=light\nCost=1200\nSpeed=14\nROT=5\n\
             [InfantryTypes]\n0=E1\n1=IVAN\n2=YURI\n3=ENG\n\
             [E1]\nSize=1\nIFVMode=1\nPrimary=IFVGun\nStrength=100\nArmor=none\nCost=200\nSpeed=4\n\
             [IVAN]\nSize=1\nIvan=yes\nAttackCursorOnFriendlies=yes\nPrimary=IvanStick\nStrength=100\nArmor=none\nCost=600\nSpeed=4\n\
             [YURI]\nSize=1\nPrimary=MindRay\nStrength=100\nArmor=none\nCost=800\nSpeed=4\n\
             [ENG]\nSize=1\nEngineer=yes\nStrength=75\nArmor=none\nCost=500\nSpeed=4\n\
             [Cannon]\nDamage=100\nROF=26\nRange=5\nProjectile=Shell\nWarhead=AP\nSpeed=60\n\
             [PrismBeam]\nDamage=100\nROF=26\nRange=6\nProjectile=Inv\nWarhead=AP\nSpeed=100\n\
             [Missile]\nDamage=50\nROF=26\nRange=6\nProjectile=Shell\nWarhead=AP\nSpeed=50\n\
             [IFVGun]\nDamage=40\nROF=13\nRange=5\nProjectile=Inv\nWarhead=AP\nSpeed=100\n\
             [FlakGun]\nDamage=30\nROF=20\nRange=5\nProjectile=Inv\nWarhead=AP\nSpeed=100\n\
             [BunkerBuster]\nDamage=150\nROF=30\nRange=8\nProjectile=Inv\nWarhead=ORCAAP\nSpeed=100\n\
             [DroneJump]\nDamage=50\nROF=30\nRange=2\nLimboLaunch=yes\nProjectile=Shell\nWarhead=ParasiteWH\nSpeed=40\n\
             [IvanStick]\nDamage=1\nROF=20\nRange=2\nProjectile=Inv\nWarhead=IvanStickWH\nSpeed=100\n\
             [MindRay]\nDamage=1\nROF=30\nRange=7\nProjectile=Inv\nWarhead=MindWH\nSpeed=100\n\
             [Shell]\nInviso=no\nAG=yes\nAA=no\nSubjectToWalls=yes\n\
             [Inv]\nInviso=yes\nAG=yes\nAA=no\nSubjectToWalls=yes\n\
             [Warheads]\n0=IvanBlastWH\n\
             [AP]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [ORCAAP]\nBullets=yes\nPenetratesBunker=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [ParasiteWH]\nParasite=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [IvanStickWH]\nIvanBomb=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [IvanBlastWH]\nCellSpread=2\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
             [MindWH]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
        ),
        &IniFile::default(),
    )
}

fn scene(enable_bunkers: bool) -> (Sim, Rules) {
    let r = rules();
    let kinds: Vec<String> = KINDS.iter().map(|s| (*s).to_string()).collect();
    let mut s = Sim::new(11);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.set_field_timing(vec![5; kinds.len()]);
    s.configure_turrets(&kinds, &r);
    s.configure_transports(&kinds, &r);
    s.configure_charge_turrets(&kinds, &r);
    s.configure_veterancy(&kinds, &r);
    s.configure_target_rules(&kinds, &r);
    s.configure_blasts(&kinds, &r);
    s.configure_engineers(&kinds, &r);
    s.configure_mind_control(&kinds, &r);
    s.configure_parasites(&kinds, &r);
    s.configure_demolitions(&kinds, &r);
    s.configure_walls(&kinds, &r);
    s.configure_wall_shots(&r);
    s.configure_passing_fire(&kinds, &r);
    s.enable_ground_fire();
    if enable_bunkers {
        s.configure_tank_bunkers(&kinds, &r);
    }
    (s, r)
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

fn place_bunker(s: &mut Sim, kind: u16, cell: (u16, u16), owner: u8) -> u32 {
    let id = s.next_id_peek();
    step_checked(
        s,
        &[Command::PlaceBuilding {
            kind,
            x: cell.0,
            y: cell.1,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 7,
            power: 0,
            owner,
            role: Role::Combat,
        }],
    );
    id
}

fn spawn(s: &mut Sim, r: &Rules, kind: u16, at: (u16, u16), owner: u8, loco: Loco) -> u32 {
    let id = s.next_id_peek();
    let t = r.techno(KINDS[usize::from(kind)]).unwrap();
    let weapon = t
        .primary
        .as_deref()
        .and_then(|w| WeaponSpec::from_rules(r, w));
    let hp = t.strength.unwrap_or(200);
    let armor = if loco == Loco::Track { 5 } else { 0 };
    let (x, y) = centre(at);
    step_checked(
        s,
        &[
            Command::Spawn {
                kind,
                x,
                y,
                loco,
                speed: Fix::from_raw(32),
                hp,
                armor,
                weapon,
            },
            Command::AssignOwner { id, owner },
        ],
    );
    id
}

fn drive_into_bunker(s: &mut Sim, unit: u32, bunker: u32) -> Vec<Event> {
    let mut all = step_checked(
        s,
        &[Command::EnterBuilding {
            id: unit,
            building: bunker,
        }],
    );
    for _ in 0..80 {
        if s.bunker_occupant(bunker) == Some(unit) {
            break;
        }
        all.extend(step_checked(s, &[]));
    }
    assert_eq!(s.bunker_occupant(bunker), Some(unit));
    all
}

#[test]
fn eligible_and_ineligible_vehicle_types_are_enforced() {
    let (mut s, r) = scene(true);
    let bnk = place_bunker(&mut s, K_BNK, (10, 10), OWNER_PLAYER);
    let host = s.buildings().iter().find(|b| b.id == bnk).unwrap().clone();

    // Eligible: MTNK, SREF (charge turret), FV (empty & with passenger), HTK (empty & with passengers).
    for kind in [K_MTNK, K_SREF, K_FV, K_HTK] {
        let u = spawn(&mut s, &r, kind, (9, 10), OWNER_PLAYER, Loco::Track);
        assert!(
            s.can_enter_bunker(s.ground_unit(u).unwrap(), &host),
            "kind {} should be eligible",
            KINDS[usize::from(kind)]
        );
        step_checked(&mut s, &[Command::Remove { id: u }]);
    }

    // Ineligible: Bunkerable=no (HARV, DRON), Turret=no (BFRT, MGTK), Hover (ROBO), no weapon (NO_GUN).
    for kind in [K_HARV, K_DRON, K_BFRT, K_MGTK, K_ROBO, K_NOGUN] {
        let u = spawn(&mut s, &r, kind, (9, 10), OWNER_PLAYER, Loco::Track);
        assert!(
            !s.can_enter_bunker(s.ground_unit(u).unwrap(), &host),
            "kind {} must be refused",
            KINDS[usize::from(kind)]
        );
        step_checked(&mut s, &[Command::Remove { id: u }]);
    }

    // Enemy (or another side) at the door is refused.
    let foe = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_ENEMY, Loco::Track);
    assert!(!s.can_enter_bunker(s.ground_unit(foe).unwrap(), &host));
    step_checked(&mut s, &[Command::Remove { id: foe }]);

    // Harvester role is refused even if its kind were otherwise eligible.
    let harv_role = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    step_checked(
        &mut s,
        &[Command::AssignRole {
            id: harv_role,
            role: Role::Harvester,
        }],
    );
    assert!(!s.can_enter_bunker(s.ground_unit(harv_role).unwrap(), &host));
    step_checked(&mut s, &[Command::Remove { id: harv_role }]);

    // Parasited vehicle is refused (ModEnc Bunkerable).
    let victim = spawn(&mut s, &r, K_MTNK, (15, 10), OWNER_PLAYER, Loco::Track);
    let drone = spawn(&mut s, &r, K_DRON, (16, 10), OWNER_ENEMY, Loco::Track);
    step_checked(
        &mut s,
        &[Command::Attack {
            id: drone,
            target: victim,
        }],
    );
    for _ in 0..30 {
        if s.parasite_in(victim).is_some() {
            break;
        }
        step_checked(&mut s, &[]);
    }
    assert!(s.parasite_in(victim).is_some());
    assert!(!s.can_enter_bunker(s.ground_unit(victim).unwrap(), &host));
}

#[test]
fn bunkered_tank_raises_walls_and_fires_with_damage_rof_and_range_bonuses() {
    let (mut s, r) = scene(true);
    let bnk = place_bunker(&mut s, K_BNK, (10, 10), OWNER_PLAYER);
    let tank = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    let evs = drive_into_bunker(&mut s, tank, bnk);
    assert!(evs.iter().any(|e| matches!(
        e,
        Event::BunkerWalls { building, vehicle, up: true } if *building == bnk && *vehicle == tank
    )));

    // Enemy at (17, 10): distance from bunker centre (11.0, 11.0) to (17.5, 10.5) is ~6.5 cells
    // (outside Cannon's 5-cell range, inside 5 + BunkerWeaponRangeBonus 2 = 7 cells!).
    let foe = spawn(&mut s, &r, K_TARGET, (17, 10), OWNER_ENEMY, Loco::Track);
    let mut fired = false;
    for _ in 0..40 {
        let evs = step_checked(&mut s, &[]);
        if evs.iter().any(|e| matches!(e, Event::Fired { shooter, target, .. } if *shooter == tank && *target == foe)) {
            fired = true;
            break;
        }
    }
    assert!(fired, "bunkered tank must fire with +2 range bonus");
    // ROF = ceil(26 / 1.3) = 20 ticks!
    assert_eq!(s.ground_unit(tank).unwrap().cooldown, 20);
    // Wait for shell to impact: Damage = 100 * 1.3 = 130 (500 -> 370 HP)!
    for _ in 0..30 {
        step_checked(&mut s, &[]);
        if s.ground_unit(foe).unwrap().hp < 500 {
            break;
        }
    }
    assert_eq!(s.ground_unit(foe).unwrap().hp, 370);
}

#[test]
fn a_vehicle_in_its_bunker_faces_the_bottom_left() {
    let (mut s, r) = scene(true);
    let bunker = place_bunker(&mut s, K_BNK, (10, 10), OWNER_PLAYER);
    let tank = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    s.units[0].facing = 30;
    drive_into_bunker(&mut s, tank, bunker);
    assert_eq!(s.ground_unit(tank).unwrap().facing, 128);
}

#[test]
fn non_penetrating_hits_hurt_bunker_and_penetrating_hits_hurt_tank_inside() {
    let (mut s, r) = scene(true);
    let bnk = place_bunker(&mut s, K_BNK, (10, 10), OWNER_PLAYER);
    let tank = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    drive_into_bunker(&mut s, tank, bnk);
    // Disarm bunkered tank so it doesn't kill attackers during the test.
    s.units.iter_mut().find(|u| u.id == tank).unwrap().weapon = None;

    // Ordinary enemy tank fires at the bunkered tank -> bunker takes 100 damage, tank stays at 300 HP!
    let foe = spawn(&mut s, &r, K_TARGET, (15, 10), OWNER_ENEMY, Loco::Track);
    step_checked(
        &mut s,
        &[Command::Attack {
            id: foe,
            target: tank,
        }],
    );
    for _ in 0..40 {
        step_checked(&mut s, &[]);
        if s.buildings().iter().find(|b| b.id == bnk).unwrap().hp < 1000 {
            break;
        }
    }
    assert_eq!(s.buildings().iter().find(|b| b.id == bnk).unwrap().hp, 900);
    assert_eq!(s.ground_unit(tank).unwrap().hp, 300);
    step_checked(&mut s, &[Command::Destroy { id: foe }]);

    // PenetratesBunker=yes attacker (ORCA with ORCAAP, 150 dmg) fires at the BUNKER -> hits the TANK inside!
    let buster = spawn(&mut s, &r, K_ORCA, (16, 10), OWNER_ENEMY, Loco::Fly);
    step_checked(
        &mut s,
        &[Command::Attack {
            id: buster,
            target: bnk,
        }],
    );
    assert_eq!(s.buildings().iter().find(|b| b.id == bnk).unwrap().hp, 900);
    assert_eq!(s.ground_unit(tank).unwrap().hp, 150);

    // Second penetrating shot kills the tank inside -> walls go down, bunker stands empty at 900 HP!
    let mut walls_down = false;
    for _ in 0..35 {
        let evs = step_checked(&mut s, &[]);
        if evs.iter().any(
            |e| matches!(e, Event::BunkerWalls { building, up: false, .. } if *building == bnk),
        ) {
            walls_down = true;
            break;
        }
    }
    assert!(walls_down);
    assert!(s.ground_unit(tank).is_none());
    assert_eq!(s.bunker_occupant(bnk), None);
    assert_eq!(s.buildings().iter().find(|b| b.id == bnk).unwrap().hp, 900);

    // Third penetrating shot against the now-EMPTY bunker hurts the bunker itself!
    for _ in 0..35 {
        step_checked(&mut s, &[]);
        if s.buildings().iter().find(|b| b.id == bnk).unwrap().hp < 900 {
            break;
        }
    }
    assert_eq!(s.buildings().iter().find(|b| b.id == bnk).unwrap().hp, 750);
}

#[test]
fn bunker_death_sale_capture_and_owner_loss_handle_reloading_and_aiming_tank() {
    let (mut base, r) = scene(true);
    let bnk = place_bunker(&mut base, K_CAPBNK, (10, 10), OWNER_PLAYER);
    let tank = spawn(&mut base, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    drive_into_bunker(&mut base, tank, bnk);
    let foe = spawn(&mut base, &r, K_TARGET, (16, 10), OWNER_ENEMY, Loco::Track);
    // Give tank a reload and an attack order (unit) or ground aim.
    base.units
        .iter_mut()
        .find(|u| u.id == tank)
        .unwrap()
        .cooldown = 12;
    step_checked(
        &mut base,
        &[Command::Attack {
            id: tank,
            target: foe,
        }],
    );

    // 1. Bunker dies -> tank survives at bunker centre with reload and attack intact.
    let mut dead = base.clone();
    step_checked(&mut dead, &[Command::Destroy { id: bnk }]);
    assert!(dead.buildings().iter().all(|b| b.id != bnk));
    let u = dead.ground_unit(tank).expect("tank survives bunker death");
    assert!(!dead.is_bunkered(tank));
    assert!(u.cooldown > 0);

    // 2. Bunker is sold -> tank survives and credits refunded!
    let mut sold = base.clone();
    let credits_before = sold.credits();
    step_checked(
        &mut sold,
        &[Command::Sell {
            id: bnk,
            cost: 400,
            percent: Decimal::parse("0.5").unwrap(),
        }],
    );
    assert!(sold.ground_unit(tank).is_some());
    assert!(!sold.is_bunkered(tank));
    assert_eq!(sold.credits(), credits_before + 200);

    // 3. Bunker captured by Engineer (Capturable=true) -> walls lower and tank exits cleanly!
    let mut cap = base.clone();
    // Place enemy bunker with enemy tank, capture with player Engineer.
    let e_bnk = place_bunker(&mut cap, K_CAPBNK, (20, 10), OWNER_ENEMY);
    let e_tank = spawn(&mut cap, &r, K_MTNK, (19, 10), OWNER_ENEMY, Loco::Track);
    drive_into_bunker(&mut cap, e_tank, e_bnk);
    cap.units
        .iter_mut()
        .find(|u| u.id == e_tank)
        .unwrap()
        .cooldown = 10;
    let eng = spawn(&mut cap, &r, K_ENG, (19, 11), OWNER_PLAYER, Loco::Foot);
    step_checked(
        &mut cap,
        &[Command::Engineer {
            id: eng,
            building: e_bnk,
            action: EngineerAction::Capture,
        }],
    );
    for _ in 0..30 {
        step_checked(&mut cap, &[]);
        if cap
            .buildings()
            .iter()
            .find(|b| b.id == e_bnk)
            .unwrap()
            .owner
            == OWNER_PLAYER
        {
            break;
        }
    }
    assert_eq!(
        cap.buildings()
            .iter()
            .find(|b| b.id == e_bnk)
            .unwrap()
            .owner,
        OWNER_PLAYER
    );
    assert_eq!(cap.bunker_occupant(e_bnk), None);
    assert_eq!(cap.ground_unit(e_tank).unwrap().owner, OWNER_ENEMY);

    // 4. Ground-aiming tank inside bunker when bunker dies -> tank survives cleanly.
    let mut grnd = base.clone();
    let (gx, gy) = centre((15, 10));
    step_checked(
        &mut grnd,
        &[Command::AttackGround {
            id: tank,
            x: gx,
            y: gy,
        }],
    );
    assert_eq!(
        grnd.ground_unit(tank).unwrap().attack_ground,
        Some((gx, gy))
    );
    step_checked(&mut grnd, &[Command::Destroy { id: bnk }]);
    assert!(grnd.ground_unit(tank).is_some());
    assert!(!grnd.is_bunkered(tank));

    // 5. Bunker loses its owner (becomes OWNER_NEUTRAL) -> walls lower, tank exits cleanly!
    let mut lost = base.clone();
    lost.on_bunker_owner_changed(bnk, OWNER_NEUTRAL);
    step_checked(&mut lost, &[]);
    assert_eq!(lost.bunker_occupant(bnk), None);
    assert!(lost.ground_unit(tank).is_some());
}

#[test]
fn orders_to_bunkered_tank_and_transport_bomb_mind_control_and_walls() {
    let (mut s, r) = scene(true);
    let bnk = place_bunker(&mut s, K_BNK, (10, 10), OWNER_PLAYER);
    let tank = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    drive_into_bunker(&mut s, tank, bnk);
    let b_centre = s.buildings().iter().find(|b| b.id == bnk).unwrap().centre();

    // Attack out of range: tank stays inside bunker (never moves out to chase).
    let far = spawn(&mut s, &r, K_TARGET, (26, 10), OWNER_ENEMY, Loco::Track);
    step_checked(
        &mut s,
        &[Command::Attack {
            id: tank,
            target: far,
        }],
    );
    for _ in 0..10 {
        step_checked(&mut s, &[]);
    }
    assert!(s.is_bunkered(tank));
    assert_eq!(
        (
            s.ground_unit(tank).unwrap().x,
            s.ground_unit(tank).unwrap().y
        ),
        b_centre
    );

    // Stop: clears attack order while staying inside.
    step_checked(&mut s, &[Command::Stop { id: tank }]);
    assert!(s.is_bunkered(tank));
    assert_eq!(s.ground_unit(tank).unwrap().attack, None);

    // Deploy: refused while inside bunker.
    let yard = BuildingSpec {
        w: 2,
        h: 2,
        hp: 1000,
        armor: 7,
        power: 0,
        role: Role::ConstructionYard,
        adjacent: 2,
        base_normal: true,
        free_unit: None,
        slaves: None,
        water_bound: false,
    };
    assert!(!s.can_deploy(tank, K_MTNK, &yard));
    step_checked(
        &mut s,
        &[Command::Deploy {
            id: tank,
            vehicle_kind: K_MTNK,
            building_kind: K_BNK,
            building: yard,
        }],
    );
    assert!(s.is_bunkered(tank));

    // Guard (AttackMove at bunker): stays inside!
    step_checked(
        &mut s,
        &[Command::AttackMove {
            id: tank,
            x: b_centre.0,
            y: b_centre.1,
        }],
    );
    assert!(s.is_bunkered(tank));

    // Wall blocks bunkered tank's SubjectToWalls shot (#1888).
    s.place_wall_produced(K_WALL, 13, 10);
    let mid = spawn(&mut s, &r, K_TARGET, (16, 10), OWNER_ENEMY, Loco::Track);
    step_checked(
        &mut s,
        &[Command::Attack {
            id: tank,
            target: mid,
        }],
    );
    for _ in 0..20 {
        let evs = step_checked(&mut s, &[]);
        assert!(!evs
            .iter()
            .any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == tank)));
    }
    step_checked(&mut s, &[Command::Destroy { id: mid }]);
    step_checked(&mut s, &[Command::Destroy { id: far }]);

    // Move out: lowers walls and drives to destination!
    let (mx, my) = centre((6, 10));
    let evs = step_checked(
        &mut s,
        &[Command::Move {
            id: tank,
            x: mx,
            y: my,
        }],
    );
    assert!(evs.iter().any(|e| matches!(
        e,
        Event::BunkerWalls { building, vehicle, up: false } if *building == bnk && *vehicle == tank
    )));
    assert!(!s.is_bunkered(tank));

    // Loaded transport (FV with E1 inside) enters bunker, cannot unload while inside!
    let fv = spawn(&mut s, &r, K_FV, (9, 10), OWNER_PLAYER, Loco::Track);
    let e1 = spawn(&mut s, &r, K_E1, (9, 11), OWNER_PLAYER, Loco::Foot);
    step_checked(
        &mut s,
        &[Command::Board {
            id: e1,
            carrier: fv,
        }],
    );
    assert_eq!(s.passengers(fv).len(), 1);
    drive_into_bunker(&mut s, fv, bnk);
    assert!(!s.can_unload(s.ground_unit(fv).unwrap()));
    step_checked(&mut s, &[Command::Evacuate { building: bnk }]);
    assert!(!s.is_bunkered(fv));
    assert!(s.can_unload(s.ground_unit(fv).unwrap()));
    step_checked(&mut s, &[Command::Remove { id: fv }]);

    // Vehicle with an Ivan bomb enters bunker; bomb keeps burning and blows up!
    let bombed = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    let ivan = spawn(&mut s, &r, K_IVAN, (8, 10), OWNER_PLAYER, Loco::Foot);
    step_checked(
        &mut s,
        &[Command::Attack {
            id: ivan,
            target: bombed,
        }],
    );
    assert!(s.bomb_on(bombed).is_some());
    drive_into_bunker(&mut s, bombed, bnk);
    let mut blew = false;
    for _ in 0..25 {
        let evs = step_checked(&mut s, &[]);
        if evs.iter().any(|e| matches!(e, Event::BombExploded { .. })) {
            blew = true;
            break;
        }
    }
    assert!(
        blew,
        "bomb on bunkered vehicle must keep burning and detonate"
    );
    step_checked(&mut s, &[Command::Remove { id: ivan }]);
    step_checked(&mut s, &[Command::Evacuate { building: bnk }]);
    step_checked(&mut s, &[Command::Remove { id: bombed }]);

    // Mind-controlled enemy tank enters player's bunker; when Yuri dies, tank reverts to enemy and may drive out.
    let _enemy_anchor = spawn(&mut s, &r, K_TARGET, (28, 28), OWNER_ENEMY, Loco::Track);
    let enemy_tank = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_ENEMY, Loco::Track);
    let yuri = spawn(&mut s, &r, K_YURI, (9, 13), OWNER_PLAYER, Loco::Foot);
    step_checked(
        &mut s,
        &[Command::Attack {
            id: yuri,
            target: enemy_tank,
        }],
    );
    assert_eq!(s.ground_unit(enemy_tank).unwrap().owner, OWNER_PLAYER);
    drive_into_bunker(&mut s, enemy_tank, bnk);
    step_checked(&mut s, &[Command::Destroy { id: yuri }]);
    assert_eq!(s.ground_unit(enemy_tank).unwrap().owner, OWNER_ENEMY);
    assert!(s.is_bunkered(enemy_tank));
    step_checked(
        &mut s,
        &[Command::Move {
            id: enemy_tank,
            x: mx,
            y: my,
        }],
    );
    assert!(!s.is_bunkered(enemy_tank));
}

#[test]
fn older_matches_keep_tank_bunkers_inert_and_omit_table_from_save() {
    let (mut old, r) = scene(false);
    assert!(!old.uses_tank_bunkers());
    let bnk = place_bunker(&mut old, K_BNK, (10, 10), OWNER_PLAYER);
    let tank = spawn(&mut old, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    let host = old
        .buildings()
        .iter()
        .find(|b| b.id == bnk)
        .unwrap()
        .clone();
    assert!(!old.can_enter_bunker(old.ground_unit(tank).unwrap(), &host));
    step_checked(
        &mut old,
        &[Command::EnterBuilding {
            id: tank,
            building: bnk,
        }],
    );
    for _ in 0..10 {
        step_checked(&mut old, &[]);
    }
    assert_eq!(old.bunker_occupant(bnk), None);
}

/// The site warhead does not penetrate bunkers, so radiation counts as any
/// other blast around one. Outside it the same tank is hurt.
#[test]
fn a_tank_in_its_bunker_takes_no_radiation() {
    let (mut s, r) = scene(true);
    let glow = Rules::load(
        &IniFile::parse(
            "[Radiation]\nRadDurationMultiple=1\nRadApplicationDelay=16\nRadLevelMax=500\n\
             RadLevelDelay=90\nRadLightDelay=90\nRadLevelFactor=0.2\nRadLightFactor=0.1\n\
             RadTintFactor=1.0\nRadColor=0,255,0\nRadSiteWarhead=Site\n\
             [Warheads]\n0=Site\n1=Fallout\n\
             [Site]\nRadiation=yes\nVerses=100%,100%,100%,50%,10%,10%,0%,0%,0%,100%,100%\n\
             [Fallout]\nCellSpread=6\n\
             [VehicleTypes]\n0=MTNK\n[MTNK]\nPrimary=Dirt\n\
             [Dirt]\nDamage=1\nROF=10\nRange=5\nWarhead=Fallout\nRadLevel=500\n",
        ),
        &IniFile::default(),
    );
    let kinds: Vec<String> = KINDS.iter().map(|s| (*s).to_string()).collect();
    s.configure_radiation(&kinds, &glow);
    let bunker = place_bunker(&mut s, K_BNK, (10, 10), OWNER_PLAYER);
    let inside = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    drive_into_bunker(&mut s, inside, bunker);
    let beside = spawn(&mut s, &r, K_MTNK, (12, 12), OWNER_PLAYER, Loco::Track);
    let place = s.ground_unit(inside).map(|u| (u.x, u.y)).unwrap();
    let dirt = glow.weapons.get("Dirt").unwrap().source_id();
    s.radiate_from_weapon(Some(dirt), place);
    for _ in 0..40 {
        step_checked(&mut s, &[]);
    }
    let hp = |s: &Sim, id| s.ground_unit(id).unwrap().hp;
    assert_eq!(hp(&s, inside), 300);
    let hurt = hp(&s, beside);
    assert!(hurt < 300, "{hurt}");
    assert_eq!(s.buildings()[0].hp, 1000);

    let (x, y) = centre((14, 10));
    let out = Command::Move { id: inside, x, y };
    step_checked(&mut s, &[out]);
    for _ in 0..40 {
        step_checked(&mut s, &[]);
    }
    assert_eq!(s.bunker_occupant(bunker), None);
    assert!(hp(&s, inside) < 300);
}

/// A bunker with steel armour, a tank with heavy armour, and whoever shoots.
/// Each pair names a warhead and what it does to heavy and to steel.
const SHOOTERS: &str = "[BuildingTypes]\n0=BUNKER\n1=TOWER\n\
    [BUNKER]\nBunker=yes\nStrength=1000\nArmor=steel\nCost=400\nImmuneToPsionics=no\n\
    [TOWER]\nPrimary=SoftShot\nStrength=500\nArmor=steel\nCost=400\n\
    [VehicleTypes]\n0=TANK\n1=PIERCE\n2=BLAST\n3=FIST\n4=DEEP\n\
    [InfantryTypes]\n0=MIND\n1=PRIME\n\
    [TANK]\nTurret=yes\nPrimary=TankShot\nStrength=300\nArmor=heavy\nCost=700\nSpeed=5\nROT=5\n\
    [PIERCE]\nPrimary=PierceShot\nStrength=300\nArmor=heavy\nCost=700\nSpeed=5\nROT=5\n\
    [BLAST]\nPrimary=BlastShot\nStrength=300\nArmor=heavy\nCost=700\nSpeed=5\nROT=5\n\
    [DEEP]\nPrimary=DeepShot\nStrength=300\nArmor=heavy\nCost=700\nSpeed=5\nROT=5\n\
    [FIST]\nPrimary=FistShot\nStrength=300\nArmor=heavy\nCost=700\nSpeed=5\nROT=5\n\
    [MIND]\nPrimary=MindShot\nStrength=100\nArmor=none\nCost=800\nSpeed=4\n\
    [PRIME]\nPrimary=PrimeShot\nStrength=100\nArmor=none\nCost=800\nSpeed=4\n\
    [TankShot]\nDamage=100\nROF=26\nRange=5\nProjectile=Inv\nWarhead=AP\n\
    [SoftShot]\nDamage=100\nROF=26\nRange=8\nSpeed=60\nProjectile=Ball\nWarhead=SoftWH\n\
    [PierceShot]\nDamage=100\nROF=26\nRange=6\nProjectile=Inv\nWarhead=PierceWH\n\
    [BlastShot]\nDamage=100\nROF=26\nRange=6\nSpeed=60\nProjectile=Ball\nWarhead=BlastWH\n\
    [DeepShot]\nDamage=100\nROF=26\nRange=6\nSpeed=60\nProjectile=Ball\nWarhead=DeepWH\n\
    [FistShot]\nDamage=100\nROF=26\nRange=1.4\nProjectile=Inv\nWarhead=AP\n\
    [MindShot]\nDamage=1\nROF=30\nRange=7\nProjectile=Inv\nWarhead=MindWH\n\
    [PrimeShot]\nDamage=1\nROF=30\nRange=7\nProjectile=Inv\nWarhead=PrimeWH\n\
    [Inv]\nInviso=yes\nAG=yes\nAA=no\n\
    [Ball]\nAG=yes\nAA=no\n\
    [AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
    [SoftWH]\nVerses=100%,100%,100%,100%,100%,100%,50%,50%,50%,100%,100%\n\
    [PierceWH]\nPenetratesBunker=yes\nVerses=100%,100%,100%,100%,100%,100%,0%,0%,0%,100%,100%\n\
    [BlastWH]\nPenetratesBunker=yes\nCellSpread=3\nPercentAtMax=1\n\
    Verses=100%,100%,100%,100%,100%,100%,0%,0%,0%,100%,100%\n\
    [DeepWH]\nPenetratesBunker=yes\nCellSpread=3\nPercentAtMax=1\n\
    Verses=100%,100%,100%,100%,100%,100%,1%,1%,1%,100%,100%\n\
    [MindWH]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,0%,0%,0%,100%,100%\n\
    [PrimeWH]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";
const TYPES: [&str; 9] = [
    "BUNKER", "TOWER", "TANK", "PIERCE", "BLAST", "FIST", "DEEP", "MIND", "PRIME",
];

/// The bunker belongs to `side` and has a tank without a weapon inside.
fn loaded(side: u8) -> (Sim, Rules, u32, u32) {
    loaded_by(side, SHOOTERS)
}

fn loaded_by(side: u8, rules: &str) -> (Sim, Rules, u32, u32) {
    let r = Rules::load(&IniFile::parse(rules), &IniFile::default());
    let kinds: Vec<String> = TYPES.iter().map(|s| (*s).to_string()).collect();
    let mut s = Sim::new(11);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.set_field_timing(vec![5; kinds.len()]);
    s.configure_turrets(&kinds, &r);
    s.configure_target_rules(&kinds, &r);
    s.configure_blasts(&kinds, &r);
    s.configure_mind_control(&kinds, &r);
    s.configure_defences(&kinds, &r);
    s.enable_ground_fire();
    s.configure_tank_bunkers(&kinds, &r);
    let bunker = place_bunker(&mut s, 0, (10, 10), side);
    let tank = put(&mut s, &r, "TANK", (9, 10), side);
    drive_into_bunker(&mut s, tank, bunker);
    s.units[0].weapon = None;
    (s, r, bunker, tank)
}

fn put(s: &mut Sim, r: &Rules, name: &str, at: (u16, u16), owner: u8) -> u32 {
    let id = s.next_id_peek();
    let t = r.techno(name).unwrap();
    let foot = t.kind == TechnoKind::Infantry;
    let (x, y) = centre(at);
    let weapon = WeaponSpec::from_rules(r, t.primary.as_deref().unwrap());
    let kind = TYPES.iter().position(|k| *k == name).unwrap() as u16;
    let spawn = Command::Spawn {
        kind,
        x,
        y,
        loco: if foot { Loco::Foot } else { Loco::Track },
        speed: Fix::from_raw(256),
        hp: t.strength.unwrap(),
        armor: if foot { 0 } else { 5 },
        weapon,
    };
    step_checked(s, &[spawn, Command::AssignOwner { id, owner }]);
    id
}

fn health(s: &Sim, bunker: u32, tank: u32) -> (i64, i64) {
    let b = s.buildings().iter().find(|b| b.id == bunker).unwrap();
    (b.hp, s.ground_unit(tank).unwrap().hp)
}

/// Order `name` to attack the tank or its bunker and report what both keep.
fn shot_at(name: &str, at_bunker: bool) -> (i64, i64) {
    let (mut s, r, bunker, tank) = loaded(OWNER_PLAYER);
    let id = put(&mut s, &r, name, (6, 10), OWNER_ENEMY);
    let target = if at_bunker { bunker } else { tank };
    step_checked(&mut s, &[Command::Attack { id, target }]);
    for _ in 0..20 {
        step_checked(&mut s, &[]);
    }
    health(&s, bunker, tank)
}

#[test]
fn a_penetrating_shot_has_to_hurt_the_bunker_to_reach_inside() {
    for at_bunker in [false, true] {
        for name in ["PIERCE", "BLAST"] {
            assert_eq!(shot_at(name, at_bunker), (1000, 300), "{name} {at_bunker}");
        }
        // One percent against steel is enough, and the bunker keeps it all.
        assert_eq!(shot_at("DEEP", at_bunker), (1000, 200), "{at_bunker}");
        assert_eq!(shot_at("TANK", at_bunker), (900, 300), "{at_bunker}");
    }
}

#[test]
fn a_blast_beside_the_bunker_follows_the_same_rule() {
    for (name, left) in [("BLAST", 300), ("DEEP", 200)] {
        let (mut s, r, bunker, tank) = loaded(OWNER_PLAYER);
        let beside = put(&mut s, &r, "TANK", (12, 12), OWNER_PLAYER);
        s.units.iter_mut().find(|u| u.id == beside).unwrap().weapon = None;
        let id = put(&mut s, &r, name, (15, 12), OWNER_ENEMY);
        let attack = Command::Attack { id, target: beside };
        step_checked(&mut s, &[attack]);
        for _ in 0..20 {
            step_checked(&mut s, &[]);
        }
        assert_eq!(s.ground_unit(beside).unwrap().hp, 200, "{name}");
        assert_eq!(health(&s, bunker, tank), (1000, left), "{name}");
    }
}

#[test]
fn a_defence_hurts_the_bunker_by_the_armour_of_the_bunker() {
    let (mut s, _, bunker, tank) = loaded(OWNER_PLAYER);
    place_bunker(&mut s, 1, (14, 10), OWNER_ENEMY);
    for _ in 0..40 {
        step_checked(&mut s, &[]);
        if health(&s, bunker, tank).0 < 1000 {
            break;
        }
    }
    assert_eq!(health(&s, bunker, tank), (950, 300));
}

#[test]
fn a_fist_finds_nobody_in_a_bunker() {
    let (mut s, r, bunker, tank) = loaded(OWNER_PLAYER);
    let fist = put(&mut s, &r, "FIST", (9, 11), OWNER_ENEMY);
    let order = |s: &mut Sim, target| {
        step_checked(s, &[Command::Attack { id: fist, target }]);
        s.ground_unit(fist).unwrap().attack
    };
    assert_eq!(order(&mut s, tank), None);
    assert_eq!(order(&mut s, bunker), Some(bunker));
    step_checked(&mut s, &[Command::Evacuate { building: bunker }]);
    assert_eq!(s.bunker_occupant(bunker), None);
    assert_eq!(order(&mut s, tank), Some(tank));
}

/// Whoever can control buildings takes the tank out of a loaded bunker, and
/// the bunker once it is empty. The tank stays inside until it is sent away.
#[test]
fn mind_control_takes_the_vehicle_out_of_a_loaded_bunker() {
    for at_bunker in [false, true] {
        let (mut s, r, bunker, tank) = loaded(OWNER_ENEMY);
        let target = if at_bunker { bunker } else { tank };
        let weak = put(&mut s, &r, "MIND", (7, 10), OWNER_PLAYER);
        assert!(!s.can_control(weak, tank, true));
        assert!(!s.can_control(weak, bunker, true));
        let prime = put(&mut s, &r, "PRIME", (10, 21), OWNER_PLAYER);
        assert!(s.can_control(prime, target, true));
        assert!(!s.can_control(prime, bunker, false));
        step_checked(&mut s, &[Command::Attack { id: prime, target }]);
        for _ in 0..60 {
            step_checked(&mut s, &[]);
        }
        let owner = |s: &Sim| s.ground_unit(tank).unwrap().owner;
        let host = |s: &Sim| s.buildings()[0].owner;
        assert_eq!((owner(&s), host(&s)), (OWNER_PLAYER, OWNER_ENEMY));
        assert_eq!(s.bunker_occupant(bunker), Some(tank));

        let (x, y) = centre((6, 14));
        step_checked(&mut s, &[Command::Move { id: tank, x, y }]);
        assert_eq!(s.bunker_occupant(bunker), None);
        for _ in 0..60 {
            step_checked(&mut s, &[]);
        }
        assert_eq!(s.ground_unit(tank).map(|u| (u.x, u.y)), Some((x, y)));
        assert!(s.can_control(prime, bunker, true));
        assert!(!s.can_control(weak, bunker, true));
        assert!(!s.can_control(prime, bunker, false));
    }
}

#[test]
fn whether_a_loaded_bunker_can_be_controlled_depends_on_the_vehicle() {
    let immune_tank = SHOOTERS.replace("[TANK]\n", "[TANK]\nImmuneToPsionics=yes\n");
    let immune_bunker = SHOOTERS.replace("ImmuneToPsionics=no", "ImmuneToPsionics=yes");
    for (rules, taken) in [(immune_tank, false), (immune_bunker, true)] {
        let (mut s, r, bunker, tank) = loaded_by(OWNER_ENEMY, &rules);
        let prime = put(&mut s, &r, "PRIME", (10, 21), OWNER_PLAYER);
        assert_eq!(s.can_control(prime, tank, true), taken);
        assert_eq!(s.can_control(prime, bunker, true), taken);
        let attack = Command::Attack {
            id: prime,
            target: bunker,
        };
        step_checked(&mut s, &[attack]);
        for _ in 0..60 {
            step_checked(&mut s, &[]);
        }
        let side = if taken { OWNER_PLAYER } else { OWNER_ENEMY };
        assert_eq!(s.ground_unit(tank).unwrap().owner, side);
        assert_eq!(s.buildings()[0].owner, OWNER_ENEMY);
    }
}

#[test]
fn a_bunker_of_one_cell_lets_nobody_in() {
    for (size, enters) in [((1, 1), false), ((2, 1), true), ((1, 2), true)] {
        let (mut s, r, first, _) = loaded(OWNER_PLAYER);
        step_checked(&mut s, &[Command::Destroy { id: first }]);
        let building = s.next_id_peek();
        let place = Command::PlaceBuilding {
            kind: 0,
            x: 20,
            y: 20,
            w: size.0,
            h: size.1,
            hp: 1000,
            armor: 7,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        };
        step_checked(&mut s, &[place]);
        let id = put(&mut s, &r, "TANK", (19, 20), OWNER_PLAYER);
        step_checked(&mut s, &[Command::EnterBuilding { id, building }]);
        for _ in 0..60 {
            step_checked(&mut s, &[]);
        }
        assert_eq!(s.bunker_occupant(building).is_some(), enters, "{size:?}");
    }
}

/// Fragments of a shell beside the bunker hit the bunker and the vehicle
/// beside it, and not the tank inside.
#[test]
fn fragments_spare_a_tank_in_its_bunker() {
    let (mut s, r) = scene(true);
    let plan = Rules::load(
        &IniFile::parse(
            "[VehicleTypes]\n0=Shooter\n[Shooter]\nPrimary=Cannon\n\
             [Cannon]\nDamage=100\nROF=26\nRange=5\nProjectile=Parts\nWarhead=AP\nSpeed=60\n\
             [Fragment]\nDamage=15\nROF=10\nRange=3\nProjectile=Shell\nWarhead=AP\nSpeed=60\n\
             [Parts]\nInviso=yes\nShrapnelWeapon=Fragment\nShrapnelCount=5\n\
             [Shell]\nInviso=no\nAG=yes\nAA=no\n\
             [AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
        ),
        &IniFile::default(),
    );
    let kinds: Vec<String> = KINDS.iter().map(|s| (*s).to_string()).collect();
    s.configure_split_shots(&kinds, &plan);
    let bunker = place_bunker(&mut s, K_BNK, (10, 10), OWNER_PLAYER);
    let tank = spawn(&mut s, &r, K_MTNK, (9, 10), OWNER_PLAYER, Loco::Track);
    drive_into_bunker(&mut s, tank, bunker);
    let near = spawn(&mut s, &r, K_TARGET, (8, 10), OWNER_PLAYER, Loco::Track);
    let other = spawn(&mut s, &r, K_TARGET, (8, 12), OWNER_PLAYER, Loco::Track);
    let foe = spawn(&mut s, &r, K_TARGET, (5, 10), OWNER_ENEMY, Loco::Track);
    for u in &mut s.units {
        u.weapon = u.weapon.filter(|_| u.id == foe);
    }
    let order = Command::Attack {
        id: foe,
        target: near,
    };
    step_checked(&mut s, &[order]);
    for _ in 0..25 {
        step_checked(&mut s, &[]);
    }
    assert!(s.ground_unit(near).unwrap().hp <= 400);
    assert!(s.ground_unit(other).unwrap().hp < 500);
    assert_eq!(s.ground_unit(tank).unwrap().hp, 300);
    assert!(s.buildings()[0].hp < 1000);
}

#[test]
fn missing_and_negative_bunker_bonuses_follow_the_page() {
    let bonus = |text: &str| {
        let text = format!("[CombatDamage]\n{text}\n{SHOOTERS}");
        let r = Rules::load(&IniFile::parse(&text), &IniFile::default());
        let kinds: Vec<String> = TYPES.iter().map(|s| (*s).to_string()).collect();
        let mut s = Sim::new(1);
        s.configure_tank_bunkers(&kinds, &r);
        (s.bunkers.range_bonus(), s.bunkers.damage_factor())
    };
    let times = |text| Decimal::parse(text).unwrap();
    assert_eq!(bonus(""), (512, Decimal::ONE));
    let set = "BunkerWeaponRangeBonus=3\nBunkerDamageMultiplier=-1.3";
    assert_eq!(bonus(set), (768, times("1.3")));
}

/// An order from far away leads up to the bunker, whichever of the two it
/// names.
#[test]
fn attackers_come_up_to_a_loaded_bunker() {
    for at_bunker in [true, false] {
        let (mut s, r, bunker, tank) = loaded(OWNER_PLAYER);
        let id = put(&mut s, &r, "TANK", (22, 10), OWNER_ENEMY);
        let target = if at_bunker { bunker } else { tank };
        step_checked(&mut s, &[Command::Attack { id, target }]);
        for _ in 0..120 {
            step_checked(&mut s, &[]);
        }
        let (left, kept) = health(&s, bunker, tank);
        assert!(left < 1000, "{at_bunker}");
        assert_eq!(kept, 300);
    }
}
