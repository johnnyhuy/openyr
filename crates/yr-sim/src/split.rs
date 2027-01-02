//! Split shots (#1804). When a shot whose projectile names a
//! `ShrapnelWeapon` lands on a cell with something on the ground, the split
//! weapon fires from the point of impact. The table is resolved once when
//! a match starts; saves without it never split.
use crate::{
    hash::Hasher,
    save::{require, SaveError},
    terrain::Loco,
    Fix, Sim, WeaponSpec, LEPTONS_PER_CELL,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use yr_rules::Rules;

/// Most split shots one parent shot can ever produce, children included.
pub(crate) const MAX_PER_SHOT: u32 = 64;
/// Most split shots one tick can ever produce across every parent shot.
pub(crate) const MAX_PER_TICK: u32 = 1024;
/// Most generations one chain can split through (elite prism needs two).
const MAX_GENERATIONS: u8 = 4;
/// Shots from a negative count whose firer can no longer be found.
const GONE_FIRER_COUNT: u32 = 3;
/// Loader limit for a count, however hostile the rules are.
const COUNT_LIMIT: u64 = 1 << 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Block {
    Never,
    Always,
    /// `DirectRocker=` blocks only when the object hit is a vehicle.
    Vehicles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    weapon: WeaponSpec,
    count: i64,
    block: Block,
    generations: u8,
}

/// Parent weapon source id to its split plan, resolved with the match.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Splits(BTreeMap<u64, Plan>);

/// Remaining split shots for one tick, shared by both firing phases.
#[derive(Clone, Copy)]
pub(crate) struct Budget {
    tick_left: u32,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            tick_left: MAX_PER_TICK,
        }
    }
}

impl Splits {
    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    fn plan(&self, source: u64) -> Option<Plan> {
        self.0.get(&source).copied()
    }

    /// Whether a shot of this origin can split where it lands.
    pub(crate) fn splits(&self, origin: Option<crate::ShotOrigin>) -> bool {
        origin
            .and_then(|o| o.weapon)
            .is_some_and(|source| self.0.contains_key(&source))
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"SPLIT001"));
        h.write_u64(self.0.len() as u64);
        for (&source, p) in &self.0 {
            h.write_u64(source);
            // Hash the whole plan, the source and the block included.
            // `WeaponSpec::hash` leaves the source out on purpose, since
            // it only picks art everywhere else; here it picks a weapon.
            h.write_u64(p.weapon.source.unwrap_or(0));
            p.weapon.hash(h);
            h.write_i64(p.count);
            h.write_u64(match p.block {
                Block::Never => 0,
                Block::Always => 1,
                Block::Vehicles => 2,
            });
            h.write_u64(p.generations.into());
        }
    }

    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        for (&source, p) in &self.0 {
            crate::save::weapon(p.weapon)?;
            require(p.weapon.damage > 0, "invalid split weapon")?;
            require(p.weapon.source.is_some(), "split weapon without an id")?;
            require(p.count.unsigned_abs() <= COUNT_LIMIT, "invalid split count")?;
            // The generations must be the chain length in this table, so
            // a save cannot invent a longer chain than the rules make.
            let mut generations: u8 = 0;
            let mut current = source;
            while generations < MAX_GENERATIONS {
                let Some(plan) = self.0.get(&current) else {
                    break;
                };
                generations += 1;
                let Some(next) = plan.weapon.source else {
                    break;
                };
                current = next;
                if !self.0.contains_key(&current) {
                    break;
                }
            }
            require(
                p.generations == generations.max(1),
                "invalid split generations",
            )?;
        }
        Ok(())
    }

    fn load(rules: &Rules) -> Self {
        // First pass: parent source to (split source, count, block).
        let mut raw: BTreeMap<u64, (u64, i64, Block)> = BTreeMap::new();
        for w in rules.weapons.iter() {
            if !w.defined {
                continue;
            }
            let source = w.source_id();
            if rules
                .weapons
                .iter()
                .filter(|e| e.source_id() == source)
                .count()
                != 1
            {
                continue;
            }
            let Some(projectile) = w
                .projectile
                .as_deref()
                .and_then(|id| rules.projectiles.get(id))
                .filter(|p| p.defined)
            else {
                continue;
            };
            let Some(split_name) = projectile.shrapnel_weapon.as_deref() else {
                continue;
            };
            let Some(split) = WeaponSpec::from_rules(rules, split_name).filter(|s| s.damage > 0)
            else {
                continue;
            };
            let Some(split_source) = split.source else {
                continue;
            };
            let Some(wh) = w
                .impact_warhead()
                .and_then(|id| rules.warheads.get(id))
                .filter(|wh| wh.defined)
            else {
                continue;
            };
            let yes = |flag: Option<bool>| flag == Some(true);
            let block = if [
                wh.mind_control,
                wh.temporal,
                wh.ivan_bomb,
                wh.bomb_disarm,
                wh.electric_assault,
                wh.parasite,
                wh.is_locomotor,
                wh.airstrike,
                wh.makes_disguise,
                wh.nuke_maker,
            ]
            .iter()
            .any(|&f| yes(f))
            {
                Block::Always
            } else if yes(wh.direct_rocker) {
                Block::Vehicles
            } else {
                Block::Never
            };
            raw.insert(
                source,
                (
                    split_source,
                    projectile
                        .shrapnel_count
                        .unwrap_or(0)
                        .clamp(-(COUNT_LIMIT as i64), COUNT_LIMIT as i64),
                    block,
                ),
            );
        }
        // Resolved specs by split source, then generations with cycle caps.
        let mut specs: BTreeMap<u64, WeaponSpec> = BTreeMap::new();
        for w in rules.weapons.iter() {
            if let Some(spec) = WeaponSpec::from_rules(rules, &w.id).filter(|s| s.damage > 0) {
                if let Some(source) = spec.source {
                    specs.insert(source, spec);
                }
            }
        }
        // The cap alone ends every walk, cycles included.
        let generations = |start: u64| -> u8 {
            let mut current = start;
            let mut depth: u8 = 0;
            while depth < MAX_GENERATIONS {
                let Some(&(next, _, _)) = raw.get(&current) else {
                    break;
                };
                depth += 1;
                current = next;
            }
            depth
        };
        let mut out = BTreeMap::new();
        for (&source, &(split_source, count, block)) in &raw {
            let Some(&weapon) = specs.get(&split_source) else {
                continue;
            };
            out.insert(
                source,
                Plan {
                    weapon,
                    count,
                    block,
                    generations: generations(source).max(1),
                },
            );
        }
        Self(out)
    }
}

struct Candidate {
    id: u32,
    armor: u8,
    pos: (Fix, Fix),
    ring: i32,
    cell: (i32, i32),
}

struct Volley {
    from: (Fix, Fix),
    target: u32,
    plan: Plan,
    generations: u8,
}

impl Sim {
    /// New matches only, after the setup fingerprint. A save without this
    /// table keeps the earlier single-target behaviour.
    pub fn configure_split_shots(&mut self, _kinds: &[String], rules: &Rules) {
        self.splits = Splits::load(rules);
    }

    pub fn splits_shots(&self) -> bool {
        !self.splits.empty()
    }

    pub(crate) fn validate_splits(&self) -> Result<(), SaveError> {
        self.splits.validate()
    }

    pub(crate) fn split_budget() -> Budget {
        Budget::default()
    }

    fn firer(&self, id: u32) -> Option<(Fix, Fix)> {
        if let Some(u) = self.ground_unit(id) {
            return Some((u.x, u.y));
        }
        if let Some(u) = self.contained_units().find(|u| u.id == id) {
            return Some((u.x, u.y));
        }
        self.buildings
            .iter()
            .find(|b| b.id == id)
            .map(|b| b.centre())
    }

    fn triggered(&self, centre: (Fix, Fix), target: u32, plan: &Plan) -> bool {
        match plan.block {
            Block::Always => return false,
            Block::Vehicles => {
                if self
                    .ground_unit(target)
                    .is_some_and(|u| matches!(u.loco, Loco::Track | Loco::Ship | Loco::Hover))
                {
                    return false;
                }
            }
            Block::Never => {}
        }
        let cell = (centre.0.to_int_floor(), centre.1.to_int_floor());
        // An impact point inside a structure never splits, whatever
        // stands on that cell. The simulation keeps no tree or wall
        // objects, so terrain cannot trigger a split either.
        if self.buildings.iter().any(|b| {
            (b.cell.0..b.cell.0 + b.size.0).contains(&(cell.0 as u16))
                && (b.cell.1..b.cell.1 + b.size.1).contains(&(cell.1 as u16))
        }) {
            return false;
        }
        // Ground layer only: a flying target does not trigger by itself,
        // and the object just hit counts even when the hit killed it.
        self.units.iter().any(|u| {
            !u.is_airborne()
                && (u.x.to_int_floor(), u.y.to_int_floor()) == cell
                && (u.hp > 0 || u.id == target)
        })
    }

    fn candidates(&self, from: (Fix, Fix), weapon: WeaponSpec, house: u8) -> Vec<Candidate> {
        let centre_cell = (from.0.to_int_floor(), from.1.to_int_floor());
        let radius = i64::from(weapon.range.raw());
        let within = |pos: (Fix, Fix)| {
            let dx = i128::from(i64::from(pos.0.raw()) - i64::from(from.0.raw()));
            let dy = i128::from(i64::from(pos.1.raw()) - i64::from(from.1.raw()));
            dx * dx + dy * dy <= i128::from(radius) * i128::from(radius)
        };
        let mut out: Vec<Candidate> = Vec::new();
        for u in &self.units {
            // Ground layer only: airborne aircraft stay out, docked planes are on ground.
            // A Tank Bunker takes the fragments for the vehicle inside, and
            // none goes after what is under water.
            if u.hp <= 0
                || u.is_airborne()
                || u.owner == house
                || self.is_down(u)
                || self.is_bunkered(u.id)
            {
                continue;
            }
            let pos = (u.x, u.y);
            if !within(pos) || self.wall_blocks_from(from, pos, weapon) {
                continue;
            }
            let cell = (pos.0.to_int_floor(), pos.1.to_int_floor());
            out.push(Candidate {
                id: u.id,
                armor: u.armor,
                pos,
                ring: (cell.0 - centre_cell.0)
                    .abs()
                    .max((cell.1 - centre_cell.1).abs()),
                cell,
            });
        }
        for b in &self.buildings {
            // A garrisoned building belongs to its controller, judged the
            // way ordinary targeting judges it for this firer, so a house
            // held by the firer's own side is skipped and unseen control
            // decides nothing the firer could not already target.
            if b.hp <= 0 || self.visible_controller(b, house) == house {
                continue;
            }
            let pos = nearest_cell(b, from);
            if !within(pos) || self.wall_blocks_from(from, pos, weapon) {
                continue;
            }
            let cell = (pos.0.to_int_floor(), pos.1.to_int_floor());
            out.push(Candidate {
                id: b.id,
                armor: b.armor,
                pos,
                ring: (cell.0 - centre_cell.0)
                    .abs()
                    .max((cell.1 - centre_cell.1).abs()),
                cell,
            });
        }
        // Cell by cell in expanding rings, then by cell, then by id. This
        // is the order CellSpread visits cells in, applied to objects.
        out.sort_by_key(|c| (c.ring, c.cell.1, c.cell.0, c.id));
        out
    }

    /// Fire every split shot for one landed hit. Kills are credited by the
    /// caller over the events this appends, so they name the firer. The
    /// firer's house travels with the shot, so its own side stays skipped
    /// after it dies.
    pub(crate) fn apply_splits(
        &mut self,
        shooter: u32,
        house: u8,
        weapon: Option<u64>,
        target: u32,
        centre: (Fix, Fix),
        budget: &mut Budget,
    ) {
        let Some(plan) = weapon.and_then(|source| self.splits.plan(source)) else {
            return;
        };
        let mut queue = VecDeque::from([Volley {
            from: centre,
            target,
            generations: plan.generations,
            plan,
        }]);
        let mut per_shot = MAX_PER_SHOT;
        while let Some(volley) = queue.pop_front() {
            if per_shot == 0 || budget.tick_left == 0 {
                break;
            }
            if !self.triggered(volley.from, volley.target, &volley.plan) {
                continue;
            }
            let plan = volley.plan;
            let firer = self.firer(shooter);
            // A split is a weapon the firer fired, so its rank damage
            // applies the way the parent weapon's did.
            let weapon = match self
                .ground_unit(shooter)
                .or_else(|| self.contained_units().find(|u| u.id == shooter))
            {
                Some(u) => self.veterancy.armed(u, plan.weapon),
                None => plan.weapon,
            };
            let targeted_ok = weapon.range > Fix::from_int(1);
            let found = if targeted_ok {
                self.candidates(volley.from, weapon, house)
            } else {
                Vec::new()
            };
            let want: u32 = match plan.count {
                0 => u32::try_from(found.len()).unwrap_or(u32::MAX),
                c if c > 0 => u32::try_from(c).unwrap_or(u32::MAX),
                c => match firer {
                    Some(pos) => {
                        let from_cell =
                            (volley.from.0.to_int_floor(), volley.from.1.to_int_floor());
                        let firer_cell = (pos.0.to_int_floor(), pos.1.to_int_floor());
                        let dist = (from_cell.0 - firer_cell.0)
                            .abs()
                            .max((from_cell.1 - firer_cell.1).abs());
                        u32::try_from(c.unsigned_abs().saturating_sub(dist as u64))
                            .unwrap_or(u32::MAX)
                    }
                    None => GONE_FIRER_COUNT,
                },
            };
            let origin = crate::ShotOrigin {
                shooter,
                weapon: weapon.source,
                damage: weapon.damage,
            };
            let mut fired: u32 = 0;
            for candidate in &found {
                if fired >= want || per_shot == 0 || budget.tick_left == 0 {
                    break;
                }
                fired += 1;
                per_shot -= 1;
                budget.tick_left -= 1;
                let damage = weapon.damage_against(candidate.armor);
                self.apply_split_hit(candidate.id, damage, origin, volley.from);
                if volley.generations > 1 {
                    if let Some(child) = plan
                        .weapon
                        .source
                        .and_then(|source| self.splits.plan(source))
                    {
                        queue.push_back(Volley {
                            from: candidate.pos,
                            target: candidate.id,
                            generations: (volley.generations - 1).min(child.generations),
                            plan: child,
                        });
                    }
                }
            }
            let mut leftover = want.saturating_sub(fired);
            let impact_cell = (volley.from.0.to_int_floor(), volley.from.1.to_int_floor());
            while leftover > 0 && per_shot > 0 && budget.tick_left > 0 {
                leftover -= 1;
                per_shot -= 1;
                budget.tick_left -= 1;
                // The only place split shots ever draw, and only for shots
                // that found no object.
                let pick = (self.rng.draw_scenario() % 25) as i32;
                let cell = (impact_cell.0 + pick % 5 - 2, impact_cell.1 + pick / 5 - 2);
                let pos = (
                    Fix::from_raw(cell.0 * LEPTONS_PER_CELL + LEPTONS_PER_CELL / 2),
                    Fix::from_raw(cell.1 * LEPTONS_PER_CELL + LEPTONS_PER_CELL / 2),
                );
                self.events.push(crate::Event::SplitImpact {
                    target: 0,
                    x: pos.0,
                    y: pos.1,
                    from: volley.from,
                    origin: Some(origin),
                });
            }
        }
    }

    fn apply_split_hit(
        &mut self,
        target: u32,
        damage: i64,
        origin: crate::ShotOrigin,
        from: (Fix, Fix),
    ) {
        let Some(pos) = self.target_pos(target) else {
            return;
        };
        self.events.push(crate::Event::SplitImpact {
            target,
            x: pos.0,
            y: pos.1,
            from,
            origin: Some(origin),
        });
        if self.curtain_ticks(target) > 0 {
            return;
        }
        if self.ground_unit(target).is_some() {
            self.hit(target, crate::Blow::new(damage, Some(origin)));
        } else if !self.force_shield.blocks(target) {
            if let Some(b) = self.buildings.iter_mut().find(|b| b.id == target) {
                self.radiation
                    .hit_building(&mut self.events, b, damage, Some(origin));
            }
        }
    }
}

/// Nearest footprint cell centre to `centre`, as blast damage uses.
fn nearest_cell(building: &crate::Building, centre: (Fix, Fix)) -> (Fix, Fix) {
    let axis = |v: Fix, start: u16, size: u16| {
        let low = i32::from(start);
        let high = low + i32::from(size.saturating_sub(1));
        Fix::from_int(v.to_int_floor().clamp(low, high)) + Fix::from_raw(LEPTONS_PER_CELL / 2)
    };
    (
        axis(centre.0, building.cell.0, building.size.0),
        axis(centre.1, building.cell.1, building.size.1),
    )
}

#[cfg(test)]
mod tests;
