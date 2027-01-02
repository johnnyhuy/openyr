//! Naval and land target restrictions for ships, submarines, defences and
//! land units (#1850).
//!
//! `LandTargeting` (0..=2) and `NavalTargeting` (0..=6, where every other
//! value means 5) follow the ModEnc tables. Air targets (`TargetClass::air`) bypass these rules and stay
//! under projectile AA/AG checks (`TargetRules`). Older saves omit this
//! table and retain unrestricted target selection.

use crate::{
    combat::{instant_fire, types, Types},
    hash::Hasher,
    save::{require, SaveError},
    targets::Profile as TargetProfile,
    terrain::Ground,
    Building, Fix, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Rules, TechnoKind};

const MAX_NAVAL_TARGETING: u8 = 6;
const MAX_LAND_TARGETING: u8 = 2;

/// Target domain and classification for naval/land targeting checks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TargetClass {
    /// Absent for a ground point without an object.
    pub armour: Option<u8>,
    pub air: bool,
    /// Target stands on water or on a beach.
    pub water: bool,
    /// Target type has `Naval=yes`.
    pub naval: bool,
    /// Target type has `Underwater=yes`.
    pub underwater: bool,
    /// Target type has `Organic=yes` (defaults true for `InfantryTypes`).
    pub organic: bool,
    /// Target type has `Unnatural=yes`.
    pub unnatural: bool,
    /// Target type has `SpeedType=Hover`.
    pub hover: bool,
}

impl TargetClass {
    /// For a shooter that only cares about aircraft.
    pub(crate) fn only(air: bool) -> Self {
        Self {
            air,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavalChoice {
    Refuse,
    Allow,
    Primary,
    Secondary,
    /// The second weapon if there is one that works, else the first.
    PreferSecondary,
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
    #[serde(default, skip_serializing_if = "is_false")]
    pub hover: bool,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub naval_targeting: u8,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub land_targeting: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<WeaponSpec>,
}

/// A type that the rules say nothing about.
const PLAIN: NavalProfile = NavalProfile {
    naval: false,
    underwater: false,
    organic: false,
    unnatural: false,
    hover: false,
    naval_targeting: 0,
    land_targeting: 0,
    secondary: None,
};

impl NavalProfile {
    fn can_request_secondary(&self) -> bool {
        matches!(self.naval_targeting, 1 | 3 | 4) || self.land_targeting == 2
    }

    fn choice(&self, target: TargetClass) -> NavalChoice {
        select_choice(self.land_targeting, self.naval_targeting, target)
    }

    /// The weapon for `target`, where the other rules chose `weapon`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn select<'a>(
        &'a self,
        mode: Option<u8>,
        secondary: bool,
        stance: bool,
        takes_minds: bool,
        weapon: &'a WeaponSpec,
        target_profile: Option<&TargetProfile>,
        target: TargetClass,
    ) -> Option<(&'a WeaponSpec, bool)> {
        match self.choice(target) {
            NavalChoice::Refuse => None,
            NavalChoice::Allow => Some((weapon, secondary)),
            NavalChoice::Primary => (!secondary || stance).then_some((weapon, secondary)),
            choice => {
                if secondary {
                    return Some((weapon, true));
                }
                (self.secondary.as_ref())
                    .filter(|_| {
                        mode.is_none()
                            && !stance
                            && !takes_minds
                            && target_profile.is_none_or(TargetProfile::allows_secondary_ground)
                    })
                    .map(|w| (w, true))
                    .or((choice == NavalChoice::PreferSecondary).then_some((weapon, false)))
            }
        }
    }

    /// `LandTargeting=2` shoots at land on an order only.
    pub(crate) fn waits_for_order(&self, target: TargetClass) -> bool {
        !target.air && !target.water && self.land_targeting == 2
    }
}

/// Apply `LandTargeting` and `NavalTargeting` to a target, as ModEnc lists
/// their values. The second one only counts for a target that stands on
/// water or beach, and the first one only for the others. What is under
/// water is refused before this, in `diving.rs`.
pub(crate) fn select_choice(
    land_targeting: u8,
    naval_targeting: u8,
    target: TargetClass,
) -> NavalChoice {
    if target.air {
        return NavalChoice::Allow;
    }
    if !target.water {
        return match land_targeting {
            1 => NavalChoice::Refuse,
            2 => NavalChoice::Secondary,
            _ => NavalChoice::Allow,
        };
    }
    match naval_targeting {
        0 => NavalChoice::Allow,
        1 if target.underwater => NavalChoice::PreferSecondary,
        1 => NavalChoice::Allow,
        2 if !target.underwater => NavalChoice::Refuse,
        3 if target.organic || target.unnatural => NavalChoice::Secondary,
        4 if target.organic || target.hover => NavalChoice::Primary,
        // Nobody sets charges yet, so the guns of Tanya, the SEALs and
        // Boris stand in.
        4 => NavalChoice::PreferSecondary,
        6 => NavalChoice::Refuse,
        _ => NavalChoice::Primary,
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct NavalRules(BTreeMap<u16, NavalProfile>);

impl NavalRules {
    pub(crate) fn load(types: &Types<'_>, rules: &Rules) -> Self {
        let mut table = BTreeMap::new();
        for &(kind, t) in types {
            let naval_targeting = match t.naval_targeting.unwrap_or(0) {
                v @ 0..=MAX_NAVAL_TARGETING => v,
                _ => 5,
            };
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
                hover: (t.speed_type.as_deref()).is_some_and(|s| s.eq_ignore_ascii_case("Hover")),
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

    /// `NavalTargeting=0` cannot touch what is under water.
    pub(crate) fn reaches_under_water(&self, kind: u16) -> bool {
        self.empty() || self.profile(kind).naval_targeting != 0
    }

    fn profile(&self, kind: u16) -> &NavalProfile {
        self.0.get(&kind).unwrap_or(&PLAIN)
    }

    /// What limits the targets of a shooter. Most types have no limit, and
    /// nobody has to look at the map for their targets.
    pub(crate) fn limits(&self, shooter: u16) -> Option<&NavalProfile> {
        (self.0.get(&shooter)).filter(|p| p.naval_targeting != 0 || p.land_targeting != 0)
    }

    pub(crate) fn secondary_weapon(&self, kind: u16) -> Option<&WeaponSpec> {
        self.0.get(&kind).and_then(|p| p.secondary.as_ref())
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
                | (u64::from(p.unnatural) << 3)
                | (u64::from(p.hover) << 4);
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
            .is_some_and(|c| matches!(c.ground, Ground::Water | Ground::Beach))
    }

    /// Whether `u` cannot follow a target to where it floats.
    pub(crate) fn out_of_depth(&self, u: &Unit, at: (Fix, Fix), target: TargetClass) -> bool {
        target.water
            && !self.terrain.as_ref().is_some_and(|g| {
                u16::try_from(at.0.to_int_floor())
                    .ok()
                    .zip(u16::try_from(at.1.to_int_floor()).ok())
                    .is_some_and(|(x, y)| g.passable_ignoring_buildings(u.loco, x, y))
            })
    }

    pub(crate) fn target_class_unit(&self, u: &Unit) -> TargetClass {
        TargetClass {
            armour: Some(u.armor),
            ..if u.is_airborne() {
                TargetClass::only(true)
            } else {
                self.target_class(u.kind, (u.x, u.y))
            }
        }
    }

    pub(crate) fn target_class_building(&self, b: &Building) -> TargetClass {
        TargetClass {
            armour: Some(b.armor),
            ..self.target_class(b.kind, b.centre())
        }
    }

    /// Nothing asks about water in a match without the rules for it.
    pub(crate) fn target_class(&self, kind: u16, at: (Fix, Fix)) -> TargetClass {
        if self.naval.empty() {
            return TargetClass::default();
        }
        let p = self.naval.profile(kind);
        TargetClass {
            armour: None,
            air: false,
            water: self.point_on_water(at),
            naval: p.naval,
            underwater: p.underwater,
            organic: p.organic,
            unnatural: p.unnatural,
            hover: p.hover,
        }
    }

    pub(crate) fn point_target_class(&self, pos: (Fix, Fix)) -> TargetClass {
        TargetClass {
            water: !self.naval.empty() && self.point_on_water(pos),
            ..Default::default()
        }
    }

    pub(crate) fn naval_allows_primary(&self, shooter_kind: u16, target_id: u32) -> bool {
        let Some(naval) = self.naval.limits(shooter_kind) else {
            return true;
        };
        self.target_info(target_id).is_none_or(|t| {
            !matches!(
                naval.choice(t.class),
                NavalChoice::Refuse | NavalChoice::Secondary
            )
        })
    }
}

#[cfg(test)]
mod tests;
