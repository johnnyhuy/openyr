//! Integer sight and exploration for skirmish participants.

use crate::{save, Building, Sim, TerrainGrid, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER};

mod vision;

/// Knowledge of a present map cell from one participant's viewpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKnowledge {
    Unexplored,
    Explored,
    Visible,
}

/// Which contacts are available for direct player orders in this match.
/// Automatic targeting and computer opponents still use current sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerSight {
    Current,
    Explored,
}

impl PlayerSight {
    pub fn cell(self, sim: &Sim, x: i32, y: i32) -> bool {
        if sim.exploration.is_none() {
            return true;
        }
        let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
            return false;
        };
        match sim.cell_knowledge(OWNER_PLAYER, x, y) {
            Some(CellKnowledge::Visible) => true,
            Some(CellKnowledge::Explored) => self == Self::Explored,
            _ => false,
        }
    }

    pub fn building(self, sim: &Sim, b: &Building) -> bool {
        b.owner == OWNER_PLAYER
            || sim.exploration.is_none()
            || (0..i32::from(b.size.1)).any(|dy| {
                (0..i32::from(b.size.0))
                    .any(|dx| self.cell(sim, i32::from(b.cell.0) + dx, i32::from(b.cell.1) + dy))
            })
    }
}

/// Native reference bound for `Sight=`. It caps work for authored rules.
pub const MAX_SIGHT: u8 = 32;

/// The saved sight rule applies whenever a new observation is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum SightGeometry {
    /// Early saves project circles from every foundation cell.
    #[default]
    Circular,
    /// Mobile units and yards use a single origin.
    Octagonal,
    /// Buildings project their own sight from their first cell.
    BuildingOrigin,
}

impl SightGeometry {
    fn is_circular(&self) -> bool {
        *self == Self::Circular
    }
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Exploration {
    sight: Vec<u8>,
    #[serde(default, skip_serializing_if = "SightGeometry::is_circular")]
    geometry: SightGeometry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vision: Option<vision::Vision>,
    players: [Knowledge; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    free_for_all: Option<FreeForAllKnowledge>,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct FreeForAllKnowledge {
    /// Owner of the second legacy slot, then owner of the third layer.
    computers: [u8; 2],
    third: Knowledge,
}

/// Explored and currently visible cells for one participant, indexed on
/// the session's terrain grid. Compare snapshots only within that grid.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Knowledge {
    explored: Vec<u64>,
    visible: Vec<u64>,
}

impl Exploration {
    fn new(
        mut sight: Vec<u8>,
        grid: &TerrainGrid,
        computers: Option<[u8; 2]>,
        geometry: SightGeometry,
    ) -> Self {
        sight.truncate(usize::from(u16::MAX) + 1);
        sight.iter_mut().for_each(|n| *n = (*n).min(MAX_SIGHT));
        let words = (grid.width() * grid.height()).div_ceil(64);
        let fresh = || Knowledge {
            explored: vec![0; words],
            visible: vec![0; words],
        };
        Self {
            sight,
            geometry,
            vision: None,
            players: std::array::from_fn(|_| fresh()),
            free_for_all: computers.map(|computers| FreeForAllKnowledge {
                computers,
                third: fresh(),
            }),
        }
    }

    pub(crate) fn has_third_viewpoint(&self) -> bool {
        self.free_for_all.is_some()
    }

    pub(crate) fn player_index(&self, owner: u8) -> Option<usize> {
        if owner == OWNER_PLAYER {
            Some(0)
        } else if let Some(extra) = &self.free_for_all {
            extra
                .computers
                .iter()
                .position(|&id| id == owner)
                .map(|i| i + 1)
        } else {
            (owner == OWNER_ENEMY).then_some(1)
        }
    }

    fn players(&self) -> impl Iterator<Item = &Knowledge> {
        self.players
            .iter()
            .chain(self.free_for_all.as_ref().map(|extra| &extra.third))
    }

    fn players_mut(&mut self) -> impl Iterator<Item = &mut Knowledge> {
        self.players
            .iter_mut()
            .chain(self.free_for_all.as_mut().map(|extra| &mut extra.third))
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
        if let Some(extra) = &self.free_for_all {
            let [first, second] = extra.computers;
            save::require(
                first < second
                    && extra
                        .computers
                        .iter()
                        .all(|&owner| !matches!(owner, OWNER_PLAYER | OWNER_NEUTRAL)),
                "invalid free-for-all exploration owners",
            )?;
        }
        for player in self.players() {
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
        match self.geometry {
            SightGeometry::Circular => {}
            SightGeometry::Octagonal => h.write_u64(0x4f435441474f4e),
            SightGeometry::BuildingOrigin => h.write_u64(u64::from_be_bytes(*b"BUILDING")),
        }
        h.write_u64(self.sight.len() as u64);
        for &radius in &self.sight {
            h.write_u64(u64::from(radius));
        }
        if let Some(vision) = &self.vision {
            vision.hash(h);
        }
        for player in &self.players {
            for &word in player.explored.iter().chain(&player.visible) {
                h.write_u64(word);
            }
        }
        if let Some(extra) = &self.free_for_all {
            h.write_u64(0x534947485433);
            for owner in extra.computers {
                h.write_u64(u64::from(owner));
            }
            for &word in extra.third.explored.iter().chain(&extra.third.visible) {
                h.write_u64(word);
            }
        }
    }

    // Recruitment and admission can both cross a cell between sight updates.
    // Keep the ground the walker saw without creating an extra live observer.
    pub(crate) fn remember_passage(
        &mut self,
        grid: &TerrainGrid,
        owner: u8,
        kind: u16,
        cell: (i32, i32),
    ) {
        let radius = self.sight(kind);
        let geometry = self.geometry;
        if let Some(player) = self.view_mut(owner) {
            visit_sight(grid, radius, [cell; 2], geometry, |i| {
                player.explored[i / 64] |= 1 << (i % 64);
            });
        }
    }

    // Admission removes the walker before the end-of-tick sight update.
    // Remember its last outdoor cell without keeping a live observer there.
    pub(crate) fn remember_entry(
        &mut self,
        grid: &TerrainGrid,
        guest: &crate::Unit,
        bunker: Option<&Building>,
    ) {
        if self.geometry != SightGeometry::BuildingOrigin {
            return;
        }
        let last = (guest.x.to_int_floor(), guest.y.to_int_floor());
        self.remember_passage(grid, guest.owner, guest.kind, last);
        let Some(player) = self.view_mut(guest.owner) else {
            return;
        };

        // A neutral bunker first discovered from inside uncovers a small
        // patch around the centre. An already scouted centre adds nothing.
        let Some(b) = bunker else { return };
        let (x, y) = b.centre();
        let centre = (x.to_int_floor(), y.to_int_floor());
        let (Ok(x), Ok(y)) = (u16::try_from(centre.0), u16::try_from(centre.1)) else {
            return;
        };
        let Some(i) = grid.local_index(x, y) else {
            return;
        };
        if player.explored[i / 64] & (1 << (i % 64)) == 0 {
            visit_sight(grid, 3, [centre; 2], SightGeometry::BuildingOrigin, |i| {
                player.explored[i / 64] |= 1 << (i % 64);
            });
        }
    }

    fn view_mut(&mut self, owner: u8) -> Option<&mut Knowledge> {
        let index = self.player_index(owner)?;
        self.players_mut().nth(index)
    }

    fn reveal(
        &mut self,
        grid: &TerrainGrid,
        owner: u8,
        radius: i32,
        bounds: [(i32, i32); 2],
        geometry: SightGeometry,
        full_view: u8,
    ) {
        let Some(index) = self.player_index(owner) else {
            return;
        };
        if full_view & (1 << index) != 0 {
            return;
        }
        let Some(player) = self.players_mut().nth(index) else {
            return;
        };
        visit_sight(grid, radius, bounds, geometry, |i| {
            let mask = 1u64 << (i % 64);
            player.visible[i / 64] |= mask;
            player.explored[i / 64] |= mask;
        });
    }
}

fn visit_sight(
    grid: &TerrainGrid,
    radius: i32,
    bounds: [(i32, i32); 2],
    geometry: SightGeometry,
    mut visit: impl FnMut(usize),
) {
    let [(left, top), (right, bottom)] = bounds;
    let (gx, gy) = grid.origin();
    let width = grid.width();
    let radius2 = radius * radius;
    let max_x = (gx + width as i32 - 1).min(i32::from(u16::MAX));
    let max_y = (gy + grid.height() as i32 - 1).min(i32::from(u16::MAX));
    let x0 = (left - radius).max(gx).max(0);
    let x1 = (right + radius).min(max_x);
    if x0 > x1 {
        return;
    }
    let y0 = (top - radius).max(gy).max(0);
    let y1 = (bottom + radius).min(max_y);
    for y in y0..=y1 {
        let dy = (top - y).max(y - bottom).max(0);
        let row = (y - gy) as usize * width;
        for x in x0..=x1 {
            let dx = (left - x).max(x - right).max(0);
            // Sight always includes the full foundation, even at Sight=0.
            let in_range = match geometry {
                SightGeometry::Circular => dx * dx + dy * dy <= radius2,
                SightGeometry::Octagonal | SightGeometry::BuildingOrigin => {
                    let ax = (x - left).abs();
                    let ay = (y - top).abs();
                    (dx == 0 && dy == 0) || ax.max(ay) + ax.min(ay) / 2 <= radius
                }
            };
            if !in_range {
                continue;
            }
            let index = row + (x - gx) as usize;
            if grid.present_at_local(index) {
                visit(index);
            }
        }
    }
}

impl Sim {
    /// Seed the circular sight layers used by older matches.
    pub fn enable_exploration(&mut self, sight_by_kind: Vec<u8>) {
        self.enable_exploration_with_geometry(sight_by_kind, SightGeometry::Circular);
    }

    /// Seed viewpoints from current positions and the configured skirmish opponents.
    pub fn enable_exploration_with_geometry(
        &mut self,
        sight_by_kind: Vec<u8>,
        geometry: SightGeometry,
    ) {
        let computers = match self.ai_players() {
            [first, second] => Some([first.owner(), second.owner()]),
            _ => None,
        };
        self.seed_exploration(sight_by_kind, computers, geometry, None);
    }

    fn seed_exploration(
        &mut self,
        sight_by_kind: Vec<u8>,
        computers: Option<[u8; 2]>,
        geometry: SightGeometry,
        vision: Option<vision::Vision>,
    ) {
        self.exploration = self
            .terrain
            .as_ref()
            .map(|grid| Exploration::new(sight_by_kind, grid, computers, geometry));
        if let Some(state) = &mut self.exploration {
            state.vision = vision;
        }
        self.refresh_exploration();
    }

    pub fn exploration_sight(&self) -> Option<&[u8]> {
        self.exploration
            .as_ref()
            .map(|state| state.sight.as_slice())
    }

    /// Both sight layers, including neighbours outside the displayed map.
    pub fn player_knowledge(&self, owner: u8) -> Option<&Knowledge> {
        let exploration = self.exploration.as_ref()?;
        exploration.players().nth(exploration.player_index(owner)?)
    }

    /// Returns no knowledge for absent cells, neutral owners or disabled tracking.
    pub fn cell_knowledge(&self, owner: u8, x: u16, y: u16) -> Option<CellKnowledge> {
        let player = self.player_knowledge(owner)?;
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

    /// An enemy Gap Generator covers its part again at the end of the tick.
    pub(crate) fn explore_all(&mut self, owner: u8) {
        let (Some(grid), Some(e)) = (&self.terrain, &mut self.exploration) else {
            return;
        };
        if let Some(view) = e.view_mut(owner) {
            grid.copy_present_bits(&mut view.explored);
        }
    }

    pub(crate) fn refresh_exploration(&mut self) {
        let full_view = self.refresh_vision();
        let (Some(grid), Some(exploration)) = (&self.terrain, &mut self.exploration) else {
            return;
        };
        if let Some(powers) = &self.powers {
            for (shot, radius) in powers.surveys() {
                let cell = (i32::from(shot.cell.0), i32::from(shot.cell.1));
                exploration.reveal(
                    grid,
                    shot.owner,
                    radius.into(),
                    [cell; 2],
                    SightGeometry::Circular,
                    full_view,
                );
            }
        }
        for unit in &self.units {
            if unit.hp > 0 {
                let cell = (unit.x.to_int_floor(), unit.y.to_int_floor());
                if let (Ok(x), Ok(y)) = (u16::try_from(cell.0), u16::try_from(cell.1)) {
                    if grid.cell(x, y).is_some() {
                        exploration.reveal(
                            grid,
                            unit.owner,
                            exploration.sight(unit.kind),
                            [cell; 2],
                            exploration.geometry,
                            full_view,
                        );
                    }
                }
            }
        }
        for b in &self.buildings {
            if b.hp > 0 {
                let (x, y) = (i32::from(b.cell.0), i32::from(b.cell.1));
                let bounds = [
                    (x, y),
                    (x + i32::from(b.size.0) - 1, y + i32::from(b.size.1) - 1),
                ];
                if self.powers.as_ref().is_some_and(|p| p.public_device(b)) {
                    visit_sight(grid, 0, bounds, SightGeometry::Circular, |i| {
                        let mask = 1u64 << (i % 64);
                        for player in exploration.players_mut() {
                            player.explored[i / 64] |= mask;
                            player.visible[i / 64] |= mask;
                        }
                    });
                }
                if exploration.geometry == SightGeometry::BuildingOrigin {
                    if self.garrisons.neutral_bunker(b) {
                        // Each side inside can see the foundation. Neither gains
                        // the sight range of a bunker it built.
                        if let Some(group) = self.garrisons.inside.get(&b.id) {
                            for u in group {
                                exploration.reveal(
                                    grid,
                                    u.owner,
                                    0,
                                    bounds,
                                    exploration.geometry,
                                    full_view,
                                );
                            }
                        }
                    } else {
                        let controller = self.garrisons.controller(b);
                        exploration.reveal(
                            grid,
                            controller,
                            exploration.sight(b.kind),
                            bounds,
                            exploration.geometry,
                            full_view,
                        );
                    }
                    continue;
                }

                // Earlier matches projected each occupant's sight from the
                // whole foundation and treated the yard separately.
                if let Some(group) = self.garrisons.inside.get(&b.id) {
                    for u in group {
                        exploration.reveal(
                            grid,
                            u.owner,
                            exploration.sight(u.kind),
                            bounds,
                            SightGeometry::Circular,
                            full_view,
                        );
                    }
                }
                let geometry = if b.role == crate::Role::ConstructionYard {
                    exploration.geometry
                } else {
                    SightGeometry::Circular
                };
                exploration.reveal(
                    grid,
                    b.owner,
                    exploration.sight(b.kind),
                    bounds,
                    geometry,
                    full_view,
                );
            }
        }
    }

    pub(crate) fn replace_exploration_terrain(&mut self) {
        if let Some(state) = self.exploration.take() {
            self.seed_exploration(
                state.sight,
                state.free_for_all.map(|extra| extra.computers),
                state.geometry,
                state.vision,
            );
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

    fn print_view(sim: &Sim, stage: &str, owners: &[u8]) {
        for &owner in owners {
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
        print_view(&sim, "before scouting", &[OWNER_PLAYER, OWNER_ENEMY]);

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
        print_view(&sim, "after scouting", &[OWNER_PLAYER, OWNER_ENEMY]);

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

    #[test]
    fn third_viewpoint_tracks_scouting_and_restores_exactly() {
        const THIRD: u8 = 3;
        let mut sim = scenario();
        sim.set_free_for_all_ai([
            crate::ai::SkirmishAi::new(THIRD, OWNER_PLAYER, Vec::new()),
            crate::ai::SkirmishAi::new(OWNER_ENEMY, OWNER_PLAYER, Vec::new()),
        ])
        .unwrap();
        let scout = sim.next_id_peek();
        sim.step(&[
            Command::Spawn {
                kind: 1,
                x: Fix::from_int(16),
                y: Fix::from_int(25),
                loco: Loco::Track,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: scout,
                owner: THIRD,
            },
            Command::PlaceBuilding {
                kind: 2,
                x: 15,
                y: 20,
                w: 1,
                h: 2,
                hp: 100,
                armor: 0,
                power: 100,
                owner: THIRD,
                role: Role::Combat,
            },
        ]);
        let unshrouded_setup = sim.setup_fingerprint_bytes().unwrap();
        sim.enable_exploration(vec![2, 1, 0, MAX_SIGHT]);
        assert_eq!(sim.setup_fingerprint_bytes().unwrap(), unshrouded_setup);
        assert_eq!(sim.cell_knowledge(THIRD, 16, 25), Some(Visible));
        assert_eq!(sim.cell_knowledge(THIRD, 15, 21), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 16, 25), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 16, 25), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(OWNER_NEUTRAL, 17, 26), None);
        assert_eq!(sim.cell_knowledge(4, 16, 25), None);

        sim.step(&[Command::Move {
            id: scout,
            x: Fix::from_int(20),
            y: Fix::from_int(25),
        }]);
        for _ in 0..8 {
            sim.step(&[]);
        }
        assert_eq!(sim.cell_knowledge(THIRD, 16, 25), Some(Explored));
        assert_eq!(sim.cell_knowledge(THIRD, 20, 25), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 20, 25), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 20, 25), Some(Unexplored));
        print_view(&sim, "after scouting", &[OWNER_PLAYER, OWNER_ENEMY, THIRD]);

        let saved = sim.save_bytes().unwrap();
        assert_eq!(u32::from_le_bytes(saved[8..12].try_into().unwrap()), 6);
        let mut restored = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(restored.save_bytes().unwrap(), saved);
        assert_eq!(restored.state_hash(), sim.state_hash());
        for state in [&mut sim, &mut restored] {
            state.step(&[Command::Destroy { id: scout }]);
            assert_eq!(state.cell_knowledge(THIRD, 20, 25), Some(Explored));
            assert_eq!(state.cell_knowledge(THIRD, 15, 21), Some(Visible));
        }
        assert_eq!(restored.save_bytes().unwrap(), sim.save_bytes().unwrap());
        print_view(
            &restored,
            "after reload and scout loss",
            &[OWNER_PLAYER, OWNER_ENEMY, THIRD],
        );

        // An intentional AI pause preserves the participant viewpoints.
        restored.set_ai(None);
        let terrain = restored.terrain().unwrap().clone();
        restored.set_terrain(terrain);
        assert_eq!(restored.cell_knowledge(THIRD, 20, 25), Some(Unexplored));
        assert_eq!(restored.cell_knowledge(THIRD, 15, 21), Some(Visible));
        println!("The third owner restores its own explored and visible cells. Scout loss and terrain replacement update only the appropriate layers.");
    }

    #[test]
    fn two_player_sight_keeps_the_historical_snapshot_hash_and_bytes() {
        let mut sim = scenario();
        sim.enable_exploration(vec![2, 1, 0, MAX_SIGHT]);
        let save = sim.save_bytes().unwrap();
        assert_eq!(u32::from_le_bytes(save[8..12].try_into().unwrap()), 5);
        assert_eq!(sim.state_hash(), 0x2760_c251_0b2a_81f8);
        // The byte fingerprint covers this version 5 scenario, including the
        // two retail random tables.
        let fingerprint = save.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
        });
        assert_eq!(fingerprint, 0x918e_252f_05e4_1a93);
        assert_eq!(
            Sim::from_save_bytes(&save).unwrap().save_bytes().unwrap(),
            save
        );
        println!("The two-player version 5 save keeps its pinned JSON bytes and state hash.");
    }

    #[test]
    fn third_viewpoint_validates_owners_layers_and_version() {
        let mut sim = scenario();
        sim.set_free_for_all_ai([
            crate::ai::SkirmishAi::new(7, OWNER_PLAYER, Vec::new()),
            crate::ai::SkirmishAi::new(3, OWNER_PLAYER, Vec::new()),
        ])
        .unwrap();
        sim.enable_exploration(vec![2, 1, 0, MAX_SIGHT]);
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 12, 22), None);
        assert_eq!(sim.cell_knowledge(3, 12, 22), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(7, 12, 22), Some(Unexplored));

        let save = sim.save_bytes().unwrap();
        let original: serde_json::Value = serde_json::from_slice(&save[12..]).unwrap();
        let check = |change: fn(&mut serde_json::Value), reason: &str| {
            let mut json = original.clone();
            change(&mut json["exploration"]["free_for_all"]);
            let mut invalid = save[..12].to_vec();
            serde_json::to_writer(&mut invalid, &json).unwrap();
            assert!(Sim::from_save_bytes(&invalid)
                .unwrap_err()
                .to_string()
                .contains(reason));
        };
        for change in [
            (|extra: &mut serde_json::Value| extra["computers"] = serde_json::json!([3, 3]))
                as fn(&mut serde_json::Value),
            |extra| extra["computers"] = serde_json::json!([7, 3]),
            |extra| extra["computers"][0] = OWNER_NEUTRAL.into(),
        ] {
            check(change, "invalid free-for-all exploration owners");
        }
        check(
            |extra| extra["third"]["explored"] = serde_json::json!([]),
            "layers do not match terrain",
        );
        check(
            |extra| extra["third"]["visible"][0] = 1.into(),
            "outside the explored layer",
        );
        check(
            |extra| extra["third"]["explored"][1] = u64::MAX.into(),
            "out-of-grid cells",
        );
        check(
            |extra| *extra = serde_json::Value::Null,
            "exploration payload does not match simulation save version",
        );

        let mut invalid = save;
        invalid[8..12].copy_from_slice(&5u32.to_le_bytes());
        assert!(Sim::from_save_bytes(&invalid)
            .unwrap_err()
            .to_string()
            .contains("exploration payload does not match simulation save version"));

        let before = sim.state_hash();
        sim.exploration
            .as_mut()
            .unwrap()
            .free_for_all
            .as_mut()
            .unwrap()
            .third
            .explored[0] = 1;
        let changed = sim.save_bytes().unwrap();
        let restored = Sim::from_save_bytes(&changed).unwrap();
        assert_eq!(restored.state_hash(), sim.state_hash());
        assert_ne!(sim.state_hash(), before);
        println!("Invalid third-player owners, layer lengths, visibility, padding and versions were rejected.");
    }
}

#[cfg(test)]
mod opening_sight;

#[cfg(test)]
mod vision_tests;
