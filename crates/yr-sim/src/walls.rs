//! Buildable and map-placed wall overlays: connection bitmasks, straight-line
//! placement up to `GuardRange=`, warhead-gated damage stages, vehicles that
//! flatten fences and mid-drive route updates (#1858, #1792).

use crate::{
    blast::Profile,
    combat::ARMOR_COUNT,
    garrison,
    hash::Hasher,
    save::{require, SaveError, MAX_PROJECTILE_DAMAGE, MAX_STAT},
    terrain::{Flattens, Loco, Mover, Overlay},
    Event, Fix, ShotOrigin, Sim, Unit,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Armor, Decimal, Rules, TechnoKind};

mod shots;
#[cfg(test)]
pub(crate) use shots::{visit_line_cells, STAND_SEARCHES};

pub(crate) const MAX_WALL_GUARD_RANGE: i64 = 64;
pub(crate) const MAX_WALL_DAMAGE_LEVELS: i64 = 8;
/// What a wall passes on to each neighbour when it loses a damage level.
const CHAIN_DAMAGE: i64 = 200;
/// The C&C Wiki says that a damaged Allied or Soviet wall can be built over
/// and that Yuri's cannot. No rules key tells them apart.
const PATCHABLE: [&str; 2] = ["GAWALL", "NAWALL"];

/// Cardinal neighbour order matching retail wall SHP frames:
/// N=1 (`y-1`), E=2 (`x+1`), S=4 (`y+1`), W=8 (`x-1`).
const CARDINALS: [(i32, i32, u8); 4] = [(0, -1, 1), (1, 0, 2), (0, 1, 4), (-1, 0, 8)];

/// How a warhead interacts with wall overlays (ModEnc `Wall`, `Wood`,
/// `WallAbsoluteDestroyer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub(crate) enum WallHit {
    /// `Wood=yes`: hurts only walls with `Armor=wood`.
    Wood = 1,
    /// `Wall=yes`: hurts any wall regardless of armor.
    Wall = 2,
    /// `WallAbsoluteDestroyer=yes`: destroys any wall in one hit.
    Absolute = 3,
}

impl WallHit {
    pub(crate) fn from_warhead(wh: &yr_rules::WarheadType) -> Option<Self> {
        if wh.wall_absolute_destroyer == Some(true) {
            Some(Self::Absolute)
        } else if wh.wall == Some(true) {
            Some(Self::Wall)
        } else if wh.wood == Some(true) {
            Some(Self::Wood)
        } else {
            None
        }
    }

    pub(crate) fn hurts_armor(self, armor: u8) -> bool {
        match self {
            Self::Absolute | Self::Wall => true,
            Self::Wood => armor == Armor::Wood.index() as u8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WallType {
    pub(crate) overlay: u16,
    pub(crate) strength: i64,
    pub(crate) armor: u8,
    pub(crate) guard_range: u8,
    pub(crate) damage_levels: u8,
    /// A new wall can go on top of a damaged one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) patch: bool,
    /// `Crushable=`: a fence or sandbags, flattened by any crusher.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) crushable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WallCell {
    pub(crate) kind: u16,
    pub(crate) hp: i64,
}

/// Read-only view of a standing wall cell for rendering and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallView {
    pub cell: (u16, u16),
    pub kind: u16,
    pub hp: i64,
    pub max_hp: i64,
    /// Cardinal connection mask: N=1 (`y-1`), E=2 (`x+1`), S=4 (`y+1`), W=8 (`x-1`).
    pub mask: u8,
    /// Damage level in `0..damage_levels`.
    pub stage: u8,
    /// Body frame index inside the wall SHP (`stage * 16 + mask`).
    pub frame: usize,
}

mod cell_list {
    use super::WallCell;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Entry {
        x: u16,
        y: u16,
        kind: u16,
        hp: i64,
    }

    pub fn serialize<S: Serializer>(
        cells: &BTreeMap<(u16, u16), WallCell>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let entries: Vec<Entry> = cells
            .iter()
            .map(|(&(x, y), c)| Entry {
                x,
                y,
                kind: c.kind,
                hp: c.hp,
            })
            .collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<(u16, u16), WallCell>, D::Error> {
        let entries = Vec::<Entry>::deserialize(deserializer)?;
        let mut out = BTreeMap::new();
        let mut prev: Option<(u16, u16)> = None;
        for e in entries {
            let key = (e.x, e.y);
            if let Some(p) = prev {
                if key <= p {
                    return Err(serde::de::Error::custom(
                        "wall cells must be strictly ordered and unique",
                    ));
                }
            }
            prev = Some(key);
            out.insert(
                key,
                WallCell {
                    kind: e.kind,
                    hp: e.hp,
                },
            );
        }
        Ok(out)
    }
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Walls {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) types: BTreeMap<u16, WallType>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) warheads: BTreeMap<u64, WallHit>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) deaths: BTreeMap<u16, (WallHit, i64)>,
    /// What an elite plane does where it crashes, if its gun is another one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) elite_crashes: BTreeMap<u16, (WallHit, i64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) bomb: Option<(WallHit, i64)>,
    /// Vehicles that drive through walls.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) crushers: BTreeMap<u16, Flattens>,
    /// Weapons whose projectile sets `SubjectToWalls=yes`. Absent in older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) subject_to_walls: Option<BTreeSet<u64>>,
    /// Leaping hunters holding an explicit attack order. Absent when empty.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) ordered_hunters: BTreeSet<u32>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        with = "cell_list"
    )]
    pub(crate) cells: BTreeMap<(u16, u16), WallCell>,
    /// Under a hull since the last movement phase, which borrows the ground.
    #[serde(skip)]
    flattened: Vec<(u32, (u16, u16))>,
}

/// An explosion that heals, or is out of all proportion, leaves walls alone.
fn can_hurt(&(_, damage): &(WallHit, i64)) -> bool {
    (1..=MAX_PROJECTILE_DAMAGE).contains(&damage)
}

impl Walls {
    pub(crate) fn empty(&self) -> bool {
        self.types.is_empty()
            && self.warheads.is_empty()
            && self.deaths.is_empty()
            && self.elite_crashes.is_empty()
            && self.bomb.is_none()
            && self.crushers.is_empty()
            && self.subject_to_walls.is_none()
            && self.ordered_hunters.is_empty()
            && self.cells.is_empty()
    }

    /// What a plane does to the walls it falls on, with its elite gun or not.
    pub(crate) fn crash(&self, kind: u16, elite: bool) -> Option<(WallHit, i64)> {
        let table = if elite {
            &self.elite_crashes
        } else {
            &self.deaths
        };
        table.get(&kind).copied()
    }

    pub(crate) fn weapon_hit(&self, weapon: Option<u64>) -> Option<WallHit> {
        self.warheads.get(&weapon?).copied()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"WALLS001"));
        h.write_u64(self.types.len() as u64);
        for (&kind, wt) in &self.types {
            h.write_u64(kind.into());
            h.write_u64(wt.overlay.into());
            h.write_i64(wt.strength);
            h.write_u64(wt.armor.into());
            h.write_u64(wt.guard_range.into());
            h.write_u64(wt.damage_levels.into());
            h.write_u64(wt.patch.into());
            h.write_u64(wt.crushable.into());
        }
        h.write_u64(self.warheads.len() as u64);
        for (&source, &hit) in &self.warheads {
            h.write_u64(source);
            h.write_u64(hit as u64);
        }
        h.write_u64(self.deaths.len() as u64);
        for (&kind, &(hit, damage)) in &self.deaths {
            h.write_u64(kind.into());
            h.write_u64(hit as u64);
            h.write_i64(damage);
        }
        if !self.elite_crashes.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"WALLELIT"));
            h.write_u64(self.elite_crashes.len() as u64);
            for (&kind, &(hit, damage)) in &self.elite_crashes {
                h.write_u64(kind.into());
                h.write_u64(hit as u64);
                h.write_i64(damage);
            }
        }
        h.write_u64(self.bomb.map_or(0, |(hit, _)| hit as u64));
        h.write_i64(self.bomb.map_or(0, |(_, damage)| damage));
        h.write_u64(self.crushers.len() as u64);
        for (&kind, &flattens) in &self.crushers {
            h.write_u64(kind.into());
            h.write_u64(flattens as u64);
        }
        h.write_u64(self.cells.len() as u64);
        for (&(x, y), cell) in &self.cells {
            h.write_u64(x.into());
            h.write_u64(y.into());
            h.write_u64(cell.kind.into());
            h.write_i64(cell.hp);
        }
        if let Some(weapons) = &self.subject_to_walls {
            h.write_u64(u64::from_be_bytes(*b"WALLSHOT"));
            h.write_u64(weapons.len() as u64);
            for &source in weapons {
                h.write_u64(source);
            }
        }
        if !self.ordered_hunters.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"WALLHUNT"));
            h.write_u64(self.ordered_hunters.len() as u64);
            for &id in &self.ordered_hunters {
                h.write_u64(id.into());
            }
        }
    }
}

impl WallType {
    fn overlay_kind(&self) -> Overlay {
        if self.crushable {
            Overlay::Fence
        } else {
            Overlay::Wall
        }
    }

    /// Health of a new wall. Each damage level takes the whole `Strength=`.
    pub(crate) fn max_hp(&self) -> i64 {
        self.strength * i64::from(self.damage_levels)
    }

    /// The damage level to draw, 0 for an unhurt wall.
    fn stage(&self, hp: i64) -> u8 {
        let lost = (self.max_hp() - hp).max(0) / self.strength.max(1);
        lost.min(i64::from(self.damage_levels) - 1) as u8
    }

    /// Health of a map wall that is drawn at `stage`.
    fn hp_at(&self, stage: u8) -> i64 {
        let stage = stage.min(self.damage_levels - 1);
        self.max_hp() - self.strength * i64::from(stage)
    }
}

pub(crate) fn point_cell(pos: (Fix, Fix)) -> Option<(u16, u16)> {
    u16::try_from(pos.0.to_int_floor())
        .ok()
        .zip(u16::try_from(pos.1.to_int_floor()).ok())
}

impl Sim {
    /// Configure wall building/overlay types and warhead wall-damage flags
    /// for a new match. Older saves omit this table and keep prior behaviour.
    pub fn configure_walls(&mut self, kinds: &[String], rules: &Rules) {
        let mut types = BTreeMap::new();
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            if t.wall != Some(true) {
                continue;
            }
            let overlay_name = t
                .art
                .as_ref()
                .and_then(|a| a.to_overlay.as_deref())
                .unwrap_or(name);
            let overlay = kinds
                .iter()
                .position(|k| k.eq_ignore_ascii_case(overlay_name))
                .and_then(|idx| u16::try_from(idx).ok())
                .unwrap_or(kind);
            let strength = t.strength.unwrap_or(100).clamp(1, MAX_STAT);
            let armor = t.armor.map_or(0, |a| a.index() as u8);
            let guard_range = t
                .guard_range
                .map_or(0, |v| v.trunc())
                .clamp(0, MAX_WALL_GUARD_RANGE) as u8;
            let damage_levels = t
                .art
                .as_ref()
                .and_then(|a| a.damage_levels)
                .unwrap_or(1)
                .clamp(1, MAX_WALL_DAMAGE_LEVELS) as u8;
            types.insert(
                kind,
                WallType {
                    overlay,
                    strength,
                    armor,
                    guard_range,
                    damage_levels,
                    patch: PATCHABLE.iter().any(|w| w.eq_ignore_ascii_case(name)),
                    crushable: t.crushable == Some(true),
                },
            );
        }
        // A wall whose overlay is no wall building of its own keeps its own
        // numbers.
        let known: BTreeSet<u16> = types.keys().copied().collect();
        for (&kind, wt) in &mut types {
            if !known.contains(&wt.overlay) {
                wt.overlay = kind;
            }
        }
        if types.is_empty() {
            self.walls = Walls::default();
            return;
        }
        let warhead = |id: Option<&str>| rules.warheads.get(id?).and_then(WallHit::from_warhead);
        let mut warheads = BTreeMap::new();
        for weapon in rules.weapons.iter() {
            if let Some(hit) = weapon
                .impact_warhead()
                .and_then(|id| rules.warheads.get(id))
                .and_then(WallHit::from_warhead)
            {
                let id = weapon.source_id();
                if rules.unique_source(id) {
                    warheads.insert(id, hit);
                }
            }
            if weapon.missile.is_some() {
                if let Some(hit) = weapon
                    .impact_warhead_for(true)
                    .and_then(|id| rules.warheads.get(id))
                    .and_then(WallHit::from_warhead)
                {
                    let id = weapon.elite_source_id();
                    if rules.unique_source(id) {
                        warheads.insert(id, hit);
                    }
                }
            }
        }
        let g = &rules.globals;
        let (mut deaths, mut elite_crashes) = (BTreeMap::new(), BTreeMap::new());
        let mut crushers = BTreeMap::new();
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            if t.kind == TechnoKind::Vehicle && t.crusher == Some(true) {
                let flattens = if t.omni_crusher == Some(true) {
                    Flattens::Walls
                } else {
                    Flattens::Fences
                };
                crushers.insert(kind, flattens);
            }
            // A plane needs no `Explodes` to go off where it falls.
            let plane = t.kind == TechnoKind::Aircraft;
            if t.explodes != Some(true) && !plane {
                continue;
            }
            let weapon = |id: Option<&str>| id.and_then(|id| rules.weapons.get(id));
            let blast = match weapon(t.death_weapon.as_deref()) {
                Some(w) => warhead(w.impact_warhead()).zip(w.damage),
                None if plane => weapon(t.primary.as_deref())
                    .and_then(|w| warhead(w.impact_warhead()).zip(w.damage)),
                // A bomber without one goes off like its bombs.
                None => weapon(t.primary.as_deref())
                    .filter(|w| {
                        let head = w.warhead.as_deref().and_then(|id| rules.warheads.get(id));
                        head.and_then(|wh| wh.ivan_bomb) == Some(true)
                    })
                    .and_then(|w| warhead(g.ivan_warhead.as_deref()).zip(w.damage)),
            };
            let elite = weapon(t.elite_primary.as_deref())
                .filter(|_| plane && t.death_weapon.is_none())
                .and_then(|w| warhead(w.impact_warhead()).zip(w.damage));
            let modifier = t.death_weapon_damage_modifier.unwrap_or(Decimal::ONE);
            for (table, blast) in [(&mut deaths, blast), (&mut elite_crashes, elite)] {
                let blast = blast.map(|(hit, damage)| (hit, modifier.mul_int(damage)));
                if let Some(blast) = blast.filter(can_hurt) {
                    table.insert(kind, blast);
                }
            }
        }
        let bomb = (warhead(g.ivan_warhead.as_deref()).zip(g.ivan_damage)).filter(can_hurt);
        self.walls = Walls {
            types,
            warheads,
            deaths,
            elite_crashes,
            bomb,
            crushers,
            subject_to_walls: None,
            ordered_hunters: BTreeSet::new(),
            cells: BTreeMap::new(),
            flattened: Vec::new(),
        };
    }

    pub fn has_walls(&self) -> bool {
        !self.walls.types.is_empty()
    }

    /// True when every wall type, death warhead and placed wall cell references
    /// a kind index within `kinds_len`.
    pub fn wall_kinds_fit(&self, kinds_len: usize) -> bool {
        self.walls
            .types
            .iter()
            .all(|(&kind, wt)| usize::from(kind) < kinds_len && usize::from(wt.overlay) < kinds_len)
            && self
                .walls
                .deaths
                .keys()
                .chain(self.walls.elite_crashes.keys())
                .chain(self.walls.crushers.keys())
                .all(|&kind| usize::from(kind) < kinds_len)
            && self
                .walls
                .cells
                .values()
                .all(|cell| usize::from(cell.kind) < kinds_len)
    }

    pub fn is_wall_kind(&self, kind: u16) -> bool {
        self.walls.types.contains_key(&kind)
    }

    /// Register a map-authored wall overlay cell so it joins neighbours,
    /// renders live and can be damaged and destroyed.
    pub fn place_map_wall(&mut self, x: u16, y: u16, kind: u16, overlay_data: u8) {
        let Some(&wt) = self.walls.types.get(&kind) else {
            return;
        };
        let Some(grid) = self.terrain.as_mut() else {
            return;
        };
        let Some(cell) = grid.cell(x, y) else {
            return;
        };
        if cell.building {
            return;
        }
        let overlay = self.walls.types.get(&wt.overlay).unwrap_or(&wt);
        grid.set_overlay(x, y, overlay.overlay_kind());
        let wall = self.new_wall(wt.overlay, overlay_data / 16);
        self.walls.cells.insert((x, y), wall);
        self.reroute_around_walls(&[(x, y)]);
    }

    /// The overlay's own numbers count once the wall stands.
    fn new_wall(&self, kind: u16, stage: u8) -> WallCell {
        let hp = self.walls.types.get(&kind).map_or(1, |wt| wt.hp_at(stage));
        WallCell { kind, hp }
    }

    /// Whether `owner` may put a wall of `kind` on top of a damaged one.
    pub(crate) fn can_patch_wall(&self, kind: u16, cell: (u16, u16)) -> bool {
        let Some(wt) = self.walls.types.get(&kind).filter(|wt| wt.patch) else {
            return false;
        };
        (self.walls.cells.get(&cell))
            .is_some_and(|wall| wall.kind == wt.overlay && wall.hp < self.new_wall(wall.kind, 0).hp)
            && !(self.units.iter())
                .any(|u| u.loco != Loco::Fly && u.held_cell() == (cell.0.into(), cell.1.into()))
    }

    fn wall_mask(&self, cell: (u16, u16), kind: u16) -> u8 {
        let mut mask = 0u8;
        for (dx, dy, bit) in CARDINALS {
            let (Some(nx), Some(ny)) = (
                u16::try_from(i32::from(cell.0) + dx).ok(),
                u16::try_from(i32::from(cell.1) + dy).ok(),
            ) else {
                continue;
            };
            if self
                .walls
                .cells
                .get(&(nx, ny))
                .is_some_and(|neighbor| neighbor.kind == kind)
            {
                mask |= bit;
            }
        }
        mask
    }

    fn view_wall(&self, cell: (u16, u16), state: WallCell) -> Option<WallView> {
        let wt = self.walls.types.get(&state.kind)?;
        let mask = self.wall_mask(cell, state.kind);
        let stage = wt.stage(state.hp);
        Some(WallView {
            cell,
            kind: state.kind,
            hp: state.hp,
            max_hp: wt.max_hp(),
            mask,
            stage,
            frame: usize::from(stage) * 16 + usize::from(mask),
        })
    }

    pub fn wall_at(&self, cell: (u16, u16)) -> Option<WallView> {
        let state = *self.walls.cells.get(&cell)?;
        self.view_wall(cell, state)
    }

    pub fn walls(&self) -> Vec<WallView> {
        self.walls
            .cells
            .iter()
            .filter_map(|(&cell, &state)| self.view_wall(cell, state))
            .collect()
    }

    fn wall_gap_cell_clear(&self, cell: (u16, u16), height: u8) -> bool {
        let Some(grid) = self.terrain.as_ref() else {
            return false;
        };
        if !grid.supports_foundation(cell.0, cell.1, 1, 1) {
            return false;
        }
        if grid.cell(cell.0, cell.1).is_none_or(|c| c.height != height) {
            return false;
        }
        !self
            .units
            .iter()
            .any(|u| u.loco != Loco::Fly && u.held_cell() == (i32::from(cell.0), i32::from(cell.1)))
    }

    /// Cells that placing wall `kind` at `origin` will occupy: `origin`
    /// itself plus any unobstructed straight cardinal gap up to `GuardRange`
    /// connecting to an existing wall of the same overlay type.
    pub fn wall_line_cells(&self, kind: u16, origin: (u16, u16)) -> Vec<(u16, u16)> {
        let Some(wt) = self.walls.types.get(&kind) else {
            return Vec::new();
        };
        let Some(origin_cell) = self
            .terrain
            .as_ref()
            .and_then(|g| g.cell(origin.0, origin.1))
        else {
            return Vec::new();
        };
        let mut cells = vec![origin];
        let range = i32::from(wt.guard_range);
        if range < 2 {
            return cells;
        }
        for (dx, dy, _) in CARDINALS {
            for step in 1..=range {
                let (Some(cx), Some(cy)) = (
                    u16::try_from(i32::from(origin.0) + dx * step).ok(),
                    u16::try_from(i32::from(origin.1) + dy * step).ok(),
                ) else {
                    break;
                };
                if let Some(existing) = self.walls.cells.get(&(cx, cy)) {
                    if existing.kind == wt.overlay && step >= 2 {
                        for s in 1..step {
                            let fx = (i32::from(origin.0) + dx * s) as u16;
                            let fy = (i32::from(origin.1) + dy * s) as u16;
                            cells.push((fx, fy));
                        }
                    }
                    break;
                }
                if !self.wall_gap_cell_clear((cx, cy), origin_cell.height) {
                    break;
                }
            }
        }
        cells
    }

    pub(crate) fn place_wall_produced(&mut self, kind: u16, x: u16, y: u16) {
        let Some(&wt) = self.walls.types.get(&kind) else {
            return;
        };
        let placed = self.wall_line_cells(kind, (x, y));
        if placed.is_empty() {
            return;
        }
        let wall = self.new_wall(wt.overlay, 0);
        let overlay =
            (self.walls.types.get(&wt.overlay)).map_or(Overlay::Wall, WallType::overlay_kind);
        let Some(grid) = self.terrain.as_mut() else {
            return;
        };
        for &(cx, cy) in &placed {
            grid.set_overlay(cx, cy, overlay);
            self.walls.cells.insert((cx, cy), wall);
            self.events.push(Event::WallPlaced {
                x: cx,
                y: cy,
                kind: wt.overlay,
            });
        }
        self.reroute_around_walls(&placed);
    }

    /// A shot without a blast lands on `pos`. `damage` is the weapon's own.
    pub(crate) fn hit_wall_at_point(
        &mut self,
        pos: (Fix, Fix),
        origin: Option<ShotOrigin>,
        damage: i64,
    ) {
        let hit = self.walls.weapon_hit(origin.and_then(|o| o.weapon));
        if let Some((hit, cell)) = hit.zip(point_cell(pos)) {
            self.damage_wall_cell(cell, hit, damage);
        }
    }

    /// Hurt one wall. ModEnc on overlay walls says that an injured one deals
    /// 200 damage to the walls in the four cells around it, which makes the
    /// last one standing the hardest to destroy.
    pub(crate) fn damage_wall_cell(&mut self, cell: (u16, u16), hit: WallHit, damage: i64) {
        if !self.injure_wall(cell, hit, damage) {
            return;
        }
        for (dx, dy, _) in CARDINALS {
            let next = (
                u16::try_from(i32::from(cell.0) + dx),
                u16::try_from(i32::from(cell.1) + dy),
            );
            if let (Ok(x), Ok(y)) = next {
                self.injure_wall((x, y), WallHit::Wall, CHAIN_DAMAGE);
            }
        }
    }

    /// Whether the wall on `cell` lost a damage level, its last one included.
    fn injure_wall(&mut self, cell: (u16, u16), hit: WallHit, damage: i64) -> bool {
        let Some(&state) = self.walls.cells.get(&cell) else {
            return false;
        };
        let Some(&wt) = self.walls.types.get(&state.kind) else {
            return false;
        };
        let hp = match hit {
            WallHit::Absolute => 0,
            _ if !hit.hurts_armor(wt.armor) || damage <= 0 => return false,
            _ => state.hp.saturating_sub(damage),
        };
        if hp > 0 {
            self.walls.cells.insert(cell, WallCell { hp, ..state });
            return wt.stage(hp) > wt.stage(state.hp);
        }
        self.remove_wall(cell);
        self.events.push(Event::WallDestroyed {
            x: cell.0,
            y: cell.1,
            kind: state.kind,
        });
        self.reroute_after_wall_breach();
        true
    }

    fn remove_wall(&mut self, cell: (u16, u16)) {
        self.walls.cells.remove(&cell);
        if let Some(grid) = self.terrain.as_mut() {
            grid.set_overlay(cell.0, cell.1, Overlay::None);
        }
        for u in &mut self.units {
            if u.attack_ground.and_then(point_cell) == Some(cell) {
                u.abandon_target();
            }
        }
    }

    /// How the ground treats this unit, and which walls it drives through.
    /// ModEnc asks for `Crusher=yes` and a wall with `Crushable=yes`. The
    /// Battle Fortress also takes concrete.
    pub(crate) fn mover(&self, unit: &Unit) -> Mover {
        self.kind_mover(unit.kind, unit.loco)
    }

    pub(crate) fn has_crushers(&self) -> bool {
        !self.walls.crushers.is_empty()
    }

    pub(crate) fn kind_mover(&self, kind: u16, loco: Loco) -> Mover {
        let flattens = match loco {
            Loco::Track | Loco::Hover => self.walls.crushers.get(&kind).copied(),
            _ => None,
        };
        Mover {
            loco,
            flattens: flattens.unwrap_or_default(),
        }
    }

    /// Note the wall under a hull. It falls once the movement phase gives
    /// the ground back.
    pub(crate) fn flatten_underneath(&mut self, i: usize) {
        if self.walls.crushers.is_empty() {
            return;
        }
        let unit = &self.units[i];
        // Where the hull is. One that leaves a factory already holds the
        // tile before the door.
        let Some(cell) = point_cell((unit.x, unit.y)) else {
            return;
        };
        let wall = self.walls.cells.get(&cell);
        let Some(wt) = wall.and_then(|wall| self.walls.types.get(&wall.kind)) else {
            return;
        };
        // Nothing on the ground stops a plane either, but it flattens nothing.
        let mover = self.mover(unit);
        if mover.flattens != Flattens::Nothing && !mover.stopped_by(wt.overlay_kind()) {
            self.walls.flattened.push((unit.id, cell));
        }
    }

    /// Nobody else's route gets longer, so they all keep theirs.
    pub(crate) fn clear_flattened_walls(&mut self) {
        for (by, cell) in std::mem::take(&mut self.walls.flattened) {
            let Some(wall) = self.walls.cells.get(&cell).copied() else {
                continue;
            };
            self.remove_wall(cell);
            self.events.push(Event::WallFlattened {
                x: cell.0,
                y: cell.1,
                kind: wall.kind,
                by,
            });
        }
    }

    /// An explosion reaches the walls around it. `damage` is the warhead's
    /// full damage, because `Wall=yes` hurts a wall whatever its armour is.
    /// A wall fills its cell, so one in the same cell takes all of it.
    pub(crate) fn blast_walls(
        &mut self,
        profile: Profile,
        centre: (Fix, Fix),
        hit: WallHit,
        damage: i64,
    ) {
        let under = point_cell(centre);
        let reached: Vec<_> = (self.walls.cells.keys())
            .filter_map(|&cell| {
                let share = || profile.share(damage, centre, garrison::centre(cell));
                let damage = if under == Some(cell) {
                    damage
                } else {
                    share()?
                };
                Some((cell, damage))
            })
            .collect();
        for (cell, damage) in reached {
            self.damage_wall_cell(cell, hit, damage);
        }
    }

    /// Clear cached paths on moving ground units whose remaining route now
    /// steps onto or diagonally clips a newly placed wall cell.
    fn reroute_around_walls(&mut self, placed: &[(u16, u16)]) {
        if placed.is_empty() {
            return;
        }
        for u in &mut self.units {
            if u.loco == Loco::Fly || u.loco == Loco::Ship || u.walking_out() || u.path.is_empty() {
                continue;
            }
            let mut prev = garrison::cell(u);
            let mut hit = false;
            for &step in &u.path {
                if placed.contains(&step)
                    || (prev.0 != step.0
                        && prev.1 != step.1
                        && (placed.contains(&(prev.0, step.1))
                            || placed.contains(&(step.0, prev.1))))
                {
                    hit = true;
                    break;
                }
                prev = step;
            }
            if hit {
                u.path.clear();
                u.drive_leg = None;
                u.drive_turn = None;
                u.blocked = 0;
            }
        }
    }

    /// Replan moving ground units when a wall breaks so detours immediately
    /// take the shorter route through the breach.
    fn reroute_after_wall_breach(&mut self) {
        for u in &mut self.units {
            if u.loco == Loco::Fly || u.loco == Loco::Ship || u.walking_out() || u.path.is_empty() {
                continue;
            }
            u.path.clear();
            u.drive_leg = None;
            u.drive_turn = None;
            u.blocked = 0;
        }
    }

    pub(crate) fn validate_walls(&self) -> Result<(), SaveError> {
        let w = &self.walls;
        // Nobody drives over anything then, so a fence is like any wall.
        if w.empty() {
            return Ok(());
        }
        let crushable = |kind| w.types.get(&kind).is_some_and(|wt: &WallType| wt.crushable);
        let fences = w.cells.values().filter(|c| crushable(c.kind)).count();
        require(
            (self.terrain.as_ref()).map_or(0, |g| g.count_overlay(Overlay::Fence)) == fences,
            "fence on the ground without its wall",
        )?;
        require(!self.uses_legacy_kernels(), "walls on legacy kernels")?;
        require(!w.types.is_empty(), "wall state without wall types")?;
        for wt in w.types.values() {
            require(
                (1..=MAX_STAT).contains(&wt.strength)
                    && usize::from(wt.armor) < ARMOR_COUNT
                    && (1..=MAX_WALL_DAMAGE_LEVELS as u8).contains(&wt.damage_levels)
                    && wt.guard_range <= MAX_WALL_GUARD_RANGE as u8
                    && w.types.contains_key(&wt.overlay),
                "invalid wall type",
            )?;
        }
        require(
            (w.deaths.values().chain(w.elite_crashes.values()))
                .chain(&w.bomb)
                .all(can_hurt),
            "invalid wall damage",
        )?;
        require(
            w.crushers.values().all(|&f| f > Flattens::Nothing),
            "crusher that flattens nothing",
        )?;
        if !w.ordered_hunters.is_empty() {
            require(
                self.walls_stop_shots()
                    && w.ordered_hunters
                        .iter()
                        .all(|&id| self.is_ordered_hunter_live(id)),
                "invalid ordered hunter",
            )?;
        }
        if !w.cells.is_empty() {
            let grid = self
                .terrain
                .as_ref()
                .ok_or_else(|| SaveError("invalid save: wall without terrain".into()))?;
            for (&(x, y), cell) in &w.cells {
                let wt = w
                    .types
                    .get(&cell.kind)
                    .ok_or_else(|| SaveError("invalid save: unknown wall kind".into()))?;
                require(
                    (1..=wt.max_hp()).contains(&cell.hp),
                    "wall health out of range",
                )?;
                require(wt.overlay == cell.kind, "wall stands as its building")?;
                let tile = grid
                    .cell(x, y)
                    .ok_or_else(|| SaveError("invalid save: wall outside terrain".into()))?;
                require(
                    tile.overlay == wt.overlay_kind() && !tile.building,
                    "wall cell disagrees with terrain",
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
