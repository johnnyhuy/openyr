//! Naval and land target restrictions for ships, submarines, defences and
//! land units (#1850).
//!
//! `LandTargeting` (0..=2) and `NavalTargeting` (0..=7) follow the ModEnc
//! tables. Air targets (`TargetClass::air`) bypass these rules and stay
//! under projectile AA/AG checks (`TargetRules`). Older saves omit this
//! table and retain unrestricted target selection.

use crate::{
    combat::{instant_fire, types, Types},
    hash::Hasher,
    save::{require, SaveError},
    targets::Profile as TargetProfile,
    terrain::{Ground, Loco},
    Building, Fix, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Rules, TechnoKind};

const MAX_NAVAL_TARGETING: u8 = 7;
const MAX_LAND_TARGETING: u8 = 2;

/// Target domain and classification for naval/land targeting checks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TargetClass {
    pub air: bool,
    /// Target is a `Naval=yes` type, a `Loco::Ship`, or stands on water.
    pub water: bool,
    /// Target type has `Naval=yes`.
    pub naval: bool,
    /// Target type has `Underwater=yes`.
    pub underwater: bool,
    /// Target type has `Organic=yes` (defaults true for `InfantryTypes`).
    pub organic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavalChoice {
    Refuse,
    Allow,
    Primary,
    Secondary,
}

fn is_false(value: &bool) -> bool {
    !value
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NavalProfile {
    #[serde(default, skip_serializing_if = "is_false")]
    pub naval: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underwater: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub organic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub unnatural: bool,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub naval_targeting: u8,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub land_targeting: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<WeaponSpec>,
}

impl NavalProfile {
    fn can_request_secondary(self) -> bool {
        matches!(self.naval_targeting, 1 | 3 | 4 | 7) || self.land_targeting == 2
    }
}

/// Apply `LandTargeting` (0..=2) and `NavalTargeting` (0..=7) to a target.
pub(crate) fn select_choice(
    land_targeting: u8,
    naval_targeting: u8,
    target: TargetClass,
) -> NavalChoice {
    if target.air {
        return NavalChoice::Allow;
    }
    let in_water = target.water || target.naval || target.underwater;
    if !in_water {
        if naval_targeting == 2 {
            return NavalChoice::Refuse;
        }
        return match land_targeting {
            1 => NavalChoice::Refuse,
            2 => NavalChoice::Secondary,
            _ => {
                if naval_targeting == 7 {
                    NavalChoice::Secondary
                } else {
                    NavalChoice::Allow
                }
            }
        };
    }
    match naval_targeting {
        // 0: UNDERWATER_NEVER
        0 => {
            if target.underwater {
                NavalChoice::Refuse
            } else {
                NavalChoice::Allow
            }
        }
        // 1: UNDERWATER_SECONDARY
        1 => {
            if target.underwater {
                NavalChoice::Secondary
            } else {
                NavalChoice::Allow
            }
        }
        // 2: UNDERWATER_ONLY
        2 => {
            if target.underwater {
                NavalChoice::Primary
            } else {
                NavalChoice::Refuse
            }
        }
        // 3: ORGANIC_SECONDARY
        3 => {
            if target.organic {
                NavalChoice::Secondary
            } else {
                NavalChoice::Primary
            }
        }
        // 4: SEAL_SPECIAL
        4 => {
            if target.organic {
                NavalChoice::Primary
            } else if target.naval || target.underwater {
                NavalChoice::Secondary
            } else {
                NavalChoice::Primary
            }
        }
        // 5: NAVAL_ALL
        5 => NavalChoice::Primary,
        // 6: NAVAL_NONE
        6 => NavalChoice::Refuse,
        // 7: NAVAL_PRIMARY
        7 => NavalChoice::Primary,
        _ => NavalChoice::Refuse,
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct NavalRules(BTreeMap<u16, NavalProfile>);

impl NavalRules {
    pub(crate) fn load(types: &Types<'_>, rules: &Rules) -> Self {
        let mut table = BTreeMap::new();
        for &(kind, t) in types {
            let naval_targeting = t
                .naval_targeting
                .filter(|&v| v <= MAX_NAVAL_TARGETING)
                .unwrap_or(0);
            let land_targeting = t
                .land_targeting
                .filter(|&v| v <= MAX_LAND_TARGETING)
                .unwrap_or(0);
            let mut profile = NavalProfile {
                naval: t.naval == Some(true),
                underwater: t.underwater == Some(true),
                // ModEnc Organic: default true on InfantryTypes, false elsewhere.
                organic: t.organic.unwrap_or(t.kind == TechnoKind::Infantry),
                unnatural: t.unnatural == Some(true),
                naval_targeting,
                land_targeting,
                secondary: None,
            };
            if profile.can_request_secondary()
                && t.firing_stance.is_none()
                && t.area_stance.is_none()
            {
                profile.secondary = t.secondary.as_deref().and_then(|id| {
                    let w = rules.weapons.get(id)?;
                    if w.missile.is_some() {
                        return None;
                    }
                    let proj = w
                        .projectile
                        .as_deref()
                        .and_then(|p| rules.projectiles.get(p));
                    if proj.is_some_and(|p| p.defined && p.anti_ground == Some(false)) {
                        return None;
                    }
                    let spec = WeaponSpec::trigger(rules, id).filter(WeaponSpec::hurts)?;
                    (spec.projectile_speed > Fix::ZERO || instant_fire(rules, w).is_some())
                        .then_some(spec)
                });
            }
            if profile != NavalProfile::default() {
                table.insert(kind, profile);
            }
        }
        Self(table)
    }

    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn profile(&self, kind: u16) -> NavalProfile {
        self.0.get(&kind).copied().unwrap_or_default()
    }

    pub(crate) fn secondary_weapon(&self, kind: u16) -> Option<&WeaponSpec> {
        self.0.get(&kind).and_then(|p| p.secondary.as_ref())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn select<'a>(
        &'a self,
        shooter: u16,
        mode: Option<u8>,
        secondary: bool,
        stance: bool,
        takes_minds: bool,
        weapon: &'a WeaponSpec,
        target_profile: Option<&TargetProfile>,
        target: TargetClass,
    ) -> Option<(&'a WeaponSpec, bool)> {
        if self.empty() || target.air {
            return Some((weapon, secondary));
        }
        let p = self.profile(shooter);
        match select_choice(p.land_targeting, p.naval_targeting, target) {
            NavalChoice::Refuse => None,
            NavalChoice::Allow => Some((weapon, secondary)),
            NavalChoice::Primary => {
                if secondary && !stance {
                    None
                } else {
                    Some((weapon, secondary))
                }
            }
            NavalChoice::Secondary => {
                if secondary {
                    Some((weapon, true))
                } else if mode.is_none()
                    && !stance
                    && !takes_minds
                    && target_profile.is_none_or(TargetProfile::allows_secondary_ground)
                {
                    self.secondary_weapon(shooter).map(|w| (w, true))
                } else {
                    None
                }
            }
        }
    }

    pub(crate) fn allows_primary(&self, shooter: u16, target: TargetClass) -> bool {
        if self.empty() || target.air {
            return true;
        }
        let p = self.profile(shooter);
        matches!(
            select_choice(p.land_targeting, p.naval_targeting, target),
            NavalChoice::Allow | NavalChoice::Primary
        )
    }

    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        for p in self.0.values() {
            require(
                *p != NavalProfile::default()
                    && p.naval_targeting <= MAX_NAVAL_TARGETING
                    && p.land_targeting <= MAX_LAND_TARGETING,
                "invalid naval targeting profile",
            )?;
            if let Some(w) = p.secondary {
                require(
                    p.can_request_secondary() && w.hurts(),
                    "invalid naval secondary weapon",
                )?;
                crate::save::weapon(w)?;
            }
        }
        Ok(())
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"NAVALRU1"));
        h.write_u64(self.0.len() as u64);
        for (&kind, p) in &self.0 {
            h.write_u64(kind.into());
            let flags = u64::from(p.naval)
                | (u64::from(p.underwater) << 1)
                | (u64::from(p.organic) << 2)
                | (u64::from(p.unnatural) << 3);
            h.write_u64(flags);
            h.write_u64(p.naval_targeting.into());
            h.write_u64(p.land_targeting.into());
            h.write_u64(u64::from(p.secondary.is_some()));
            if let Some(w) = &p.secondary {
                w.hash(h);
            }
        }
    }
}

impl Sim {
    /// Install naval/land targeting rules after the setup fingerprint.
    /// Older saves without this table keep unrestricted targeting.
    pub fn configure_naval(&mut self, kinds: &[String], rules: &Rules) {
        self.naval = NavalRules::load(&types(kinds, rules), rules);
    }

    pub fn uses_naval_rules(&self) -> bool {
        !self.naval.empty()
    }

    pub(crate) fn point_on_water(&self, (x, y): (Fix, Fix)) -> bool {
        let (Ok(cx), Ok(cy)) = (
            u16::try_from(x.to_int_floor()),
            u16::try_from(y.to_int_floor()),
        ) else {
            return false;
        };
        self.terrain
            .as_ref()
            .and_then(|g| g.cell(cx, cy))
            .is_some_and(|c| c.ground == Ground::Water)
    }

    pub(crate) fn target_class_unit(&self, u: &Unit) -> TargetClass {
        let p = self.naval.profile(u.kind);
        TargetClass {
            air: u.loco == Loco::Fly,
            water: p.naval || u.loco == Loco::Ship || self.point_on_water((u.x, u.y)),
            naval: p.naval,
            underwater: p.underwater,
            organic: p.organic,
        }
    }

    pub(crate) fn target_class_building(&self, b: &Building) -> TargetClass {
        let p = self.naval.profile(b.kind);
        TargetClass {
            air: false,
            water: p.naval || self.point_on_water(b.centre()),
            naval: p.naval,
            underwater: p.underwater,
            organic: p.organic,
        }
    }

    pub(crate) fn point_target_class(&self, pos: (Fix, Fix)) -> TargetClass {
        TargetClass {
            air: false,
            water: self.point_on_water(pos),
            naval: false,
            underwater: false,
            organic: false,
        }
    }

    pub(crate) fn naval_allows_primary(&self, shooter_kind: u16, target_id: u32) -> bool {
        if self.naval.empty() {
            return true;
        }
        self.target_info(target_id)
            .is_none_or(|t| self.naval.allows_primary(shooter_kind, t.class))
    }
}

#[cfg(test)]
mod tests;
