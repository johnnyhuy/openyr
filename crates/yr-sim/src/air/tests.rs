use super::*;
use crate::{
    building::building_role, terrain::TerrainGrid, Command, Event, Factory, Product, Role, Sim,
    UnitSpec, WeaponSpec, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

mod joins;

const PAD: u16 = 0;
const ORCA: u16 = 1;
const BEAG: u16 = 2;
const TANK: u16 = 3;
const FLAK: u16 = 4;
const PLANT: u16 = 5;
const YURI: u16 = 6;
const ENGI: u16 = 7;

fn kinds() -> Vec<String> {
    [
        "GAAIRC", "ORCA", "BEAG", "MTNK", "HTK", "INDP", "YURI", "ENGI",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

fn air_rules(extra_rules: &str, extra_art: &str) -> Rules {
    let mut rules_ini = IniFile::parse(
        "[General]\nFlightLevel=1500\nReloadRate=.3\nPadAircraft=ORCA,BEAG\nSeparateAircraft=yes\n\
         VeteranRatio=1\nVeteranCap=2\n\
         [BuildingTypes]\n0=GAAIRC\n1=INDP\n\
         [AircraftTypes]\n0=ORCA\n1=BEAG\n\
         [VehicleTypes]\n0=MTNK\n1=HTK\n\
         [InfantryTypes]\n0=YURI\n1=ENGI\n\
         [GAAIRC]\nFactory=AircraftType\nHelipad=yes\nUnitReload=yes\nNumberOfDocks=4\n\
         Strength=600\nArmor=steel\nCost=1000\nCapturable=yes\nImmuneToPsionics=no\n\
         [INDP]\nFactoryPlant=yes\nAircraftCostBonus=0.75\nStrength=1000\nArmor=wood\nCost=2500\n\
         [ORCA]\nStrength=150\nArmor=light\nCost=1200\nSpeed=14\nROT=3\nAmmo=1\n\
         Dock=GAAIRC\nAirportBound=yes\nFighter=yes\nLandable=yes\nPreventAttackMove=yes\n\
         CanPassiveAquire=no\nCanRetaliate=no\nPipScale=Ammo\nImmuneToPsionics=yes\n\
         Primary=Maverick\nElitePrimary=MaverickE\n\
         [BEAG]\nStrength=200\nArmor=light\nCost=1200\nSpeed=14\nROT=3\nAmmo=1\n\
         Dock=GAAIRC\nAirportBound=yes\nFighter=yes\nLandable=yes\nPreventAttackMove=yes\n\
         CanPassiveAquire=no\nCanRetaliate=no\nPipScale=Ammo\nImmuneToPsionics=yes\n\
         Primary=Maverick2\nElitePrimary=Maverick2E\n\
         [MTNK]\nStrength=300\nArmor=heavy\nCost=700\nSpeed=6\nPrimary=Cannon\n\
         [HTK]\nStrength=250\nArmor=light\nCost=500\nSpeed=8\nPrimary=FlakGun\n\
         [YURI]\nStrength=100\nArmor=none\nCost=800\nSpeed=5\nPrimary=MindRay\n\
         [ENGI]\nStrength=75\nArmor=none\nCost=500\nSpeed=4\nEngineer=yes\n\
         [Maverick]\nDamage=150\nROF=10\nRange=6\nSpeed=70\nProjectile=AGM\nWarhead=ORCAAP\n\
         [MaverickE]\nDamage=300\nROF=10\nRange=9\nSpeed=70\nProjectile=AGM\nWarhead=ORCAAP\n\
         [Maverick2]\nDamage=200\nROF=10\nRange=6\nSpeed=70\nProjectile=AGM\nWarhead=ORCAAP\n\
         [Maverick2E]\nDamage=400\nROF=10\nRange=9\nSpeed=70\nProjectile=AGM\nWarhead=ORCAAP\n\
         [Cannon]\nDamage=60\nROF=30\nRange=5\nSpeed=40\nProjectile=Shell\nWarhead=AP\n\
         [FlakGun]\nDamage=80\nROF=10\nRange=8\nSpeed=100\nProjectile=FlakProj\nWarhead=FlakWH\n\
         [MindRay]\nDamage=1\nROF=30\nRange=7\nSpeed=100\nProjectile=MindProj\nWarhead=MindWH\n\
         [AGM]\nAA=no\nAG=yes\n\
         [Shell]\nAA=no\nAG=yes\n\
         [FlakProj]\nAA=yes\nAG=yes\n\
         [MindProj]\nInviso=yes\nAA=yes\nAG=yes\n\
         [ORCAAP]\nCellSpread=1\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,75%,100%,100%\n\
         [AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
         [FlakWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
         [MindWH]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
    );
    rules_ini.merge_from(&IniFile::parse(extra_rules));
    let mut art_ini = IniFile::parse(
        "[GAAIRC]\nFoundation=3x2\nDockingOffset0=0,-128,0\nDockingOffset1=0,128,0\n\
         DockingOffset2=256,-128,0\nDockingOffset3=256,128,0\n\
         [INDP]\nFoundation=3x3\n",
    );
    art_ini.merge_from(&IniFile::parse(extra_art));
    Rules::load(&rules_ini, &art_ini)
}

fn flat_grid(w: usize, h: usize) -> TerrainGrid {
    TerrainGrid::from_tiles(
        0,
        0,
        w,
        h,
        (0..h as u16).flat_map(move |y| (0..w as u16).map(move |x| (x, y, 0, 13, 0))),
    )
}

fn flat_sim(rules: &Rules) -> Sim {
    let mut sim = Sim::new(42);
    sim.set_terrain(flat_grid(40, 40));
    let k = kinds();
    sim.configure_target_rules(&k, rules);
    sim.configure_blasts(&k, rules);
    sim.configure_suicides(&k, rules);
    sim.configure_veterancy(&k, rules);
    sim.configure_mind_control(&k, rules);
    sim.configure_support(&k, rules);
    sim.configure_engineers(&k, rules);
    sim.configure_air(&k, rules);
    sim.set_credits(50_000);
    sim
}

fn place_airfield(sim: &mut Sim, x: u16, y: u16, owner: u8) -> u32 {
    let id = sim.next_id_peek();
    sim.step(&[Command::PlaceBuilding {
        kind: PAD,
        x,
        y,
        w: 3,
        h: 2,
        hp: 600,
        armor: 7,
        power: -50,
        owner,
        role: Role::Airfield,
    }]);
    id
}

fn orca_spec(rules: &Rules, kind_name: &str) -> UnitSpec {
    let t = rules.techno(kind_name).unwrap();
    UnitSpec {
        loco: Loco::Fly,
        speed: Fix::from_raw((t.speed.unwrap() as i32) * 256 / 10),
        hp: t.strength.unwrap(),
        armor: t.armor.unwrap() as u8,
        weapon: WeaponSpec::from_rules(rules, t.primary.as_deref().unwrap()),
        role: Role::Combat,
    }
}

fn build_aircraft(sim: &mut Sim, rules: &Rules, kind: u16, name: &str) -> u32 {
    let before = sim.units().len();
    sim.step(&[Command::Produce {
        factory: Factory::Aircraft,
        kind,
        product: Product::Unit(orca_spec(rules, name)),
        cost: 100,
        ticks: 2,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
        if sim.units().len() > before {
            return sim.units().last().unwrap().id;
        }
    }
    panic!("aircraft did not finish building");
}

fn roundtrip(sim: &Sim) -> Sim {
    let bytes = sim.save_bytes().expect("save_bytes must succeed");
    let loaded = Sim::from_save_bytes(&bytes).expect("from_save_bytes must succeed");
    assert_eq!(sim.state_hash(), loaded.state_hash());
    assert_eq!(bytes, loaded.save_bytes().unwrap());
    loaded
}

#[test]
fn four_docks_use_exact_lepton_offsets_and_fifth_waits_for_free_slot() {
    let rules = air_rules("", "");
    assert_eq!(
        building_role(rules.techno("GAAIRC").unwrap()),
        Role::Airfield
    );
    assert_eq!(Factory::Aircraft.role(), Role::Airfield);
    assert!(!Factory::Aircraft.uses_yard());
    assert_eq!(Factory::Aircraft.setup_host(), Factory::Aircraft);

    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    assert!(!sim.buildings()[0].accepts_rally());

    let expected = [
        (Fix::from_raw(11 * 256 + 128), Fix::from_raw(10 * 256 + 128)),
        (Fix::from_raw(11 * 256 + 128), Fix::from_raw(11 * 256 + 128)),
        (Fix::from_raw(12 * 256 + 128), Fix::from_raw(10 * 256 + 128)),
        (Fix::from_raw(12 * 256 + 128), Fix::from_raw(11 * 256 + 128)),
    ];
    let mut ids = Vec::new();
    for (slot, want) in expected.into_iter().enumerate() {
        let id = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
        ids.push(id);
        let u = sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!((u.x, u.y), want, "dock slot {slot}");
        assert_eq!(u.altitude(), 0);
        assert_eq!(
            u.flight().unwrap().phase,
            FlightPhase::Docked {
                pad,
                slot: slot as u8
            }
        );
        assert_eq!(sim.unit_ammo(u), Some((1, 1)));
    }
    assert!(!sim.has_free_pad_for(OWNER_PLAYER, ORCA));

    // A 5th aircraft order is refused while all 4 docks are reserved.
    let credits_full = sim.credits();
    sim.step(&[Command::Produce {
        factory: Factory::Aircraft,
        kind: BEAG,
        product: Product::Unit(orca_spec(&rules, "BEAG")),
        cost: 100,
        ticks: 2,
    }]);
    assert_eq!(sim.units().len(), 4);
    assert!(sim.production().is_empty());
    assert_eq!(sim.credits(), credits_full);

    // Even when all 4 Harriers take off, their home docks stay reserved so a 5th is still refused.
    let moves: Vec<Command> = ids
        .iter()
        .map(|&id| Command::Move {
            id,
            x: Fix::from_int(25),
            y: Fix::from_int(25),
        })
        .collect();
    sim.step(&moves);
    for _ in 0..20 {
        sim.step(&[]);
    }
    sim.step(&[Command::Produce {
        factory: Factory::Aircraft,
        kind: BEAG,
        product: Product::Unit(orca_spec(&rules, "BEAG")),
        cost: 100,
        ticks: 2,
    }]);
    assert_eq!(sim.units().len(), 4);
    assert!(sim.production().is_empty());

    // Building a second airfield opens 4 docks so the 5th starts and spawns on pad2 dock 0.
    let pad2 = place_airfield(&mut sim, 16, 10, OWNER_PLAYER);
    sim.step(&[Command::Produce {
        factory: Factory::Aircraft,
        kind: BEAG,
        product: Product::Unit(orca_spec(&rules, "BEAG")),
        cost: 100,
        ticks: 2,
    }]);
    for _ in 0..4 {
        sim.step(&[]);
    }
    assert_eq!(sim.units().len(), 5);
    assert!(sim.production().is_empty());
    let fifth = sim.units().last().unwrap();
    assert_eq!(fifth.kind, BEAG);
    assert_eq!(
        fifth.flight().unwrap().phase,
        FlightPhase::Docked { pad: pad2, slot: 0 }
    );
}

#[test]
fn sortie_takes_off_fires_one_missile_returns_lands_and_reloads_in_270_ticks() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");

    // Spawn an enemy tank across the map.
    let tank = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(24) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 500,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_ENEMY,
        },
    ]);

    // Order attack; check every phase and verify save/load roundtrip on every single tick!
    sim.step(&[Command::Attack {
        id: orca,
        target: tank,
    }]);
    let mut saw_takeoff = false;
    let mut saw_airborne = false;
    let mut saw_returning = false;
    let mut saw_landing = false;
    let mut docked_empty_tick = None;

    for _ in 0..200 {
        let u = sim.units().iter().find(|u| u.id == orca).unwrap();
        let phase = u.flight().unwrap().phase;
        match phase {
            FlightPhase::TakingOff => saw_takeoff = true,
            FlightPhase::Airborne => {
                saw_airborne = true;
                assert_eq!(u.altitude(), 1500);
            }
            FlightPhase::Returning { pad: p, slot: 0 } => {
                assert_eq!(p, pad);
                assert_eq!(sim.unit_ammo(u), Some((0, 1)));
                saw_returning = true;
            }
            FlightPhase::Landing { pad: p, slot: 0 } => {
                assert_eq!(p, pad);
                saw_landing = true;
            }
            FlightPhase::Docked { pad: p, slot: 0 } if saw_landing => {
                assert_eq!(p, pad);
                assert_eq!(u.altitude(), 0);
                assert_eq!(sim.unit_ammo(u), Some((0, 1)));
                docked_empty_tick = Some(sim.tick());
                break;
            }
            _ => {}
        }
        // Save/load roundtrip at every tick of the sortie.
        sim = roundtrip(&sim);
        sim.step(&[]);
    }
    assert!(saw_takeoff && saw_airborne && saw_returning && saw_landing);
    assert!(docked_empty_tick.is_some(), "orca should land back on pad");
    let target_hp = sim.units().iter().find(|u| u.id == tank).unwrap().hp;
    assert_eq!(target_hp, 350, "Maverick deals 150 damage");

    // Empty docked aircraft refuses attack order until reloaded.
    sim.step(&[Command::Attack {
        id: orca,
        target: tank,
    }]);
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert!(u.is_docked(), "empty aircraft must stay docked to reload");

    // ReloadRate=.3 = 270 ticks. One tick already ran above, so 268 more ticks leaves 0 ammo.
    for _ in 0..268 {
        sim.step(&[]);
    }
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert_eq!(sim.unit_ammo(u), Some((0, 1)), "tick 269 still empty");
    sim = roundtrip(&sim);
    sim.step(&[]);
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert_eq!(sim.unit_ammo(u), Some((1, 1)), "tick 270 reloads 1 round");
    assert_eq!(u.flight().unwrap().reload_left, 0);
}

#[test]
fn prevent_attack_move_no_passive_acquire_and_stop_and_return_orders() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");

    // Enemy right next to the pad: docked ORCA does not passively acquire.
    let foe = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(14) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: foe,
            owner: OWNER_ENEMY,
        },
    ]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.units().iter().find(|u| u.id == orca).unwrap().attack,
        None
    );
    assert_eq!(sim.units().iter().find(|u| u.id == foe).unwrap().hp, 300);

    // AttackMove is refused by PreventAttackMove=yes.
    sim.step(&[Command::AttackMove {
        id: orca,
        x: Fix::from_int(20),
        y: Fix::from_int(20),
    }]);
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert!(u.is_docked(), "PreventAttackMove keeps ORCA docked");

    // Stop while docked keeps it docked.
    sim.step(&[Command::Stop { id: orca }]);
    assert!(sim
        .units()
        .iter()
        .find(|u| u.id == orca)
        .unwrap()
        .is_docked());

    // Move takes off, flies to waypoint, and enters Circling without passively attacking foe.
    sim.step(&[Command::Move {
        id: orca,
        x: Fix::from_int(15) + Fix::from_raw(128),
        y: Fix::from_int(10) + Fix::from_raw(128),
    }]);
    for _ in 0..150 {
        sim.step(&[]);
    }
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert!(matches!(
        u.flight().unwrap().phase,
        FlightPhase::Circling { .. }
    ));
    assert_eq!(u.altitude(), 1500);
    assert_eq!(sim.units().iter().find(|u| u.id == foe).unwrap().hp, 300);

    // Clicking owned airfield (EnterBuilding) returns the circling aircraft to its pad.
    let pad_b = sim.buildings()[0].clone();
    assert!(sim.can_return_to_pad(u, &pad_b));
    sim.step(&[Command::EnterBuilding {
        id: orca,
        building: pad,
    }]);
    for _ in 0..180 {
        sim.step(&[]);
    }
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert_eq!(
        u.flight().unwrap().phase,
        FlightPhase::Docked { pad, slot: 0 }
    );
}

#[test]
fn ground_only_weapons_miss_air_while_aa_shoots_down_and_credits_kill_on_impact() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");

    // Put ORCA in the air at (20, 10).
    sim.step(&[Command::Move {
        id: orca,
        x: Fix::from_int(20) + Fix::from_raw(128),
        y: Fix::from_int(10) + Fix::from_raw(128),
    }]);
    for _ in 0..60 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .altitude(),
        1500
    );

    // Spawn an enemy ground-only tank (AA=no) and a bystander tank under the crash path.
    let tank = sim.next_id_peek();
    let cannon = WeaponSpec::from_rules(&rules, "Cannon");
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(21) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: cannon,
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_ENEMY,
        },
    ]);
    let tank_ref = sim.units().iter().find(|u| u.id == tank).unwrap();
    assert!(!sim.can_attack_target(tank_ref, orca));
    sim.step(&[Command::Attack {
        id: tank,
        target: orca,
    }]);
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(sim.units().iter().find(|u| u.id == orca).unwrap().hp, 150);

    // Spawn an enemy AA Flak Track (AA=yes) that shoots down the Harrier.
    let flak = sim.next_id_peek();
    let flak_gun = WeaponSpec::from_rules(&rules, "FlakGun");
    sim.step(&[
        Command::Spawn {
            kind: FLAK,
            x: Fix::from_int(22) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 250,
            armor: 3,
            weapon: flak_gun,
        },
        Command::AssignOwner {
            id: flak,
            owner: OWNER_ENEMY,
        },
    ]);
    let flak_ref = sim.units().iter().find(|u| u.id == flak).unwrap();
    assert!(sim.can_attack_target(flak_ref, orca));
    sim.step(&[Command::Attack {
        id: flak,
        target: orca,
    }]);

    let mut saw_falling = false;
    let mut saw_crashed = false;
    let mut saw_died = false;
    let mut falling_facings = Vec::new();
    for _ in 0..80 {
        sim.step(&[]);
        for ev in sim.drain_events() {
            if matches!(ev, Event::AirCrashed { id, .. } if id == orca) {
                saw_crashed = true;
            }
            if matches!(ev, Event::Died { id } if id == orca) {
                saw_died = true;
            }
        }
        if let Some(u) = sim.units().iter().find(|u| u.id == orca) {
            if u.is_falling() {
                saw_falling = true;
                assert_eq!(u.hp, 0);
                assert!(u.altitude() > 0);
                falling_facings.push(u.facing);
                // Falling wreck ignores orders and cannot be targeted.
                assert!(!sim
                    .can_attack_target(sim.units().iter().find(|x| x.id == flak).unwrap(), orca));
                // Home dock was freed immediately on crash start.
                assert!(sim.has_free_pad_for(OWNER_PLAYER, ORCA));
                sim = roundtrip(&sim);
            }
        } else {
            break;
        }
    }
    assert!(saw_falling && saw_crashed && saw_died);
    assert!(
        falling_facings.windows(2).any(|w| w[0] != w[1]),
        "Fighter=yes crashes in a curve"
    );
    // Flak Track received veterancy XP for the kill at ground impact.
    let flak_after = sim.units().iter().find(|u| u.id == flak).unwrap();
    assert!(flak_after.experience > 0, "killer credited at crash impact");
}

#[test]
fn crash_impact_applies_primary_weapon_blast_to_ground_units() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");

    // Put ORCA airborne with zero speed so it impacts right on top of a ground victim.
    sim.step(&[Command::Move {
        id: orca,
        x: Fix::from_int(20) + Fix::from_raw(128),
        y: Fix::from_int(10) + Fix::from_raw(128),
    }]);
    for _ in 0..50 {
        sim.step(&[]);
    }
    let idx = sim.units.iter().position(|u| u.id == orca).unwrap();
    sim.units[idx].speed = Fix::ZERO;
    let crash_pos = (sim.units[idx].x, sim.units[idx].y);

    let victim = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: crash_pos.0,
            y: crash_pos.1,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: victim,
            owner: OWNER_ENEMY,
        },
    ]);

    // Order ORCA to return, then destroy its last pad so it enters Falling and crashes onto the tank.
    sim.step(&[Command::EnterBuilding {
        id: orca,
        building: pad,
    }]);
    sim.step(&[Command::Destroy { id: pad }]);
    assert!(sim
        .units()
        .iter()
        .find(|u| u.id == orca)
        .unwrap()
        .is_falling());
    for _ in 0..30 {
        sim.step(&[]);
        if sim.units().iter().all(|u| u.id != orca) {
            break;
        }
    }
    assert!(sim.units().iter().all(|u| u.id != orca));
    let victim_hp = sim.units().iter().find(|u| u.id == victim).unwrap().hp;
    assert_eq!(victim_hp, 150, "ORCA crash fires Maverick (150 damage)");
}

#[test]
fn pad_loss_destroys_docked_aircraft_and_relocates_airborne_when_another_pad_exists() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad1 = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let pad2 = place_airfield(&mut sim, 18, 10, OWNER_PLAYER);
    let docked_orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let flying_orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");

    // Send the second aircraft flying while the first stays docked on pad1.
    sim.step(&[Command::Move {
        id: flying_orca,
        x: Fix::from_int(25) + Fix::from_raw(128),
        y: Fix::from_int(20) + Fix::from_raw(128),
    }]);
    for _ in 0..25 {
        sim.step(&[]);
    }
    assert!(sim
        .units()
        .iter()
        .find(|u| u.id == docked_orca)
        .unwrap()
        .is_docked());
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == flying_orca)
            .unwrap()
            .altitude(),
        1500
    );

    // Destroying pad1 kills docked_orca with the pad, while flying_orca reassigns to pad2.
    sim.step(&[Command::Destroy { id: pad1 }]);
    assert!(sim.units().iter().all(|u| u.id != docked_orca));
    let survivor = sim.units().iter().find(|u| u.id == flying_orca).unwrap();
    assert!(!survivor.is_falling());
    assert_eq!(survivor.flight().unwrap().home, Some((pad2, 0)));
    sim = roundtrip(&sim);

    // Order flying_orca home to pad2, then destroy pad2 so it crashes at once.
    sim.step(&[Command::EnterBuilding {
        id: flying_orca,
        building: pad2,
    }]);
    sim.step(&[Command::Destroy { id: pad2 }]);
    let crashing = sim.units().iter().find(|u| u.id == flying_orca).unwrap();
    assert!(crashing.is_falling());
}

#[test]
fn pad_sale_and_mind_control_and_capture_relocate_or_clear_docked_aircraft() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad1 = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let pad2 = place_airfield(&mut sim, 18, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");

    // Selling pad1 while pad2 exists sends the docked aircraft returning to pad2.
    sim.step(&[Command::Sell {
        id: pad1,
        cost: 1000,
        percent: Decimal::HALF,
    }]);
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert_eq!(
        u.flight().unwrap().phase,
        FlightPhase::Returning { pad: pad2, slot: 0 }
    );
    assert_eq!(u.flight().unwrap().home, Some((pad2, 0)));
    sim = roundtrip(&sim);

    // ORCA is ImmuneToPsionics=yes, while GAAIRC is ImmuneToPsionics=no.
    let yuri = sim.next_id_peek();
    let mind_ray = WeaponSpec::from_rules(&rules, "MindRay");
    sim.step(&[
        Command::Spawn {
            kind: YURI,
            x: Fix::from_int(17) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: mind_ray,
        },
        Command::AssignOwner {
            id: yuri,
            owner: OWNER_ENEMY,
        },
    ]);
    assert!(!sim.can_control(yuri, orca, true));
    assert!(sim.can_control(yuri, pad2, true));

    // Climb for a couple ticks while still returning, then let Yuri mind-control pad2.
    for _ in 0..3 {
        sim.step(&[]);
    }
    assert!(matches!(
        sim.units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .flight()
            .unwrap()
            .phase,
        FlightPhase::Returning { .. }
    ));
    sim.step(&[Command::Attack {
        id: yuri,
        target: pad2,
    }]);
    for _ in 0..3 {
        sim.step(&[]);
    }
    let pad2_owner = sim.buildings().iter().find(|b| b.id == pad2).unwrap().owner;
    assert_eq!(pad2_owner, OWNER_ENEMY);
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert!(
        u.is_falling(),
        "losing last pad to mind control crashes returning aircraft"
    );
    roundtrip(&sim);
}

#[test]
fn engineer_capture_of_enemy_airfield_transfers_docked_aircraft() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let enemy_pad = place_airfield(&mut sim, 10, 10, OWNER_ENEMY);
    let _enemy_pad2 = place_airfield(&mut sim, 20, 10, OWNER_ENEMY);
    let enemy_orca = sim
        .spawn_docked(OWNER_ENEMY, ORCA, &orca_spec(&rules, "ORCA"), enemy_pad)
        .unwrap();
    let engi = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: ENGI,
            x: Fix::from_int(9) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 75,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: engi,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.step(&[Command::Engineer {
        id: engi,
        building: enemy_pad,
        action: crate::EngineerAction::Capture,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
        if sim
            .buildings()
            .iter()
            .find(|b| b.id == enemy_pad)
            .unwrap()
            .owner
            == OWNER_PLAYER
        {
            break;
        }
    }
    assert_eq!(
        sim.buildings()
            .iter()
            .find(|b| b.id == enemy_pad)
            .unwrap()
            .owner,
        OWNER_PLAYER
    );
    let u = sim.units().iter().find(|u| u.id == enemy_orca).unwrap();
    assert_eq!(
        u.owner, OWNER_PLAYER,
        "captured airfield must transfer its docked aircraft to the engineer's side"
    );
    assert_eq!(
        u.flight().unwrap().phase,
        FlightPhase::Docked {
            pad: enemy_pad,
            slot: 0
        }
    );
    roundtrip(&sim);
}

#[test]
fn padless_map_placed_aircraft_do_not_crash() {
    let rules = air_rules("", "");
    let mut sim = Sim::new(7);
    sim.set_terrain(flat_grid(30, 30));
    let neutral_plane = sim.next_id_peek();
    sim.step(&[Command::Spawn {
        kind: ORCA,
        x: Fix::from_int(12) + Fix::from_raw(128),
        y: Fix::from_int(12) + Fix::from_raw(128),
        loco: Loco::Fly,
        speed: Fix::from_raw(358),
        hp: 150,
        armor: 3,
        weapon: None,
    }]);
    let player_plane = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: ORCA,
            x: Fix::from_int(16) + Fix::from_raw(128),
            y: Fix::from_int(12) + Fix::from_raw(128),
            loco: Loco::Fly,
            speed: Fix::from_raw(358),
            hp: 150,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id: player_plane,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.configure_air(&kinds(), &rules);
    for _ in 0..30 {
        sim.step(&[]);
    }
    let np = sim.units().iter().find(|u| u.id == neutral_plane).unwrap();
    assert_eq!(np.owner, OWNER_NEUTRAL);
    assert!(np.flight().is_none(), "neutral padless map prop stays put");
    let pp = sim.units().iter().find(|u| u.id == player_plane).unwrap();
    let f = pp
        .flight()
        .expect("player padless map aircraft must have flight state");
    assert!(!f.pad_bound, "padless map aircraft must not be pad-bound");
    assert_eq!(f.home, None);
    assert_eq!(f.altitude, 1500);
    assert!(matches!(f.phase, FlightPhase::Circling { .. }));
    assert!(
        pp.hp > 0 && !pp.is_falling(),
        "padless player plane circles without crashing"
    );
    let pos_before = (pp.x, pp.y);
    let mut loaded = roundtrip(&sim);
    let pp_after_load = loaded
        .units()
        .iter()
        .find(|u| u.id == player_plane)
        .unwrap();
    assert!(
        !pp_after_load.flight().unwrap().pad_bound,
        "save must preserve pad_bound=false for padless map-placed aircraft"
    );
    for _ in 0..30 {
        loaded.step(&[]);
    }
    let pp_later = loaded
        .units()
        .iter()
        .find(|u| u.id == player_plane)
        .unwrap();
    assert!(pp_later.hp > 0 && !pp_later.is_falling());
    assert!(matches!(
        pp_later.flight().unwrap().phase,
        FlightPhase::Circling { .. }
    ));
    assert_ne!(
        (pp_later.x, pp_later.y),
        pos_before,
        "padless map aircraft keeps circling after reload"
    );
}

#[test]
fn factory_plant_aircraft_cost_bonus_applies_to_aircraft_queue() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    assert_eq!(
        sim.support_cost(OWNER_PLAYER, Factory::Aircraft, 1200),
        1200
    );
    sim.step(&[Command::PlaceBuilding {
        kind: PLANT,
        x: 5,
        y: 5,
        w: 3,
        h: 3,
        hp: 1000,
        armor: 6,
        power: -200,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    assert_eq!(sim.support_cost(OWNER_PLAYER, Factory::Aircraft, 1200), 900);
    roundtrip(&sim);
}

#[test]
fn save_validation_rejects_malformed_air_state_and_old_saves_stay_unchanged() {
    // Legacy sim without configure_air has no air table, loads cleanly from
    // pre-planes save bytes, and preserves setup fingerprint, hash and bytes.
    let mut legacy = Sim::new(42);
    legacy.set_terrain(flat_grid(20, 20));
    let tank = legacy.next_id_peek();
    legacy.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(5) + Fix::from_raw(128),
            y: Fix::from_int(5) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::from_raw(64),
            hp: 300,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_PLAYER,
        },
    ]);
    let bytes_before = legacy.save_bytes().unwrap();
    let hash_before = legacy.state_hash();
    let fp_before = legacy.setup_fingerprint_bytes().unwrap();
    assert!(!bytes_before.windows(5).any(|w| w == b"\"air\""));
    assert!(!bytes_before.windows(8).any(|w| w == b"\"flight\""));
    assert!(!legacy.uses_air_rules());

    let rules = air_rules("", "");
    let mut with_air = legacy.clone();
    with_air.configure_air(&kinds(), &rules);
    assert!(with_air.uses_air_rules());
    assert_ne!(with_air.state_hash(), hash_before);
    assert_eq!(with_air.setup_fingerprint_bytes().unwrap(), fp_before);

    let mut loaded_legacy = Sim::from_save_bytes(&bytes_before).unwrap();
    assert!(!loaded_legacy.uses_air_rules());
    assert_eq!(loaded_legacy.state_hash(), hash_before);
    assert_eq!(loaded_legacy.save_bytes().unwrap(), bytes_before);
    loaded_legacy.step(&[]);
    legacy.step(&[]);
    assert_eq!(loaded_legacy.state_hash(), legacy.state_hash());

    // Malformed saves must be rejected.
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let a1 = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let a2 = build_aircraft(&mut sim, &rules, ORCA, "ORCA");

    // 1. Flight state without air rules.
    let mut bad = sim.clone();
    bad.air = Air::default();
    assert!(bad.save_bytes().is_err());

    // 2. Duplicate dock reservation.
    let mut bad = sim.clone();
    bad.units[1].flight.as_mut().unwrap().home = Some((pad, 0));
    bad.units[1].flight.as_mut().unwrap().phase = FlightPhase::Docked { pad, slot: 0 };
    bad.units[1].x = bad.units[0].x;
    bad.units[1].y = bad.units[0].y;
    assert!(bad.save_bytes().is_err());

    // 3. Docked with non-zero altitude.
    let mut bad = sim.clone();
    bad.units[0].flight.as_mut().unwrap().altitude = 100;
    assert!(bad.save_bytes().is_err());

    // 4. Falling with positive HP.
    let mut bad = sim.clone();
    bad.units[0].flight.as_mut().unwrap().home = None;
    bad.units[0].flight.as_mut().unwrap().altitude = 500;
    bad.units[0].flight.as_mut().unwrap().phase = FlightPhase::Falling {
        killer: None,
        curve: 1,
    };
    assert!(bad.save_bytes().is_err());

    // 5. Falling with zero altitude.
    let mut bad = sim.clone();
    bad.units[0].hp = 0;
    bad.units[0].flight.as_mut().unwrap().home = None;
    bad.units[0].flight.as_mut().unwrap().altitude = 0;
    bad.units[0].flight.as_mut().unwrap().phase = FlightPhase::Falling {
        killer: None,
        curve: 1,
    };
    assert!(bad.save_bytes().is_err());

    // 6. Guard set on PreventAttackMove aircraft.
    let mut bad = sim.clone();
    bad.units[0].guard = Some((Fix::from_int(5), Fix::from_int(5)));
    assert!(bad.save_bytes().is_err());

    // 7. Non-zero reload timer when already at max ammo.
    let mut bad = sim.clone();
    bad.units[0].flight.as_mut().unwrap().reload_left = 10;
    assert!(bad.save_bytes().is_err());

    let _ = (a1, a2);
}

#[test]
fn docked_aircraft_can_be_attacked_by_ground_only_weapons() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let tank = sim.next_id_peek();
    let cannon = WeaponSpec::from_rules(&rules, "Cannon");
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(15) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: cannon,
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_ENEMY,
        },
    ]);
    let tank_ref = sim.units().iter().find(|u| u.id == tank).unwrap();
    assert!(
        sim.can_attack_target(tank_ref, orca),
        "a ground-only cannon must be able to target a parked Harrier"
    );
    sim.step(&[Command::Attack {
        id: tank,
        target: orca,
    }]);
    for _ in 0..40 {
        sim.step(&[]);
    }
    let hp = sim.units().iter().find(|u| u.id == orca).unwrap().hp;
    assert!(
        hp < 150,
        "ground cannon must damage a parked Harrier, hp={hp}"
    );
}

#[test]
fn parked_plane_is_ground_for_aa_blasts_orders_and_ivan_bombs() {
    let extra = "[CombatDamage]\nIvanTimedDelay=40\nIvanDamage=60\nIvanWarhead=IvanWH\n\
         [Warheads]\n0=ORCAAP\n1=AP\n2=FlakWH\n3=MindWH\n4=IvanSetWH\n5=IvanWH\n\
         [VehicleTypes]\n2=SAM\n\
         [InfantryTypes]\n2=IVAN\n\
         [SAM]\nStrength=200\nArmor=light\nSpeed=4\nPrimary=SamGun\n\
         [SamGun]\nDamage=50\nROF=10\nRange=8\nSpeed=100\nProjectile=SamProj\nWarhead=FlakWH\n\
         [SamProj]\nAA=yes\nAG=no\n\
         [IVAN]\nStrength=100\nArmor=none\nSpeed=4\nPrimary=IvanBomb\n\
         [IvanBomb]\nDamage=1\nROF=10\nRange=4\nProjectile=IvanP\nWarhead=IvanSetWH\n\
         [IvanP]\nInviso=yes\nAA=no\nAG=yes\n\
         [IvanSetWH]\nIvanBomb=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
         [IvanWH]\nCellSpread=2\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
         [AP]\nCellSpread=2\nPercentAtMax=1\n";
    let rules = air_rules(extra, "");
    let mut k = kinds();
    k.push("SAM".into());
    k.push("IVAN".into());
    let sam_kind = 8u16;
    let ivan_kind = 9u16;

    let mut sim = Sim::new(77);
    sim.set_terrain(flat_grid(40, 40));
    sim.configure_target_rules(&k, &rules);
    sim.configure_naval(&k, &rules);
    sim.configure_blasts(&k, &rules);
    sim.configure_suicides(&k, &rules);
    sim.configure_veterancy(&k, &rules);
    sim.configure_mind_control(&k, &rules);
    sim.configure_support(&k, &rules);
    sim.configure_engineers(&k, &rules);
    sim.configure_demolitions(&k, &rules);
    sim.configure_air(&k, &rules);
    sim.set_credits(50_000);

    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let sam = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: sam_kind,
            x: Fix::from_int(15) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 200,
            armor: 1,
            weapon: WeaponSpec::from_rules(&rules, "SamGun"),
        },
        Command::AssignOwner {
            id: sam,
            owner: OWNER_ENEMY,
        },
    ]);
    let tank = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(15) + Fix::from_raw(128),
            y: Fix::from_int(11) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: WeaponSpec::from_rules(&rules, "Cannon"),
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_ENEMY,
        },
    ]);
    let ivan = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: ivan_kind,
            x: Fix::from_int(16) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: WeaponSpec::from_rules(&rules, "IvanBomb"),
        },
        Command::AssignOwner {
            id: ivan,
            owner: OWNER_ENEMY,
        },
    ]);

    // While docked: AA-only SAM cannot target it, ground tank and Crazy Ivan can.
    let sam_ref = sim.units().iter().find(|u| u.id == sam).unwrap();
    let tank_ref = sim.units().iter().find(|u| u.id == tank).unwrap();
    let ivan_ref = sim.units().iter().find(|u| u.id == ivan).unwrap();
    assert!(!sim.can_attack_target(sam_ref, orca));
    assert!(sim.can_attack_target(tank_ref, orca));
    assert!(sim.can_attack_target(ivan_ref, orca));

    // Ground blast on the airfield damages the parked plane.
    let pad_id = sim.buildings()[0].id;
    let hp_before_blast = sim.units().iter().find(|u| u.id == orca).unwrap().hp;
    sim.step(&[Command::Attack {
        id: tank,
        target: pad_id,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
        if sim.units().iter().find(|u| u.id == orca).unwrap().hp < hp_before_blast {
            break;
        }
    }
    assert!(
        sim.units().iter().find(|u| u.id == orca).unwrap().hp < hp_before_blast,
        "ground blast on the pad must hurt a parked plane"
    );

    // Crazy Ivan sticks a bomb on the parked plane; tank targets the parked plane directly.
    sim.step(&[
        Command::Attack {
            id: ivan,
            target: orca,
        },
        Command::Attack {
            id: tank,
            target: orca,
        },
    ]);
    for _ in 0..10 {
        sim.step(&[]);
        if sim.bomb_on(orca).is_some() {
            break;
        }
    }
    assert!(
        sim.bomb_on(orca).is_some(),
        "Crazy Ivan must be able to stick a bomb on a parked plane"
    );

    // Takeoff turns the plane into an air target: tank drops its attack order,
    // AA-only SAM can now target it, and the stuck bomb flies with the plane.
    sim.step(&[Command::Move {
        id: orca,
        x: Fix::from_int(25) + Fix::from_raw(128),
        y: Fix::from_int(10) + Fix::from_raw(128),
    }]);
    sim.step(&[]);
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert!(u.is_airborne());
    assert!(sim.bomb_on(orca).is_some(), "bomb must fly with the plane");
    let sam_ref = sim.units().iter().find(|u| u.id == sam).unwrap();
    assert!(sim.can_attack_target(sam_ref, orca));
    let tank_ref = sim.units().iter().find(|u| u.id == tank).unwrap();
    assert_ne!(
        tank_ref.attack,
        Some(orca),
        "ground-only tank must drop its attack order on the plane when it takes off"
    );

    // Let the bomb detonate mid-air.
    let hp_before_bomb = sim.units().iter().find(|u| u.id == orca).unwrap().hp;
    for _ in 0..50 {
        sim.step(&[]);
        if sim.bomb_on(orca).is_none() {
            break;
        }
    }
    assert!(sim.bomb_on(orca).is_none());
    let hp_after_bomb = sim
        .units()
        .iter()
        .find(|u| u.id == orca)
        .map_or(0, |u| u.hp);
    assert!(
        hp_after_bomb < hp_before_bomb,
        "carried bomb must damage the flying plane on detonation"
    );
}

#[test]
fn aircraft_production_refuses_when_full_counts_queued_and_pauses_on_lost_dock() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad1 = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    for _ in 0..4 {
        build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    }
    // Every dock is taken: a 5th order does not start and costs nothing.
    let credits = sim.credits();
    sim.step(&[Command::Produce {
        factory: Factory::Aircraft,
        kind: BEAG,
        product: Product::Unit(orca_spec(&rules, "BEAG")),
        cost: 1200,
        ticks: 10,
    }]);
    assert!(
        sim.production().is_empty(),
        "order must not start when all docks are taken"
    );
    assert_eq!(sim.credits(), credits);

    // Add a second pad (4 more free docks); queue 4 planes: 4th succeeds, 5th is refused.
    let pad2 = place_airfield(&mut sim, 16, 10, OWNER_PLAYER);
    for _ in 0..4 {
        sim.step(&[Command::Produce {
            factory: Factory::Aircraft,
            kind: ORCA,
            product: Product::Unit(orca_spec(&rules, "ORCA")),
            cost: 100,
            ticks: 20,
        }]);
    }
    assert_eq!(sim.production().len(), 4);
    assert_eq!(sim.free_aircraft_docks(OWNER_PLAYER, ORCA), 0);
    sim.step(&[Command::Produce {
        factory: Factory::Aircraft,
        kind: ORCA,
        product: Product::Unit(orca_spec(&rules, "ORCA")),
        cost: 100,
        ticks: 20,
    }]);
    assert_eq!(
        sim.production().len(),
        4,
        "queued planes count against free docks"
    );

    // Destroy pad2 mid-build: only pad1 (4 full docks) remains, so the half-built
    // head order must pause without advancing or charging credits.
    sim.step(&[Command::Destroy { id: pad2 }]);
    let credits_after_loss = sim.credits();
    let progress_after_loss = sim.production()[0].progress;
    for _ in 0..30 {
        sim.step(&[]);
    }
    assert_eq!(sim.production()[0].progress, progress_after_loss);
    assert_eq!(sim.credits(), credits_after_loss);
    assert!(!sim.production()[0].done());
    let _ = pad1;
}

#[test]
fn capturing_or_mind_controlling_airfield_transfers_docked_planes_and_keeps_airborne() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad1 = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let pad2 = place_airfield(&mut sim, 18, 10, OWNER_PLAYER);
    let docked = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let flying = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    assert_eq!(sim.free_aircraft_docks(OWNER_PLAYER, ORCA), 6);
    assert_eq!(sim.free_aircraft_docks(OWNER_ENEMY, ORCA), 0);

    // Promote docked plane to Veteran and give it an attack order that must clear on transfer.
    let enemy_tank = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(32) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 500,
            armor: 4,
            weapon: WeaponSpec::from_rules(&rules, "Cannon"),
        },
        Command::AssignOwner {
            id: enemy_tank,
            owner: OWNER_ENEMY,
        },
    ]);
    let friendly_tank = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(6) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 500,
            armor: 4,
            weapon: WeaponSpec::from_rules(&rules, "Cannon"),
        },
        Command::AssignOwner {
            id: friendly_tank,
            owner: OWNER_PLAYER,
        },
    ]);
    // Give docked plane Veteran experience and set attackers on both sides targeting it.
    {
        let u = sim.units.iter_mut().find(|u| u.id == docked).unwrap();
        u.experience = 2_400;
        u.attack = Some(enemy_tank);
    }
    assert_eq!(
        sim.rank(sim.units().iter().find(|u| u.id == docked).unwrap()),
        crate::Rank::Veteran
    );
    sim.step(&[
        Command::Move {
            id: flying,
            x: Fix::from_int(28) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
        },
        Command::Attack {
            id: enemy_tank,
            target: docked,
        },
        Command::Attack {
            id: friendly_tank,
            target: docked,
        },
    ]);
    for _ in 0..25 {
        sim.step(&[]);
    }
    // Keep docked plane on pad1 (reloading with ammo=0 and a queued attack order)
    // so it remains Docked on the tick Yuri mind-controls pad1.
    {
        let pad_b = sim.buildings().iter().find(|b| b.id == pad1).unwrap();
        let pad_spec = sim.air.pads.get(&pad_b.kind).unwrap();
        let dock_pos = pad_point(pad_b, pad_spec, 0);
        let u = sim.units.iter_mut().find(|u| u.id == docked).unwrap();
        (u.x, u.y) = dock_pos;
        u.attack = Some(enemy_tank);
        u.target = None;
        let fl = u.flight.as_deref_mut().unwrap();
        fl.ammo = 0;
        fl.altitude = 0;
        fl.home = Some((pad1, 0));
        fl.phase = FlightPhase::Docked { pad: pad1, slot: 0 };
    }
    {
        let et = sim.units.iter_mut().find(|u| u.id == enemy_tank).unwrap();
        et.attack = Some(docked);
        let ft = sim
            .units
            .iter_mut()
            .find(|u| u.id == friendly_tank)
            .unwrap();
        ft.attack = Some(docked);
    }
    assert!(
        sim.units()
            .iter()
            .find(|u| u.id == flying)
            .unwrap()
            .altitude()
            > 0
    );
    // Enemy Yuri mind-controls pad1: docked plane transfers to OWNER_ENEMY, flying stays OWNER_PLAYER.
    let yuri = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: YURI,
            x: Fix::from_int(14) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::from_raw(16),
            hp: 100,
            armor: 0,
            weapon: WeaponSpec::from_rules(&rules, "MindRay"),
        },
        Command::AssignOwner {
            id: yuri,
            owner: OWNER_ENEMY,
        },
    ]);
    sim.step(&[Command::Attack {
        id: yuri,
        target: pad1,
    }]);
    for _ in 0..10 {
        if sim.buildings().iter().find(|b| b.id == pad1).unwrap().owner == OWNER_ENEMY {
            break;
        }
        sim.step(&[]);
    }
    assert_eq!(
        sim.buildings().iter().find(|b| b.id == pad1).unwrap().owner,
        OWNER_ENEMY
    );
    let d = sim.units().iter().find(|u| u.id == docked).unwrap();
    assert_eq!(
        d.owner, OWNER_ENEMY,
        "docked plane must transfer with captured/mind-controlled airfield"
    );
    assert_eq!(
        d.flight().unwrap().phase,
        FlightPhase::Docked { pad: pad1, slot: 0 }
    );
    assert_eq!(d.attack, None, "transferred plane must clear attack order");
    assert_eq!(d.attack_ground, None);
    assert_eq!(d.target, None);
    assert_eq!(d.guard, None);
    assert_eq!(
        sim.rank(d),
        crate::Rank::Veteran,
        "transferred plane must keep its rank"
    );
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == enemy_tank)
            .unwrap()
            .attack,
        None,
        "enemy attacker must drop attack on newly friendly docked plane"
    );
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == friendly_tank)
            .unwrap()
            .attack,
        None,
        "former ally attacker must drop stale attack on transferred docked plane"
    );
    assert_eq!(
        sim.free_aircraft_docks(OWNER_ENEMY, ORCA),
        3,
        "enemy gained pad1 with 1 occupied dock and 3 free docks"
    );
    assert_eq!(
        sim.free_aircraft_docks(OWNER_PLAYER, ORCA),
        3,
        "player retains pad2 with 3 free docks (1 reserved for airborne plane)"
    );
    let f = sim.units().iter().find(|u| u.id == flying).unwrap();
    assert_eq!(
        f.owner, OWNER_PLAYER,
        "airborne plane must stay with its original owner"
    );
    roundtrip(&sim);

    // Killing Yuri releases pad1 back to OWNER_PLAYER, bringing the docked plane back with its rank.
    sim.step(&[Command::Destroy { id: yuri }]);
    assert_eq!(
        sim.buildings().iter().find(|b| b.id == pad1).unwrap().owner,
        OWNER_PLAYER
    );
    let d_back = sim.units().iter().find(|u| u.id == docked).unwrap();
    assert_eq!(d_back.owner, OWNER_PLAYER);
    assert_eq!(sim.rank(d_back), crate::Rank::Veteran);
    assert_eq!(sim.free_aircraft_docks(OWNER_PLAYER, ORCA), 6);
    assert_eq!(sim.free_aircraft_docks(OWNER_ENEMY, ORCA), 0);
    roundtrip(&sim);
    let _ = pad2;
}

#[test]
fn last_airfield_lost_lets_active_plane_finish_attack_and_crashes_returning_at_once() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let attacker = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let returner = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let target = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(36) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 5000,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
    ]);
    // Lift returner out and order it back to pad; send attacker toward distant tank.
    sim.step(&[
        Command::Move {
            id: returner,
            x: Fix::from_int(22) + Fix::from_raw(128),
            y: Fix::from_int(14) + Fix::from_raw(128),
        },
        Command::Attack {
            id: attacker,
            target,
        },
    ]);
    for _ in 0..17 {
        sim.step(&[]);
    }
    sim.step(&[Command::EnterBuilding {
        id: returner,
        building: pad,
    }]);
    sim.step(&[]);
    assert!(matches!(
        sim.units()
            .iter()
            .find(|u| u.id == returner)
            .unwrap()
            .flight()
            .unwrap()
            .phase,
        FlightPhase::Returning { .. }
    ));

    // Destroy the last airfield while attacker still has ammo and returner is heading home.
    sim.step(&[Command::Destroy { id: pad }]);
    assert!(
        sim.units()
            .iter()
            .find(|u| u.id == returner)
            .unwrap()
            .is_falling(),
        "returning plane must crash at once when the last airfield falls"
    );
    assert!(
        !sim.units()
            .iter()
            .find(|u| u.id == attacker)
            .unwrap()
            .is_falling(),
        "active plane with ammo must stay airborne to finish its attack"
    );

    // Attacker finishes its attack run, unloads its missile, and then crashes.
    let mut tank_damaged = false;
    let mut attacker_crashed = false;
    for _ in 0..220 {
        sim.step(&[]);
        if sim.units().iter().find(|u| u.id == target).unwrap().hp < 5000 {
            tank_damaged = true;
        }
        if sim.units().iter().all(|u| u.id != attacker) {
            attacker_crashed = true;
            break;
        }
    }
    assert!(
        tank_damaged,
        "attacker must unload its missile before crashing"
    );
    assert!(
        attacker_crashed,
        "attacker must crash after unloading with no pad"
    );
}

#[test]
fn pad_sale_relocates_docked_aircraft_onto_the_surviving_pad() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad1 = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let pad2 = place_airfield(&mut sim, 20, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    sim.step(&[Command::Sell {
        id: pad1,
        cost: 1000,
        percent: Decimal::HALF,
    }]);
    for _ in 0..200 {
        sim.step(&[]);
    }
    let u = sim.units().iter().find(|u| u.id == orca).unwrap();
    assert_eq!(
        u.flight().unwrap().phase,
        FlightPhase::Docked { pad: pad2, slot: 0 },
        "evicted aircraft must fly to and land on the surviving pad"
    );
}

#[test]
fn damaged_docked_aircraft_repairs_for_free_before_reloading_ammo() {
    let rules = air_rules("[General]\nRepairStep=8\nRepairRate=.016\n", "");
    let (expected_step, expected_interval) = dock_repair_from_rules(&rules);
    assert_eq!(expected_step, 8);
    assert_eq!(expected_interval, 58);
    let expected_reload = reload_ticks_from_rules(&rules);
    assert_eq!(expected_reload, 270);

    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    // Empty ammo and damage the docked plane by 20 HP (2 full steps of 8 + 1 clamped step of 4).
    {
        let u = sim.units.iter_mut().find(|u| u.id == orca).unwrap();
        u.hp = 130;
        u.flight.as_deref_mut().unwrap().ammo = 0;
    }
    let credits_before = sim.credits();
    let mut prev_hp = 130i64;
    let mut heals: Vec<(u32, i64)> = Vec::new();
    let mut reloaded_at = None;
    for step in 1..=600u32 {
        sim.step(&[]);
        roundtrip(&sim);
        let u = sim.units().iter().find(|u| u.id == orca).unwrap();
        if u.hp > prev_hp {
            heals.push((step, u.hp - prev_hp));
            prev_hp = u.hp;
        }
        if u.hp < u.max_hp {
            assert_eq!(
                sim.unit_ammo(u),
                Some((0, 1)),
                "ammo must not reload while aircraft is still damaged"
            );
        }
        if sim.unit_ammo(u) == Some((1, 1)) {
            reloaded_at = Some(step);
            break;
        }
    }
    assert_eq!(sim.credits(), credits_before, "dock repair must be free");
    let step_i64 = i64::from(expected_step);
    assert_eq!(
        heals,
        vec![
            (expected_interval, step_i64),
            (expected_interval * 2, step_i64),
            (expected_interval * 3, 20 - step_i64 * 2),
        ],
        "dock repair must heal by RepairStep every 4 * RepairRate ticks"
    );
    let repaired_at = heals.last().unwrap().0;
    let reloaded_at = reloaded_at.expect("aircraft reloaded after repair");
    assert_eq!(
        reloaded_at,
        repaired_at + expected_reload,
        "270-tick reload must start immediately after the final repair tick"
    );
}

#[test]
fn destroying_a_parked_aircraft_does_not_fire_its_crash_weapon() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let pos = {
        let u = sim.units().iter().find(|u| u.id == orca).unwrap();
        (u.x, u.y)
    };
    let victim = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: pos.0,
            y: pos.1,
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: victim,
            owner: OWNER_ENEMY,
        },
    ]);
    sim.step(&[Command::Destroy { id: orca }]);
    let hp = sim.units().iter().find(|u| u.id == victim).unwrap().hp;
    assert_eq!(
        hp, 300,
        "destroying a parked Harrier must not fire its Maverick blast"
    );
}

#[test]
fn fighter_aircraft_strafes_over_its_target() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 6, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let tank = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(26) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 5000,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_ENEMY,
        },
    ]);
    sim.step(&[Command::Attack {
        id: orca,
        target: tank,
    }]);
    let mut closest = i32::MAX;
    let mut dist_at_fire = None;
    let mut closest_after_fire = i32::MAX;
    for _ in 0..160 {
        sim.step(&[]);
        let Some(u) = sim.units().iter().find(|u| u.id == orca) else {
            break;
        };
        let Some(t) = sim.units().iter().find(|u| u.id == tank) else {
            break;
        };
        let dx = i64::from((u.x - t.x).raw());
        let dy = i64::from((u.y - t.y).raw());
        let dist = (dx * dx + dy * dy).isqrt() as i32;
        let phase = u.flight().unwrap().phase;
        if matches!(phase, FlightPhase::Airborne | FlightPhase::Circling { .. }) {
            closest = closest.min(dist);
            if dist_at_fire.is_some() {
                closest_after_fire = closest_after_fire.min(dist);
            }
        }
        if dist_at_fire.is_none() && u.flight().unwrap().ammo == 0 {
            dist_at_fire = Some(dist);
        }
        if dist_at_fire.is_some()
            && matches!(
                phase,
                FlightPhase::Returning { .. } | FlightPhase::Docked { .. }
            )
        {
            break;
        }
    }
    let fired_at = dist_at_fire.expect("Harrier should fire its one missile");
    assert!(
        fired_at >= 2 * 256,
        "Harrier should open fire from weapon range before passing overhead (fired_at={fired_at})"
    );
    assert!(
        closest_after_fire <= 128 && closest <= 128,
        "Fighter=yes Harrier must fly directly over its target after firing; fired_at={fired_at}, closest_after_fire={closest_after_fire}, closest={closest}"
    );
}

#[test]
fn aircraft_turns_at_its_rot_rate_instead_of_turning_on_the_spot() {
    let rules = air_rules("", "");
    let rot = rules.techno("ORCA").unwrap().rot.unwrap() as u8;
    assert_eq!(rot, 3);
    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    // Spawn facing is 128 (+y). This move is due north (-y), a half turn (128 units).
    sim.step(&[Command::Move {
        id: orca,
        x: Fix::from_int(10) + Fix::from_raw(128),
        y: Fix::from_int(3) + Fix::from_raw(128),
    }]);
    let mut previous = sim.units().iter().find(|u| u.id == orca).unwrap().facing;
    let mut worst = 0u8;
    let mut turn_ticks = 0u32;
    let mut reached_north = None;
    for tick in 1..=80u32 {
        sim.step(&[]);
        let facing = sim.units().iter().find(|u| u.id == orca).unwrap().facing;
        let delta = facing.wrapping_sub(previous);
        let delta = delta.min(delta.wrapping_neg());
        assert!(
            delta <= rot,
            "tick {tick}: ROT={rot} aircraft turned {delta}/256 in one tick"
        );
        if delta > 0 {
            turn_ticks += 1;
        }
        worst = worst.max(delta);
        if reached_north.is_none() && angle_diff(facing, 0) <= rot {
            reached_north = Some(tick);
        }
        previous = facing;
    }
    assert_eq!(
        worst, rot,
        "ROT={rot} aircraft must turn by exactly {rot}/256 per tick while turning"
    );
    let min_ticks = 128u32.div_ceil(u32::from(rot));
    assert!(
        turn_ticks >= min_ticks - 1,
        "half turn at ROT={rot} must take ~{min_ticks} turning ticks, saw {turn_ticks}"
    );
    assert!(
        reached_north.is_some(),
        "aircraft must complete its turn toward north"
    );
}

#[test]
fn empty_jet_moves_only_while_clicked_then_returns_home() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    // Empty the Harrier and launch it airborne over (20, 10).
    let hold_x = Fix::from_int(20) + Fix::from_raw(128);
    let hold_y = Fix::from_int(10) + Fix::from_raw(128);
    sim.step(&[Command::Move {
        id: orca,
        x: hold_x,
        y: hold_y,
    }]);
    for _ in 0..20 {
        sim.step(&[]);
    }
    {
        let u = sim.units.iter_mut().find(|u| u.id == orca).unwrap();
        u.flight.as_deref_mut().unwrap().ammo = 0;
    }
    // Keep clicking Move over (20, 10) for 60 ticks: empty jet stays airborne there.
    for _ in 0..60 {
        sim.step(&[Command::Move {
            id: orca,
            x: hold_x,
            y: hold_y,
        }]);
        let phase = sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .flight()
            .unwrap()
            .phase;
        assert!(
            matches!(phase, FlightPhase::Airborne),
            "empty jet must stay airborne while player keeps clicking Move; got {phase:?}"
        );
    }
    // Stop clicking: empty jet finishes reaching the point and automatically returns to dock.
    let mut docked = false;
    for _ in 0..240 {
        sim.step(&[]);
        let phase = sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .flight()
            .unwrap()
            .phase;
        if phase == (FlightPhase::Docked { pad, slot: 0 }) {
            docked = true;
            break;
        }
    }
    assert!(
        docked,
        "empty jet must return and dock once player stops clicking Move"
    );
}

#[test]
fn airborne_aircraft_never_stands_still_orbits_by_rot_and_hits_close_dock() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    let pad = place_airfield(&mut sim, 18, 18, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let hold_x = Fix::from_int(26) + Fix::from_raw(128);
    let hold_y = Fix::from_int(18) + Fix::from_raw(128);
    sim.step(&[Command::Move {
        id: orca,
        x: hold_x,
        y: hold_y,
    }]);
    let mut prev_pos = None;
    let mut orbit_radii = Vec::new();
    for _ in 0..200 {
        sim.step(&[]);
        let u = sim.units().iter().find(|u| u.id == orca).unwrap();
        let phase = u.flight().unwrap().phase;
        if matches!(
            phase,
            FlightPhase::Airborne | FlightPhase::Circling { .. } | FlightPhase::Returning { .. }
        ) {
            if let Some(p) = prev_pos {
                assert_ne!(
                    (u.x, u.y),
                    p,
                    "airborne plane must never stand still in {phase:?}"
                );
            }
            prev_pos = Some((u.x, u.y));
        } else {
            prev_pos = None;
        }
        if let FlightPhase::Circling { centre } = phase {
            let dx = i64::from((u.x - centre.0).raw());
            let dy = i64::from((u.y - centre.1).raw());
            orbit_radii.push((dx * dx + dy * dy).isqrt() as i32);
        }
    }
    assert!(
        orbit_radii.len() >= 40,
        "plane should have settled into circling orbit"
    );
    let settled = &orbit_radii[orbit_radii.len() - 25..];
    let avg_r = settled.iter().sum::<i32>() / settled.len() as i32;
    let speed_rule = rules.techno("ORCA").unwrap().speed.unwrap();
    let rot_rule = rules.techno("ORCA").unwrap().rot.unwrap() as u8;
    let step = air_step_speed(Fix::from_raw((speed_rule * 256 / 10) as i32));
    // Expected circle radius from Speed and ROT: step * 256 / (2 * pi * ROT) ~= step * 41 / ROT.
    let expected_r = turn_radius(step, rot_rule);
    let tolerance = (expected_r / 8).max(64);
    assert!(
        (avg_r - expected_r).abs() <= tolerance,
        "orbit radius must match Speed={speed_rule} (step={step}) and ROT={rot_rule} (expected {expected_r} +- {tolerance} leptons), got avg {avg_r}"
    );
    assert!(
        settled
            .iter()
            .all(|&r| (r - expected_r).abs() <= tolerance + 32),
        "every settled orbit sample must stay near {expected_r} leptons, got {settled:?}"
    );

    // Place the plane right beside its dock (inside turning circle) and order return.
    let dock_pos = {
        let u = sim.units.iter().find(|u| u.id == orca).unwrap();
        let pad_b = sim.buildings().iter().find(|b| b.id == pad).unwrap();
        let pad_spec = sim.air.pads.get(&pad_b.kind).unwrap();
        let _ = u;
        pad_point(pad_b, pad_spec, 0)
    };
    {
        let u = sim.units.iter_mut().find(|u| u.id == orca).unwrap();
        u.x = dock_pos.0 + Fix::from_raw(300);
        u.y = dock_pos.1;
        u.facing = 0; // Perpendicular to dock: dock is 300 leptons to its left, inside turning circle.
    }
    sim.step(&[Command::EnterBuilding {
        id: orca,
        building: pad,
    }]);
    let mut landed = false;
    for _ in 0..220 {
        sim.step(&[]);
        sim = roundtrip(&sim);
        let u = sim.units().iter().find(|u| u.id == orca).unwrap();
        if u.flight().unwrap().phase == (FlightPhase::Docked { pad, slot: 0 }) {
            landed = true;
            break;
        }
    }
    assert!(
        landed,
        "returning plane with dock inside turning circle must still fly a teardrop and land"
    );
}

#[test]
fn non_fighter_waits_to_face_target_while_fighter_fires_off_axis() {
    // BEAG gets Fighter=no in this test ruleset; ORCA stays Fighter=yes.
    let rules = air_rules("[BEAG]\nFighter=no\n", "");
    let mut sim = flat_sim(&rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let orca = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let beag = build_aircraft(&mut sim, &rules, BEAG, "BEAG");
    // Enemy tank 3 cells due north (-y); both planes spawn facing 128 (+y, opposite direction).
    let tank = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: TANK,
            x: Fix::from_int(10) + Fix::from_raw(128),
            y: Fix::from_int(7) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 5000,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_ENEMY,
        },
    ]);
    sim.step(&[
        Command::Attack {
            id: orca,
            target: tank,
        },
        Command::Attack {
            id: beag,
            target: tank,
        },
    ]);
    let mut orca_fired_tick = None;
    let mut beag_fired_tick = None;
    for tick in 1..=90 {
        sim.step(&[]);
        let u_orca = sim.units().iter().find(|u| u.id == orca).unwrap();
        let u_beag = sim.units().iter().find(|u| u.id == beag).unwrap();
        if orca_fired_tick.is_none() && u_orca.flight().unwrap().ammo == 0 {
            orca_fired_tick = Some(tick);
        }
        if beag_fired_tick.is_none() && u_beag.flight().unwrap().ammo == 0 {
            beag_fired_tick = Some(tick);
        }
    }
    let ot = orca_fired_tick.expect("Fighter=yes ORCA fires immediately once airborne");
    let bt = beag_fired_tick.expect("Fighter=no BEAG fires after turning to face target");
    assert!(
        ot + 20 < bt,
        "Fighter=yes must skip facing check (orca={ot}) while Fighter=no waits to turn (beag={bt})"
    );
}

#[test]
fn a_spent_aircraft_clears_its_guard_attack_before_saving() {
    let rules = air_rules("[ORCA]\nCanApproachTarget=no\nCanPassiveAquire=yes\n", "");
    let mut sim = flat_sim(&rules);
    sim.configure_stationary_guards(&kinds(), &rules);
    place_airfield(&mut sim, 10, 10, OWNER_PLAYER);
    let plane = build_aircraft(&mut sim, &rules, ORCA, "ORCA");
    let tank = sim.spawn_owned(
        TANK,
        &UnitSpec {
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 500,
            armor: 4,
            weapon: None,
            role: Role::Combat,
        },
        (14, 10),
        OWNER_ENEMY,
    );
    // Start immediately after acquisition. The shot spends the last round
    // and the aircraft releases its attack before the save boundary.
    let u = sim.units.iter_mut().find(|u| u.id == plane).unwrap();
    let flight = u.flight.as_deref_mut().unwrap();
    flight.phase = FlightPhase::Airborne;
    flight.altitude = 1500;
    u.attack = Some(tank);
    u.stationary_attack = true;
    sim = roundtrip(&sim);
    sim.drain_events();
    sim.step(&[]);
    assert!(sim.drain_events().iter().any(|event| matches!(
        event, Event::Fired { shooter, target, .. } if *shooter == plane && *target == tank
    )));
    let u = sim.ground_unit(plane).unwrap();
    assert_eq!(sim.unit_ammo(u), Some((0, 1)));
    assert_eq!(u.attack, None);
    assert!(
        !u.stationary_attack,
        "tick {} cleared the target and left the guard attack marker",
        sim.tick(),
    );
    let mut restored = roundtrip(&sim);
    sim.step(&[]);
    restored.step(&[]);
    assert_eq!(sim.state_hash(), restored.state_hash());
    eprintln!(
        "tick {}: spent guard attack saves and continues after reload",
        sim.tick() - 1
    );
}

#[test]
fn capturing_an_airfield_counts_the_docked_plane_as_captured() {
    let rules = air_rules("", "");
    let mut sim = flat_sim(&rules);
    sim.configure_scores(&kinds(), &rules);
    let pad = place_airfield(&mut sim, 10, 10, OWNER_ENEMY);
    let plane = sim
        .spawn_docked(OWNER_ENEMY, ORCA, &orca_spec(&rules, "ORCA"), pad)
        .unwrap();
    let engi = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: ENGI,
            x: Fix::from_int(9) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 75,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: engi,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.step(&[Command::Engineer {
        id: engi,
        building: pad,
        action: crate::EngineerAction::Capture,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
        if sim.buildings().iter().find(|b| b.id == pad).unwrap().owner == OWNER_PLAYER {
            break;
        }
    }
    assert_eq!(sim.ground_unit(plane).unwrap().owner, OWNER_PLAYER);
    let old = sim.tally(OWNER_ENEMY).unwrap();
    let taker = sim.tally(OWNER_PLAYER).unwrap();
    assert_eq!(
        old.lost.units, 1,
        "the docked plane changed sides; its old owner lost it"
    );
    assert_eq!(
        taker.killed.units, 1,
        "the docked plane was captured and counts as a kill"
    );
}
