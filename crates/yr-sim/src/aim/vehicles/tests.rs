//! A vehicle at (16, 16) turns towards targets around it. North is heading
//! 0, east is 64, south is 128 and west is 192. ROT 5 is 5 units a tick.
use crate::{aim::heading_step, terrain::Loco, Command, Event, Fix, Sim, TerrainGrid, WeaponSpec};
use crate::{OWNER_ENEMY, OWNER_PLAYER};
use yr_formats::IniFile;
use yr_rules::Rules;

const RULES: &str = "[VehicleTypes]\n0=Tank\n1=Hunter\n2=Target\n3=Slug\n4=Van\n5=Rack\n6=Wheel\n\
    [AircraftTypes]\n0=Package\n[InfantryTypes]\n0=Fitter\n\
    [Tank]\nTurret=yes\nROT=5\nPrimary=Gun\n[Hunter]\nTurret=no\nROT=5\nPrimary=Gun\n\
    [Slug]\nTurret=yes\nROT=1\nPrimary=Gun\n[Wheel]\nTurret=yes\nPrimary=Gun\n\
    [Van]\nTurret=yes\nROT=5\nGunner=yes\nPassengers=1\nSizeLimit=1\nPrimary=Gun\nWeaponCount=2\n\
    Weapon1=Gun\nWeapon2=Tool\n[Fitter]\nSize=1\nIFVMode=1\n\
    [Rack]\nTurret=no\nROT=5\nPrimary=Launch\nSpawns=Package\nSpawnsNumber=2\n\
    SpawnRegenRate=25\nSpawnReloadRate=4\n\
    [Gun]\nDamage=10\nROF=20\nRange=8\nProjectile=Shot\nWarhead=Hit\n\
    [Tool]\nDamage=-10\nROF=20\nRange=8\nProjectile=Shot\nWarhead=Hit\n\
    [Launch]\nDamage=1\nROF=60\nBurst=2\nRange=8\nProjectile=Shot\nSpawner=yes\nWarhead=Hit\n\
    [Package]\nMissileSpawn=yes\nSpeed=32\n[Shot]\nInviso=yes\nAA=yes\nAG=yes\n\
    [General]\nTestType=Package\nTestDamage=70\nTestPauseFrames=2\nTestTiltFrames=3\n\
    [CombatDamage]\nTestWarhead=Hit\n\
    [Hit]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

const KINDS: [&str; 8] = [
    "Tank", "Hunter", "Target", "Slug", "Van", "Rack", "Wheel", "Fitter",
];
const TANK: u16 = 0;
const HUNTER: u16 = 1;
const TARGET: u16 = 2;
const SLUG: u16 = 3;
const VAN: u16 = 4;
const RACK: u16 = 5;
const WHEEL: u16 = 6;
const FITTER: u16 = 7;

const NORTH: (i32, i32) = (16, 12);
const EAST: (i32, i32) = (20, 16);
const SOUTH: (i32, i32) = (16, 20);
const WEST: (i32, i32) = (12, 16);

struct Range {
    s: Sim,
    rules: Rules,
}

impl Range {
    /// One vehicle of the player's, unit 1, at (16, 16).
    fn new(patch: &str, kind: u16, facing: u8, aims: bool) -> Self {
        let mut ini = IniFile::parse(RULES);
        ini.merge_from(&IniFile::parse(patch));
        let rules = Rules::load(&ini, &IniFile::default());
        let kinds = KINDS.map(str::to_owned);
        let mut s = Sim::new(5);
        s.set_terrain(TerrainGrid::new(0, 0, 42, 42));
        s.configure_launchers(&kinds, &rules);
        s.configure_minimum_ranges(&kinds, &rules);
        s.configure_bursts(&kinds, &rules);
        s.configure_target_rules(&kinds, &rules);
        let rate = |id: &String| rules.techno(id).and_then(|t| u8::try_from(t.rot?).ok());
        s.set_field_timing(kinds.iter().map(|id| rate(id).unwrap_or(0)).collect());
        s.enable_measured_steering();
        s.enable_yard_turns([]);
        s.configure_turrets(&kinds, &rules);
        s.configure_transports(&kinds, &rules);
        s.configure_gattlings(&kinds, &rules);
        if aims {
            s.configure_vehicle_aim(&rules);
        }
        let mut range = Self { s, rules };
        range.add(kind, (16, 16), OWNER_PLAYER, facing);
        range
    }

    fn add(&mut self, kind: u16, at: (i32, i32), owner: u8, facing: u8) -> u32 {
        let commands = self.spawn(kind, at, owner, facing);
        self.step(&commands);
        self.s.next_id_peek() - 1
    }

    fn spawn(&self, kind: u16, (x, y): (i32, i32), owner: u8, facing: u8) -> [Command; 3] {
        let id = self.s.next_id_peek();
        let primary = self.rules.techno(KINDS[usize::from(kind)]).unwrap();
        [
            Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(y),
                loco: if kind == FITTER {
                    Loco::Foot
                } else {
                    Loco::Track
                },
                speed: Fix::from_int(1),
                hp: 1_000_000,
                armor: 0,
                weapon: (primary.primary.as_deref())
                    .and_then(|w| WeaponSpec::trigger(&self.rules, w)),
            },
            Command::AssignOwner { id, owner },
            Command::SetMapUnitFacing { id, facing },
        ]
    }

    fn foe(&self, at: (i32, i32)) -> [Command; 3] {
        self.spawn(TARGET, at, OWNER_ENEMY, 0)
    }

    fn clone_range(&self) -> Self {
        Self {
            s: self.s.clone(),
            rules: self.rules.clone(),
        }
    }

    /// Step a restored copy beside the original, so every tick is also a
    /// save. Returns what unit 1 fired at.
    fn step(&mut self, commands: &[Command]) -> Vec<u32> {
        let bytes = self.s.save_bytes().unwrap();
        let mut copy = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(copy.state_hash(), self.s.state_hash());
        copy.step(commands);
        self.s.step(commands);
        assert_eq!(copy.state_hash(), self.s.state_hash());
        assert_eq!(copy.save_bytes().unwrap(), self.s.save_bytes().unwrap());
        assert_eq!(copy.events, self.s.events);
        self.fired()
    }

    /// A step without the save, for long runs.
    fn quick(&mut self, commands: &[Command]) -> Vec<u32> {
        self.s.step(commands);
        self.fired()
    }

    fn fired(&mut self) -> Vec<u32> {
        (self.s.drain_events().into_iter())
            .filter_map(|e| match e {
                Event::Fired {
                    shooter: 1, target, ..
                } => Some(target),
                _ => None,
            })
            .collect()
    }

    /// The hull and the gun of unit 1.
    fn pose(&self) -> (u8, u8) {
        let u = &self.s.units()[0];
        (u.facing, u.weapon_facing())
    }

    fn go(&self, id: u32, (x, y): (i32, i32)) -> Command {
        Command::Move {
            id,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
        }
    }

    /// Hull, gun and shots after each tick.
    fn trace(&mut self, first: &[Command], ticks: usize) -> Vec<(u8, u8, usize)> {
        (0..ticks)
            .map(|n| {
                let shots = self.step(if n == 0 { first } else { &[] }).len();
                let (hull, gun) = self.pose();
                (hull, gun, shots)
            })
            .collect()
    }

    /// Tick of the first shot, counting from the one these commands are on.
    fn first_shot(&mut self, first: &[Command]) -> Option<usize> {
        (1..=200).find(|&n| !self.step(if n == 1 { first } else { &[] }).is_empty())
    }
}

#[test]
fn a_vehicle_fires_on_the_tick_its_gun_comes_round() {
    // Every tick turns 5 and the gun may fire from 4 away.
    for (from, at, tick, stop) in [
        (64, EAST, 1, 64),
        (63, EAST, 1, 64),
        (55, EAST, 1, 60),
        (54, EAST, 2, 64),
        // A quarter turn is 64, so the gun is 4 away after 12 ticks.
        (0, EAST, 12, 60),
        (0, WEST, 12, 196),
        // A half turn is 128 and goes clockwise. 25 ticks are 125.
        (0, SOUTH, 25, 125),
        (192, EAST, 25, 61),
        // Across zero, 48 clockwise and 64 the other way.
        (240, (18, 14), 9, 29),
        (32, (14, 14), 12, 228),
    ] {
        for kind in [TANK, HUNTER] {
            let mut r = Range::new("", kind, from, true);
            let foe = r.foe(at);
            let log = r.trace(&foe, tick);
            let fired: Vec<_> = log.iter().map(|(_, _, n)| *n).collect();
            assert!(
                fired[..tick - 1].iter().all(|n| *n == 0),
                "{from} {at:?} {log:?}"
            );
            assert_eq!(fired[tick - 1], 1, "{from} {at:?} {log:?}");
            let hull = if kind == TANK { from } else { stop };
            assert_eq!(r.pose(), (hull, stop), "{from} {at:?}");
        }
    }
}

#[test]
fn a_rate_of_zero_or_an_older_match_points_at_once() {
    for (kind, aims, pose) in [
        (WHEEL, true, (0, 128)),
        (TANK, false, (0, 128)),
        (HUNTER, false, (128, 128)),
    ] {
        let mut r = Range::new("", kind, 0, aims);
        let foe = r.foe(SOUTH);
        assert_eq!(r.first_shot(&foe), Some(1));
        assert_eq!(r.pose(), pose);
    }
    // Without a target such a turret stays where it is, as before.
    for (kind, aims) in [(WHEEL, true), (TANK, false)] {
        let mut r = Range::new("", kind, 0, aims);
        let foe = r.foe(SOUTH);
        r.step(&foe);
        let id = r.s.next_id_peek() - 1;
        let log = r.trace(&[Command::Remove { id }], 2);
        assert_eq!(log, [(0, 128, 0), (0, 128, 0)]);
    }
    // Neither does a soldier turn first, whatever ROT he has.
    let mut r = Range::new("[Fitter]\nROT=5\nPrimary=Gun\n", FITTER, 0, true);
    let foe = r.foe(SOUTH);
    assert_eq!(r.trace(&foe, 1), [(128, 128, 1)]);
    // ROT 1 is one unit a tick.
    let mut r = Range::new("", SLUG, 0, true);
    let foe = r.foe(EAST);
    assert_eq!(r.first_shot(&foe), Some(60));
}

#[test]
fn a_vehicle_reloads_while_its_gun_turns() {
    // The second target is opposite. The first shot leaves at once and the
    // next one 25 ticks after the gun starts back, not 20 later still.
    for kind in [TANK, HUNTER] {
        let mut r = Range::new("", kind, 0, true);
        let first = r.foe(NORTH);
        assert_eq!(r.trace(&first, 1)[0].2, 1);
        let north = r.s.next_id_peek() - 1;
        let mut next = r.foe(SOUTH).to_vec();
        next.push(Command::Remove { id: north });
        assert_eq!(r.first_shot(&next), Some(25));
    }
}

#[test]
fn a_new_order_turns_the_gun_from_where_it_is() {
    for kind in [TANK, HUNTER] {
        let mut r = Range::new("", kind, 0, true);
        let foe = r.foe(EAST);
        r.trace(&foe, 5);
        assert_eq!(r.pose().1, 25);
        let west = r.s.next_id_peek();
        let mut commands = r.foe(WEST).to_vec();
        commands.push(Command::Attack {
            id: 1,
            target: west,
        });
        // 192 is 89 back from 25, and 85 of those take 17 ticks.
        let log = r.trace(&commands, 17);
        assert_eq!(log[0].1, 20);
        assert_eq!(log[16], (if kind == TANK { 0 } else { 196 }, 196, 1));
        assert!(log[..16].iter().all(|(_, _, n)| *n == 0));
    }
}

#[test]
fn a_turret_goes_back_to_the_front_without_a_target() {
    let mut r = Range::new("", TANK, 0, true);
    let foe = r.foe(EAST);
    r.trace(&foe, 6);
    assert_eq!(r.pose(), (0, 30));
    let id = r.s.next_id_peek() - 1;
    let gone = r.trace(&[Command::Remove { id }], 7);
    let guns: Vec<_> = gone.iter().map(|(_, gun, _)| *gun).collect();
    assert_eq!(guns, [25, 20, 15, 10, 5, 0, 0]);
    // A fixed gun leaves the hull where it is.
    let mut r = Range::new("", HUNTER, 0, true);
    let foe = r.foe(EAST);
    r.trace(&foe, 6);
    let id = r.s.next_id_peek() - 1;
    r.trace(&[Command::Remove { id }], 3);
    assert_eq!(r.pose(), (30, 30));
}

#[test]
fn hull_and_turret_turn_on_their_own() {
    // The target is far to the north, so the tank drives. The hull starts
    // out east and turns while the turret does.
    let mut r = Range::new("", TANK, 64, true);
    let far = r.s.next_id_peek();
    let foe = r.foe((16, 2));
    r.step(&foe);
    let log = r.trace(&[Command::Attack { id: 1, target: far }], 13);
    let guns: Vec<_> = log.iter().map(|(_, gun, _)| *gun).collect();
    // The tank has moved a little east by the end, so the target is at 255.
    assert_eq!(guns, [59, 54, 49, 44, 39, 34, 29, 24, 19, 14, 9, 4, 255]);
    // The hull goes north-east first, because it starts in a corner.
    assert!(log.iter().any(|(hull, gun, _)| hull.abs_diff(*gun) > 20));
    // An order to go elsewhere brings the turret back to the front.
    let order = r.go(1, (16, 30));
    let mut last = 255_u8;
    for (_, gun, _) in r.trace(&[order], 40) {
        let turned = gun.wrapping_sub(last);
        assert!(turned.min(turned.wrapping_neg()) <= 5, "{last} to {gun}");
        last = gun;
    }
    assert_eq!(r.pose(), (128, 128));

    // A turret that points away keeps its heading while the hull turns.
    let mut r = Range::new("", TANK, 0, true);
    let foe = r.foe(EAST);
    assert_eq!(r.trace(&foe, 13)[12].1, 64);
    let far = r.s.next_id_peek();
    let mut commands = r.foe((40, 16)).to_vec();
    commands.push(Command::Remove { id: far - 1 });
    commands.push(Command::Attack { id: 1, target: far });
    for (hull, gun, _) in r.trace(&commands, 14) {
        assert_eq!(gun, 64, "hull {hull}");
    }
    // Fourteen steps of 5, because the way there starts south-east.
    assert_eq!(r.pose().0, 70);
}

#[test]
fn a_turret_that_is_round_before_the_range_fires_on_arrival() {
    // The target is out of range in front and the turret starts behind.
    let mut r = Range::new("", TANK, 0, true);
    let foe = r.foe((16, 28));
    let id = r.s.next_id_peek();
    r.step(&foe);
    let mut commands = vec![Command::Attack { id: 1, target: id }];
    for tick in 0..400 {
        let shots = r.quick(&commands).len();
        commands.clear();
        let u = &r.s.units()[0];
        let near = (Fix::from_int(28) - u.y).raw() <= 8 * 256;
        assert_eq!(shots > 0, near, "tick {tick} at {:?}", u.y);
        if near {
            assert!(tick > 26);
            return;
        }
    }
    panic!("never arrived");
}

#[test]
fn a_turret_stays_on_a_target_that_drives_past() {
    let mut r = Range::new("", TANK, 0, true);
    let id = r.s.next_id_peek();
    let mut commands = r.foe((22, 11)).to_vec();
    commands.push(r.go(id, (10, 11)));
    let mut shots = 0;
    let mut behind = 0;
    for _ in 0..300 {
        shots += r.quick(&commands).len();
        commands.clear();
        let (x, y) = r.s.target_pos(id).unwrap();
        let (hull, gun) = r.pose();
        assert_eq!(hull, 0);
        let o = Fix::from_int(16);
        if gun == crate::native::facing((x - o).raw(), (y - o).raw()) {
            behind += 1;
        }
    }
    assert!(shots > 5 && behind > 200, "{shots} {behind}");
}

#[test]
fn a_fixed_gun_stops_its_drive_turn_first() {
    // It is turning south for a move when a target appears in the east.
    let mut r = Range::new("", HUNTER, 0, true);
    let order = r.go(1, (16, 40));
    r.trace(&[order], 4);
    assert_eq!(r.pose(), (20, 20));
    assert!(r.s.units()[0].steering());
    let id = r.s.next_id_peek();
    let mut commands = r.foe(EAST).to_vec();
    commands.push(Command::Attack { id: 1, target: id });
    let log = r.trace(&commands, 8);
    assert!(!r.s.units()[0].steering());
    // 64 is 44 on, so it is 4 away after 8 ticks.
    assert_eq!(log[7], (60, 60, 1));
    assert!(log[..7].iter().all(|(_, _, n)| *n == 0));
    let u = &r.s.units()[0];
    assert_eq!((u.x, u.y), (Fix::from_int(16), Fix::from_int(16)));
}

#[test]
fn a_fixed_gun_does_not_turn_twice_in_a_tick() {
    // The target drives into range on the tick the vehicle starts after it.
    let mut r = Range::new("", HUNTER, 0, true);
    let id = r.add(TARGET, (30, 16), OWNER_ENEMY, 192);
    let order = r.go(id, (16, 16));
    for _ in 0..40 {
        let away = r.s.units()[1].x - Fix::from_int(16);
        if away.raw() <= 9 * 256 {
            break;
        }
        r.quick(&[order]);
    }
    let (before, _) = r.pose();
    assert_eq!(before, 0);
    let mut commands = vec![Command::Attack { id: 1, target: id }];
    let mut last = before;
    for tick in 0..8 {
        r.quick(&commands);
        commands.clear();
        assert_eq!(r.pose().0.wrapping_sub(last), 5, "tick {tick}");
        last = r.pose().0;
    }
}

#[test]
fn a_turret_keeps_its_heading_while_the_hull_turns_to_deploy() {
    let mut r = Range::new("", TANK, 0, true);
    let foe = r.foe(EAST);
    assert_eq!(r.trace(&foe, 13)[12].1, 64);
    let order = Command::Deploy {
        id: 1,
        vehicle_kind: TANK,
        building_kind: 9,
        building: crate::BuildingSpec {
            w: 3,
            h: 3,
            hp: 2000,
            armor: 3,
            power: 0,
            role: crate::Role::ConstructionYard,
            adjacent: 2,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        },
    };
    let log = r.trace(&[order], 3);
    let hulls: Vec<_> = log.iter().map(|(hull, _, _)| *hull).collect();
    assert_eq!(hulls, [5, 10, 15]);
    // The order drops the target, so the turret goes back to the front.
    let guns: Vec<_> = log.iter().map(|(_, gun, _)| *gun).collect();
    assert_eq!(guns, [59, 54, 49]);
}

#[test]
fn a_burst_goes_on_and_keeps_turning() {
    let patch = "[Gun]\nBurst=3\nSpeed=64\n[Shot]\nInviso=no\n";
    for kind in [TANK, HUNTER] {
        let mut r = Range::new(patch, kind, 0, true);
        let foe = r.foe(EAST);
        let log = r.trace(&foe, 20);
        let shots: Vec<_> = (log.iter().enumerate())
            .filter(|(_, (_, _, n))| *n > 0)
            .map(|(i, (_, gun, _))| (i + 1, *gun))
            .collect();
        assert_eq!(shots, [(12, 60), (13, 64), (14, 64)]);
    }
    // The target jumps behind the gun after the first round.
    let mut r = Range::new(patch, TANK, 64, true);
    let foe = r.foe(EAST);
    assert_eq!(r.step(&foe).len(), 1);
    r.s.units[1].x = Fix::from_int(12);
    assert_eq!(r.trace(&[], 3), [(64, 69, 1), (64, 74, 1), (64, 79, 0)]);
}

#[test]
fn the_second_missile_of_a_pair_does_not_wait() {
    let mut r = Range::new("", RACK, 0, true);
    let foe = r.foe(EAST);
    r.step(&foe);
    // Launchers with a rack do not pick targets that far off by themselves
    // in every match, so give the order.
    let id = r.s.next_id_peek() - 1;
    let log = r.trace(&[Command::Attack { id: 1, target: id }], 30);
    let shots: Vec<_> = (log.iter().enumerate())
        .filter(|(_, (_, _, n))| *n > 0)
        .map(|(i, _)| i + 2)
        .collect();
    assert_eq!(shots, [12, 16]);
    // The target jumps behind the launcher after the first missile.
    let mut r = Range::new("", RACK, 64, true);
    let foe = r.foe(EAST);
    let mut shots = vec![r.step(&foe).len()];
    r.s.units[1].x = Fix::from_int(12);
    shots.extend(r.trace(&[], 5).iter().map(|(_, _, n)| *n));
    assert_eq!(shots, [1, 0, 0, 0, 1, 0]);
    assert_ne!(r.pose().0, 192);
}

#[test]
fn a_gun_that_needs_no_aim_fires_at_once_and_turns_no_hull() {
    let omni = "[Gun]\nOmniFire=yes\n";
    let mut r = Range::new(omni, HUNTER, 0, true);
    let foe = r.foe(SOUTH);
    assert_eq!(r.trace(&foe, 1), [(0, 0, 1)]);
    // A turret still follows its target.
    let mut r = Range::new(omni, TANK, 0, true);
    let foe = r.foe(SOUTH);
    assert_eq!(r.trace(&foe, 2), [(0, 5, 1), (0, 10, 0)]);
}

#[test]
fn a_repair_vehicle_turns_to_what_it_repairs() {
    let mut r = Range::new("", VAN, 0, true);
    let fitter = r.add(FITTER, (17, 16), OWNER_PLAYER, 0);
    let mut commands = vec![Command::Board {
        id: fitter,
        carrier: 1,
    }];
    for _ in 0..40 {
        r.step(&commands);
        commands.clear();
    }
    assert!(r.s.is_repair_carrier(1));
    let hurt = r.add(TARGET, EAST, OWNER_PLAYER, 0);
    r.step(&[Command::SetMapUnitHealth {
        id: hurt,
        health: 128,
    }]);
    let hp = |r: &Range| (r.s.units().iter()).find(|u| u.id == hurt).unwrap().hp;
    let before = hp(&r);
    let (_, from) = r.pose();
    assert_eq!(from, r.pose().0);
    let mut commands = vec![Command::RepairVehicle {
        id: 1,
        target: hurt,
    }];
    let turn = 64u8.wrapping_sub(from);
    let turn = turn.min(turn.wrapping_neg());
    let due = usize::from(turn.saturating_sub(4)).div_ceil(5).max(1);
    for tick in 1..=due {
        assert_eq!(hp(&r), before, "tick {tick} of {due}");
        r.step(&commands);
        commands.clear();
    }
    assert_eq!(hp(&r), before + 10);
}

#[test]
fn a_target_on_top_of_the_vehicle_needs_no_turn() {
    for (kind, facing) in [(TANK, 90), (HUNTER, 90)] {
        let mut r = Range::new("", kind, facing, true);
        let foe = r.foe((16, 16));
        assert_eq!(r.trace(&foe, 1), [(facing, facing, 1)]);
    }
}

#[test]
fn stages_of_a_gattling_rise_while_it_turns() {
    let patch = "[Tank]\nPrimary=\nIsGattling=yes\nWeaponCount=2\nWeapon1=Gun\nWeapon2=Gun\n\
        WeaponStages=2\nStage1=3\nStage2=30\nRateUp=1\nRateDown=2\n";
    let mut r = Range::new(patch, TANK, 0, true);
    let foe = r.foe(EAST);
    for tick in 1..=12 {
        let shots = r.step(if tick == 1 { &foe } else { &[] }).len();
        assert_eq!(shots > 0, tick == 12, "tick {tick}");
        assert_eq!(r.s.units[0].spin.unwrap().timer(), tick);
    }
}

#[test]
fn an_older_match_keeps_its_bytes_and_hash() {
    let mut old = Range::new("", TANK, 0, false);
    let new = Range::new("", TANK, 0, true);
    assert!(!old.s.aims_vehicles() && new.s.aims_vehicles());
    assert_ne!(old.s.state_hash(), new.s.state_hash());
    assert_eq!(
        old.s.setup_fingerprint_bytes().unwrap(),
        new.s.setup_fingerprint_bytes().unwrap()
    );
    let text = |s: &Sim| String::from_utf8(s.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(!text(&old.s).contains("free_aim"));
    assert!(text(&new.s).contains("\"free_aim\":[]"));
    // A list with a weapon in it is another match again.
    let free = Range::new("[Gun]\nOmniFire=yes\n", TANK, 0, true);
    assert_ne!(free.s.state_hash(), new.s.state_hash());
    let foe = old.foe(SOUTH);
    assert_eq!(old.trace(&foe, 3), [(0, 128, 1), (0, 128, 0), (0, 128, 0)]);
    // The same match on ad0766fc, the commit before vehicles aimed.
    assert_eq!(old.s.state_hash(), 0x3981_06b9_6b70_ca06);
    assert_eq!(old.s.save_bytes().unwrap().len(), 159_636);
}

#[test]
fn hostile_lists_and_headings_are_refused() {
    let mut r = Range::new("", TANK, 0, true);
    let foe = r.foe(EAST);
    r.trace(&foe, 3);
    let bytes = r.s.save_bytes().unwrap();
    let text = String::from_utf8(bytes[12..].to_vec()).unwrap();
    let load = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        let mut save = bytes[..12].to_vec();
        save.extend(text.replacen(from, to, 1).bytes());
        Sim::from_save_bytes(&save)
    };
    assert!(load("\"free_aim\":[]", "\"free_aim\":[7]").is_ok());
    // No match with an older clock had such a list.
    for clock in ["\"yard_turns\":true,", "\"measured_steering\":true,"] {
        assert!(load(clock, "").is_err(), "{clock}");
    }
    let rates = &text[text.find("\"field_rates\":").unwrap()..];
    let rates = &rates[..rates.find("},").unwrap()];
    let list = "\"rates\":[5,5,5,1,5,5,0,0],\"free_aim\":[]";
    assert!(load(rates, list).is_err());
    for (from, to) in [
        ("\"free_aim\":[]", "\"free_aim\":[-1]"),
        ("\"free_aim\":[]", "\"free_aim\":[18446744073709551616]"),
        ("\"free_aim\":[]", "\"free_aim\":\"all\""),
        ("\"turret_aim\":15", "\"turret_aim\":0"),
        ("\"turret_aim\":15", "\"turret_aim\":256"),
    ] {
        assert!(load(from, to).is_err(), "{to}");
    }
}

/// Shots of unit 1 and the longest wait for one while a target goes round.
fn wait_for(r: &mut Range, limit: usize, mut go: impl FnMut(&mut Range, usize) -> Vec<Command>) {
    let (mut shots, mut longest, mut wait) = (0, 0, 0);
    for tick in 0..2000 {
        let commands = go(r, tick);
        wait += 1;
        if !r.quick(&commands).is_empty() {
            (shots, wait) = (shots + 1, 0);
        }
        longest = longest.max(wait);
    }
    println!(
        "CIRCLE kind {} shots {shots} longest wait {longest}",
        r.s.units[0].kind
    );
    assert!(shots >= 3 && longest < limit, "{shots} {longest}");
}

#[test]
fn a_target_that_circles_gets_shot_within_200_ticks() {
    // Speed 10 is 41 leptons a tick. One cell away that is 6.5 units a tick,
    // faster than the gun, which meets it coming round the other way. Only a
    // perfect circle at just above 5 units a tick stays ahead for longer.
    for kind in [TANK, HUNTER] {
        for radius in [128, 192, 256, 384, 768, 1_536_i64] {
            let mut r = Range::new("", kind, 128, true);
            r.add(TARGET, NORTH, OWNER_ENEMY, 0);
            let long = radius << 16;
            let (mut x, mut y) = (0, -long);
            wait_for(&mut r, 200, |r, _| {
                // A step along the tangent, and back onto the circle.
                (x, y) = (x - y * 41 / radius, y + x * 41 / radius);
                let length = (x * x + y * y).isqrt();
                (x, y) = (x * long / length, y * long / length);
                let at = |v: i64| Fix::from_raw(16 * 256 + (v >> 16) as i32);
                let u = &mut r.s.units[1];
                (u.x, u.y) = (at(x), at(y));
                vec![]
            });
        }
    }
}

#[test]
fn a_target_that_drives_round_the_vehicle_gets_shot() {
    // On the ground it drives from corner to corner and turns at each.
    // At ROT 1 the gun can trail it for much longer.
    for (kind, limit) in [(TANK, 100), (HUNTER, 100), (SLUG, 600)] {
        for cells in [1, 2, 4, 6] {
            let mut r = Range::new("[Target]\nROT=5\n", kind, 128, true);
            let id = r.add(TARGET, (16 - cells, 16 - cells), OWNER_ENEMY, 0);
            r.s.units[1].speed = Fix::from_raw(256);
            let corners = [(1, -1), (1, 1), (-1, 1), (-1, -1)];
            let mut next = 0;
            wait_for(&mut r, limit, |r, _| {
                if r.s.units[1].target.is_some() {
                    return vec![];
                }
                next += 1;
                let (x, y) = corners[(next - 1) % 4];
                vec![r.go(id, (16 + x * cells, 16 + y * cells))]
            });
        }
    }
}

#[test]
fn two_targets_that_trade_places_do_not_stop_the_gun() {
    // A vehicle keeps the target it has, whichever is nearer.
    for kind in [TANK, HUNTER, SLUG] {
        let mut r = Range::new("", kind, 64, true);
        let north = r.add(TARGET, NORTH, OWNER_ENEMY, 0);
        let south = r.add(TARGET, SOUTH, OWNER_ENEMY, 0);
        let mut shots = 0;
        for tick in 0..400 {
            let near = if tick % 2 == 0 { north } else { south };
            for u in &mut r.s.units[1..] {
                let away = if u.id == near { 3 } else { 5 };
                u.y = Fix::from_int(16 + if u.id == north { -away } else { away });
            }
            shots += r.quick(&[]).len();
        }
        assert!(shots > 10, "{kind}: {shots}");
    }
}

#[test]
fn a_computer_team_leaves_a_turning_vehicle_its_target() {
    // The script of a team picks the nearest target again on every tick.
    for kind in [TANK, HUNTER, SLUG] {
        let mut r = Range::new("", kind, 64, true);
        let north = r.add(TARGET, NORTH, OWNER_ENEMY, 0);
        r.add(TARGET, SOUTH, OWNER_ENEMY, 0);
        let mut shots = Vec::new();
        for tick in 0..400 {
            for u in &mut r.s.units[1..] {
                let near = (u.id == north) == (tick % 4 < 2);
                let away = if near { 3 } else { 5 };
                u.y = Fix::from_int(16 + if u.id == north { -away } else { away });
            }
            crate::ai::attack_quarry(&mut r.s, &[1], 1, &[], |owner| owner == OWNER_ENEMY);
            shots.extend(r.quick(&[]));
        }
        assert!(shots.len() > if kind == SLUG { 2 } else { 8 }, "{kind}");
        // It gives up a target that is no enemy any more, or is dead.
        for gone in [true, false] {
            let id = r.s.units[0].attack.unwrap();
            let owner = OWNER_PLAYER;
            r.quick(&[if gone {
                Command::AssignOwner { id, owner }
            } else {
                Command::Destroy { id }
            }]);
            r.add(TARGET, EAST, OWNER_ENEMY, 0);
            crate::ai::attack_quarry(&mut r.s, &[1], 1, &[], |owner| owner == OWNER_ENEMY);
            assert_ne!(r.s.units[0].attack, Some(id));
            assert!(r.s.units[0].attack.is_some());
        }
    }
    // In an older match the team changes the target whenever it likes.
    let mut r = Range::new("", TANK, 64, false);
    let far = r.add(TARGET, (16, 22), OWNER_ENEMY, 0);
    r.s.units[0].attack = Some(far);
    let near = r.add(TARGET, NORTH, OWNER_ENEMY, 0);
    crate::ai::attack_quarry(&mut r.s, &[1], 1, &[], |owner| owner == OWNER_ENEMY);
    assert_eq!(r.s.units[0].attack, Some(near));
}

#[test]
fn a_computer_team_chooses_again_after_each_shot() {
    // The second weapon, for aircraft, and a veteran have reloads of their own.
    let second =
        "[Tank]\nSecondary=Quick\n[Gun]\nProjectile=Low\n[Low]\nInviso=yes\nAA=no\nAG=yes\n\
        [High]\nInviso=yes\nAA=yes\nAG=no\n\
        [Quick]\nDamage=10\nROF=10\nRange=8\nProjectile=High\nWarhead=Hit\n";
    let veteran = "[General]\nVeteranRatio=3.0\nVeteranROF=0.6\nVeteranCap=2\n\
        [Tank]\nCost=100\nVeteranAbilities=ROF\n";
    for (patch, reload) in [("", 20), (second, 10), (veteran, 12)] {
        let mut r = Range::new(patch, TANK, 0, true);
        let kinds = KINDS.map(str::to_owned);
        r.s.configure_veterancy(&kinds, &r.rules);
        r.s.configure_rank_bonuses(&kinds, &r.rules);
        r.s.units[0].experience = if patch == veteran { 301 } else { 0 };
        let north = r.add(TARGET, NORTH, OWNER_ENEMY, 0);
        let south = r.add(TARGET, (16, 21), OWNER_ENEMY, 0);
        for u in &mut r.s.units[1..] {
            u.loco = if patch == second {
                Loco::Fly
            } else {
                Loco::Track
            };
        }
        let order = [Command::Attack {
            id: 1,
            target: north,
        }];
        assert!((0..40).any(|_| !r.quick(&order).is_empty()));
        assert_eq!(r.s.units[0].cooldown, reload, "{patch}");
        let near = |r: &mut Range, away: [i32; 2]| {
            r.s.units[1].y = Fix::from_int(16 - away[0]);
            r.s.units[2].y = Fix::from_int(16 + away[1]);
            crate::ai::attack_quarry(&mut r.s, &[1], 1, &[], |owner| owner == OWNER_ENEMY);
            let choice = r.s.units[0].attack;
            (choice, r.quick(&[]).len())
        };
        // It has fired, so it chooses, and keeps that target while it reloads
        // even if another is nearer.
        assert_eq!(near(&mut r, [3, 5]), (Some(north), 0), "{patch}");
        assert_eq!(near(&mut r, [5, 3]), (Some(north), 0), "{patch}");
        // One it cannot reach any more is given up at once.
        assert_eq!(near(&mut r, [14, 3]), (Some(south), 0), "{patch}");
        for _ in 0..60 {
            if near(&mut r, [3, 3]).1 > 0 {
                break;
            }
        }
        assert_eq!(r.s.units[0].cooldown, reload, "{patch}");
        assert_eq!(near(&mut r, [3, 5]).0, Some(north), "{patch}");
        assert_eq!(near(&mut r, [5, 3]).0, Some(north), "{patch}");
    }
}

/// The team takes the nearest target, one tick before the vehicle acts. Unit
/// 2 is to the north and unit 3 to the south, this many cells away.
fn team_tick(r: &mut Range, [north, south]: [i32; 2]) -> (Option<u32>, Vec<u32>) {
    r.s.units[1].y = Fix::from_int(16 - north);
    r.s.units[2].y = Fix::from_int(16 + south);
    crate::ai::attack_quarry(&mut r.s, &[1], 1, &[], |owner| owner == OWNER_ENEMY);
    (r.s.units[0].attack, r.step(&[]))
}

fn two_targets(patch: &str, kind: u16) -> Range {
    let mut r = Range::new(patch, kind, 0, true);
    // Neither is in sight before the team looks for one.
    r.add(TARGET, (16, 2), OWNER_ENEMY, 0);
    r.add(TARGET, (16, 30), OWNER_ENEMY, 0);
    r.step(&[]);
    assert_eq!(r.s.units[0].shots, 0);
    r
}

#[test]
fn a_computer_team_does_not_break_a_burst() {
    for omni in ["", "OmniFire=yes\n"] {
        let patch = format!("[Gun]\nBurst=3\nSpeed=64\n{omni}[Shot]\nInviso=no\n");
        for kind in [TANK, HUNTER] {
            let mut r = two_targets(&patch, kind);
            assert_eq!(team_tick(&mut r, [3, 5]), (Some(2), vec![2]));
            // The other one is nearer now, and two rounds are to come.
            assert_eq!(team_tick(&mut r, [5, 3]), (Some(2), vec![2]));
            assert_eq!(team_tick(&mut r, [5, 3]), (Some(2), vec![2]));
            assert_eq!(team_tick(&mut r, [5, 3]), (Some(3), vec![]));
        }
    }
}

#[test]
fn a_computer_team_does_not_lose_the_second_missile_of_a_pair() {
    for patch in ["", "[Launch]\nOmniFire=yes\n"] {
        let mut r = two_targets(patch, RACK);
        assert_eq!(team_tick(&mut r, [3, 5]), (Some(2), vec![2]));
        // The second leaves four ticks after the first.
        for shots in [vec![], vec![], vec![], vec![2]] {
            assert_eq!(team_tick(&mut r, [5, 3]), (Some(2), shots), "{patch}");
        }
        assert_eq!(team_tick(&mut r, [5, 3]), (Some(3), vec![]), "{patch}");
    }
}

#[test]
fn a_computer_team_sees_a_shot_whatever_the_gun_is_now() {
    // The first stage reloads in 20 ticks and is over on the tick it fires.
    let stages = "[Tank]\nPrimary=\nIsGattling=yes\nWeaponCount=4\nWeapon1=Gun\nWeapon2=Gun\n\
        Weapon3=Quick\nWeapon4=Quick\nWeaponStages=2\nStage1=1\nStage2=30\nRateUp=1\n\
        RateDown=2\n[Quick]\nDamage=10\nROF=10\nRange=8\nProjectile=Shot\nWarhead=Hit\n";
    let ranks = "[General]\nVeteranRatio=3.0\nVeteranROF=0.5\nVeteranCap=2\n\
        [Tank]\nCost=100\nVeteranAbilities=ROF\n";
    for patch in [stages, ranks] {
        let mut r = two_targets(patch, TANK);
        let kinds = KINDS.map(str::to_owned);
        r.s.configure_veterancy(&kinds, &r.rules);
        r.s.configure_rank_bonuses(&kinds, &r.rules);
        assert_eq!(team_tick(&mut r, [3, 5]), (Some(2), vec![2]), "{patch}");
        assert_eq!(r.s.units[0].cooldown, 20);
        if patch == ranks {
            r.s.units[0].experience = 301;
        } else {
            assert_eq!(r.s.units[0].spin.unwrap().stage(), 1);
        }
        // It chooses once, and then the other one has to wait for the shot.
        assert_eq!(team_tick(&mut r, [5, 3]).0, Some(3), "{patch}");
        for tick in 0..60 {
            let (choice, shots) = team_tick(&mut r, [3, 5]);
            assert_eq!(choice, Some(3), "{patch} {tick}");
            if !shots.is_empty() {
                assert_eq!((tick, shots), (23, vec![3]), "{patch}");
                break;
            }
        }
        assert_eq!(team_tick(&mut r, [3, 5]).0, Some(2), "{patch}");
    }
}

#[test]
fn a_computer_team_keeps_only_what_its_step_could_choose() {
    let site = |owner, x| Command::PlaceBuilding {
        kind: 9,
        x,
        y: 15,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        role: crate::Role::Combat,
        owner,
    };
    for argument in [2, 7] {
        let mut r = two_targets("", HUNTER);
        // It starts to turn to the unit in the south.
        assert_eq!(team_tick(&mut r, [5, 3]), (Some(3), vec![]));
        let script = |r: &mut Range| {
            crate::ai::attack_quarry(&mut r.s, &[1], argument, &[9], |o| o == OWNER_ENEMY)
        };
        // With no structure left the step is done.
        assert!(script(&mut r.clone_range()), "{argument}");
        r.step(&[site(OWNER_ENEMY, 20)]);
        assert!(!script(&mut r), "{argument}");
        let id = r.s.buildings()[0].id;
        assert_eq!(r.s.units[0].attack, Some(id), "{argument}");
        // It is turning to the structure, which the next step can still
        // choose, so a nearer unit has to wait.
        r.step(&[]);
        assert_eq!(team_tick(&mut r, [3, 2]).0, Some(id), "{argument}");
    }
}

#[test]
fn hostile_targets_of_a_team_are_refused() {
    let mut r = two_targets("", HUNTER);
    assert_eq!(team_tick(&mut r, [5, 3]), (Some(3), vec![]));
    let text = |r: &Range| String::from_utf8(r.s.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(text(&r).contains("\"kept\":3"));
    let with = |kept| {
        let mut changed = r.s.clone();
        changed.units[0].kept = kept;
        assert_ne!(changed.state_hash(), r.s.state_hash());
        changed.save_bytes().is_ok()
    };
    // Any earlier object could have been the target, dead or alive.
    assert!(with(None) && with(Some(2)));
    assert!(!with(Some(0)) && !with(Some(1)) && !with(Some(4)));
    // Only a gun that turns has one.
    for loco in [Loco::Foot, Loco::Fly] {
        let mut changed = r.s.clone();
        changed.units[0].loco = loco;
        assert!(changed.save_bytes().is_err());
    }
    let mut old = Range::new("", HUNTER, 0, false);
    old.add(TARGET, SOUTH, OWNER_ENEMY, 0);
    crate::ai::attack_quarry(&mut old.s, &[1], 1, &[], |o| o == OWNER_ENEMY);
    assert!(old.s.units[0].attack.is_some() && !text(&old).contains("\"kept\""));
}

#[test]
fn a_computer_team_gives_up_an_occupied_house() {
    // An enemy inside makes the house hostile, but no script aims at it.
    let mut r = two_targets("", HUNTER);
    r.step(&[Command::PlaceBuilding {
        kind: 9,
        x: 20,
        y: 15,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        role: crate::Role::Combat,
        owner: crate::OWNER_NEUTRAL,
    }]);
    let mut soldier = r.s.units[1].clone();
    soldier.id = 99;
    let id = r.s.buildings()[0].id;
    r.s.garrisons.inside.insert(id, vec![soldier]);
    assert_eq!(r.s.building_controller(&r.s.buildings[0]), OWNER_ENEMY);
    r.s.units[0].attack = Some(id);
    r.s.units[0].kept = Some(id);
    assert_eq!(r.s.kept_target(&r.s.units[0]), Some(id));
    crate::ai::attack_quarry(&mut r.s, &[1], 1, &[], |o| o == OWNER_ENEMY);
    assert_ne!(r.s.units[0].attack, Some(id));
}

#[test]
fn a_computer_team_forgets_its_choice_with_the_order() {
    let mut r = two_targets("", HUNTER);
    assert_eq!(team_tick(&mut r, [5, 3]), (Some(3), vec![]));
    assert_eq!(r.s.units[0].kept, Some(3));
    // Sent away before it fired, it has no choice to save any more.
    let away = [r.go(1, (16, 17))];
    r.step(&away);
    assert_eq!((r.s.units[0].attack, r.s.units[0].kept), (None, None));
    // It meets the same target again by itself, and a nearer one turns up.
    r.step(&[Command::Attack { id: 1, target: 3 }]);
    assert_eq!(team_tick(&mut r, [2, 5]).0, Some(2));
}

#[test]
fn a_vehicle_that_changes_sides_can_still_be_saved() {
    // The team may take the vehicle itself for a rival then.
    let mut r = Range::new("", HUNTER, 0, true);
    r.step(&[Command::AssignOwner {
        id: 1,
        owner: OWNER_ENEMY,
    }]);
    crate::ai::attack_quarry(&mut r.s, &[1], 1, &[], |o| o == OWNER_ENEMY);
    assert_eq!(r.s.units[0].attack, Some(1));
    assert!(r.s.save_bytes().is_ok());
    for _ in 0..30 {
        r.step(&[]);
    }
}

#[test]
fn the_key_of_a_setup_leaves_out_what_a_team_chose() {
    let mut r = two_targets("", HUNTER);
    assert_eq!(team_tick(&mut r, [5, 3]), (Some(3), vec![]));
    assert!(r.s.units[0].kept.is_some());
    let key = r.s.setup_fingerprint_bytes().unwrap();
    r.s.units[0].kept = None;
    assert_eq!(r.s.setup_fingerprint_bytes().unwrap(), key);
}

#[test]
fn whatever_drives_or_sails_turns_its_gun() {
    for (loco, tick) in [
        (Loco::Track, 12),
        (Loco::Ship, 12),
        (Loco::Foot, 1),
        (Loco::Fly, 1),
    ] {
        let mut r = Range::new("", HUNTER, 0, true);
        r.s.units[0].loco = loco;
        let foe = r.foe(EAST);
        assert_eq!(r.first_shot(&foe), Some(tick), "{loco:?}");
    }
    // A turret turns alone, at sea as well.
    for loco in [Loco::Track, Loco::Ship] {
        let mut r = Range::new("", TANK, 0, true);
        r.s.units[0].loco = loco;
        let foe = r.foe(EAST);
        assert_eq!(r.first_shot(&foe), Some(12), "{loco:?}");
        assert_eq!(r.pose(), (0, 60), "{loco:?}");
    }
}

#[test]
fn a_tank_that_drives_in_a_circle_keeps_its_turret_where_it_should_be() {
    // Moves drop the target, so the turret follows the hull. The first stop
    // with a target in range then turns the gun and fires.
    for kind in [TANK, HUNTER] {
        let mut r = Range::new("", kind, 0, true);
        let id = r.add(TARGET, (16, 40), OWNER_ENEMY, 0);
        let corners = [(20, 16), (20, 20), (16, 20), (16, 16)];
        for n in 0..240 {
            let order = r.go(1, corners[n / 20 % 4]);
            let commands = if n % 20 == 0 { vec![order] } else { vec![] };
            r.quick(&commands);
            let (hull, gun) = r.pose();
            assert_eq!(hull, gun);
        }
        let mut commands = vec![Command::Attack { id: 1, target: id }];
        let shot = (0..200).find(|_| {
            let shots = r.quick(&commands);
            commands.clear();
            !shots.is_empty()
        });
        assert!(shot.is_some());
        assert_eq!(heading_step(r.pose().1, 128, 5), 128);
    }
}
