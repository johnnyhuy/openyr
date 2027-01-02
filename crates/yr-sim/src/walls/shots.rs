//! Line-of-sight and moving-projectile wall interception for `SubjectToWalls=yes` (#1888).

use super::{point_cell, WallHit};
use crate::{garrison, terrain::Loco, Fix, Sim, Unit, WeaponSpec, LEPTONS_PER_CELL};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use yr_rules::Rules;

/// Cap the firing-stand search box around a target so huge custom ranges stay bounded.
const MAX_STAND_SEARCH_CELLS: i32 = 64;

#[cfg(test)]
std::thread_local! {
    /// Count of grid scans performed by `collect_stands` / fallback search on cache misses.
    pub(crate) static STAND_SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Visit every map cell crossed by the straight segment from `from` to `to`
/// using exact integer arithmetic in leptons.
///
/// The sequence for `(to, from)` is the exact reverse of `(from, to)` for every
/// pair of lepton coordinates. When the segment passes through an exact grid
/// corner, both orthogonal corner cells are visited in reverse-symmetric order
/// (`(cx, cy + sy)` then `(cx + sx, cy)`), matching movement's no-corner-cutting
/// rule so shots cannot slip through a diagonal wall seam.
///
/// Returning `false` from `visit` stops traversal early.
pub(crate) fn visit_line_cells(
    from: (Fix, Fix),
    to: (Fix, Fix),
    mut visit: impl FnMut((i32, i32)) -> bool,
) -> bool {
    const CELL: i64 = LEPTONS_PER_CELL as i64;
    let (ax, ay) = (i64::from(from.0.raw()), i64::from(from.1.raw()));
    let (bx, by) = (i64::from(to.0.raw()), i64::from(to.1.raw()));
    let (mut cx, mut cy) = (ax.div_euclid(CELL), ay.div_euclid(CELL));
    let (cx1, cy1) = (bx.div_euclid(CELL), by.div_euclid(CELL));
    if !visit((cx as i32, cy as i32)) {
        return false;
    }
    let abs_dx = (bx - ax).unsigned_abs() as i128;
    let abs_dy = (by - ay).unsigned_abs() as i128;
    let sx = (cx1 - cx).signum();
    let sy = (cy1 - cy).signum();
    while cx != cx1 || cy != cy1 {
        if cx == cx1 {
            cy += sy;
            if !visit((cx as i32, cy as i32)) {
                return false;
            }
        } else if cy == cy1 {
            cx += sx;
            if !visit((cx as i32, cy as i32)) {
                return false;
            }
        } else {
            let next_x = if sx > 0 { (cx + 1) * CELL } else { cx * CELL };
            let next_y = if sy > 0 { (cy + 1) * CELL } else { cy * CELL };
            let num_x = i128::from((next_x - ax).abs());
            let num_y = i128::from((next_y - ay).abs());
            match (num_x * abs_dy).cmp(&(num_y * abs_dx)) {
                Ordering::Less => {
                    cx += sx;
                    if !visit((cx as i32, cy as i32)) {
                        return false;
                    }
                }
                Ordering::Greater => {
                    cy += sy;
                    if !visit((cx as i32, cy as i32)) {
                        return false;
                    }
                }
                Ordering::Equal => {
                    if !visit((cx as i32, (cy + sy) as i32)) {
                        return false;
                    }
                    if !visit(((cx + sx) as i32, cy as i32)) {
                        return false;
                    }
                    cx += sx;
                    cy += sy;
                    if !visit((cx as i32, cy as i32)) {
                        return false;
                    }
                }
            }
        }
    }
    true
}

impl Sim {
    /// Record weapons whose projectile sets `SubjectToWalls=yes` for a new match.
    /// Call after `configure_walls`. Older saves omit this table and keep every shot.
    pub fn configure_wall_shots(&mut self, rules: &Rules) {
        if self.uses_legacy_kernels() || self.walls.types.is_empty() {
            return;
        }
        let mut weapons = BTreeSet::new();
        for w in rules.weapons.iter() {
            let subject = w
                .projectile
                .as_deref()
                .and_then(|id| rules.projectiles.get(id))
                .is_some_and(|p| p.defined && p.subject_to_walls == Some(true));
            if !subject {
                continue;
            }
            let id = w.source_id();
            if rules.unique_source(id) {
                weapons.insert(id);
            }
            if w.has_elite_missile() {
                let eid = w.elite_source_id();
                if rules.unique_source(eid) {
                    weapons.insert(eid);
                }
            }
        }
        self.walls.subject_to_walls = Some(weapons);
    }

    pub fn walls_stop_shots(&self) -> bool {
        self.walls.subject_to_walls.is_some()
    }

    pub(crate) fn weapon_subject_to_walls(&self, weapon: Option<u64>) -> bool {
        let Some(weapons) = &self.walls.subject_to_walls else {
            return false;
        };
        weapon.is_some_and(|id| weapons.contains(&id))
    }

    fn standing_wall_at(&self, cell: (i32, i32)) -> Option<((u16, u16), u8)> {
        let (Ok(x), Ok(y)) = (u16::try_from(cell.0), u16::try_from(cell.1)) else {
            return None;
        };
        let grid = self.terrain.as_ref()?;
        if !grid.cell(x, y).is_some_and(|c| c.overlay.is_wall()) {
            return None;
        }
        let wall = self.walls.cells.get(&(x, y))?;
        let armor = self.walls.types.get(&wall.kind)?.armor;
        Some(((x, y), armor))
    }

    /// Whether a ground shot from `from` to `to` with `weapon` is prevented
    /// from firing by a standing wall between the two endpoints.
    ///
    /// Endpoints themselves are excluded so force-firing directly at a wall
    /// cell still works, while any wall strictly before the target counts.
    pub(crate) fn wall_blocks_from(
        &self,
        from: (Fix, Fix),
        to: (Fix, Fix),
        weapon: WeaponSpec,
    ) -> bool {
        if self.walls.cells.is_empty() || !self.weapon_subject_to_walls(weapon.source) {
            return false;
        }
        let hit = self.walls.weapon_hit(weapon.source);
        if weapon.damage > 0 && matches!(hit, Some(WallHit::Wall | WallHit::Absolute)) {
            return false;
        }
        let start = (from.0.to_int_floor(), from.1.to_int_floor());
        let end = (to.0.to_int_floor(), to.1.to_int_floor());
        let moving = weapon.projectile_speed > Fix::ZERO;
        let mut blocked = false;
        visit_line_cells(from, to, |cell| {
            if cell == start || cell == end {
                return true;
            }
            let Some((_, armor)) = self.standing_wall_at(cell) else {
                return true;
            };
            let hurts = weapon.damage > 0 && hit.is_some_and(|h| h.hurts_armor(armor));
            if !hurts {
                blocked = true;
                return false;
            }
            // A moving shot breaks the first wall it reaches. An instant shot
            // passes a wall it can hurt, so keep scanning for a solid one behind it.
            !moving
        });
        blocked
    }

    /// Whether a unit's shot at `to` is blocked by a wall. Anything in the air
    /// shoots and is shot at over walls.
    pub(crate) fn wall_blocks_aim(
        &self,
        u: &Unit,
        to: (Fix, Fix),
        target_air: bool,
        weapon: WeaponSpec,
    ) -> bool {
        if u.loco == Loco::Fly || target_air {
            return false;
        }
        self.wall_blocks_from((u.x, u.y), to, weapon)
    }

    /// First standing wall crossed by a moving projectile step `from -> to`,
    /// excluding `exclude_cell` (the exact target cell of a direct force-fire).
    pub(crate) fn first_wall_on_segment(
        &self,
        from: (Fix, Fix),
        to: (Fix, Fix),
        exclude_cell: Option<(u16, u16)>,
    ) -> Option<(u16, u16)> {
        if self.walls.cells.is_empty() {
            return None;
        }
        let exclude = exclude_cell.map(|(x, y)| (i32::from(x), i32::from(y)));
        let mut found = None;
        visit_line_cells(from, to, |cell| {
            if exclude == Some(cell) {
                return true;
            }
            if let Some((wall_cell, _)) = self.standing_wall_at(cell) {
                found = Some(wall_cell);
                return false;
            }
            true
        });
        found
    }

    fn weapon_reaches_from(&self, from: (Fix, Fix), to: (Fix, Fix), min: i32, max: Fix) -> bool {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let too_close = min > 0
            && dx.raw().unsigned_abs() < min as u32
            && dy.raw().unsigned_abs() < min as u32
            && crate::dist2(dx, dy) < i64::from(min).pow(2);
        !too_close && crate::weapon_reaches(dx, dy, max, self.rng.is_legacy())
    }

    /// Whether `dest` is still a passable firing spot with range and a clear line to `to`.
    pub(crate) fn valid_firing_stand(
        &self,
        u: &Unit,
        dest: (Fix, Fix),
        to: (Fix, Fix),
        min_range: i32,
        weapon: WeaponSpec,
    ) -> bool {
        let Some(grid) = self.terrain.as_ref() else {
            return false;
        };
        let Some(cell) = point_cell(dest) else {
            return false;
        };
        grid.passable(self.mover(u), cell.0, cell.1)
            && self.weapon_reaches_from(dest, to, min_range, weapon.range)
            && !self.wall_blocks_from(dest, to, weapon)
            && (u.blocked == 0 || !self.cell_held_by_other(u, cell))
    }

    fn wall_filter_tag(&self, weapon: WeaponSpec) -> Option<u8> {
        let hit = self.walls.weapon_hit(weapon.source);
        match hit {
            Some(WallHit::Wall | WallHit::Absolute) if weapon.damage > 0 => None,
            Some(WallHit::Wood) if weapon.damage > 0 => {
                Some(if weapon.projectile_speed > Fix::ZERO {
                    2
                } else {
                    1
                })
            }
            _ => Some(0),
        }
    }

    fn cell_held_by_other(&self, u: &Unit, cell: (u16, u16)) -> bool {
        let target = (i32::from(cell.0), i32::from(cell.1));
        self.units.iter().any(|o| {
            o.id != u.id
                && o.hp > 0
                && o.loco != Loco::Fly
                && o.held_cell() == target
                && !self.drives_over(u, o)
        })
    }

    fn search_bounds(
        grid: &crate::TerrainGrid,
        target_pos: (Fix, Fix),
        range: Fix,
    ) -> Option<((u16, u16), (u16, u16))> {
        let r = ((range.raw() + LEPTONS_PER_CELL - 1) / LEPTONS_PER_CELL)
            .clamp(1, MAX_STAND_SEARCH_CELLS);
        let (ox, oy) = grid.origin();
        let max_x = ox + grid.width() as i32 - 1;
        let max_y = oy + grid.height() as i32 - 1;
        let tc = (target_pos.0.to_int_floor(), target_pos.1.to_int_floor());
        let x0 = (tc.0 - r).max(ox);
        let x1 = (tc.0 + r).min(max_x);
        let y0 = (tc.1 - r).max(oy);
        let y1 = (tc.1 + r).min(max_y);
        if x0 > x1 || y0 > y1 {
            return None;
        }
        Some(((x0 as u16, y0 as u16), (x1 as u16, y1 as u16)))
    }

    fn collect_stands(
        &self,
        grid: &crate::TerrainGrid,
        labels: &[u32],
        start_label: u32,
        target_pos: (Fix, Fix),
        min_range: i32,
        weapon: WeaponSpec,
    ) -> Vec<(u16, u16)> {
        #[cfg(test)]
        STAND_SEARCHES.set(STAND_SEARCHES.get() + 1);
        let Some(((x0, y0), (x1, y1))) = Self::search_bounds(grid, target_pos, weapon.range) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                let Some(idx) = grid.local_index(cx, cy) else {
                    continue;
                };
                if labels[idx] != start_label {
                    continue;
                }
                let pos = garrison::centre((cx, cy));
                if self.weapon_reaches_from(pos, target_pos, min_range, weapon.range)
                    && !self.wall_blocks_from(pos, target_pos, weapon)
                {
                    out.push((cx, cy));
                }
            }
        }
        out
    }

    /// Find the closest reachable cell from which `u` has weapon range and a
    /// clear line to `target_pos`. Returns `(cell, occupied)`.
    pub(crate) fn find_firing_stand(
        &self,
        u: &Unit,
        target_pos: (Fix, Fix),
        min_range: i32,
        weapon: WeaponSpec,
    ) -> Option<((u16, u16), bool)> {
        let grid = self.terrain.as_ref()?;
        let mover = self.mover(u);
        let start = garrison::cell(u);
        let wall_tag = self.wall_filter_tag(weapon)?;
        let tc = (target_pos.0.to_int_floor(), target_pos.1.to_int_floor());
        let score = |c: (u16, u16)| {
            let dsx = i64::from(c.0) - i64::from(start.0);
            let dsy = i64::from(c.1) - i64::from(start.1);
            let dtx = i64::from(c.0) - i64::from(tc.0);
            let dty = i64::from(c.1) - i64::from(tc.1);
            (dsx * dsx + dsy * dsy, dtx * dtx + dty * dty, c.1, c.0)
        };
        let ((x0, y0), (x1, y1)) = Self::search_bounds(grid, target_pos, weapon.range)?;
        let bw = usize::from(x1 - x0) + 1;
        let bh = usize::from(y1 - y0) + 1;
        let pick_best = |stands: &[(u16, u16)]| -> Option<((u16, u16), bool)> {
            if stands.is_empty() {
                return None;
            }
            // Build a compact occupancy/claim table over the search box in one O(units)
            // pass rather than scanning all units for each candidate stand.
            const HELD: u8 = 1;
            const CLAIMED: u8 = 2;
            let mut marks = vec![0u8; bw * bh];
            for o in &self.units {
                if o.id == u.id || o.hp <= 0 || o.loco == Loco::Fly {
                    continue;
                }
                if !self.drives_over(u, o) {
                    let (hx, hy) = o.held_cell();
                    if hx >= i32::from(x0)
                        && hx <= i32::from(x1)
                        && hy >= i32::from(y0)
                        && hy <= i32::from(y1)
                    {
                        marks
                            [(hy - i32::from(y0)) as usize * bw + (hx - i32::from(x0)) as usize] |=
                            HELD;
                    }
                }
                if o.owner == u.owner && o.attack == u.attack && o.attack_ground == u.attack_ground
                {
                    if let Some(dest) = o.target.and_then(point_cell) {
                        if dest.0 >= x0 && dest.0 <= x1 && dest.1 >= y0 && dest.1 <= y1 {
                            marks[usize::from(dest.1 - y0) * bw + usize::from(dest.0 - x0)] |=
                                CLAIMED;
                        }
                    }
                }
            }
            let mark_at = |c: (u16, u16)| -> u8 {
                if c.0 >= x0 && c.0 <= x1 && c.1 >= y0 && c.1 <= y1 {
                    marks[usize::from(c.1 - y0) * bw + usize::from(c.0 - x0)]
                } else {
                    0
                }
            };
            let mut best_open = None;
            let mut best_free = None;
            let mut best_any = None;
            for &c in stands {
                let s = score(c);
                let m = mark_at(c);
                if best_any.is_none_or(|(_, bs)| s < bs) {
                    best_any = Some((c, s));
                }
                if m & HELD == 0 {
                    if best_free.is_none_or(|(_, bs)| s < bs) {
                        best_free = Some((c, s));
                    }
                    if m & CLAIMED == 0 && best_open.is_none_or(|(_, bs)| s < bs) {
                        best_open = Some((c, s));
                    }
                }
            }
            if let Some((c, _)) = best_open {
                return Some((c, false));
            }
            if let Some((c, _)) = best_free {
                return Some((c, false));
            }
            best_any.map(|(c, _)| (c, true))
        };
        let target_raw = (target_pos.0.raw(), target_pos.1.raw());
        let compute = |labels: &[u32], start_label: u32| {
            self.collect_stands(grid, labels, start_label, target_pos, min_range, weapon)
        };
        if let Some(result) = grid.pick_cached_stand(
            mover,
            start,
            target_raw,
            min_range,
            weapon.range.raw(),
            wall_tag,
            compute,
            pick_best,
        ) {
            return result;
        }
        // Fallback when `start` itself sits on a blocked cell (e.g. stepping out).
        #[cfg(test)]
        STAND_SEARCHES.set(STAND_SEARCHES.get() + 1);
        let mut stands = Vec::new();
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                if !grid.can_reach(mover, false, start, (cx, cy)) {
                    continue;
                }
                let pos = garrison::centre((cx, cy));
                if self.weapon_reaches_from(pos, target_pos, min_range, weapon.range)
                    && !self.wall_blocks_from(pos, target_pos, weapon)
                {
                    stands.push((cx, cy));
                }
            }
        }
        pick_best(&stands)
    }

    /// Whether `u` has at least one reachable cell with weapon range and a
    /// clear line to `target_pos`. Uses the same derived cache as `find_firing_stand`.
    pub(crate) fn has_firing_stand(
        &self,
        u: &Unit,
        target_pos: (Fix, Fix),
        min_range: i32,
        weapon: WeaponSpec,
    ) -> bool {
        if u.loco == Loco::Fly || self.terrain.is_none() || self.walls.cells.is_empty() {
            return true;
        }
        let Some(wall_tag) = self.wall_filter_tag(weapon) else {
            return true;
        };
        let grid = self.terrain.as_ref().unwrap();
        let mover = self.mover(u);
        let start = garrison::cell(u);
        let target_raw = (target_pos.0.raw(), target_pos.1.raw());
        let compute = |labels: &[u32], start_label: u32| {
            self.collect_stands(grid, labels, start_label, target_pos, min_range, weapon)
        };
        if let Some(has) = grid.pick_cached_stand(
            mover,
            start,
            target_raw,
            min_range,
            weapon.range.raw(),
            wall_tag,
            compute,
            |stands| !stands.is_empty(),
        ) {
            return has;
        }
        self.find_firing_stand(u, target_pos, min_range, weapon)
            .is_some()
    }

    /// Move unit `i` towards a clear firing spot when a wall blocks its line,
    /// keeping an existing valid destination to avoid oscillation or per-tick searches.
    pub(crate) fn pursue_firing_stand(
        &mut self,
        i: usize,
        target_pos: (Fix, Fix),
        min_range: i32,
        weapon: WeaponSpec,
        blocked_by_wall: bool,
    ) {
        if !blocked_by_wall {
            if self.walls_stop_shots() && !self.walls.cells.is_empty() {
                let u = &self.units[i];
                if let Some(dest) = u.target {
                    if self.valid_firing_stand(u, dest, target_pos, min_range, weapon) {
                        return;
                    }
                }
            }
            self.units[i].target = Some(target_pos);
            return;
        }
        let u = &self.units[i];
        if let Some(dest) = u.target {
            if self.valid_firing_stand(u, dest, target_pos, min_range, weapon) {
                return;
            }
        }
        if u.path.is_empty() && u.blocked != 0 {
            self.units[i].blocked -= 1;
            return;
        }
        let start = garrison::cell(u);
        match self.find_firing_stand(u, target_pos, min_range, weapon) {
            Some((stand, occupied)) => {
                if occupied && start.0.abs_diff(stand.0).max(start.1.abs_diff(stand.1)) <= 1 {
                    let u = &mut self.units[i];
                    u.target = None;
                    u.path.clear();
                    u.blocked = crate::BLOCKED_REPLAN_TICKS - 1;
                } else {
                    self.units[i].target = Some(garrison::centre(stand));
                }
            }
            None => {
                let u = &mut self.units[i];
                u.target = None;
                u.path.clear();
                u.drive_leg = None;
                u.drive_turn = None;
                u.blocked = crate::BLOCKED_REPLAN_TICKS - 1;
            }
        }
    }
}
