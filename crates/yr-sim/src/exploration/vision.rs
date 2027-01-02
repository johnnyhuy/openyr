//! Spy Satellite, Gap Generator and Psychic Sensor simulation state.
//!
//! A satellite supplies the first layer. Gaps remove it and earlier scouting,
//! then local observers draw their ordinary sight over the gaps.

use super::*;
use crate::{Fix, Unit};
use yr_rules::{Rules, TechnoKind};

/// Vanilla ceiling from ModEnc (`GapRadiusInCells`): values above 127 produce no shroud.
pub const MAX_VISION_RADIUS: u8 = 127;

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Source {
    kind: u16,
    powered: bool,
    satellite: bool,
    gap: u8,
    sensor: u8,
}

impl Source {
    fn useful(&self) -> bool {
        self.satellite || self.gap > 0 || self.sensor > 0
    }

    fn uses_power(&self) -> bool {
        self.gap > 0 || self.sensor > 0
    }
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Vision {
    sources: Vec<Source>,
    /// One bit per viewpoint. Losing the last uplink resets memory only once.
    online: u8,
}

impl Vision {
    pub(super) fn hash(&self, h: &mut crate::hash::Hasher) {
        h.write_u64(u64::from_be_bytes(*b"VISION01"));
        h.write_u64(self.online.into());
        h.write_u64(self.sources.len() as u64);
        for s in &self.sources {
            h.write_u64(s.kind.into());
            h.write_u64(s.powered.into());
            h.write_u64(s.satellite.into());
            h.write_u64(s.gap.into());
            h.write_u64(s.sensor.into());
        }
    }
}

fn valid_radius(value: Option<i64>) -> u8 {
    match value {
        Some(r) if (1..=i64::from(MAX_VISION_RADIUS)).contains(&r) => r as u8,
        _ => 0,
    }
}

type Point = (Fix, Fix);

impl Sim {
    /// Install after the kind-indexed sight table in a new match.
    pub fn configure_vision(&mut self, kinds: &[String], rules: &Rules) {
        let Some(e) = &mut self.exploration else {
            return;
        };
        let sources: Vec<_> = kinds
            .iter()
            .take(e.sight.len())
            .enumerate()
            .filter_map(|(kind, id)| {
                let t = rules.techno(id)?;
                if t.kind != TechnoKind::Building {
                    return None;
                }
                let satellite = t.spy_sat == Some(true);
                let gap = if t.gap_generator == Some(true) {
                    valid_radius(t.gap_radius_in_cells)
                } else {
                    0
                };
                let sensor = valid_radius(t.psychic_detection_radius);
                // ModEnc: SpySat is not affected by Powered=yes. Store powered
                // only for gap or sensor roles that actually read it.
                let powered = t.powered == Some(true) && (gap > 0 || sensor > 0);
                let source = Source {
                    kind: kind as u16,
                    powered,
                    satellite,
                    gap,
                    sensor,
                };
                source.useful().then_some(source)
            })
            .collect();
        e.vision = (!sources.is_empty()).then_some(Vision { sources, online: 0 });
        self.refresh_exploration();
    }

    pub fn has_vision(&self) -> bool {
        self.exploration
            .as_ref()
            .is_some_and(|e| e.vision.is_some())
    }

    pub fn vision_kinds_fit(&self, kinds: usize) -> bool {
        self.exploration
            .as_ref()
            .and_then(|e| e.vision.as_ref())
            .is_none_or(|v| v.sources.iter().all(|s| usize::from(s.kind) < kinds))
    }

    pub fn satellite_online(&self, owner: u8) -> bool {
        self.exploration.as_ref().is_some_and(|e| {
            e.vision.as_ref().is_some_and(|v| {
                e.player_index(owner)
                    .is_some_and(|i| v.online & (1 << i) != 0)
            })
        })
    }

    fn has_power(&self, owner: u8, cache: &mut [Option<bool>; 3], index: usize) -> bool {
        *cache[index].get_or_insert_with(|| !self.devices_lack_power(owner))
    }

    fn satellite_mask(&self) -> u8 {
        let Some(e) = &self.exploration else {
            return 0;
        };
        let Some(v) = &e.vision else {
            return 0;
        };
        let mut online = 0u8;
        for b in &self.buildings {
            if b.hp <= 0 || b.packing.is_some() {
                continue;
            }
            let Ok(idx) = v.sources.binary_search_by_key(&b.kind, |s| s.kind) else {
                continue;
            };
            if !v.sources[idx].satellite {
                continue;
            }
            let owner = self.building_controller(b);
            if let Some(i) = e.player_index(owner) {
                online |= 1 << i;
            }
        }
        online
    }

    pub(crate) fn validate_vision(&self) -> Result<(), save::SaveError> {
        let Some(e) = &self.exploration else {
            return Ok(());
        };
        let Some(v) = &e.vision else {
            return Ok(());
        };
        save::require(
            !self.uses_legacy_kernels()
                && !v.sources.is_empty()
                && v.sources.windows(2).all(|w| w[0].kind < w[1].kind)
                && v.sources.iter().all(|s| {
                    usize::from(s.kind) < e.sight.len()
                        && s.useful()
                        && (!s.powered || s.uses_power())
                        && s.gap <= MAX_VISION_RADIUS
                        && s.sensor <= MAX_VISION_RADIUS
                }),
            "invalid vision sources",
        )?;
        save::require(
            v.online == self.satellite_mask(),
            "invalid satellite viewpoints",
        )
    }

    /// Update satellite and gap layers, returning a bitmask of viewpoints that
    /// already see every present cell with no enemy gap over them.
    pub(super) fn refresh_vision(&mut self) -> u8 {
        let Some(e) = &self.exploration else {
            return 0;
        };
        if e.vision.is_none() {
            if let Some(e) = &mut self.exploration {
                for player in e.players_mut() {
                    player.visible.fill(0);
                }
            }
            return 0;
        }
        let mut online = 0u8;
        let mut gaps = Vec::new();
        let mut power = [None; 3];
        if let Some(v) = &e.vision {
            for b in &self.buildings {
                if b.hp <= 0 || b.packing.is_some() {
                    continue;
                }
                let Ok(idx) = v.sources.binary_search_by_key(&b.kind, |s| s.kind) else {
                    continue;
                };
                let source = &v.sources[idx];
                if !source.satellite && source.gap == 0 {
                    continue;
                }
                let owner = self.building_controller(b);
                let Some(index) = e.player_index(owner) else {
                    continue;
                };
                if source.satellite {
                    online |= 1 << index;
                }
                if source.gap > 0 && (!source.powered || self.has_power(owner, &mut power, index)) {
                    let (x, y) = b.centre();
                    gaps.push((index, (x.to_int_floor(), y.to_int_floor()), source.gap));
                }
            }
        }
        // ModEnc: a gap hides nothing from a computer player.
        let computers: Vec<_> = (self.ai_players().iter())
            .filter_map(|ai| e.player_index(ai.owner()))
            .collect();
        let Some(grid) = &self.terrain else {
            return 0;
        };
        let e = self.exploration.as_mut().unwrap();
        let previous = e
            .vision
            .as_mut()
            .map_or(0, |v| std::mem::replace(&mut v.online, online));
        let mut full_view = 0u8;
        for (i, view) in e.players_mut().enumerate() {
            let bit = 1u8 << i;
            if online & bit != 0 {
                grid.copy_present_bits(&mut view.visible);
                view.explored.copy_from_slice(&view.visible);
            } else {
                view.visible.fill(0);
                if previous & bit != 0 {
                    view.explored.fill(0);
                }
            }
            let mut gapped = false;
            for &(owner, cell, radius) in &gaps {
                if owner == i || computers.contains(&i) {
                    continue;
                }
                gapped = true;
                visit_sight(
                    grid,
                    radius.into(),
                    [cell; 2],
                    SightGeometry::Circular,
                    |j| {
                        let keep = !(1u64 << (j % 64));
                        view.visible[j / 64] &= keep;
                        view.explored[j / 64] &= keep;
                    },
                );
            }
            if online & bit != 0 && !gapped {
                full_view |= bit;
            }
        }
        full_view
    }

    /// Orders of everybody else that aim inside an active Psychic Sensor of
    /// `owner`, neutral units included.
    /// Warnings may cross shroud without granting sight of either endpoint.
    pub fn psychic_orders(&self, owner: u8) -> impl Iterator<Item = (&Unit, Point)> {
        let e = self.exploration.as_ref();
        let viewer = e.and_then(|e| e.player_index(owner));
        let mut sensors = Vec::new();
        if let (Some(e), Some(v), Some(viewer_idx)) = (e, e.and_then(|e| e.vision.as_ref()), viewer)
        {
            if v.sources.iter().any(|s| s.sensor > 0) {
                let mut power = [None; 3];
                for b in &self.buildings {
                    if b.hp <= 0 || b.packing.is_some() {
                        continue;
                    }
                    let Ok(idx) = v.sources.binary_search_by_key(&b.kind, |s| s.kind) else {
                        continue;
                    };
                    let s = &v.sources[idx];
                    if s.sensor == 0 {
                        continue;
                    }
                    let controller = self.building_controller(b);
                    if e.player_index(controller) != Some(viewer_idx) {
                        continue;
                    }
                    if s.powered && !self.has_power(controller, &mut power, viewer_idx) {
                        continue;
                    }
                    sensors.push((b.centre(), Fix::from_int(s.sensor.into())));
                }
            }
        }
        self.units
            .iter()
            .take(if sensors.is_empty() {
                0
            } else {
                self.units.len()
            })
            .filter_map(move |u| {
                if u.hp <= 0 || u.owner == owner || self.conceals(owner, u) {
                    return None;
                }
                let target = u
                    .attack
                    .and_then(|id| self.target_pos(id))
                    .or(u.attack_ground)
                    .or(u.target)
                    .or(u.guard)?;
                sensors
                    .iter()
                    .any(|&((x, y), r)| {
                        let dx = i64::from(x.raw()) - i64::from(target.0.raw());
                        let dy = i64::from(y.raw()) - i64::from(target.1.raw());
                        dx * dx + dy * dy <= i64::from(r.raw()).pow(2)
                    })
                    .then_some((u, target))
            })
    }
}
