//! What a click means for C4 infantry, Crazy Ivans and Engineers (#1849).
use super::*;
use yr_rules::Rules;
use yr_sim::{Role, WeaponSpec, OWNER_ENEMY};

const KINDS: [&str; 7] = ["SEAL", "IVAN", "ENG", "GI", "TANK", "DECOY", "HUT"];
const RULES: &str = "[Warheads]\n0=Boom\n1=Blow\n\
    [InfantryTypes]\n0=SEAL\n1=IVAN\n2=ENG\n3=GI\n[VehicleTypes]\n0=TANK\n1=DECOY\n\
    [BuildingTypes]\n0=HUT\n\
    [SEAL]\nC4=yes\nPrimary=Gun\n[IVAN]\nIvan=yes\nPrimary=Bomber\nAttackCursorOnFriendlies=yes\n\
    [ENG]\nEngineer=yes\nPrimary=Defuse\nBombSight=4\n[GI]\nPrimary=Gun\n[TANK]\n\
    [DECOY]\nBombable=no\n\
    [Gun]\nDamage=20\nROF=20\nRange=5\nProjectile=P\nWarhead=SA\n\
    [Bomber]\nDamage=400\nROF=50\nRange=1.5\nProjectile=P\nWarhead=Stick\n\
    [Defuse]\nDamage=1\nROF=20\nRange=1.5\nProjectile=P\nWarhead=Cut\n\
    [P]\nInviso=yes\n[SA]\n[Stick]\nIvanBomb=yes\n[Cut]\nBombDisarm=yes\n\
    [Boom]\nCellSpread=1.5\n[Blow]\n\
    [CombatDamage]\nC4Delay=.03\nC4Warhead=Blow\nIvanWarhead=Boom\nIvanDamage=450\nIvanTimedDelay=450\n";

struct Field {
    sim: Sim,
    rules: Rules,
}

impl Field {
    fn new() -> Field {
        let rules = Rules::load(&yr_formats::IniFile::parse(RULES), &Default::default());
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
        sim.configure_demolitions(&KINDS.map(str::to_owned), &rules);
        Field { sim, rules }
    }

    fn unit(&mut self, kind: &str, cell: (u16, u16), owner: u8) -> u32 {
        let weapon = match kind {
            "SEAL" | "GI" => Some("Gun"),
            "IVAN" => Some("Bomber"),
            "ENG" => Some("Defuse"),
            _ => None,
        };
        let id = self.sim.next_id_peek();
        self.sim.step(&[
            Command::Spawn {
                kind: KINDS.iter().position(|&k| k == kind).unwrap() as u16,
                x: Fix::from_int(cell.0.into()) + Fix::from_raw(128),
                y: Fix::from_int(cell.1.into()) + Fix::from_raw(128),
                loco: if matches!(kind, "TANK" | "DECOY") {
                    Loco::Track
                } else {
                    Loco::Foot
                },
                speed: Fix::from_raw(128),
                hp: 100,
                armor: 0,
                weapon: weapon.map(|w| WeaponSpec::from_rules(&self.rules, w).unwrap()),
            },
            Command::AssignOwner { id, owner },
        ]);
        id
    }

    fn hut(&mut self, cell: (u16, u16), owner: u8) -> u32 {
        let id = self.sim.next_id_peek();
        self.sim.step(&[Command::PlaceBuilding {
            kind: 6,
            x: cell.0,
            y: cell.1,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner,
            role: Role::Combat,
        }]);
        id
    }

    fn click(&self, selected: &[u32], cell: (i32, i32)) -> (Kind, Vec<Command>) {
        let selected = selected.iter().copied().collect();
        let action = orders(&self.sim, &selected, cell, false, false);
        (action.cursor, action.commands)
    }

    /// Stick a bomb from `side` on `carrier`, then send the Ivan away.
    fn bomb(&mut self, side: u8, cell: (u16, u16), carrier: u32) {
        let ivan = self.unit("IVAN", cell, side);
        self.sim.step(&[Command::Attack {
            id: ivan,
            target: carrier,
        }]);
        for _ in 0..40 {
            if self.sim.bomb_on(carrier).is_some() {
                break;
            }
            self.sim.step(&[]);
        }
        assert!(self.sim.bomb_on(carrier).is_some());
        self.sim.step(&[Command::Remove { id: ivan }]);
    }
}

fn attack(id: u32, target: u32) -> Vec<Command> {
    vec![Command::Attack { id, target }]
}

#[test]
fn a_seal_over_an_enemy_building_gets_the_charge_cursor() {
    let mut f = Field::new();
    let hut = f.hut((10, 4), OWNER_ENEMY);
    let seal = f.unit("SEAL", (4, 4), OWNER_PLAYER);
    assert_eq!(
        f.click(&[seal], (10, 4)),
        (Kind::Demolish, attack(seal, hut))
    );
    let gi = f.unit("GI", (4, 6), OWNER_PLAYER);
    assert_eq!(f.click(&[gi], (10, 4)), (Kind::Attack, attack(gi, hut)));
    // The planter's cursor wins in a mixed group.
    let (cursor, commands) = f.click(&[seal, gi], (10, 4));
    assert_eq!((cursor, commands.len()), (Kind::Demolish, 2));
}

#[test]
fn an_ivan_gets_the_bomb_cursor_over_anything_that_can_carry_one() {
    let mut f = Field::new();
    let tank = f.unit("TANK", (10, 4), OWNER_ENEMY);
    let decoy = f.unit("DECOY", (10, 8), OWNER_ENEMY);
    let own = f.unit("TANK", (10, 12), OWNER_PLAYER);
    let hut = f.hut((14, 4), OWNER_PLAYER);
    let ivan = f.unit("IVAN", (4, 4), OWNER_PLAYER);
    assert_eq!(
        f.click(&[ivan], (10, 4)),
        (Kind::IvanBomb, attack(ivan, tank))
    );
    assert_eq!(f.click(&[ivan], (10, 8)), (Kind::Blocked, vec![]));
    assert_ne!(decoy, tank);
    // AttackCursorOnFriendlies: its own side needs no forced fire.
    assert_eq!(
        f.click(&[ivan], (10, 12)),
        (Kind::IvanBomb, attack(ivan, own))
    );
    assert_eq!(
        f.click(&[ivan], (14, 4)),
        (Kind::IvanBomb, attack(ivan, hut))
    );
    // A group that is not all bombers still selects.
    let gi = f.unit("GI", (4, 6), OWNER_PLAYER);
    assert_eq!(f.click(&[ivan, gi], (10, 12)).0, Kind::Select);
    // Over itself an Ivan only selects.
    assert_eq!(f.click(&[ivan], (4, 4)).0, Kind::Select);
}

#[test]
fn an_engineer_over_a_bomb_it_can_see_gets_the_disarm_cursor() {
    let mut f = Field::new();
    let own = f.unit("TANK", (8, 4), OWNER_PLAYER);
    let enemy = f.unit("TANK", (8, 10), OWNER_ENEMY);
    let hut = f.hut((14, 14), OWNER_PLAYER);
    let engineer = f.unit("ENG", (2, 2), OWNER_PLAYER);
    assert_eq!(f.click(&[engineer], (8, 4)).0, Kind::Select);
    assert_eq!(f.click(&[engineer], (8, 10)), (Kind::Blocked, vec![]));
    f.bomb(OWNER_PLAYER, (9, 4), own);
    f.bomb(OWNER_PLAYER, (9, 10), enemy);
    f.bomb(OWNER_PLAYER, (13, 14), hut);
    for (cell, target) in [((8, 4), own), ((8, 10), enemy), ((14, 14), hut)] {
        assert_eq!(
            f.click(&[engineer], cell),
            (Kind::Disarm, attack(engineer, target)),
            "{cell:?}"
        );
    }
}
