//! Fixed-point movement costs for ground units in new skirmishes.

use super::{Fix, Ground, Loco, TerrainGrid};
use yr_rules::{Decimal, LandRule, LandRules};

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(super) struct LandMovement {
    clear: Surface,
    rough: Surface,
    road: Surface,
    // Saves made before the doorway step place recruits outside immediately.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    walk_out: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    roll_out: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(super) struct Surface {
    foot: Fix,
    track: Fix,
    pub(super) buildable: bool,
}

impl Surface {
    fn new(rule: LandRule) -> Self {
        let rate = |value: Option<Decimal>| {
            let units = value
                .unwrap_or(Decimal::ONE)
                .units()
                .clamp(0, Decimal::ONE.units());
            // Preserve the distinction between a very slow cell and a blocked cell.
            let raw = (units * 256 / Decimal::ONE.units()).max(i64::from(units > 0));
            Fix::from_raw(raw as i32)
        };
        Self {
            foot: rate(rule.foot),
            track: rate(rule.track),
            buildable: rule.buildable.unwrap_or(true),
        }
    }

    pub(super) fn speed(self, loco: Loco) -> Option<Fix> {
        match loco {
            Loco::Foot => Some(self.foot),
            Loco::Track => Some(self.track),
            Loco::Ship | Loco::Fly | Loco::Hover => None,
        }
    }
}

/// Fixed-point hover speed factors from the `[Clear]`, `[Rough]`, `[Road]`,
/// `[Water]`, `[Beach]`, `[Tiberium]` and `[Rock]` land sections.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct HoverSurfaces {
    pub(super) clear: Fix,
    pub(super) rough: Fix,
    pub(super) road: Fix,
    pub(super) water: Fix,
    pub(super) beach: Fix,
    pub(super) tiberium: Fix,
    pub(super) rock: Fix,
}

impl HoverSurfaces {
    pub(super) fn new(rules: &LandRules) -> Self {
        let rate = |value: Option<Decimal>, default: Decimal| {
            let units = value
                .unwrap_or(default)
                .units()
                .clamp(0, Decimal::ONE.units());
            let raw = (units * 256 / Decimal::ONE.units()).max(i64::from(units > 0));
            Fix::from_raw(raw as i32)
        };
        Self {
            clear: rate(rules.clear.hover, Decimal::ONE),
            rough: rate(rules.rough.hover, Decimal::ONE),
            road: rate(rules.road.hover, Decimal::ONE),
            water: rate(rules.water.hover, Decimal::ONE),
            beach: rate(rules.beach.hover, Decimal::ONE),
            tiberium: rate(rules.tiberium.hover, Decimal::ONE),
            rock: rate(rules.rock.hover, Decimal::ZERO),
        }
    }

    pub(super) fn speed(self, ground: Ground) -> Option<Fix> {
        match ground {
            Ground::Clear => Some(self.clear),
            Ground::Rough => Some(self.rough),
            Ground::Road | Ground::Paved => Some(self.road),
            Ground::Water => Some(self.water),
            Ground::Beach => Some(self.beach),
            Ground::Cliff => Some(self.rock),
            Ground::Absent => None,
        }
    }

    fn all(self) -> [Fix; 7] {
        [
            self.clear,
            self.rough,
            self.road,
            self.water,
            self.beach,
            self.tiberium,
            self.rock,
        ]
    }

    pub(super) fn valid(self) -> bool {
        self.all()
            .into_iter()
            .all(|v| (Fix::ZERO..=Fix::ONE).contains(&v))
    }

    pub(super) fn hash(&self, h: &mut crate::hash::Hasher) {
        h.write_u64(u64::from_be_bytes(*b"HOVRLAND"));
        for v in self.all() {
            h.write_i64(i64::from(v.raw()));
        }
    }
}

impl LandMovement {
    pub(super) fn set_rough_foot(&mut self, value: Fix) {
        self.rough.foot = value;
    }

    pub(super) fn surface(&self, ground: Ground) -> Option<Surface> {
        match ground {
            Ground::Clear => Some(self.clear),
            Ground::Road | Ground::Paved => Some(self.road),
            Ground::Rough => Some(self.rough),
            Ground::Beach | Ground::Water | Ground::Cliff | Ground::Absent => None,
        }
    }

    fn surfaces(&self) -> [Surface; 3] {
        [self.clear, self.rough, self.road]
    }

    pub(super) fn valid(&self) -> bool {
        self.surfaces().into_iter().all(|s| {
            (Fix::ZERO..=Fix::ONE).contains(&s.foot) && (Fix::ZERO..=Fix::ONE).contains(&s.track)
        })
    }

    pub(super) fn hash(&self, h: &mut crate::hash::Hasher) {
        h.write_u64(u64::from_be_bytes(*b"LANDMOVE"));
        if self.walk_out {
            h.write_u64(u64::from_be_bytes(*b"WALK_OUT"));
        }
        if self.roll_out {
            h.write_u64(u64::from_be_bytes(*b"ROLL_OUT"));
        }
        for s in self.surfaces() {
            h.write_i64(i64::from(s.foot.raw()));
            h.write_i64(i64::from(s.track.raw()));
            h.write_u64(u64::from(s.buildable));
        }
    }
}

impl TerrainGrid {
    /// Apply the same merged rules before choosing starts and during play.
    pub fn configure_land(&mut self, rules: &LandRules) {
        self.configure_land_with_exits(rules, true, true);
    }

    /// A restarted match keeps the exit behaviour recorded in its terrain.
    pub fn configure_land_with_exits(&mut self, rules: &LandRules, walk_out: bool, roll_out: bool) {
        self.infantry = None;
        self.land = Some(LandMovement {
            clear: Surface::new(rules.clear),
            rough: Surface::new(rules.rough),
            road: Surface::new(rules.road),
            walk_out,
            roll_out,
        });
        self.cache.invalidate_all();
    }

    /// Apply hover speed multipliers from the merged land sections.
    pub fn configure_hover_land(&mut self, rules: &LandRules) {
        self.hover = Some(HoverSurfaces::new(rules));
        self.cache.invalidate_all();
    }

    /// A zero rate on dry ground rejects the order. Water and shore clicks
    /// still allow the unit to approach the closest accessible bank.
    pub(crate) fn blocked_destination(&self, loco: Loco, (x, y): (u16, u16)) -> bool {
        if loco == Loco::Hover {
            let Some(hover) = self.hover else {
                return false;
            };
            return self.cell(x, y).is_some_and(|c| {
                matches!(
                    c.ground,
                    Ground::Clear | Ground::Rough | Ground::Road | Ground::Paved
                ) && hover.speed(c.ground) == Some(Fix::ZERO)
            });
        }
        let Some(land) = &self.land else { return false };
        self.cell(x, y)
            .is_some_and(|c| land.surface(c.ground).and_then(|s| s.speed(loco)) == Some(Fix::ZERO))
    }

    pub fn walks_from_door(&self) -> bool {
        self.land.is_some_and(|land| land.walk_out)
    }

    pub fn rolls_from_factory(&self) -> bool {
        self.land.is_some_and(|land| land.roll_out)
    }

    pub(crate) fn uses_land_rules(&self) -> bool {
        self.land.is_some()
    }
}
