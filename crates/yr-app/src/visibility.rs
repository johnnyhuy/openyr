//! Local battlefield visibility for presentation and input.

use crate::{animation::UnitAnimations, session::Session};
use yr_sim::{Building, Fix, PlayerSight, Sim, Unit, OWNER_PLAYER};

/// A live contact that passed the player's visibility checks.
#[derive(Clone, Copy)]
pub enum Contact<'a> {
    Unit(&'a Unit),
    Building(&'a Building),
}

impl Contact<'_> {
    pub fn displayed_position(self, frame: &UnitAnimations) -> (f32, f32) {
        match self {
            Self::Unit(u) => frame.pose(u).0,
            Self::Building(b) => {
                let (x, y) = b.centre();
                (x.raw() as f32 / 256., y.raw() as f32 / 256.)
            }
        }
    }
}

/// A session can show live contacts on scouted ground after the scout leaves.
/// The simulation still distinguishes current sight from explored ground.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub(crate) sim: &'a Sim,
    pub(crate) policy: PlayerSight,
    buildings: Option<&'a crate::selection::BuildingUi>,
    /// How far a hovercraft stands off the ground, in leptons.
    hover: i32,
    /// Which kinds go down in water when they are lost.
    sink_kinds: &'a [bool],
}

/// Whether a point lies over water.
pub(crate) fn on_water(grid: Option<&yr_sim::TerrainGrid>, x: Fix, y: Fix) -> bool {
    let cell = |v: Fix| u16::try_from(v.to_int_floor()).ok();
    (grid.zip(cell(x)).zip(cell(y)))
        .and_then(|((grid, x), y)| grid.cell(x, y))
        .is_some_and(|c| c.ground == yr_sim::terrain::Ground::Water)
}

impl Session {
    pub fn sight(&self) -> Sight<'_> {
        Sight::new(&self.sim, self.explored_terrain_fog)
            .with_buildings(&self.building_ui)
            .with_hover(self.hover_visuals.height)
            .with_sinking(&self.sink_kinds)
    }
}

impl<'a> Sight<'a> {
    pub(crate) fn new(sim: &'a Sim, fog: bool) -> Self {
        Self {
            sim,
            policy: if fog {
                PlayerSight::Current
            } else {
                PlayerSight::Explored
            },
            buildings: None,
            hover: 0,
            sink_kinds: &[],
        }
    }

    pub(crate) fn with_hover(mut self, height: i32) -> Self {
        self.hover = height;
        self
    }

    pub(crate) fn with_sinking(mut self, kinds: &'a [bool]) -> Self {
        self.sink_kinds = kinds;
        self
    }

    /// Whether a unit of this kind that is lost here goes under slowly.
    pub(crate) fn sinks(self, kind: u16, x: Fix, y: Fix) -> bool {
        self.sink_kinds.get(usize::from(kind)) == Some(&true) && on_water(self.sim.terrain(), x, y)
    }

    /// Where shots leave and strike a unit above the ground it is over. A
    /// hovercraft bobs around this height.
    pub(crate) fn altitude(self, u: &Unit) -> i32 {
        let hovers = u.loco == yr_sim::terrain::Loco::Hover
            && self.sim.uses_hover_rules()
            && !self.sim.is_deactivated(u.id);
        match u.altitude() {
            0 if hovers => self.hover,
            altitude => altitude,
        }
    }

    pub(crate) fn with_buildings(mut self, ui: &'a crate::selection::BuildingUi) -> Self {
        self.buildings = Some(ui);
        self
    }

    pub fn routes(self) -> yr_sim::Routes<'a> {
        self.sim.player_routes(self.policy)
    }

    pub fn cell(self, x: i32, y: i32) -> bool {
        self.policy.cell(self.sim, x, y)
    }

    pub fn point(self, x: Fix, y: Fix) -> bool {
        self.cell(x.to_int_floor(), y.to_int_floor())
    }

    /// A detector shows a boat under water farther than its side sees, on
    /// any ground that is not black.
    pub fn unit(self, unit: &Unit) -> bool {
        let (x, y) = (unit.x.to_int_floor(), unit.y.to_int_floor());
        !self.sim.conceals(OWNER_PLAYER, unit)
            && (unit.owner == OWNER_PLAYER
                || self.cell(x, y)
                || (self.sim.detected(OWNER_PLAYER, unit)
                    && PlayerSight::Explored.cell(self.sim, x, y)))
    }

    /// Whether this is a unit that is under water where the player cannot
    /// find it, whatever ground it is over.
    pub fn concealed(self, id: u32) -> bool {
        let units = self.sim.units();
        (units.binary_search_by_key(&id, |u| u.id))
            .is_ok_and(|i| self.sim.conceals(OWNER_PLAYER, &units[i]))
    }

    pub(crate) fn hidden_building(self, b: &Building) -> bool {
        self.buildings.is_some_and(|ui| ui.hidden(b.kind))
    }

    pub fn building(self, building: &Building) -> bool {
        !self.hidden_building(building) && self.policy.building(self.sim, building)
    }

    /// A neutral roof can project onto explored ground before the player
    /// discovers its foundation. It grants no sight or targeting rights.
    pub fn neutral_exterior(self, building: &Building) -> bool {
        self.policy == PlayerSight::Explored
            && building.owner == yr_sim::OWNER_NEUTRAL
            && !self.hidden_building(building)
    }

    pub fn contact(self, id: u32) -> Option<Contact<'a>> {
        let units = self.sim.units();
        if let Ok(i) = units.binary_search_by_key(&id, |u| u.id) {
            let u = &units[i];
            return (u.hp > 0 && self.unit(u)).then_some(Contact::Unit(u));
        }
        let buildings = self.sim.buildings();
        let b = &buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?];
        (b.hp > 0 && self.building(b)).then_some(Contact::Building(b))
    }

    pub fn target_position(self, id: u32) -> Option<(Fix, Fix)> {
        Some(match self.contact(id)? {
            Contact::Unit(u) => (u.x, u.y),
            Contact::Building(b) => b.centre(),
        })
    }

    /// Position and altitude of a visible projectile target, including an
    /// aircraft that just entered `Falling` while a round is still in the sky.
    pub fn projectile_target(self, id: u32) -> Option<((Fix, Fix), i32)> {
        let units = self.sim.units();
        if let Ok(i) = units.binary_search_by_key(&id, |u| u.id) {
            let u = &units[i];
            return ((u.hp > 0 || u.is_falling()) && self.unit(u))
                .then_some(((u.x, u.y), self.altitude(u)));
        }
        let buildings = self.sim.buildings();
        let b = &buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?];
        (b.hp > 0 && self.building(b)).then_some((b.centre(), 0))
    }
}
