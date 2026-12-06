//! Integer sight and exploration for the two skirmish participants.

use crate::{save, Sim, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};

/// Knowledge of a present map cell from one participant's viewpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKnowledge {
    Unexplored,
    Explored,
    Visible,
}

/// Native reference bound for `Sight=`. It caps work for authored rules.
pub const MAX_SIGHT: u8 = 32;

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Exploration {
    sight: Vec<u8>,
    players: [Knowledge; 2],
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Knowledge {
    explored: Vec<u64>,
    visible: Vec<u64>,
}

impl Exploration {
    fn new(mut sight: Vec<u8>, grid: &TerrainGrid) -> Self {
        sight.truncate(usize::from(u16::MAX) + 1);
        sight.iter_mut().for_each(|n| *n = (*n).min(MAX_SIGHT));
        let words = (grid.width() * grid.height()).div_ceil(64);
        Self {
            sight,
            players: std::array::from_fn(|_| Knowledge {
                explored: vec![0; words],
                visible: vec![0; words],
            }),
        }
    }

    fn sight(&self, kind: u16) -> i32 {
        i32::from(self.sight.get(usize::from(kind)).copied().unwrap_or(0))
    }

    pub(crate) fn validate(&self, grid: &TerrainGrid) -> Result<(), save::SaveError> {
        save::require(
            self.sight.len() <= usize::from(u16::MAX) + 1
                && self.sight.iter().all(|&radius| radius <= MAX_SIGHT),
            "invalid exploration sight table",
        )?;
        let cells = grid.width() * grid.height();
        let words = cells.div_ceil(64);
        for player in &self.players {
            save::require(
                player.explored.len() == words && player.visible.len() == words,
                "exploration layers do not match terrain",
            )?;
            save::require(
                player
                    .explored
                    .iter()
                    .zip(&player.visible)
                    .all(|(seen, visible)| visible & !seen == 0),
                "visible terrain is outside the explored layer",
            )?;
            if !cells.is_multiple_of(64) {
                let valid = (1u64 << (cells % 64)) - 1;
                save::require(
                    player
                        .explored
                        .last()
                        .is_some_and(|word| word & !valid == 0),
                    "exploration contains out-of-grid cells",
                )?;
            }
        }
        Ok(())
    }

    pub(crate) fn hash(&self, h: &mut crate::hash::Hasher) {
        h.write_u64(0x5349474854);
        h.write_u64(self.sight.len() as u64);
        for &radius in &self.sight {
            h.write_u64(u64::from(radius));
        }
        for player in &self.players {
            for &word in player.explored.iter().chain(&player.visible) {
                h.write_u64(word);
            }
        }
    }

    fn reveal(&mut self, grid: &TerrainGrid, owner: u8, kind: u16, bounds: [(i32, i32); 2]) {
        let radius = self.sight(kind);
        let Some(player) = self.players.get_mut(usize::from(owner)) else {
            return;
        };
        let [(left, top), (right, bottom)] = bounds;
        let (gx, gy) = grid.origin();
        let radius2 = radius * radius;
        let max_x = (gx + grid.width() as i32 - 1).min(i32::from(u16::MAX));
        let max_y = (gy + grid.height() as i32 - 1).min(i32::from(u16::MAX));
        let xs = (left - radius).max(gx).max(0)..=(right + radius).min(max_x);
        for y in (top - radius).max(gy).max(0)..=(bottom + radius).min(max_y) {
            let dy = (top - y).max(y - bottom).max(0);
            for x in xs.clone() {
                let dx = (left - x).max(x - right).max(0);
                if dx * dx + dy * dy > radius2 {
                    continue;
                }
                if let Some(index) = grid.local_index(x as u16, y as u16) {
                    let mask = 1u64 << (index % 64);
                    player.visible[index / 64] |= mask;
                    player.explored[index / 64] |= mask;
                }
            }
        }
    }
}

impl Sim {
    /// Seed both viewpoints from current unit and building positions.
    pub fn enable_exploration(&mut self, sight_by_kind: Vec<u8>) {
        self.exploration = self
            .terrain
            .as_ref()
            .map(|grid| Exploration::new(sight_by_kind, grid));
        self.refresh_exploration();
    }

    pub fn exploration_sight(&self) -> Option<&[u8]> {
        self.exploration
            .as_ref()
            .map(|state| state.sight.as_slice())
    }

    /// Returns no knowledge for absent cells, neutral owners or disabled tracking.
    pub fn cell_knowledge(&self, owner: u8, x: u16, y: u16) -> Option<CellKnowledge> {
        let player = self.exploration.as_ref()?.players.get(usize::from(owner))?;
        let index = self.terrain.as_ref()?.local_index(x, y)?;
        let mask = 1u64 << (index % 64);
        Some(if player.visible[index / 64] & mask != 0 {
            CellKnowledge::Visible
        } else if player.explored[index / 64] & mask != 0 {
            CellKnowledge::Explored
        } else {
            CellKnowledge::Unexplored
        })
    }

    pub(crate) fn refresh_exploration(&mut self) {
        let (Some(grid), Some(exploration)) = (&self.terrain, &mut self.exploration) else {
            return;
        };
        for player in &mut exploration.players {
            player.visible.fill(0);
        }
        for unit in &self.units {
            if unit.hp > 0 && matches!(unit.owner, OWNER_PLAYER | OWNER_ENEMY) {
                let cell = (unit.x.to_int_floor(), unit.y.to_int_floor());
                if let (Ok(x), Ok(y)) = (u16::try_from(cell.0), u16::try_from(cell.1)) {
                    if grid.cell(x, y).is_some() {
                        exploration.reveal(grid, unit.owner, unit.kind, [cell; 2]);
                    }
                }
            }
        }
        for b in &self.buildings {
            if b.hp > 0 && matches!(b.owner, OWNER_PLAYER | OWNER_ENEMY) {
                let (x, y) = (i32::from(b.cell.0), i32::from(b.cell.1));
                exploration.reveal(
                    grid,
                    b.owner,
                    b.kind,
                    [
                        (x, y),
                        (x + i32::from(b.size.0) - 1, y + i32::from(b.size.1) - 1),
                    ],
                );
            }
        }
    }

    pub(crate) fn replace_exploration_terrain(&mut self) {
        if let Some(state) = self.exploration.take() {
            self.enable_exploration(state.sight);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{terrain::Loco, Command, Fix, Role, OWNER_NEUTRAL};
    use CellKnowledge::{Explored, Unexplored, Visible};

    const HOLE: (u16, u16) = (13, 22);

    fn scenario() -> Sim {
        let mut sim = Sim::new(42);
        let tiles = (20..27).flat_map(|y| {
            (10..28)
                .filter(move |&x| (x, y) != HOLE)
                .map(move |x| (x, y, 0, 0, 0))
        });
        sim.set_terrain(TerrainGrid::from_tiles(10, 20, 18, 7, tiles));
        for (kind, x, y, owner) in [
            (0, 12, 22, OWNER_PLAYER),
            (1, 24, 24, OWNER_ENEMY),
            (3, 17, 26, OWNER_NEUTRAL),
        ] {
            let id = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind,
                    x: Fix::from_int(x),
                    y: Fix::from_int(y),
                    loco: Loco::Track,
                    speed: Fix::ONE,
                    hp: 100,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner { id, owner },
            ]);
        }
        sim.step(&[Command::PlaceBuilding {
            kind: 2,
            x: 24,
            y: 20,
            w: 2,
            h: 1,
            hp: 100,
            armor: 0,
            power: 100,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        }]);
        sim
    }

    fn print_view(sim: &Sim, stage: &str) {
        for owner in [OWNER_PLAYER, OWNER_ENEMY] {
            println!("{stage}, owner {owner}, tick {}", sim.tick());
            for y in 20..27 {
                let row: String = (10..28)
                    .map(|x| match sim.cell_knowledge(owner, x, y) {
                        Some(Unexplored) => '#',
                        Some(Explored) => '.',
                        Some(Visible) => 'V',
                        None => ' ',
                    })
                    .collect();
                println!("{row}");
            }
        }
    }

    #[test]
    fn two_players_keep_independent_exploration_across_movement_and_save() {
        let mut sim = scenario();
        let legacy = sim.save_bytes().unwrap();
        let mut control = Sim::from_save_bytes(&legacy).unwrap();
        assert_eq!(control.save_bytes().unwrap(), legacy);
        assert_eq!(control.cell_knowledge(OWNER_PLAYER, 12, 22), None);
        sim.enable_exploration(vec![2, 1, 0, u8::MAX]);
        assert_eq!(sim.exploration_sight(), Some(&[2, 1, 0, MAX_SIGHT][..]));
        assert_eq!(
            sim.setup_fingerprint_bytes().unwrap(),
            control.setup_fingerprint_bytes().unwrap()
        );
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 10, 22), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 10, 21), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 10, 22), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 25, 20), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 25, 24), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 25, 24), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 17, 26), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(OWNER_NEUTRAL, 17, 26), None);
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, HOLE.0, HOLE.1), None);
        print_view(&sim, "before scouting");

        let orders = [
            Command::Move {
                id: 1,
                x: Fix::from_int(17),
                y: Fix::from_int(23),
            },
            Command::Move {
                id: 2,
                x: Fix::from_int(23),
                y: Fix::from_int(25),
            },
        ];
        for tick in 0..12 {
            let commands = if tick == 0 { &orders[..] } else { &[] };
            sim.step(commands);
            control.step(commands);
        }
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 10, 22), Some(Explored));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 19, 23), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 25, 24), Some(Explored));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 23, 26), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 19, 23), Some(Unexplored));
        print_view(&sim, "after scouting");

        let saved = sim.save_bytes().unwrap();
        assert_eq!(u32::from_le_bytes(saved[8..12].try_into().unwrap()), 5);
        let mut loaded = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(loaded.save_bytes().unwrap(), saved);
        assert_eq!(loaded.state_hash(), sim.state_hash());
        assert_eq!(
            sim.setup_fingerprint_bytes().unwrap(),
            control.setup_fingerprint_bytes().unwrap()
        );
        println!("Both players restored the same visible and explored cells. Tracking consumed no RNG and changed no orders or movement.");

        let power = sim.power_of(OWNER_ENEMY);
        assert_eq!(power, (100, 0));
        for state in [&mut sim, &mut loaded] {
            state.step(&[Command::Destroy { id: 4 }]);
            assert_eq!(state.power_of(OWNER_ENEMY), (0, 0));
            assert_eq!(state.cell_knowledge(OWNER_ENEMY, 25, 20), Some(Explored));
            assert_eq!(state.cell_knowledge(OWNER_PLAYER, 10, 22), Some(Explored));
        }
        assert_eq!(loaded.save_bytes().unwrap(), sim.save_bytes().unwrap());
        println!("Removing the enemy generator cleared its current sight and preserved explored terrain.");
    }

    #[test]
    fn snapshot_rejects_invalid_exploration_layers_and_sight() {
        let mut sim = scenario();
        sim.enable_exploration(vec![2, 1]);
        let saved = sim.save_bytes().unwrap();
        let original: serde_json::Value = serde_json::from_slice(&saved[12..]).unwrap();
        let check = |mutate: fn(&mut serde_json::Value), message: &str| {
            let mut json = original.clone();
            mutate(&mut json["exploration"]);
            let mut bytes = saved[..12].to_vec();
            serde_json::to_writer(&mut bytes, &json).unwrap();
            assert!(Sim::from_save_bytes(&bytes)
                .unwrap_err()
                .to_string()
                .contains(message));
        };
        check(
            |state| state["sight"][0] = 33.into(),
            "invalid exploration sight table",
        );
        check(
            |state| state["players"][0]["visible"] = serde_json::json!([]),
            "layers do not match terrain",
        );
        check(
            |state| state["players"][0]["visible"][0] = u64::MAX.into(),
            "outside the explored layer",
        );
        check(
            |state| state["players"][0]["explored"][1] = u64::MAX.into(),
            "out-of-grid cells",
        );
    }
}
