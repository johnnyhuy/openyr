//! Deterministic simulation core for OpenYR.
//!
//! Rules (docs/architecture.md): fixed-point tick maths, no
//! `HashMap`/`HashSet` iteration in sim paths, fixed tick order, seeded
//! RNG carried in the state, and a state hash so identical command
//! streams provably produce identical games. No I/O, no wall clock.
//! The retail lepton distance and scatter kernels live in `native` and
//! use the original floating operations. Callers here only see integers.
//!
//! This is the M4 skeleton: units with positions and move targets on a
//! flat plane. Terrain, combat and economy arrive in later issues and
//! plug into the same tick phases.

pub mod ai;
mod aim;
mod air;
pub use air::{Flight, FlightPhase};
pub mod building;
pub mod combat;
mod crates;
mod crush;
mod defence;
mod deployment;
mod elite;
pub use elite::elite_type;
mod engineer;
pub mod exploration;
mod fix;
mod garrison;
mod gattling;
mod harvest;
mod hash;
#[cfg(test)]
mod impact_tests;
mod launcher;
pub use launcher::Launch;
mod movement;
mod stance;
pub use sonic::{SonicWave, WAVE_TICKS};
pub use stance::{FiringStance, InfantryPhase};
mod transport;
mod veterancy;
use deployment::YardOrder;
mod blast;
mod build_limit;
mod bunker;
mod burst;
mod charge;
mod demolition;
mod depot;
mod diving;
pub use demolition::{Bomb, BombMark, Charge, ChargeOrder};
mod explode;
mod fleet;
mod force_shield;
mod hover;
mod mind;
pub use mind::MindLink;
mod native;
mod naval;
mod orders;
mod overpower;
mod parasite;
mod passing;
pub mod path;
mod powered;
mod powers;
mod primary;
mod prism;
pub mod production;
mod radiation;
pub use radiation::{RadDisplay, RadSiteView};
mod reach;
mod rng;
mod routes;
mod sonic;
mod split;
mod suicide;
mod support;
mod tally;
pub use tally::{Count, Tally};
mod targets;
mod walls;
pub use routes::Routes;
pub mod save;
pub mod service;
pub mod terrain;

pub use build_limit::QueuePreview;
pub use building::Building;
pub use building::SlaveMiner;
pub use combat::WeaponSpec;
pub use crates::{CrateHome, CrateSetup};
pub use engineer::{EngineerAction, EngineerRules, SiteBenefit};
pub use exploration::{CellKnowledge, PlayerSight};
pub use fix::Fix;
pub use force_shield::ShieldShot;
pub use garrison::{GarrisonFireRules, GarrisonType};
pub use movement::INFANTRY_OFFSETS;
pub use orders::GuardPost;
pub use powers::{Power, PowerShot, PowerTimer};
pub use production::{BuildOrder, BuildingSpec, Factory, Product, SlaveSpec, UnitSpec};
pub use rng::Rng;
pub use service::RepairSpec;
pub use terrain::TerrainGrid;
pub use transport::TransportRules;
pub use veterancy::Rank;
pub use walls::WallView;

/// One cell in leptons: positions are in leptons (256 per cell), the
/// original game's sub-cell unit.
pub const LEPTONS_PER_CELL: i32 = 256;

#[cfg(test)]
mod map_health_tests;
#[cfg(test)]
mod shipyard_tests;
#[cfg(test)]
mod slave_tests;

/// Native scenario health policy shared by placed structures and units.
fn initial_map_health(strength: i64, health: u16) -> (i64, i64) {
    let maximum = strength.clamp(1, i64::from(i32::MAX));
    let current = i128::from(maximum) * i128::from(health.min(256)) / 256;
    ((current as i64).max(1), maximum)
}

/// Commands are the only way to mutate the sim from outside. Applied in
/// slice order at the start of a tick, so replays are command streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Spawn {
        /// Caller type tag (e.g. a rules-id index), kept on the unit for
        /// rendering; opaque to the sim.
        kind: u16,
        x: Fix,
        y: Fix,
        loco: terrain::Loco,
        speed: Fix,
        hp: i64,
        armor: u8,
        weapon: Option<WeaponSpec>,
    },
    Engineer {
        id: u32,
        building: u32,
        action: EngineerAction,
    },
    EnterBuilding {
        id: u32,
        building: u32,
    },
    Board {
        id: u32,
        carrier: u32,
    },
    RepairVehicle {
        id: u32,
        target: u32,
    },
    Unload {
        id: u32,
    },
    Evacuate {
        building: u32,
    },
    Move {
        id: u32,
        x: Fix,
        y: Fix,
    },
    /// Move to a point, engaging any hostile that comes in weapon range.
    AttackMove {
        id: u32,
        x: Fix,
        y: Fix,
    },
    Attack {
        id: u32,
        target: u32,
    },
    /// Force-fire on a ground point.
    AttackGround {
        id: u32,
        x: Fix,
        y: Fix,
    },
    /// Send a harvester into its auto-loop (ore -> refinery -> ore).
    Harvest {
        id: u32,
    },
    /// Start the gathering loop at a specific deposit.
    HarvestAt {
        id: u32,
        cell: (u16, u16),
    },
    /// Mark a unit's economy role (scenario setup).
    AssignRole {
        id: u32,
        role: Role,
    },
    /// Set a unit's owner (scenario setup).
    AssignOwner {
        id: u32,
        owner: u8,
    },
    /// Scenario setup: apply a map's 0..256 health fraction to a spawned unit.
    /// Retain the type maximum within snapshot bounds. Zero/rounded-down HP
    /// starts at one and overfull fractions become full health. Missing ids
    /// are ignored. Ordinary spawns and produced units never use this command.
    SetMapUnitHealth {
        id: u32,
        health: u16,
    },
    /// Scenario setup: initialize a map unit's heading in the same 256ths
    /// convention as ordinary movement (zero is cell -y). Missing ids are ignored.
    SetMapUnitFacing {
        id: u32,
        facing: u8,
    },
    /// Place a building: footprint cells, health, armour, power
    /// (positive produces, negative drains).
    PlaceBuilding {
        /// Caller type tag, kept on the building (see `Spawn`).
        kind: u16,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        hp: i64,
        armor: u8,
        power: i64,
        owner: u8,
        role: Role,
    },
    /// Scenario setup: place a map structure at its authored 0..256 health
    /// fraction. Keep the full type maximum; zero/rounded-down HP starts at one.
    /// Fractions above 256 are full health; type HP uses the snapshot's
    /// supported 1..=i32::MAX range.
    PlaceMapBuilding {
        kind: u16,
        x: u16,
        y: u16,
        spec: BuildingSpec,
        health: u16,
        owner: u8,
    },
    /// Scenario/debug: destroy a unit or building outright.
    Destroy {
        id: u32,
    },
    Stop {
        id: u32,
    },
    /// Queue a build at the player's factory of `factory` kind; `kind` is
    /// the caller's type index, echoed in [`Event::Produced`] /
    /// [`Event::Placed`].
    Produce {
        factory: Factory,
        kind: u16,
        product: Product,
        cost: i64,
        ticks: u32,
    },
    /// Put the finished structure of `kind` (head of the building queue)
    /// on the map with its top-left footprint cell at `(x, y)`. Ignored
    /// unless it is done, a construction yard still stands, and
    /// [`Sim::can_place`] allows the spot.
    PlaceProduced {
        kind: u16,
        x: u16,
        y: u16,
    },
    /// Choose the local production building for its queue.
    SetPrimary {
        id: u32,
    },
    /// Set the destination for future units from this production building.
    SetRally {
        id: u32,
        cell: (u16, u16),
    },
    /// Take up a firing position, or pack up the existing position.
    SetStance {
        id: u32,
        stance: Option<FiringStance>,
    },
    /// Convert a player-owned deployable vehicle into its rules-defined structure.
    Deploy {
        id: u32,
        vehicle_kind: u16,
        building_kind: u16,
        building: BuildingSpec,
    },
    /// Give an existing structure its `Enslaves=` roster. Ignored when the
    /// building is missing, already has slaves, or the roster is out of range.
    ArmSlaves {
        id: u32,
        slaves: SlaveSpec,
    },
    /// Pack a player-owned deployed structure back into its rules-defined vehicle.
    Undeploy {
        id: u32,
        building_kind: u16,
        vehicle_kind: u16,
        vehicle: UnitSpec,
        /// Zero keeps immediate conversion for structures without a packing sequence.
        packing_ticks: u32,
        /// A ground order must reach this exact cell after the yard packs.
        destination: Option<(u16, u16)>,
    },
    /// Toggle repair of a player-owned structure using a rules recipe.
    Repair {
        id: u32,
        spec: Option<RepairSpec>,
    },
    /// Set off the player's own bomb on `id` before its fuse runs out.
    DetonateBomb {
        id: u32,
    },
    /// Sell an owned structure. The session supplies its rules value.
    Sell {
        id: u32,
        cost: i64,
        percent: yr_rules::Decimal,
    },
    /// Set suspension on the player's unfinished head of this factory queue.
    /// A mismatched kind or already completed order is ignored.
    HoldProduce {
        factory: Factory,
        kind: u16,
        held: bool,
    },
    /// Cancel a held head of this kind, otherwise the newest matching order.
    /// Refund exactly what that order had drawn.
    CancelProduce {
        factory: Factory,
        kind: u16,
    },
    Remove {
        id: u32,
    },
    /// Guard a place, or a unit or building of the same side. Without a post
    /// the unit guards the place where it is.
    Guard {
        id: u32,
        post: Option<GuardPost>,
    },
    /// Step to a free cell nearby.
    Scatter {
        id: u32,
    },
    /// Every soldier of the player cheers.
    Cheer,
    /// Fire a charged Force Shield at a map cell. The simulation refuses
    /// the order unless that owner is ready, a lab still stands and the
    /// cell is on the map. A refused order keeps the charge.
    FireForceShield {
        owner: u8,
        x: u16,
        y: u16,
    },
    FirePower {
        owner: u8,
        power: Power,
        x: u16,
        y: u16,
    },
}

impl Command {
    /// The unit that a player's order is for. Setup commands give `None`.
    fn orders_unit(&self) -> Option<u32> {
        match *self {
            Command::Engineer { id, .. }
            | Command::EnterBuilding { id, .. }
            | Command::Board { id, .. }
            | Command::RepairVehicle { id, .. }
            | Command::Unload { id }
            | Command::Move { id, .. }
            | Command::AttackMove { id, .. }
            | Command::Attack { id, .. }
            | Command::AttackGround { id, .. }
            | Command::Harvest { id }
            | Command::HarvestAt { id, .. }
            | Command::SetStance { id, .. }
            | Command::Guard { id, .. }
            | Command::Scatter { id }
            | Command::Stop { id } => Some(id),
            _ => None,
        }
    }
}

/// Resolve every shooter before applying instant hits, including occupants.
#[derive(Default)]
struct Shots {
    spawned: Vec<Projectile>,
    instant: Vec<InstantHit>,
    /// Controller and victim of each shot that takes a mind.
    minds: Vec<(u32, u32)>,
    /// Bomber or Engineer and target of each shot that handles a bomb.
    bombs: Vec<(u32, u32)>,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub(crate) enum ShotBoost {
    #[default]
    None = 0,
    OpenTopped = 1,
    Bunker = 2,
    Crate = 3,
    OpenToppedCrate = 4,
    BunkerCrate = 5,
}

impl ShotBoost {
    /// Add the firepower of a crate.
    pub(crate) fn crated(self, crated: bool) -> Self {
        match (self, crated) {
            (Self::None, true) => Self::Crate,
            (Self::OpenTopped, true) => Self::OpenToppedCrate,
            (Self::Bunker, true) => Self::BunkerCrate,
            (boost, _) => boost,
        }
    }

    /// Where the shot was fired from, and whether a crate strengthened it.
    pub(crate) fn parts(self) -> (Self, bool) {
        match self {
            Self::Crate => (Self::None, true),
            Self::OpenToppedCrate => (Self::OpenTopped, true),
            Self::BunkerCrate => (Self::Bunker, true),
            boost => (boost, false),
        }
    }

    fn is_none(&self) -> bool {
        *self == Self::None
    }
}

struct InstantHit {
    origin: ShotOrigin,
    /// The firer's house, carried so splits still skip its own side.
    house: u8,
    target: u32,
    damage: i64,
    blast: Option<blast::Key>,
    impact_at: Option<(Fix, Fix)>,
    /// A blast around the shooter and a house that it spares.
    own_blast: Option<(blast::Profile, Option<u8>)>,
    boost: ShotBoost,
    penetrates_bunker: bool,
}

#[derive(Clone, Copy)]
struct TargetInfo {
    pos: (Fix, Fix),
    armor: u8,
    class: naval::TargetClass,
}

enum ShotTarget {
    Object(u32, u8),
    Ground((Fix, Fix)),
}

impl Shots {
    #[allow(clippy::too_many_arguments)]
    fn fire(
        &mut self,
        shooter_house: (u32, u8),
        pos: (Fix, Fix),
        w: WeaponSpec,
        target: ShotTarget,
        launch: Option<Launch>,
        blast: Option<blast::Key>,
        stops_at_walls: bool,
    ) {
        self.fire_with(
            shooter_house,
            pos,
            w,
            target,
            launch,
            blast,
            stops_at_walls,
            ShotBoost::None,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn fire_with(
        &mut self,
        (shooter, house): (u32, u8),
        (x, y): (Fix, Fix),
        w: WeaponSpec,
        target: ShotTarget,
        launch: Option<Launch>,
        blast: Option<blast::Key>,
        stops_at_walls: bool,
        boost: ShotBoost,
        penetrates_bunker: bool,
    ) {
        let (target, damage, ground) = match target {
            ShotTarget::Object(id, armor) => (id, w.damage_against(armor), None),
            ShotTarget::Ground(point) => (0, 0, Some(point)),
        };
        let origin = ShotOrigin {
            shooter,
            weapon: w.source,
            damage: w.damage,
        };
        if w.projectile_speed == Fix::ZERO {
            self.instant.push(InstantHit {
                origin,
                house,
                target,
                damage,
                blast,
                impact_at: ground,
                own_blast: None,
                boost,
                penetrates_bunker,
            });
        } else {
            self.spawned.push(Projectile {
                blast,
                launch,
                origin: Some(origin),
                x,
                y,
                owner: shooter,
                house: Some(house),
                target,
                ground,
                damage,
                speed: w.projectile_speed,
                stops_at_walls,
                boost,
                penetrates_bunker,
            });
        }
    }
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

/// Things that happened during a tick, for the renderer/audio to react
/// to. Deterministic, drained by the caller after each step.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The player's soldiers cheer.
    Cheered,
    /// A submarine has begun to go down.
    Submerging {
        id: u32,
        x: Fix,
        y: Fix,
    },
    /// A submarine has begun to come up.
    Surfacing {
        id: u32,
        x: Fix,
        y: Fix,
    },
    Passenger {
        carrier: u32,
        kind: u16,
        entered: bool,
    },
    /// A unit of `owner` opened the crate that lay here and got this.
    CrateOpened {
        powerup: yr_rules::Powerup,
        owner: u8,
        x: Fix,
        y: Fix,
    },
    /// A passenger fired from inside an open-topped transport.
    OpenToppedFired {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        elite: bool,
        carrier: u32,
        shooter: u32,
        kind: u16,
        slot: u8,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        secondary: bool,
        target: u32,
    },
    /// Tank Bunker protective walls rose around an entering vehicle or lowered
    /// when the vehicle exited or died inside.
    BunkerWalls {
        building: u32,
        vehicle: u32,
        up: bool,
    },
    RepairStarted {
        id: u32,
    },
    RepairCancelled {
        id: u32,
    },
    BuildingCaptured {
        id: u32,
        kind: u16,
    },
    RepairCompleted {
        id: u32,
    },
    EngineerRepaired {
        id: u32,
    },
    Sold {
        id: u32,
        value: i64,
        total: i64,
    },
    StanceChanged {
        id: u32,
        deploying: bool,
    },
    /// A building began its pre-firing wind-up (`IsAnimDelayedFire=yes`).
    DefenceWindUp {
        shooter: u32,
        target: u32,
    },
    Fired {
        /// Select the alternate firing point for this round.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follow_up: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        secondary: bool,
        shooter: u32,
        target: u32,
        /// Numbered weapon at launch, even if the passenger has since left.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<u8>,
        /// Fired by an elite, from the weapons of that rank. A promotion
        /// later in the tick does not change this.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        elite: bool,
    },
    GarrisonFired {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        elite: bool,
        building: u32,
        shooter: u32,
        kind: u16,
        slot: u8,
        target: u32,
    },
    /// Actual flight segment, including the final step to an impact. This
    /// observation carries no presentation clock and consumes no RNG.
    ProjectileMoved {
        from: (Fix, Fix),
        to: (Fix, Fix),
        origin: Option<ShotOrigin>,
    },
    Hit {
        target: u32,
        damage: i64,
        /// Ownership at impact, including structures removed by this hit.
        building_owner: Option<u8>,
    },
    /// A shot reached its target, including hits that inflict zero damage.
    Impact {
        target: u32,
        x: Fix,
        y: Fix,
        origin: Option<ShotOrigin>,
        /// Start of this projectile's final step. Instant shots and
        /// events from older saves have no flight segment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flight_from: Option<(Fix, Fix)>,
    },
    /// One split shot left a parent impact (#1804). A `target` of zero
    /// means the shot found no object and landed on a random cell.
    SplitImpact {
        target: u32,
        x: Fix,
        y: Fix,
        /// Point of the parent impact this shot split from.
        from: (Fix, Fix),
        origin: Option<ShotOrigin>,
    },
    /// The positive-health target was killed by this hit. Later arrivals in
    /// the same phase cannot replace the lethal shot's provenance.
    FatalHit {
        target: u32,
        kind: u16,
        owner: u8,
        facing: u8,
        x: Fix,
        y: Fix,
        origin: Option<ShotOrigin>,
    },
    Died {
        id: u32,
    },
    /// A C4 charge was laid on a building and its fuse lit.
    ChargePlanted {
        planter: u32,
        building: u32,
    },
    /// A bomb was stuck on a unit or building.
    BombAttached {
        planter: u32,
        carrier: u32,
    },
    /// A bomb went off, or a Crazy Ivan blew up, at `x`, `y` and `altitude`.
    BombExploded {
        x: Fix,
        y: Fix,
        #[serde(default, skip_serializing_if = "is_zero_i32")]
        altitude: i32,
    },
    /// An Engineer removed a bomb.
    BombDisarmed {
        engineer: u32,
        carrier: u32,
    },
    /// A vehicle drove over this unit. No weapon was involved.
    /// Its ordinary `Died` follows on the same tick.
    Crushed {
        id: u32,
        by: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vehicle_crusher: Option<u16>,
        kind: u16,
        x: Fix,
        y: Fix,
    },
    /// Keep each surviving hit distinct even if another lands on this tick.
    BuildingDamaged {
        target: u32,
        before: i64,
        after: i64,
        max_hp: i64,
    },
    /// This unit or building now obeys the side of its controller.
    MindControlled {
        controller: u32,
        victim: u32,
    },
    /// The link ended and the victim went back to its first owner.
    MindReleased {
        id: u32,
    },
    /// A controller took more minds than it can bear.
    MindOverloaded {
        id: u32,
    },
    /// A harvester took positive damage, including a lethal hit.
    HarvesterDamaged {
        owner: u8,
    },
    /// A harvester delivered `value` in cargo; `total` is the capped credit pool.
    Unloaded {
        id: u32,
        value: i64,
        total: i64,
    },
    /// The player suspended an unfinished factory head.
    ProductionHeld,
    /// The player removed an order and recovered its paid credits.
    ProductionCancelled {
        refund: i64,
    },
    /// At least one player factory could not pay its instalment this tick.
    ProductionShortfall,
    /// A factory finished a build and the unit `id` rolled out.
    Produced {
        id: u32,
        kind: u16,
    },
    /// A unit and everyone it carried were ground at `building` for `value`
    /// credits together.
    Ground {
        id: u32,
        kind: u16,
        value: i64,
        total: i64,
        building: u32,
    },
    /// A damaged vehicle or ship reached the dock of `building` and its
    /// repair began.
    DockStarted {
        id: u32,
        building: u32,
    },
    /// A repair at `building` is finished and the unit drives off.
    UnitRepaired {
        id: u32,
        building: u32,
    },
    /// A soldier entered or left a bio reactor.
    Absorbed {
        id: u32,
        kind: u16,
        building: u32,
        entered: bool,
    },
    /// A free copy of a trained soldier left the cloning building `vats`.
    Cloned {
        id: u32,
        kind: u16,
        vats: u32,
    },
    /// A structure finished building and waits to be placed.
    Ready {
        kind: u16,
    },
    /// A wall overlay cell was placed on the map.
    WallPlaced {
        x: u16,
        y: u16,
        kind: u16,
    },
    /// A wall overlay cell was destroyed and left clear ground behind.
    WallDestroyed {
        x: u16,
        y: u16,
        kind: u16,
    },
    /// A vehicle drove over a fence or a wall and left nothing of it.
    WallFlattened {
        x: u16,
        y: u16,
        kind: u16,
        by: u32,
    },
    /// A structure was placed from the production queue or deployed from a vehicle.
    Placed {
        id: u32,
        kind: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deployed_from: Option<u16>,
        /// The production host at the instant the order was placed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        yard_id: Option<u32>,
        /// The vehicle consumed by this placement. Used to follow selection.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vehicle_id: Option<u32>,
    },
    /// An accepted ground order uses the vehicle's voice while the yard still exists.
    YardMoveOrdered {
        vehicle_kind: u16,
    },
    /// A deployed structure packed back into its vehicle.
    Undeployed {
        id: u32,
        /// Follow the selected yard without guessing the next unit ID.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        yard_id: Option<u32>,
        vehicle_kind: u16,
        building_kind: u16,
    },
    /// An aircraft lifted off from a pad.
    AirTakeoff {
        id: u32,
        kind: u16,
        x: Fix,
        y: Fix,
    },
    /// An aircraft began vertical descent onto a pad.
    AirLanding {
        id: u32,
        kind: u16,
        x: Fix,
        y: Fix,
    },
    /// An airborne aircraft was shot down or lost its last pad and started falling.
    AirCrashing {
        id: u32,
        kind: u16,
        owner: u8,
        x: Fix,
        y: Fix,
    },
    /// A falling aircraft hit the ground.
    AirCrashed {
        id: u32,
        kind: u16,
        x: Fix,
        y: Fix,
    },
    /// A `PoweredUnit=yes` vehicle went offline or came back online.
    UnitPowerChanged {
        id: u32,
        kind: u16,
        x: Fix,
        y: Fix,
        active: bool,
    },
}

/// What a unit is for; drives the economy state machine.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Combat,
    Harvester,
    Refinery,
    /// Building that hosts the vehicle production queue.
    WarFactory,
    /// Building that hosts the infantry production queue.
    Barracks,
    /// Building that hosts the structure queue.
    ConstructionYard,
    /// Building that hosts the naval production queue.
    Shipyard,
    /// Building that hosts the aircraft production queue and pads.
    Airfield,
}

/// Owner ids used by units and buildings.
pub const OWNER_PLAYER: u8 = 0;
pub const OWNER_ENEMY: u8 = 1;
pub const OWNER_NEUTRAL: u8 = 2;

/// Credits per harvested bail (RA2 bail values).
pub const BAIL_ORE: i64 = 25;
pub const BAIL_GEM: i64 = 50;
/// Bails a harvester carries before returning (RA2 capacity).
pub const HARVESTER_CAPACITY: u8 = 20;
/// Ticks spent loading one bail / unloading the cargo.
pub const HARVEST_TICKS: u32 = 20;
pub const UNLOAD_TICKS: u32 = 30;
/// Attack-move ends once a unit stalls within this many cells of its
/// destination (a crowd holds the exact cell).
pub const GUARD_ARRIVE_CELLS: i32 = 3;
/// Ticks a unit waits on an occupied cell before replanning around units.
pub const BLOCKED_REPLAN_TICKS: u16 = 10;
/// How far (cells) a blocked goal is substituted by a standable one.
pub const GOAL_SEARCH_CELLS: i32 = 6;

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
enum Harvest {
    Idle,
    ToOre(u16, u16),
    Loading(u32),
    ToRefinery(u16, u16),
    Unloading(u32),
    /// No ore this gatherer can reach. The number counts down to the
    /// next look, so a waiting gatherer does not search every tick.
    Waiting(u32),
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub id: u32,
    /// Caller type tag from `Spawn`/`Produce` (renderer art lookup).
    pub kind: u16,
    pub x: Fix,
    pub y: Fix,
    pub target: Option<(Fix, Fix)>,
    /// Leptons per tick at 100% terrain speed.
    pub speed: Fix,
    pub loco: terrain::Loco,
    /// Zero is cell -y, clockwise in 256ths.
    pub facing: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turret_aim: Option<u8>,
    /// A started steering step can outlive the route that requested it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drive_turn: Option<u8>,
    /// Waypoint whose remaining displacement would turn an aligned hull.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drive_leg: Option<(Fix, Fix)>,
    /// Remaining waypoints (map cells) from the last A* plan.
    pub path: std::collections::VecDeque<(u16, u16)>,
    pub hp: i64,
    pub max_hp: i64,
    /// Armour class index (`Armor::ALL` order).
    pub armor: u8,
    pub weapon: Option<WeaponSpec>,
    pub cooldown: u32,
    /// Credits of enemies destroyed, up to what the highest rank needs.
    #[serde(default, skip_serializing_if = "veterancy::none")]
    experience: i64,
    /// Armour, firepower and speed from crates, one bit each.
    #[serde(default, skip_serializing_if = "crates::none")]
    boosts: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rack: Option<Box<launcher::Rack>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    burst: Option<burst::Pending>,
    /// How far a gattling weapon has spun up. Absent at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spin: Option<gattling::Spin>,
    pub attack: Option<u32>,
    /// Whom this vehicle fires at on its way, without an order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passing: Option<u32>,
    /// The target was acquired on guard by a kind that holds position.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    stationary_attack: bool,
    /// Ground point for an explicit force-fire order. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attack_ground: Option<(Fix, Fix)>,
    /// What a computer team chose for a gun that turns, until the next shot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kept: Option<u32>,
    /// Attack-move destination: resume towards it once no hostile is in range.
    guard: Option<(Fix, Fix)>,
    pub shots: u32,
    pub role: Role,
    pub owner: u8,
    /// Credits worth of ore/gems currently carried.
    pub cargo: i64,
    pub bails: u8,
    harvest: Harvest,
    /// A deposit chosen while the current load is on its way to a refinery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resume_ore: Option<(u16, u16)>,
    /// Chosen refinery for the current delivery in nearest-refinery matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refinery: Option<u32>,
    /// Consecutive ticks spent waiting on a cell another unit holds.
    blocked: u16,
    /// Structure this slave returns ore to. Ordinary units omit it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enslaver: Option<u32>,
    /// Bail capacity. Zero uses the shared harvester capacity.
    #[serde(default, skip_serializing_if = "production::is_zero_u8")]
    capacity: u8,
    /// Ticks to gather one bail. Zero uses the shared harvest interval.
    #[serde(default, skip_serializing_if = "production::is_zero_u32")]
    gather_ticks: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_yard: Option<Box<YardOrder>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stance: Option<Box<stance::Position>>,
    /// Reserved outdoor cell. Orders can change while this first step finishes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    landing: Option<(u16, u16)>,
    /// Origin of the current step. A departing passenger finishes the step
    /// even if the vehicle moves away or is lost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exit_from: Option<u32>,
    /// Keep the ramp position if the factory disappears mid-step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rollout: Option<production::Rollout>,
    /// Airborne, docking, reloading and crashing state for aircraft (#1851).
    /// Omitted from saves when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) flight: Option<Box<air::Flight>>,
    /// When a submarine is out of sight and when it is fully up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) dive: Option<diving::Dive>,
    /// Deterministic hover velocity ramp and straightaway boost. Omitted at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hover_motion: Option<hover::Motion>,
}

impl Unit {
    fn set_attack_target(&mut self, target: Option<u32>) {
        self.attack = target;
        self.stationary_attack = false;
    }

    /// Release the pursuit but keep any guard destination for acquisition.
    fn abandon_target(&mut self) {
        self.set_attack_target(None);
        self.attack_ground = None;
        self.cancel_salvo();
        self.drive_leg = None;
        self.target = None;
        self.path.clear();
    }

    /// Heading of the weapon in world space, independent of steering.
    pub fn weapon_facing(&self) -> u8 {
        self.turret_aim.unwrap_or(self.facing)
    }

    fn aim_turret(&mut self, dx: Fix, dy: Fix) {
        let bearing = native::facing(dx.raw(), dy.raw());
        self.turret_aim = (bearing != self.facing).then_some(bearing);
    }

    /// Occupancy and planning use the reserved destination. Sight and
    /// presentation always use the current position.
    fn held_cell(&self) -> (i32, i32) {
        match self.landing {
            Some((x, y)) => (i32::from(x), i32::from(y)),
            None => (self.x.to_int_floor(), self.y.to_int_floor()),
        }
    }

    pub fn leaving_barracks(&self) -> bool {
        self.walking_out() && self.exit_from.is_none() && self.rollout.is_none()
    }

    /// The host whose roof can still obscure this unit.
    pub fn rolling_out_of(&self) -> Option<u32> {
        self.rollout.map(|r| r.factory)
    }

    pub fn disembarking(&self) -> bool {
        self.exit_from.is_some()
    }

    fn walking_out(&self) -> bool {
        self.landing.is_some()
    }

    /// Structure this slave hauls ore back to.
    pub fn master(&self) -> Option<u32> {
        self.enslaver
    }

    /// Refinery chosen for the current delivery, if any.
    pub fn chosen_refinery(&self) -> Option<u32> {
        self.refinery
    }
}

/// Immutable presentation provenance captured when the weapon fires.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ShotOrigin {
    pub shooter: u32,
    pub weapon: Option<u64>,
    /// Delivered damage before target armour, used for impact art selection.
    pub damage: i64,
}

/// What is about to reach a unit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Blow {
    /// After armour and distance.
    damage: i64,
    /// Before either.
    strength: i64,
    origin: Option<ShotOrigin>,
}

impl Blow {
    pub(crate) fn new(damage: i64, origin: Option<ShotOrigin>) -> Self {
        Self {
            damage,
            strength: origin.map_or(damage, |o| o.damage),
            origin,
        }
    }
}

/// A homing projectile in flight. Presentation observes the saved position;
/// it cannot change the flight or advance a separate movement clock.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Projectile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blast: Option<blast::Key>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<Launch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ShotOrigin>,
    pub x: Fix,
    pub y: Fix,
    owner: u32,
    /// The firer's house, so splits still skip its own side after it
    /// dies. Only a shot whose weapon splits carries one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    house: Option<u8>,
    target: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ground: Option<(Fix, Fix)>,
    damage: i64,
    speed: Fix,
    /// Ground shot whose projectile sets `SubjectToWalls=yes`. Absent in older saves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    stops_at_walls: bool,
    /// Damage/blast multiplier source for open-topped or bunkered fire.
    #[serde(default, skip_serializing_if = "ShotBoost::is_none")]
    boost: ShotBoost,
    /// Warhead sets `PenetratesBunker=yes`. Absent in older saves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    penetrates_bunker: bool,
}

impl Projectile {
    /// Who earns what it destroys.
    pub(crate) fn shooter(&self) -> u32 {
        self.origin.map_or(self.owner, |o| o.shooter)
    }

    /// Resolve through the viewer's sight policy before displaying a target.
    pub fn target_id(&self) -> u32 {
        self.target
    }

    pub fn ground_target(&self) -> Option<(Fix, Fix)> {
        self.ground
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Sim {
    tick: u64,
    rng: native::Streams,
    next_id: u32,
    /// Kept in id order; all iteration is over this Vec.
    units: Vec<Unit>,
    terrain: Option<TerrainGrid>,
    projectiles: Vec<Projectile>,
    #[serde(default, skip_serializing_if = "launcher::Launchers::empty")]
    launchers: launcher::Launchers,
    #[serde(default, skip_serializing_if = "reach::MinimumRanges::empty")]
    minimum_ranges: reach::MinimumRanges,
    #[serde(default, skip_serializing_if = "burst::Bursts::empty")]
    bursts: burst::Bursts,
    #[serde(default, skip_serializing_if = "blast::Blasts::empty")]
    blasts: blast::Blasts,
    #[serde(default, skip_serializing_if = "targets::TargetRules::empty")]
    target_rules: targets::TargetRules,
    /// Saves without this table keep unrestricted land and naval targeting.
    #[serde(default, skip_serializing_if = "naval::NavalRules::empty")]
    pub(crate) naval: naval::NavalRules,
    /// Saves without this table hold fire while ships sail and let spawned
    /// missiles follow their target.
    #[serde(default, skip_serializing_if = "fleet::Fleet::empty")]
    pub(crate) fleet: fleet::Fleet,
    /// Saves without this table keep aircraft on their earlier flat paths.
    #[serde(default, skip_serializing_if = "air::Air::empty")]
    pub(crate) air: air::Air,
    #[serde(default, skip_serializing_if = "defence::Defences::empty")]
    defences: defence::Defences,
    /// Saves without this table keep infantry as an obstacle to vehicles.
    #[serde(default, skip_serializing_if = "crush::Crushing::empty")]
    crushing: crush::Crushing,
    /// Saves without this table leave a destroyed object with no area damage.
    #[serde(default, skip_serializing_if = "explode::Explosions::empty")]
    explosions: explode::Explosions,
    /// Saves without this table never promote a unit.
    #[serde(default, skip_serializing_if = "veterancy::Veterancy::empty")]
    veterancy: veterancy::Veterancy,
    /// Saves without this table keep the ordinary weapons at every rank.
    #[serde(default, skip_serializing_if = "elite::Elites::empty")]
    elites: elite::Elites,
    /// Saves without this table leave numbered-only vehicles unarmed.
    #[serde(default, skip_serializing_if = "charge::ChargeTurrets::empty")]
    charge_turrets: charge::ChargeTurrets,
    #[serde(default, skip_serializing_if = "prism::PrismSupport::empty")]
    prism_support: prism::PrismSupport,
    #[serde(default, skip_serializing_if = "overpower::Overpower::empty")]
    overpower: overpower::Overpower,
    /// Saves without this table never change sides under mind control.
    #[serde(default, skip_serializing_if = "mind::MindControl::empty")]
    mind: mind::MindControl,
    /// Saves without this table fire the first weapon of a gattling only.
    #[serde(default, skip_serializing_if = "gattling::Gattlings::empty")]
    gattlings: gattling::Gattlings,
    /// Saves without this table leave buildings unshielded.
    #[serde(default, skip_serializing_if = "force_shield::ForceShield::empty")]
    force_shield: force_shield::ForceShield,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    powers: Option<powers::Powers>,
    /// Saves without this table keep unlimited construction.
    #[serde(default, skip_serializing_if = "build_limit::BuildLimits::empty")]
    build_limits: build_limit::BuildLimits,
    /// Saves without this table never split a shot on impact.
    #[serde(default, skip_serializing_if = "split::Splits::empty")]
    splits: split::Splits,
    /// Saves without this table keep earlier target acquisition and firing.
    #[serde(default, skip_serializing_if = "suicide::Suicides::empty")]
    suicides: suicide::Suicides,
    /// Earlier matches reserve ground orders for suicide weapons.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ground_fire: bool,
    /// Saves without this table keep support buildings inert.
    #[serde(default, skip_serializing_if = "support::Support::empty")]
    support: support::Support,
    /// Attack dogs and Terror Drones. Saves without this table keep their
    /// jumps as ordinary shots.
    #[serde(default, skip_serializing_if = "parasite::Parasites::empty")]
    parasites: parasite::Parasites,
    /// Saves without this table have no live wall overlay table.
    #[serde(default, skip_serializing_if = "walls::Walls::empty")]
    walls: walls::Walls,
    /// Saves without this table have no radiation fields, radiation immunity,
    /// repeating area-fire deployment or unconditional self-healing.
    #[serde(default, skip_serializing_if = "radiation::Radiation::empty")]
    pub(crate) radiation: radiation::Radiation,
    /// Repair depots and shipyards. Saves without this table leave them
    /// taking off a Terror Drone and nothing more.
    #[serde(default, skip_serializing_if = "depot::Docks::empty")]
    docks: depot::Docks,
    /// Submarines that dive. Saves without this table keep them in sight.
    #[serde(default, skip_serializing_if = "diving::Diving::empty")]
    diving: diving::Diving,
    /// Saves without this table have no crates.
    #[serde(default, skip_serializing_if = "crates::Crates::empty")]
    crates: crates::Crates,
    #[serde(default, skip_serializing_if = "sonic::Sonic::empty")]
    sonic: sonic::Sonic,
    /// Hover physics (`HoverBoost`, `HoverAcceleration`, `HoverBrake`).
    #[serde(default, skip_serializing_if = "hover::HoverRules::empty")]
    hover: hover::HoverRules,
    /// Units that need a building (`PoweredUnit`, `PowersUnit`).
    #[serde(default, skip_serializing_if = "powered::PoweredUnits::empty")]
    powered: powered::PoweredUnits,
    events: Vec<Event>,
    economies: std::collections::BTreeMap<u8, Economy>,
    ai: Option<ai::ComputerPlayers>,
    buildings: Vec<Building>,
    /// (min, max) low-power production speed factors from the rules.
    low_power_speeds: (Fix, Fix),
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    repairs: std::collections::BTreeMap<u32, service::RepairJob>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exploration: Option<exploration::Exploration>,
    /// Saves without this table keep the earlier waypoint and turning rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vehicle_turn_rates: Option<movement::VehicleTiming>,
    /// Saves without this flag pick ore by distance alone, even when a
    /// nearer patch cannot be reached.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    reachable_ore: bool,
    /// New attack-move rules, with overrides for hunters' scanning weapons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attack_move_ranges: Option<std::collections::BTreeMap<u16, Fix>>,
    /// Kinds whose turret fires while they drive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passing_fire: Option<passing::PassingFire>,
    /// Saves without this table have no orders to guard, scatter or cheer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orders: Option<Box<orders::Orders>>,
    /// Kinds that can fire on guard but do not drive towards their targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stationary_guards: Option<std::collections::BTreeSet<u16>>,
    #[serde(default, skip_serializing_if = "garrison::Garrisons::empty")]
    garrisons: garrison::Garrisons,
    #[serde(default, skip_serializing_if = "engineer::Engineers::empty")]
    engineers: engineer::Engineers,
    /// Saves without this table keep guns where charges would be.
    #[serde(default, skip_serializing_if = "demolition::Demolitions::empty")]
    demolitions: demolition::Demolitions,
    #[serde(default, skip_serializing_if = "transport::Transports::empty")]
    transports: transport::Transports,
    /// Saves without this table keep infantry-only ground transports (#1850).
    #[serde(default, skip_serializing_if = "transport::VehicleTransports::empty")]
    vehicle_transports: transport::VehicleTransports,
    /// Saves without this table keep open-topped transports silent.
    #[serde(
        default,
        skip_serializing_if = "transport::open_topped::OpenTopped::empty"
    )]
    open_topped: transport::open_topped::OpenTopped,
    /// Saves without this table keep Tank Bunkers inert.
    #[serde(default, skip_serializing_if = "bunker::TankBunkers::empty")]
    bunkers: bunker::TankBunkers,
    /// Saves without this table count nothing for the score screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scores: Option<tally::Scores>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
struct Economy {
    credits: i64,
    production: Vec<BuildOrder>,
    /// Missing keys use the first factory. A vacant choice after sale keeps
    /// production available without marking a surviving factory as primary.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    primary: std::collections::BTreeMap<Factory, Option<u32>>,
}

impl Economy {
    /// Add credits up to the most a save can hold.
    fn add_credits(&mut self, amount: i64) {
        self.credits = self.credits.saturating_add(amount).min(save::MAX_STAT);
    }
}

/// Exterior one-cell ring around a footprint. The building's own cells
/// are not a stand.
fn beside_footprint(origin: (u16, u16), size: (u16, u16), cell: (u16, u16)) -> bool {
    let (x, y, cx, cy) = (
        i32::from(origin.0),
        i32::from(origin.1),
        i32::from(cell.0),
        i32::from(cell.1),
    );
    let (right, bottom) = (x + i32::from(size.0), y + i32::from(size.1));
    let inside = cx >= x && cx < right && cy >= y && cy < bottom;
    !inside && cx >= x - 1 && cx <= right && cy >= y - 1 && cy <= bottom
}

fn footprint_perimeter(origin: (u16, u16), size: (u16, u16)) -> impl Iterator<Item = (u16, u16)> {
    let (x, y) = origin;
    let right = x.saturating_add(size.0);
    let bottom = y.saturating_add(size.1);
    let left = x.saturating_sub(1);
    let top = y.saturating_sub(1);
    (left..=right)
        .flat_map(move |cx| [(cx, bottom), (cx, top)])
        .chain((y..bottom).flat_map(move |cy| [(left, cy), (right, cy)]))
        .filter(move |&p| beside_footprint(origin, size, p))
}

impl Sim {
    pub fn new(seed: u64) -> Sim {
        Self::new_with_rng(native::Streams::from_seed(seed))
    }

    /// Rebuild the initial setup of a match saved with the older engine.
    pub fn new_with_legacy_kernels(seed: u64) -> Sim {
        Self::new_with_rng(native::Streams::Legacy(Rng::new(seed)))
    }

    /// Whether this match retains OpenYR's pre-Random2 simulation rules.
    pub fn uses_legacy_kernels(&self) -> bool {
        self.rng.is_legacy()
    }

    fn new_with_rng(rng: native::Streams) -> Sim {
        Sim {
            tick: 0,
            rng,
            next_id: 1,
            units: Vec::new(),
            terrain: None,
            projectiles: Vec::new(),
            launchers: Default::default(),
            minimum_ranges: Default::default(),
            bursts: Default::default(),
            blasts: Default::default(),
            target_rules: Default::default(),
            naval: Default::default(),
            fleet: Default::default(),
            air: Default::default(),
            defences: Default::default(),
            crushing: Default::default(),
            explosions: Default::default(),
            veterancy: Default::default(),
            elites: Default::default(),
            charge_turrets: Default::default(),
            prism_support: Default::default(),
            overpower: Default::default(),
            mind: Default::default(),
            walls: Default::default(),
            radiation: Default::default(),
            gattlings: Default::default(),
            force_shield: Default::default(),
            powers: None,
            build_limits: Default::default(),
            splits: Default::default(),
            scores: None,
            suicides: Default::default(),
            ground_fire: false,
            support: Default::default(),
            parasites: Default::default(),
            docks: Default::default(),
            diving: Default::default(),
            crates: Default::default(),
            sonic: Default::default(),
            hover: Default::default(),
            powered: Default::default(),
            events: Vec::new(),
            economies: std::collections::BTreeMap::new(),
            ai: None,
            buildings: Vec::new(),
            low_power_speeds: (Fix::from_raw(128), Fix::ONE),
            repairs: Default::default(),
            exploration: None,
            vehicle_turn_rates: None,
            reachable_ore: false,
            attack_move_ranges: None,
            stationary_guards: None,
            passing_fire: None,
            orders: None,
            garrisons: Default::default(),
            engineers: Default::default(),
            demolitions: Default::default(),
            transports: Default::default(),
            vehicle_transports: Default::default(),
            open_topped: Default::default(),
            bunkers: Default::default(),
        }
    }

    /// Attach the scenario terrain (static; fingerprinted into the hash).
    pub fn set_terrain(&mut self, terrain: TerrainGrid) {
        self.terrain = Some(terrain);
        self.replace_exploration_terrain();
    }

    pub fn terrain(&self) -> Option<&TerrainGrid> {
        self.terrain.as_ref()
    }

    /// Id the next spawned entity will get (setup code predicts ids
    /// for queued spawn commands).
    pub fn next_id_peek(&self) -> u32 {
        self.next_id
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// Units off the field that keep their identity until release or loss.
    pub fn contained_units(&self) -> impl Iterator<Item = &Unit> {
        self.garrisons
            .inside
            .values()
            .chain(self.transports.inside.values())
            .chain(self.support.inside.values())
            .flatten()
            .chain(self.parasite_units())
    }

    fn interrupt_unit(&mut self, id: u32) -> Option<&mut Unit> {
        let unit = self.interrupt_route(id)?;
        unit.drive_turn = None;
        unit.drive_leg = None;
        Some(unit)
    }

    fn order_move(&mut self, id: u32, to: (Fix, Fix)) {
        let clear_route = self.vehicle_turn_rates.is_some();
        if let Some(u) = self.interrupt_route(id).filter(|u| u.stance.is_none()) {
            u.burst = None;
            u.set_attack_target(None);
            u.attack_ground = None;
            u.guard = None;
            if clear_route && u.target != Some(to) {
                u.drive_leg = None;
                u.path.clear();
                u.blocked = 0;
            }
            u.target = Some(to);
            self.on_air_move_ordered(id);
            self.walls.ordered_hunters.remove(&id);
        }
    }

    /// Drop the unit's route and target where it is.
    fn halt(&mut self, id: u32) {
        if let Some(u) = self.interrupt_route(id) {
            u.drive_leg = None;
            u.hover_motion = None;
            u.cancel_salvo();
            u.set_attack_target(None);
            u.attack_ground = None;
            u.guard = None;
            u.target = None;
            u.path.clear();
            self.stop_air(id);
            self.walls.ordered_hunters.remove(&id);
        }
    }

    fn interrupt_route(&mut self, id: u32) -> Option<&mut Unit> {
        self.transports.cancel_unload(id);
        self.cancel_entry(id);
        self.forget_guard(id);
        let unit = self.units.iter_mut().find(|u| u.id == id)?;
        unit.pending_yard = None;
        unit.cancel_harvest();
        Some(unit)
    }

    pub fn projectiles(&self) -> &[Projectile] {
        &self.projectiles
    }

    /// Advance one tick: apply commands (in order), then move units (in
    /// id order). Phase order is part of the determinism contract.
    pub fn step(&mut self, commands: &[Command]) {
        self.step_with_player_sight(commands, PlayerSight::Current);
    }

    /// Apply the scenario's sight policy even on ticks without new orders.
    pub fn step_with_player_sight(&mut self, commands: &[Command], sight: PlayerSight) {
        let legacy = self.rng.is_legacy();
        let first_event = self.events.len();
        self.force_shield_begin();
        self.powers_begin();
        for u in &mut self.units {
            if u.advance_stance() {
                let (id, deploying) = (u.id, false);
                self.events.push(Event::StanceChanged { id, deploying });
            }
        }
        let group_moves = self.group_moves(commands, sight);
        let mut limits_dirty = false;
        for cmd in commands {
            if !matches!(
                cmd,
                Command::Produce { .. }
                    | Command::HoldProduce { .. }
                    | Command::CancelProduce { .. }
            ) {
                limits_dirty = true;
            }
            if cmd.orders_unit().is_some_and(|id| self.is_deactivated(id)) {
                continue;
            }
            match *cmd {
                Command::Engineer {
                    id,
                    building,
                    action,
                } => self.order_engineer(id, building, action, sight),
                Command::EnterBuilding { id, building } => {
                    if !self.order_air_return(id, building)
                        && !self.order_support_entry(id, building)
                        && !self.order_bunker_entry(id, building)
                    {
                        self.order_entry(id, building);
                    }
                }
                Command::Board { id, carrier } => self.order_boarding(id, carrier),
                Command::Unload { id } => self.unload(id),
                Command::Evacuate { building } => {
                    if self.bunker_occupant(building).is_some()
                        && self
                            .buildings
                            .iter()
                            .any(|b| b.id == building && self.can_evacuate_bunker(b))
                    {
                        self.evacuate_bunker(building, None);
                    } else if !self.support_occupants(building).is_empty()
                        && self.buildings.iter().any(|b| b.id == building && b.hp > 0)
                    {
                        self.evacuate_support(building);
                    } else if let Some(b) = self
                        .buildings
                        .iter()
                        .find(|b| b.id == building && self.can_evacuate(b))
                        .cloned()
                    {
                        self.evacuate(&b, garrison::Evacuation::ThroughOpening);
                    }
                }
                Command::Spawn {
                    kind,
                    x,
                    y,
                    loco,
                    speed,
                    hp,
                    armor,
                    weapon,
                } => {
                    let id = self.next_id;
                    self.next_id += 1;
                    self.units.push(Unit {
                        id,
                        kind,
                        x,
                        y,
                        target: None,
                        speed,
                        loco,
                        facing: 128,
                        path: std::collections::VecDeque::new(),
                        hp,
                        max_hp: hp,
                        armor,
                        weapon,
                        cooldown: 0,
                        experience: 0,
                        boosts: 0,
                        rack: None,
                        burst: None,
                        kept: None,
                        spin: None,
                        attack: None,
                        passing: None,
                        stationary_attack: false,
                        attack_ground: None,
                        guard: None,
                        shots: 0,
                        role: Role::Combat,
                        // Unassigned spawns are neutral until AssignOwner.
                        owner: OWNER_NEUTRAL,
                        cargo: 0,
                        bails: 0,
                        harvest: Harvest::Idle,
                        resume_ore: None,
                        refinery: None,
                        blocked: 0,
                        enslaver: None,
                        capacity: 0,
                        gather_ticks: 0,
                        stance: None,
                        pending_yard: None,
                        drive_turn: None,
                        drive_leg: None,
                        turret_aim: None,
                        landing: None,
                        exit_from: None,
                        rollout: None,
                        flight: None,
                        dive: None,
                        hover_motion: None,
                    });
                }
                Command::PlaceBuilding {
                    kind,
                    x,
                    y,
                    w,
                    h,
                    hp,
                    armor,
                    power,
                    owner,
                    role,
                } => {
                    let spec = BuildingSpec {
                        w,
                        h,
                        hp,
                        armor,
                        power,
                        role,
                        adjacent: 0,
                        base_normal: true,
                        free_unit: None,
                        slaves: None,
                        water_bound: false,
                    };
                    self.place_structure(kind, x, y, &spec, owner);
                }
                Command::PlaceMapBuilding {
                    kind,
                    x,
                    y,
                    mut spec,
                    health,
                    owner,
                } => {
                    let (hp, maximum) = initial_map_health(spec.hp, health);
                    spec.hp = maximum;
                    self.place_structure(kind, x, y, &spec, owner);
                    self.buildings.last_mut().unwrap().hp = hp;
                }
                Command::SetMapUnitFacing { id, facing } => {
                    if let Some(unit) = self.units.iter_mut().find(|u| u.id == id) {
                        unit.drive_turn = None;
                        unit.drive_leg = None;
                        unit.facing = facing;
                        unit.turret_aim = None;
                    }
                }
                Command::SetMapUnitHealth { id, health } => {
                    if let Some(unit) = self.units.iter_mut().find(|u| u.id == id) {
                        (unit.hp, unit.max_hp) = initial_map_health(unit.max_hp, health);
                    }
                }
                Command::SetPrimary { id } => self.set_primary(id),
                Command::SetRally { id, cell } => self.set_rally(id, Some(cell)),
                Command::PlaceProduced { kind, x, y } => {
                    self.place_produced(OWNER_PLAYER, kind, x, y);
                }
                Command::SetStance { id, stance } => self.set_stance(id, stance),
                Command::Deploy {
                    id,
                    vehicle_kind,
                    building_kind,
                    building,
                } => self.deploy(OWNER_PLAYER, id, vehicle_kind, building_kind, building),
                Command::Undeploy {
                    id,
                    building_kind,
                    vehicle_kind,
                    vehicle,
                    destination,
                    packing_ticks,
                } => self.order_packing(
                    id,
                    building_kind,
                    vehicle_kind,
                    vehicle,
                    destination,
                    packing_ticks,
                ),
                Command::ArmSlaves { id, slaves } => self.arm_slaves(id, slaves),
                Command::Repair { id, spec } => self.set_repair(id, spec),
                Command::Sell { id, cost, percent } => self.sell_structure(id, cost, percent),
                Command::AssignOwner { id, owner } => {
                    let before = self.side_of(id);
                    if let Some(u) = self.interrupt_unit(id) {
                        u.owner = owner;
                        if before != Some(owner) {
                            u.stance = None;
                            self.lose_transport(id);
                        }
                    }
                    self.forget_refinery(id);
                    self.settle_mind(id);
                    // A plane that stays on its side keeps its dock.
                    if before != Some(owner) {
                        self.on_air_owner_changed(id);
                    }
                }
                Command::Destroy { id } => {
                    if let Some(u) = self.units.iter_mut().find(|u| u.id == id) {
                        u.hp = 0;
                    }
                    if let Some(b) = self.buildings.iter_mut().find(|b| b.id == id) {
                        b.hp = 0;
                    }
                    self.reap_dead();
                }
                Command::AssignRole { id, role } => {
                    if let Some(u) = self.interrupt_unit(id) {
                        u.role = role;
                        if role != Role::Combat {
                            u.stance = None;
                            self.lose_transport(id);
                        }
                    }
                    if role != Role::Refinery {
                        self.forget_refinery(id);
                    }
                }
                Command::Harvest { id } => self.order_harvest(id, None, sight),
                Command::HarvestAt { id, cell } => self.order_harvest(id, Some(cell), sight),
                Command::RepairVehicle { id, target } => {
                    if self.can_repair_vehicle(id, target) {
                        let host = self.interrupt_unit(id).unwrap();
                        garrison::stop_entry(host);
                        host.set_attack_target(Some(target));
                        host.attack_ground = None;
                        host.guard = None;
                    }
                }
                Command::Attack { id, target } => {
                    if self.order_charge(id, target) {
                        continue;
                    }
                    if self.bunker_of(id) == Some(target) {
                        continue;
                    }
                    if self.is_repair_carrier(id)
                        || self.ground_unit(id).is_some_and(|u| {
                            u.hp <= 0
                                || (u.flight.is_some() && !self.air_has_ammo(u))
                                || if u.stance.is_some() {
                                    !self.can_attack_target(u, target)
                                } else {
                                    !self.weapon_accepts(u, target, true)
                                        || self
                                            .target_info(target)
                                            .is_some_and(|t| self.rejects_target(u, t))
                                }
                        })
                    {
                        continue;
                    }
                    if let Some(u) = self.interrupt_route(id) {
                        u.drive_turn = None;
                        if u.attack != Some(target) {
                            u.drive_leg = None;
                            u.burst = None;
                        }
                        u.set_attack_target(Some(target));
                        u.attack_ground = None;
                        u.guard = None;
                        let kind = u.kind;
                        if self.walls_stop_shots() && self.hunts(kind) {
                            self.walls.ordered_hunters.insert(id);
                        }
                        self.on_air_attack_ordered(id);
                    } else if self.can_order_defence_attack(id, target) {
                        self.defences.order(id, target);
                    } else if self.can_order_garrison_attack(id, target) {
                        self.garrisons.volleys.entry(id).or_default().target = Some(target);
                    }
                }
                Command::AttackGround { id, x, y } => {
                    if !self
                        .ground_unit(id)
                        .is_some_and(|u| self.can_attack_ground(u, (x, y)))
                    {
                        continue;
                    }
                    if let Some(u) = self.interrupt_route(id) {
                        u.drive_turn = None;
                        if u.attack_ground != Some((x, y)) {
                            u.drive_leg = None;
                            u.cancel_salvo();
                        }
                        u.set_attack_target(None);
                        u.attack_ground = Some((x, y));
                        u.guard = None;
                        self.on_air_attack_ordered(id);
                        self.walls.ordered_hunters.remove(&id);
                    }
                }
                Command::AttackMove { id, x, y } => {
                    if self
                        .ground_unit(id)
                        .is_some_and(|u| u.hp <= 0 || self.prevents_attack_move(u.kind))
                    {
                        continue;
                    }
                    if let Some(building) = self.bunker_of(id) {
                        let inside = self
                            .buildings
                            .iter()
                            .find(|b| b.id == building)
                            .is_some_and(|b| Self::point_in_building(b, (x, y)));
                        if inside {
                            if let Some(u) = self.interrupt_route(id) {
                                u.drive_turn = None;
                                u.drive_leg = None;
                                u.path.clear();
                                u.burst = None;
                                u.set_attack_target(None);
                                u.attack_ground = None;
                                u.guard = Some((x, y));
                                u.target = None;
                            }
                            continue;
                        }
                        if self.try_exit_bunker_towards(id, (x, y)) == Some(false) {
                            continue;
                        }
                    }
                    let field = self.uses_field_timing();
                    if let Some(u) = self.interrupt_route(id).filter(|u| u.stance.is_none()) {
                        u.drive_turn = None;
                        if u.target != Some((x, y)) {
                            u.drive_leg = None;
                        }
                        // Repeating the order must not undo a detour around
                        // another unit. A pursuit has its own route.
                        if !field
                            || u.guard != Some((x, y))
                            || u.target != u.guard
                            || u.attack.is_some()
                            || u.attack_ground.is_some()
                        {
                            u.path.clear();
                            if field {
                                u.blocked = 0;
                            }
                        }
                        u.burst = None;
                        u.set_attack_target(None);
                        u.attack_ground = None;
                        u.guard = Some((x, y));
                        u.target = Some((x, y));
                        self.walls.ordered_hunters.remove(&id);
                    }
                }
                Command::Stop { id } => {
                    // The carrier finishes releasing passengers and turning in place.
                    if self.transports.unloading.contains(&id)
                        || self.transports.exit_turns.contains(&id)
                    {
                        continue;
                    }
                    self.stop_garrison_attack(id);
                    self.stop_defence_attack(id);
                    self.set_rally(id, None);
                    if let Ok(i) = self.buildings.binary_search_by_key(&id, |b| b.id) {
                        self.buildings[i].packing = None;
                    }
                    if self.ground_unit(id).is_some_and(|u| u.hp <= 0) {
                        continue;
                    }
                    self.halt(id);
                }
                Command::Guard { id, post } => {
                    let post = post.map(|post| match post {
                        GuardPost::Place(x, y) => {
                            let (x, y) = group_moves.get(&(id, (x, y))).copied().unwrap_or((x, y));
                            GuardPost::Place(x, y)
                        }
                        object => object,
                    });
                    self.order_guard(id, post);
                }
                Command::Scatter { id } => self.scatter(id),
                Command::Cheer => self.cheer(),
                Command::Move { id, x, y } => {
                    if self.ground_unit(id).is_some_and(|u| u.hp <= 0) {
                        continue;
                    }
                    let (x, y) = group_moves.get(&(id, (x, y))).copied().unwrap_or((x, y));
                    if self.try_exit_bunker_towards(id, (x, y)) == Some(false) {
                        continue;
                    }
                    self.order_move(id, (x, y));
                }
                Command::Remove { id } => {
                    self.cancel_entry(id);
                    self.remove_bunkered_unit(id);
                    self.lose_transport(id);
                    self.forget_refinery(id);
                    self.forget_powered_unit(id);
                    self.walls.ordered_hunters.remove(&id);
                    self.units.retain(|u| u.id != id);
                }
                Command::FirePower { owner, power, x, y } => self.fire_power(owner, power, (x, y)),
                Command::DetonateBomb { id } => self.detonate_bomb(id),
                Command::FireForceShield { owner, x, y } => {
                    self.fire_force_shield(owner, (x, y));
                }
                Command::Produce { factory, kind, .. } => {
                    if limits_dirty {
                        self.build_limits.invalidate();
                        limits_dirty = false;
                    }
                    let air_room = factory != Factory::Aircraft
                        || !self.uses_air_rules()
                        || self.free_aircraft_docks(OWNER_PLAYER, kind) > 0;
                    if air_room
                        && self.can_queue_build_limit(
                            OWNER_PLAYER,
                            kind,
                            self.production_of(OWNER_PLAYER),
                            0,
                        )
                    {
                        let mut order = *cmd;
                        if let Command::Produce { factory, cost, .. } = &mut order {
                            *cost = self.support_cost(OWNER_PLAYER, *factory, *cost);
                        }
                        let economy = self.economies.entry(OWNER_PLAYER).or_default();
                        if let Some(event) = production::apply(&mut economy.production, order) {
                            self.events.push(event);
                        }
                    }
                }
                Command::HoldProduce { .. } | Command::CancelProduce { .. } => {
                    let economy = self.economies.entry(OWNER_PLAYER).or_default();
                    if let Some(event) = production::apply(&mut economy.production, *cmd) {
                        if let Event::ProductionCancelled { refund } = event {
                            self.refund(OWNER_PLAYER, refund);
                        }
                        self.events.push(event);
                    }
                }
            }
        }
        self.finish_packing();
        // Commands apply first, so losing a factory stops AI production this tick.
        if let Some(mut ai) = self.ai.take() {
            ai.step(self);
            self.ai = Some(ai);
        }
        let turrets = self.turret_headings();
        self.advance_yard_turns();
        let first_new_id = self.next_id;
        self.production_phase();
        self.air_phase();
        self.service_phase();
        self.cash_phase();
        self.recovery_phase();
        self.rank_heal_phase();
        self.slave_phase();
        if let Some(mut grid) = self.terrain.take() {
            self.harvest_phase(&mut grid);
            self.terrain = Some(grid);
        }
        self.guard_phase(sight);
        // Idle armed units defend themselves: an idle combat unit (no
        // order of any kind) engages the nearest hostile in weapon range.
        // Only kinds that may approach follow enemies outside weapon range.
        for i in 0..self.units.len() {
            self.clear_invalid_target(i);
            let u = &self.units[i];
            if u.hp <= 0
                || u.role != Role::Combat
                || self.is_deactivated(u.id)
                || u.deploying()
                || u.steering()
                || self.transports.unloading.contains(&u.id)
                || self.transports.exit_turns.contains(&u.id)
                || u.walking_out()
                || u.guard.is_some()
                || u.attack.is_some()
                || u.attack_ground.is_some()
                || u.target.is_some()
                || !self.can_passive_acquire(u)
                || self.air_prevents_passive(u)
                || self.guards(u.id)
            {
                continue;
            }
            if let Some(id) = self.nearest_hostile_in_range(i) {
                let stationary = self.guard_holds_position(u);
                let uid = self.units[i].id;
                self.units[i].attack = Some(id);
                self.walls.ordered_hunters.remove(&uid);
                self.units[i].stationary_attack = stationary;
            }
        }
        // Attack-move: engage the nearest hostile in weapon range, else
        // keep (or resume) moving to the guarded destination.
        for i in 0..self.units.len() {
            if self.units[i].walking_out() || self.is_deactivated(self.units[i].id) {
                continue;
            }
            let Some(dest) = self.units[i].guard else {
                continue;
            };
            if self.units[i].attack.is_some() {
                continue;
            }
            let hostile = self
                .can_passive_acquire(&self.units[i])
                .then(|| self.nearest_hostile_in_range(i))
                .flatten();
            let uid = self.units[i].id;
            let stationary = self.guard_holds_position(&self.units[i]);
            let u = &mut self.units[i];
            if let Some(id) = hostile {
                u.attack = Some(id);
                u.stationary_attack = stationary;
                u.target = None;
                u.path.clear();
                self.walls.ordered_hunters.remove(&uid);
            } else if u.target.is_none() {
                // Arrived, or as close as the crowd/terrain allows.
                let near = Fix::from_int(GUARD_ARRIVE_CELLS);
                if dist2(dest.0 - u.x, dest.1 - u.y)
                    <= i64::from(near.raw()) * i64::from(near.raw())
                {
                    u.guard = None;
                } else {
                    u.target = Some(dest);
                }
            }
        }
        // Attackers close to range; in-range attackers hold position.
        for i in 0..self.units.len() {
            if self.units[i].hp <= 0
                || self.units[i].walking_out()
                || self.is_deactivated(self.units[i].id)
                || !self.air_can_pursue(&self.units[i])
            {
                continue;
            }
            if let Some(pos) = self.units[i].attack_ground {
                let Some((gw, min_range, in_range)) = self.ground_reach_limits(&self.units[i], pos)
                else {
                    self.units[i].abandon_target();
                    continue;
                };
                let blocked = self.wall_blocks_aim(&self.units[i], pos, false, gw);
                if self.units[i].flight.is_some() {
                    // Fixed-wing aircraft never hold position or snap facing to fire.
                    self.units[i].target = Some(pos);
                } else if in_range && !blocked {
                    let (dx, dy) = (pos.0 - self.units[i].x, pos.1 - self.units[i].y);
                    let turret = self.has_turret(&self.units[i]);
                    let turning = self.vehicle_gun_step(&self.units[i]).is_some();
                    self.units[i].path.clear();
                    let u = &mut self.units[i];
                    u.target = None;
                    u.drive_turn = None;
                    if turning || (dx, dy) == (Fix::ZERO, Fix::ZERO) {
                        // Turns after movement, or already standing on the point.
                    } else if turret {
                        u.aim_turret(dx, dy);
                    } else {
                        u.facing = native::facing(dx.raw(), dy.raw());
                    }
                } else if self.units[i].stance.is_some() {
                    self.units[i].attack_ground = None;
                } else {
                    self.pursue_firing_stand(i, pos, min_range, gw, blocked);
                }
                continue;
            }
            let Some(enemy) = self.units[i].attack else {
                continue;
            };
            let Some((mode, w)) = self.armament(&self.units[i]) else {
                continue;
            };
            if mode.is_some() && w.damage < 0 && !self.can_repair_vehicle(self.units[i].id, enemy) {
                self.end_repair(i);
                continue;
            }
            let Some(target) = self.target_info(enemy) else {
                continue;
            };
            let u = &self.units[i];
            if self.rejects_target(u, target) {
                self.units[i].abandon_target();
                continue;
            }
            let (ex, ey, near, min_range, aim_w, blocked) = if self.holds_charge(u, enemy) {
                // The assault weapon reaches less far than the main gun,
                // so go on until it can touch the coil.
                let aim_w = self.overpower.assault(u.kind).unwrap_or(w);
                let aim_pos = self
                    .buildings
                    .iter()
                    .find(|b| b.id == enemy)
                    .map_or(target.pos, |b| blast::nearest_cell(b, (u.x, u.y)));
                let blocked = self.wall_blocks_aim(u, aim_pos, false, aim_w);
                let (ex, ey) = if blocked { aim_pos } else { target.pos };
                (
                    ex,
                    ey,
                    self.charge_shot(u, enemy).is_some(),
                    0,
                    aim_w,
                    blocked,
                )
            } else if let Some((ax, ay, in_range)) = self.suicide_building_reach(u, mode, &w, enemy)
            {
                let blocked = self.wall_blocks_aim(u, (ax, ay), false, w);
                (ax, ay, in_range && !blocked, 0, w, blocked)
            } else {
                let reach = self.targeting(u, mode, &w)(target.pos, target.class);
                let (in_range, min_range, aim_w, blocked) = match reach {
                    Some(r) => {
                        let b = self.wall_blocks_aim(u, target.pos, target.class.air, *r.weapon);
                        (r.in_range && !b, r.min_range, *r.weapon, b)
                    }
                    None => (false, 0, w, false),
                };
                (
                    target.pos.0,
                    target.pos.1,
                    in_range,
                    min_range,
                    aim_w,
                    blocked,
                )
            };
            let (dx, dy) = (ex - self.units[i].x, ey - self.units[i].y);
            if self.units[i].flight.is_some() {
                // Fixed-wing aircraft never hold position or snap facing to fire.
                self.units[i].target = Some((ex, ey));
            } else if near {
                let turret = self.has_turret(&self.units[i]);
                let turning = self.vehicle_gun_step(&self.units[i]).is_some();
                self.units[i].path.clear();
                let u = &mut self.units[i];
                u.target = None;
                u.drive_turn = None;
                if turning {
                    // It turns after the movement phase.
                } else if turret {
                    u.aim_turret(dx, dy);
                } else {
                    u.facing = if legacy {
                        native::legacy_facing(dx, dy)
                    } else {
                        native::facing(dx.raw(), dy.raw())
                    };
                }
            } else if self.units[i].stance.is_some() {
                self.units[i].set_attack_target(None);
            } else if self.is_bunkered(self.units[i].id) {
                let u = &mut self.units[i];
                u.target = None;
                u.path.clear();
                u.drive_turn = None;
                u.drive_leg = None;
            } else {
                self.pursue_firing_stand(i, (ex, ey), min_range, aim_w, blocked);
            }
        }
        // Lend the grid to movement and restore it before passenger placement.
        let terrain = self.terrain.take();
        self.movement_phase(terrain.as_ref(), first_new_id, legacy);
        self.terrain = terrain;
        self.crate_phase();
        self.clear_flattened_walls();
        self.release_passengers();
        self.admit_infantry();
        self.admit_support();
        self.service_docks();
        self.admit_passengers();
        self.admit_bunkers();
        self.resolve_engineers(sight);
        self.resolve_planters();
        self.choose_passing_targets();
        self.aim_vehicles(&turrets);
        let mut split_budget = Self::split_budget();
        self.fire_phase(&mut split_budget);
        self.parasite_bites();
        self.projectile_phase(&mut split_budget);
        self.wave_phase();
        self.evacuate_damaged_garrisons();
        self.mind_overload_phase();
        self.resolve_death_explosions();
        self.radiation_phase();
        self.mind_release_phase();
        self.force_shield_phase();
        self.powers_phase();
        self.demolition_phase();
        self.sync_powered_units();
        self.settle_parasites();
        self.settle_bunkers();
        self.settle_docks();
        self.settle_transports();
        self.scatter_from_hits(first_event);
        self.settle_guards();
        self.refresh_exploration();
        self.forget_dropped_targets();
        self.tick += 1;
        self.dive_phase();
        self.build_limits.invalidate();
        self.forget_gone();
    }

    /// Move in ID order, following A* waypoints when terrain is available.
    fn movement_phase(&mut self, terrain: Option<&TerrainGrid>, first_new_id: u32, legacy: bool) {
        let mut routes = terrain.map(path::MoveRoutes::new);
        let mut i = 0;
        while let Some(u) = self.units.get(i) {
            let (id, from, seen) = (u.id, (u.x, u.y), self.events.len());
            if !self.is_bunkered(id)
                && !self.is_deactivated(id)
                && (id < first_new_id || !u.walking_out())
            {
                self.move_unit(i, routes.as_mut(), terrain, legacy);
            }
            let moved = (self.units[i].x, self.units[i].y) != from;
            if moved && self.can_crush(&self.units[i]) {
                self.crush_underneath(i);
            }
            if moved {
                self.flatten_underneath(i);
            }
            // Remove the dead now. They cannot act later in this tick or
            // hold the tile against the next unit to move.
            let crushed = |e: &Event| matches!(e, Event::Crushed { .. });
            if self.events[seen..].iter().any(crushed) {
                self.reap_dead_with(&[], terrain);
                i = self.units.partition_point(|u| u.id <= id);
            } else {
                i += 1;
            }
        }
    }

    fn move_unit(
        &mut self,
        i: usize,
        routes: Option<&mut path::MoveRoutes<'_>>,
        terrain: Option<&TerrainGrid>,
        legacy: bool,
    ) {
        if self.units[i].flight.is_some() {
            self.move_air_unit(i, terrain);
            return;
        }
        let leg = self.units[i].drive_leg.take();
        if let Some(landing) = self.units[i].landing {
            // Units keep their reserved landing until their first
            // outdoor step is complete, even when Stop clears the route.
            self.walk_out(i, landing, terrain);
            return;
        }
        // A vehicle on a repair dock moves only by driving on or off it.
        if self.docked_at(self.units[i].id).is_some() {
            return;
        }
        // Finish the current heading even if Stop has cleared the route.
        // A replacement route can travel on that heading this tick,
        // but must wait for the next tick to turn again.
        if self.units[i].steering() || self.units[i].target.is_some() {
            self.units[i].turret_aim = None;
        }
        let drive = if let Some(goal) = self.units[i].drive_turn {
            let (rate, _) = self.drive_step(i);
            if !self.units[i].turn_towards(goal, rate) {
                return;
            }
            self.units[i].drive_turn = None;
            movement::Drive::Turned
        } else {
            leg.map_or(movement::Drive::Start, movement::Drive::Continue)
        };
        let Some((tx, ty)) = self.units[i].target else {
            self.units[i].hover_motion = None;
            return;
        };
        match routes {
            Some(routes) => self.move_on_grid(i, routes, tx, ty, drive),
            None => {
                let (rate, mut speed) = self.drive_step(i);
                if !legacy && !self.align_for_drive(i, (tx, ty), rate, drive) {
                    self.units[i].hover_motion = None;
                    return;
                }
                if self.units[i].loco == terrain::Loco::Hover {
                    let heading = self.units[i].facing;
                    let rem_dist = native::lepton_distance(
                        (tx - self.units[i].x).raw(),
                        (ty - self.units[i].y).raw(),
                    );
                    speed = self.hover_step_budget(i, speed, heading, rem_dist);
                }
                let field = self.uses_field_timing();
                let u = &mut self.units[i];
                let approach = if legacy {
                    native::legacy_approach
                } else {
                    native::approach
                };
                let (nx, ny) = approach(u.x, u.y, tx, ty, speed);
                u.x = nx;
                u.y = ny;
                if u.x == tx && u.y == ty {
                    u.target = None;
                    u.hover_motion = None;
                } else if !legacy && field && rate != 0 {
                    u.keep_course((tx, ty));
                }
            }
        }
    }

    /// Nearest hostile (other non-neutral owner) unit or building within
    /// unit `i`'s weapon range; ties go to the first in id order.
    /// Neutral and unarmed units never acquire.
    fn nearest_hostile_in_range(&self, i: usize) -> Option<u32> {
        self.nearest_hostile(i, None)
    }

    /// The same for a guard, which also sees what is out of range and inside
    /// the area that it watches.
    fn nearest_hostile(&self, i: usize, watch: Option<&orders::Watch>) -> Option<u32> {
        let me = &self.units[i];
        if me.owner == OWNER_NEUTRAL || self.mind_is_full(me) {
            return None;
        }
        let (mode, w) = self.armament(me).filter(|(_, w)| w.damage > 0)?;
        let legacy = self.rng.is_legacy();
        let reach = self.targeting(me, mode, &w);
        let mut best: Option<(i64, u32)> = None;
        let hostile = |owner| owner != me.owner && owner != OWNER_NEUTRAL;
        let naval = self.naval.limits(me.kind);
        let hunting = self.hunting_reach(me.kind);
        let stationary = self.guard_holds_position(me);
        let limited_attack_move = self.uses_attack_move_ranges() && me.guard.is_some();
        let routes = watch.map(|w| self.player_routes(w.sight));
        let mut consider =
            |id: u32, kind: u16, x: Fix, y: Fix, air: bool, known: &dyn Fn() -> bool| {
                let class = match naval.filter(|_| !air) {
                    Some(_) => self.target_class(kind, (x, y)),
                    None => naval::TargetClass::only(air),
                };
                if naval.is_some_and(|n| n.waits_for_order(class)) {
                    return;
                }
                let (dx, dy) = (x - me.x, y - me.y);
                let Some(found) = reach((x, y), class) else {
                    return;
                };
                let near = if stationary {
                    found.in_range
                } else if limited_attack_move {
                    self.in_attack_move_range(me, &found, (dx, dy))
                } else {
                    hunting.map_or(found.in_range, |scan| {
                        i64::from(native::lepton_distance(dx.raw(), dy.raw())) <= scan
                    })
                };
                let watched =
                    watch.is_some_and(|w| !stationary && !found.too_close && w.covers((x, y)));
                if !near && !watched {
                    return;
                }
                let d = if legacy {
                    dist2(dx, dy)
                } else {
                    i64::from(native::lepton_distance(dx.raw(), dy.raw()))
                };
                if best.is_none_or(|(bd, _)| d < bd)
                    && !self.wall_blocks_aim(me, (x, y), air, *found.weapon)
                    && self.weapon_accepts(me, id, false)
                    && (near || known())
                {
                    best = Some((d, id));
                }
            };
        for o in &self.units {
            if o.hp > 0 && hostile(o.owner) {
                let known = || {
                    (routes.as_ref()).is_some_and(|r| r.knows(o) && r.can_move_to(me.id, o.x, o.y))
                };
                consider(o.id, o.kind, o.x, o.y, o.is_airborne(), &known);
            }
        }
        for b in &self.buildings {
            if hostile(self.visible_controller(b, me.owner)) {
                let (bx, by) = b.centre();
                let known = || {
                    (watch.zip(routes.as_ref())).is_some_and(|(w, r)| {
                        w.sight.building(self, b) && r.can_move_to(me.id, bx, by)
                    })
                };
                consider(b.id, b.kind, bx, by, false, &known);
            }
        }
        best.map(|(_, id)| id)
    }

    /// The ore this gatherer heads for, `chosen` as long as it can be
    /// worked. With the reachable rule that means a way there is open too,
    /// on the real map for a player as well. Movement uses that map, so a
    /// gatherer sent by what its owner knows could stand still for good.
    fn ore_for(
        &mut self,
        grid: &mut TerrainGrid,
        i: usize,
        from: (u16, u16),
        chosen: (u16, u16),
    ) -> Option<(u16, u16, terrain::Overlay)> {
        let kept = (grid.cell(chosen.0, chosen.1).filter(|c| c.resource != 0))
            .map(|c| (chosen.0, chosen.1, c.overlay));
        if !self.reachable_ore {
            return kept.or_else(|| grid.nearest_resource(from));
        }
        // Route checks read the grid from its usual place.
        self.terrain = Some(std::mem::replace(grid, TerrainGrid::new(0, 0, 0, 0)));
        let (routes, unit) = (self.routes(), &self.units[i]);
        let open = |cell| routes.can_harvest_at(unit, cell);
        let ore = kept.filter(|&(x, y, _)| open((x, y))).or_else(|| {
            let grid = self.terrain.as_ref()?;
            grid.nearest_resource_where(from, open)
        });
        drop(routes);
        *grid = self.terrain.take().unwrap();
        ore
    }

    /// Harvester state machine (runs before movement): pick ore, drive,
    /// load bails, return to a refinery, unload into credits.
    fn harvest_phase(&mut self, grid: &mut TerrainGrid) {
        for i in 0..self.units.len() {
            if self.units[i].hp <= 0
                || self.units[i].role != Role::Harvester
                || self.units[i].walking_out()
            {
                continue;
            }
            let cell = (
                self.units[i].x.to_int_floor().max(0) as u16,
                self.units[i].y.to_int_floor().max(0) as u16,
            );
            match self.units[i].harvest {
                Harvest::Idle => {}
                Harvest::Waiting(left) => {
                    self.units[i].harvest = if left > 1 {
                        Harvest::Waiting(left - 1)
                    } else if self.steps_aside(i) {
                        Harvest::Waiting(1)
                    } else {
                        Harvest::ToOre(u16::MAX, u16::MAX)
                    };
                }
                Harvest::ToOre(tx, ty) => {
                    match self.ore_for(grid, i, cell, (tx, ty)) {
                        Some((ox, oy, _)) => {
                            if (ox, oy) != (tx, ty) {
                                garrison::stop_entry(&mut self.units[i]);
                            }
                            self.units[i].harvest = Harvest::ToOre(ox, oy);
                            if (ox, oy) == cell {
                                self.units[i].harvest = Harvest::Loading(self.gather_interval(i));
                                self.units[i].target = None;
                                self.units[i].path.clear();
                            } else {
                                self.units[i].target = Some((
                                    Fix::from_int(i32::from(ox)) + Fix::from_raw(128),
                                    Fix::from_int(i32::from(oy)) + Fix::from_raw(128),
                                ));
                            }
                        }
                        None => {
                            // An exhausted deposit must not leave a route to empty ground.
                            garrison::stop_entry(&mut self.units[i]);
                            let mut dock = None;
                            if self.units[i].bails > 0 {
                                self.units[i].refinery = None;
                                dock = self.choose_dock(i);
                            }
                            if let Some(rc) = dock {
                                self.units[i].harvest = Harvest::ToRefinery(rc.0, rc.1);
                            } else {
                                self.units[i].finish_harvest();
                                if self.reachable_ore {
                                    self.units[i].harvest =
                                        Harvest::Waiting(harvest::ORE_WAIT_TICKS);
                                }
                            }
                        }
                    }
                }
                Harvest::Loading(mut left) => {
                    if left > 0 {
                        left -= 1;
                        self.units[i].harvest = Harvest::Loading(left);
                    } else if let Some(kind) = grid.take_bail(cell.0, cell.1) {
                        self.units[i].bails += 1;
                        self.units[i].cargo += match kind {
                            terrain::Overlay::Gem => BAIL_GEM,
                            _ => BAIL_ORE,
                        };
                        if self.units[i].bails >= self.carry_limit(i) {
                            self.units[i].refinery = None;
                            if let Some(rc) = self.choose_dock(i) {
                                self.units[i].harvest = Harvest::ToRefinery(rc.0, rc.1);
                            } else {
                                self.units[i].finish_harvest();
                            }
                        } else {
                            self.units[i].harvest = Harvest::Loading(self.gather_interval(i));
                        }
                    } else {
                        self.units[i].harvest = Harvest::ToOre(u16::MAX, u16::MAX);
                    }
                }
                Harvest::ToRefinery(rx, ry) => {
                    let prev_refinery = self.units[i].refinery;
                    let Some(rcell) = self.choose_dock(i) else {
                        self.units[i].refinery = None;
                        self.units[i].target = None;
                        self.units[i].path.clear();
                        continue;
                    };
                    let switched = self.units[i].refinery != prev_refinery;
                    if rcell != (rx, ry) || switched {
                        self.units[i].harvest = Harvest::ToRefinery(rcell.0, rcell.1);
                        self.units[i].path.clear();
                        if switched {
                            self.units[i].blocked = 0;
                        }
                    }
                    if self.at_dock(i, cell) {
                        self.units[i].harvest = Harvest::Unloading(UNLOAD_TICKS);
                        self.units[i].target = None;
                        self.units[i].path.clear();
                    } else if self.vehicle_turn_rates.is_some() {
                        self.route_to_dock(i, grid, cell, rcell);
                    } else {
                        self.units[i].target = Some((
                            Fix::from_int(i32::from(rcell.0)) + Fix::from_raw(128),
                            Fix::from_int(i32::from(rcell.1)) + Fix::from_raw(128),
                        ));
                    }
                }
                Harvest::Unloading(mut left) => {
                    // Losing the refinery or moving away retains the cargo.
                    // Resume the approach and restart unloading at a live host.
                    if !self.at_dock(i, cell) {
                        self.units[i].refinery = None;
                        self.units[i].harvest = Harvest::ToRefinery(u16::MAX, u16::MAX);
                        continue;
                    }
                    if left > 0 {
                        left -= 1;
                        self.units[i].harvest = Harvest::Unloading(left);
                    } else {
                        let owner = self.units[i].owner;
                        let value = self.ore_value(owner, self.units[i].cargo);
                        self.earn(owner, value);
                        self.count_bails(owner, self.units[i].bails);
                        self.units[i].cargo = 0;
                        self.units[i].bails = 0;
                        self.units[i].refinery = None;
                        self.events.push(Event::Unloaded {
                            id: self.units[i].id,
                            value,
                            total: self.credits_of(owner),
                        });
                        let (x, y) = self.units[i]
                            .resume_ore
                            .take()
                            .unwrap_or((u16::MAX, u16::MAX));
                        self.units[i].harvest = Harvest::ToOre(x, y);
                    }
                }
            }
        }
    }

    fn arm_slaves(&mut self, id: u32, slaves: SlaveSpec) {
        if !slaves.sane() {
            return;
        }
        let Some(building) = self.buildings.iter_mut().find(|b| b.id == id && b.hp > 0) else {
            return;
        };
        if building.slaves.is_some() {
            return;
        }
        building.slaves = Some(SlaveMiner {
            spec: slaves,
            reload_left: 0,
            dead: 0,
            regen_left: 0,
        });
    }

    fn note_slave_death(&mut self, master: u32) {
        let Some(state) = self
            .buildings
            .iter_mut()
            .find(|b| b.id == master)
            .and_then(|b| b.slaves.as_mut())
        else {
            return;
        };
        if state.dead >= state.spec.count {
            return;
        }
        if state.dead == 0 {
            state.regen_left = state.spec.regen;
        }
        state.dead += 1;
    }

    /// Release one slave at a time, replace losses after `SlaveRegenRate`,
    /// and keep at most `SlavesNumber` in the field.
    fn slave_phase(&mut self) {
        let masters: Vec<u32> = self
            .buildings
            .iter()
            .filter(|b| b.hp > 0 && b.slaves.is_some())
            .map(|b| b.id)
            .collect();
        for id in masters {
            self.advance_slaves(id);
        }
    }

    fn advance_slaves(&mut self, id: u32) {
        let Some(index) = self.buildings.iter().position(|b| b.id == id) else {
            return;
        };
        let Some(state) = self.buildings[index].slaves.as_mut() else {
            return;
        };
        if state.dead > 0 {
            if state.regen_left > 0 {
                state.regen_left -= 1;
            }
            if state.regen_left == 0 {
                state.dead -= 1;
                if state.dead > 0 {
                    state.regen_left = state.spec.regen;
                }
            }
        }
        let spec = state.spec;
        let dead = state.dead;
        let reload_left = state.reload_left;
        let alive = self
            .units
            .iter()
            .filter(|u| u.hp > 0 && u.enslaver == Some(id))
            .count();
        let slots = usize::from(spec.count)
            .saturating_sub(alive)
            .saturating_sub(usize::from(dead));
        if slots == 0 {
            return;
        }
        if reload_left > 0 {
            self.buildings[index].slaves.as_mut().unwrap().reload_left = reload_left - 1;
            if reload_left > 1 {
                return;
            }
        }
        let building = &self.buildings[index];
        let owner = building.owner;
        let cell = building.cell;
        let size = building.size;
        let Some(exit) = self.exit_cell(spec.unit.loco, cell, size) else {
            return;
        };
        let uid = self.spawn_owned(spec.kind, &spec.unit, exit, owner);
        if let Some(unit) = self.units.iter_mut().find(|u| u.id == uid) {
            unit.enslaver = Some(id);
            unit.capacity = spec.capacity;
            unit.gather_ticks = spec.gather_ticks;
        }
        if let Some(state) = self.buildings[index].slaves.as_mut() {
            state.reload_left = spec.reload;
        }
    }

    fn carry_limit(&self, index: usize) -> u8 {
        let capacity = self.units[index].capacity;
        if capacity == 0 {
            HARVESTER_CAPACITY
        } else {
            capacity
        }
    }

    fn gather_interval(&self, index: usize) -> u32 {
        let ticks = self.units[index].gather_ticks;
        if ticks == 0 {
            HARVEST_TICKS
        } else {
            ticks
        }
    }

    fn building_cell(origin: (u16, u16), size: (u16, u16)) -> (u16, u16) {
        let cx = Fix::from_int(i32::from(origin.0)) + Fix::from_raw(i32::from(size.0) * 128);
        let cy = Fix::from_int(i32::from(origin.1)) + Fix::from_raw(i32::from(size.1) * 128);
        (
            cx.to_int_floor().max(0) as u16,
            cy.to_int_floor().max(0) as u16,
        )
    }

    pub(crate) fn live_refinery(&self, owner: u8, id: u32) -> Option<((u16, u16), (u16, u16))> {
        if let Some(b) = self
            .buildings
            .iter()
            .find(|b| b.id == id && b.owner == owner && b.role == Role::Refinery && b.hp > 0)
        {
            return Some((b.cell, b.size));
        }
        self.units
            .iter()
            .find(|u| u.id == id && u.owner == owner && u.role == Role::Refinery && u.hp > 0)
            .map(|u| {
                (
                    (
                        u.x.to_int_floor().max(0) as u16,
                        u.y.to_int_floor().max(0) as u16,
                    ),
                    (1, 1),
                )
            })
    }

    /// Nearest live owned refinery to this unit; ties go to the lower id.
    fn nearest_refinery(&self, index: usize) -> Option<(u32, (u16, u16))> {
        let unit = &self.units[index];
        if let Some(b) = self
            .buildings
            .iter()
            .filter(|b| b.owner == unit.owner && b.role == Role::Refinery && b.hp > 0)
            .min_by_key(|b| {
                let (bx, by) = b.centre();
                (dist2(bx - unit.x, by - unit.y), b.id)
            })
        {
            return Some((b.id, Self::building_cell(b.cell, b.size)));
        }
        self.units
            .iter()
            .filter(|u| u.owner == unit.owner && u.role == Role::Refinery && u.hp > 0)
            .min_by_key(|u| (dist2(u.x - unit.x, u.y - unit.y), u.id))
            .map(|u| {
                (
                    u.id,
                    (
                        u.x.to_int_floor().max(0) as u16,
                        u.y.to_int_floor().max(0) as u16,
                    ),
                )
            })
    }

    /// Keep a live owned choice, or pick the nearest refinery when needed.
    fn choose_dock(&mut self, index: usize) -> Option<(u16, u16)> {
        if self.units[index].enslaver.is_some() || !self.uses_nearest_refinery() {
            return self.dock_cell(index);
        }
        let owner = self.units[index].owner;
        if let Some(id) = self.units[index].refinery {
            if let Some((origin, size)) = self.live_refinery(owner, id) {
                return Some(Self::building_cell(origin, size));
            }
            self.units[index].refinery = None;
        }
        let (id, cell) = self.nearest_refinery(index)?;
        self.units[index].refinery = Some(id);
        Some(cell)
    }

    /// A river or a wall can cut off the chosen refinery. Change to the
    /// nearest one with a route. Units in the way do not count, so a busy
    /// refinery keeps its queue.
    fn leave_cut_off_refinery(&mut self, i: usize, grid: &TerrainGrid, start: (u16, u16)) {
        let u = &self.units[i];
        let Some(chosen) = u.refinery else {
            return;
        };
        let mut hosts: Vec<_> = self
            .buildings
            .iter()
            .filter(|b| b.owner == u.owner && b.role == Role::Refinery && b.hp > 0)
            .collect();
        hosts.sort_by_key(|b| {
            let (x, y) = b.centre();
            (b.id != chosen, dist2(x - u.x, y - u.y), b.id)
        });
        let open = hosts.iter().find(|b| {
            let dock = Self::building_cell(b.cell, b.size);
            grid.cell(dock.0, dock.1).is_some()
                && footprint_perimeter(b.cell, b.size)
                    .any(|p| grid.can_reach(self.mover(u), false, start, p))
        });
        if let Some(id) = open.map(|b| b.id).filter(|&id| id != chosen) {
            self.units[i].refinery = Some(id);
            self.units[i].blocked = 0;
        }
    }

    pub(crate) fn forget_refinery(&mut self, id: u32) {
        for unit in &mut self.units {
            if unit.refinery == Some(id) {
                unit.refinery = None;
            }
        }
    }

    /// Where this gatherer unloads. Slaves use their own structure.
    fn dock_cell(&self, index: usize) -> Option<(u16, u16)> {
        let unit = &self.units[index];
        if let Some(id) = unit.enslaver {
            let building = self
                .buildings
                .iter()
                .find(|b| b.id == id && b.owner == unit.owner && b.hp > 0)?;
            let (cx, cy) = building.centre();
            return Some((
                cx.to_int_floor().max(0) as u16,
                cy.to_int_floor().max(0) as u16,
            ));
        }
        self.refinery_cell(unit.owner)
    }

    fn route_to_dock(&mut self, i: usize, grid: &TerrainGrid, start: (u16, u16), dock: (u16, u16)) {
        let u = &self.units[i];
        let mover = self.mover(u);
        if u.path.back().is_none_or(|&cell| !self.at_dock(i, cell)) {
            if u.path.is_empty() && u.blocked != 0 {
                self.units[i].blocked -= 1;
                return;
            }
            let reachable = self.dock_bounds(i).is_some_and(|(origin, size)| {
                footprint_perimeter(origin, size).any(|p| grid.can_reach(mover, false, start, p))
            });
            let route = if reachable {
                let avoid = self.occupied_cells_except(i);
                path::find_path_until(grid.into(), mover, start, dock, &avoid, |cell| {
                    self.at_dock(i, cell)
                })
            } else {
                None
            };
            self.units[i].path = route.unwrap_or_default().into();
            // A surrounded refinery can make the search visit the whole map.
            if self.units[i].path.is_empty() {
                self.units[i].target = None;
                self.units[i].blocked = BLOCKED_REPLAN_TICKS - 1;
                self.leave_cut_off_refinery(i, grid, start);
                return;
            }
        }
        let u = &mut self.units[i];
        u.target = u.path.back().map(|&(x, y)| {
            (
                Fix::from_int(i32::from(x)) + Fix::from_raw(128),
                Fix::from_int(i32::from(y)) + Fix::from_raw(128),
            )
        });
    }

    fn dock_bounds(&self, index: usize) -> Option<((u16, u16), (u16, u16))> {
        let unit = &self.units[index];
        if let Some(id) = unit.enslaver {
            let building = self
                .buildings
                .iter()
                .find(|b| b.id == id && b.owner == unit.owner && b.hp > 0)?;
            return Some((building.cell, building.size));
        }
        if self.uses_nearest_refinery() {
            return self.live_refinery(unit.owner, unit.refinery?);
        }
        self.buildings
            .iter()
            .find(|b| b.owner == unit.owner && b.role == Role::Refinery)
            .map(|b| (b.cell, b.size))
            .or_else(|| self.refinery_cell(unit.owner).map(|c| (c, (1, 1))))
    }

    fn at_dock(&self, index: usize, cell: (u16, u16)) -> bool {
        let unit = &self.units[index];
        if let Some(id) = unit.enslaver {
            let Some(building) = self
                .buildings
                .iter()
                .find(|b| b.id == id && b.owner == unit.owner && b.hp > 0)
            else {
                return false;
            };
            return beside_footprint(building.cell, building.size, cell);
        }
        if self.uses_nearest_refinery() {
            let Some(id) = unit.refinery else {
                return false;
            };
            let Some((origin, size)) = self.live_refinery(unit.owner, id) else {
                return false;
            };
            return beside_footprint(origin, size, cell);
        }
        self.beside_refinery(unit.owner, cell)
    }

    /// Cell a harvester unloads at: a Refinery-role building's centre
    /// cell, else a Refinery-role unit's cell.
    fn refinery_cell(&self, owner: u8) -> Option<(u16, u16)> {
        if let Some(b) = self
            .buildings
            .iter()
            .find(|b| b.owner == owner && b.role == Role::Refinery)
        {
            let (cx, cy) = b.centre();
            return Some((
                cx.to_int_floor().max(0) as u16,
                cy.to_int_floor().max(0) as u16,
            ));
        }
        self.units
            .iter()
            .find(|u| u.owner == owner && u.role == Role::Refinery)
            .map(|u| {
                (
                    u.x.to_int_floor().max(0) as u16,
                    u.y.to_int_floor().max(0) as u16,
                )
            })
    }

    /// Exterior one-cell ring around the first owned refinery. A retail
    /// 4x3 footprint has no reachable cell within one of its centre.
    fn beside_refinery(&self, owner: u8, cell: (u16, u16)) -> bool {
        let bounds = self
            .buildings
            .iter()
            .find(|b| b.owner == owner && b.role == Role::Refinery)
            .map(|b| (b.cell, b.size))
            .or_else(|| self.refinery_cell(owner).map(|c| (c, (1, 1))));
        let Some(((x, y), (w, h))) = bounds else {
            return false;
        };
        beside_footprint((x, y), (w, h), cell)
    }

    /// Elapsed unloading ticks at this refinery, for presentation only.
    /// The first active harvester wins in stable id order.
    pub fn refinery_unloading(&self, id: u32) -> Option<u32> {
        let host = self
            .buildings
            .iter()
            .find(|b| b.role == Role::Refinery && b.id == id)?;
        let first = self
            .buildings
            .iter()
            .find(|b| b.owner == host.owner && b.role == Role::Refinery)?;
        self.units.iter().find_map(|u| {
            let Harvest::Unloading(left) = u.harvest else {
                return None;
            };
            if u.owner != host.owner {
                return None;
            }
            let cell = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
            let docked = if u.enslaver == Some(id) {
                beside_footprint(host.cell, host.size, cell)
            } else if u.enslaver.is_some() {
                false
            } else if self.uses_nearest_refinery() {
                u.refinery == Some(id) && beside_footprint(host.cell, host.size, cell)
            } else {
                first.id == id && self.beside_refinery(u.owner, cell)
            };
            docked.then_some(UNLOAD_TICKS.saturating_sub(left))
        })
    }

    fn fire_phase(&mut self, split_budget: &mut split::Budget) {
        let mut shots = Shots::default();
        let mut suicides = Vec::new();
        let mut leaps = Vec::new();
        for i in 0..self.units.len() {
            let pending = self.units[i].burst.take();
            let release = self.units[i].firing_slot();
            if pending.is_none() && release.is_none() {
                continue;
            }
            let u = &self.units[i];
            if u.hp <= 0 || u.walking_out() || self.is_deactivated(u.id) || !self.air_can_fire(u) {
                continue;
            }
            if let Some(base_w) = u.deployed_area_repeat() {
                if release.is_some() {
                    let w = self.armed(u, base_w);
                    self.events.push(Event::Fired {
                        follow_up: false,
                        secondary: true,
                        shooter: u.id,
                        target: u.id,
                        mode: None,
                        elite: false,
                    });
                    // It goes off in the cell of the soldier, who is not
                    // spared, and leaves its radiation there.
                    shots.instant.push(InstantHit {
                        origin: ShotOrigin {
                            shooter: u.id,
                            weapon: w.source,
                            damage: w.damage,
                        },
                        house: u.owner,
                        target: 0,
                        damage: 0,
                        blast: None,
                        impact_at: Some((u.x, u.y)),
                        own_blast: self.radiation.pulse(u.kind, w).map(|p| (p, None)),
                        boost: ShotBoost::None,
                        penetrates_bunker: false,
                    });
                    let u = &mut self.units[i];
                    u.shots += 1;
                    u.cooldown = w.rof_ticks;
                }
                continue;
            }
            if let Some((pos, (mode, secondary, base_w, slot, in_range))) = u
                .attack_ground
                .and_then(|pos| self.suicide_ground_reach(u, pos).map(|reach| (pos, reach)))
            {
                if !in_range || pending.is_some() || self.wall_blocks_aim(u, pos, false, base_w) {
                    continue;
                }
                let (dx, dy) = (pos.0 - u.x, pos.1 - u.y);
                if !self.vehicle_on_target(u, &base_w, (dx, dy)) {
                    continue;
                }
                if self.vehicle_gun_step(u).is_some() {
                    // Already turned.
                } else if self.has_turret(u) && (dx, dy) != (Fix::ZERO, Fix::ZERO) {
                    self.units[i].aim_turret(dx, dy);
                } else if !self.rng.is_legacy() && (dx, dy) != (Fix::ZERO, Fix::ZERO) {
                    let gun = &mut self.units[i];
                    gun.drive_turn = None;
                    gun.facing = native::facing(dx.raw(), dy.raw());
                }
                let u = &self.units[i];
                let w = self.armed(u, base_w);
                let elite = self.tables_for(u).elite;
                let own_blast = slot.profile(w, u.owner);
                self.events.push(Event::Fired {
                    follow_up: false,
                    secondary,
                    shooter: u.id,
                    target: 0,
                    mode,
                    elite,
                });
                shots.instant.push(InstantHit {
                    origin: ShotOrigin {
                        shooter: u.id,
                        weapon: w.source,
                        damage: w.damage,
                    },
                    house: u.owner,
                    target: 0,
                    damage: 0,
                    blast: None,
                    impact_at: Some(pos),
                    own_blast,
                    boost: ShotBoost::None,
                    penetrates_bunker: false,
                });
                let u = &mut self.units[i];
                u.drive_leg = None;
                u.kept = None;
                u.shots += 1;
                u.cooldown = w.rof_ticks;
                u.attack_ground = None;
                u.hp = 0;
                suicides.push(u.id);
                continue;
            }
            let Some(enemy_id) = u
                .firing_target()
                .or_else(|| self.passing_target(i, pending))
                .or_else(|| {
                    (u.passing).filter(|&id| pending.is_none_or(|next| next.target() == id))
                })
            else {
                continue;
            };
            let ground = u.attack_ground;
            // A trooper ordered at its own coil charges it and never hurts
            // it. The coil counts donors from the same order, so the shot
            // and the charge can never disagree.
            if self.holds_charge(u, enemy_id) {
                if release.is_some() {
                    if let Some(w) = self.charge_shot(u, enemy_id) {
                        // A rank shortens the reload. An elite keeps the
                        // ordinary assault weapon, so the event says so.
                        let w = self.veterancy.armed(u, w);
                        self.events.push(Event::Fired {
                            follow_up: false,
                            secondary: true,
                            shooter: u.id,
                            target: enemy_id,
                            mode: None,
                            elite: false,
                        });
                        let u = &mut self.units[i];
                        u.cooldown = w.rof_ticks;
                        u.shots += 1;
                    }
                }
                self.units[i].burst = pending;
                continue;
            }
            let Some((mode, w)) = self.armament(u) else {
                continue;
            };
            let repairing = mode.is_some() && w.damage < 0;
            if repairing && !self.can_repair_vehicle(u.id, enemy_id) {
                self.end_repair(i);
                continue;
            }
            let Some(TargetInfo {
                pos: (tx, ty),
                armor: earmor,
                class,
            }) = ground
                .map(|pos| self.ground_target_info(pos))
                .or_else(|| self.target_info(enemy_id))
            else {
                continue;
            };
            let suicide_bldg = self.suicide_building_reach(u, mode, &w, enemy_id);
            let (ex, ey, reach_mode, secondary, base_weapon, launcher) =
                if let Some((ax, ay, in_range)) = suicide_bldg {
                    if !in_range {
                        continue;
                    }
                    (ax, ay, mode, u.stance.is_some(), w, None)
                } else {
                    let Some(reach) = self.targeting(u, mode, &w)((tx, ty), class) else {
                        continue;
                    };
                    if !reach.in_range {
                        continue;
                    }
                    (
                        tx,
                        ty,
                        reach.mode,
                        reach.secondary,
                        *reach.weapon,
                        reach.launcher.copied(),
                    )
                };
            let mode = reach_mode;
            let target_air = ground.is_none() && class.air;
            if self.wall_blocks_aim(u, (ex, ey), target_air, base_weapon) {
                continue;
            }
            let stops_at_walls = u.loco != terrain::Loco::Fly
                && !target_air
                && self.weapon_subject_to_walls(base_weapon.source);
            let w = self.veterancy.armed(u, base_weapon);
            let tables = self.tables_for(u);
            let elite = tables.elite;
            let blast = tables.blast(u.kind, mode, secondary, w);
            let (w, bunkered) = self.bunkered_weapon(u.id, w);
            let (w, crated) = self.crates.armed(u, w);
            let boost = if bunkered {
                ShotBoost::Bunker
            } else {
                ShotBoost::None
            }
            .crated(crated);
            let penetrates =
                self.weapon_penetrates_bunker(u.kind, combat::slot(mode, secondary), elite);
            let penetrates = self.reaches_into_bunker(&w, enemy_id, penetrates);
            let impact_armor = self.effective_impact_armor(enemy_id, earmor, penetrates);
            let suicide_slot = self.suicide_slot(u, mode, secondary);
            let second = matches!(release, Some(launcher::Release::FollowUp));
            // A burst or a pair that has begun goes on, because the gun was
            // on the target when it did. Any other round waits for the gun.
            if pending.is_none()
                && !second
                && (!self.vehicle_on_target(u, &base_weapon, (ex - u.x, ey - u.y))
                    || !self.air_on_target(u, (ex - u.x, ey - u.y)))
            {
                continue;
            }
            let (alternate, next) =
                if launcher.is_none() && suicide_slot.is_none() && burst::travelling(w) {
                    let Some(round) = tables.bursts.round(
                        (u.kind, u.id),
                        combat::slot(mode, secondary),
                        enemy_id,
                        pending,
                    ) else {
                        continue;
                    };
                    round
                } else if pending.is_some() {
                    // Losing the passenger or switching to the missile rack
                    // cannot spend a round reserved for a different weapon.
                    continue;
                } else {
                    (second, None)
                };
            let gap = self.fleet.missile_gap();
            let rack = launcher.and_then(|l| Some(l.rack?.spaced(gap)));
            if (rack.is_some() && enemy_id == u.id)
                || (second && !rack.is_some_and(|r| r.paired()))
                || (rack.is_some() && !u.slot_ready(second))
            {
                continue;
            }
            // Both units may have moved since acquisition, including on
            // the step that first brings the target into range.
            let (dx, dy) = (ex - u.x, ey - u.y);
            if self.vehicle_gun_step(u).is_some() || u.flight.is_some() {
                // It has turned already, or turns on its own flight ROT clock.
            } else if self.has_turret(u) {
                self.units[i].aim_turret(dx, dy);
            } else if !self.rng.is_legacy() && (dx, dy) != (Fix::ZERO, Fix::ZERO) {
                // A fixed gun aims with the hull. At point blank range
                // there is no new bearing, so keep the approach heading.
                let gun = &mut self.units[i];
                gun.drive_turn = None;
                gun.facing = native::facing(dx.raw(), dy.raw());
            }
            if !self.surface_to_fire(i, base_weapon.source) {
                self.units[i].burst = pending;
                continue;
            }
            let u = &self.units[i];
            self.events.push(Event::Fired {
                follow_up: alternate,
                secondary,
                shooter: u.id,
                target: enemy_id,
                mode,
                elite,
            });
            if repairing {
                let target = self.units.iter_mut().find(|u| u.id == enemy_id).unwrap();
                target.hp = target
                    .hp
                    .saturating_sub(w.damage_against(earmor))
                    .min(target.max_hp);
                if target.hp == target.max_hp {
                    self.end_repair(i);
                }
                self.cure(enemy_id);
            } else if self.takes_minds(u) {
                shots.minds.push((u.id, enemy_id));
                // One shot is the whole order.
                self.units[i].set_attack_target(None);
            } else if self.handles_bombs(u) {
                shots.bombs.push((u.id, enemy_id));
                self.units[i].set_attack_target(None);
            } else if let Some(slot) = suicide_slot {
                let damage = w.damage_against(impact_armor);
                let origin = ShotOrigin {
                    shooter: u.id,
                    weapon: w.source,
                    damage: w.damage,
                };
                if w.projectile_speed == Fix::ZERO {
                    shots.instant.push(InstantHit {
                        origin,
                        house: u.owner,
                        target: enemy_id,
                        damage,
                        blast: None,
                        impact_at: suicide_bldg.map(|(ax, ay, _)| (ax, ay)),
                        own_blast: slot.profile(w, u.owner),
                        boost,
                        penetrates_bunker: penetrates,
                    });
                } else {
                    shots.fire_with(
                        (u.id, u.owner),
                        (u.x, u.y),
                        w,
                        ShotTarget::Object(enemy_id, impact_armor),
                        launcher.map(|l| l.launch(u, second, elite)),
                        blast,
                        stops_at_walls,
                        boost,
                        penetrates,
                    );
                }
            } else if self.sonic.sings(w.source) {
                let target = if ground.is_some() { 0 } else { enemy_id };
                self.send_wave(i, base_weapon, target, (ex, ey));
            } else {
                let aimed =
                    ground.or_else(|| launcher.and_then(|_| self.launch_point(u.kind, enemy_id)));
                shots.fire_with(
                    (u.id, u.owner),
                    (u.x, u.y),
                    w,
                    aimed.map_or(
                        ShotTarget::Object(enemy_id, impact_armor),
                        ShotTarget::Ground,
                    ),
                    launcher.map(|l| l.launch(u, second, elite)),
                    blast,
                    stops_at_walls,
                    boost,
                    penetrates,
                );
                if mode.is_none() && !secondary && self.hunts(u.kind) {
                    leaps.push(u.id);
                }
            }
            let u = &mut self.units[i];
            // A shot can change the hull heading after the movement phase,
            // but not that of a vehicle that fires in passing.
            if u.passing.is_none() {
                u.drive_leg = None;
            }
            u.burst = next;
            u.kept = None;
            u.shots += 1;
            u.cooldown = w.rof_ticks;
            if let Some(spec) = rack {
                spec.release(u, enemy_id, second);
            }
            if suicide_slot.is_some() {
                u.hp = 0;
                suicides.push(u.id);
            } else if u.flight.is_some() {
                self.on_air_fired(i, Some((ex, ey)));
            }
        }
        for id in leaps {
            self.take_off(id);
        }
        self.turn_gattlings();
        self.defence_fire_phase(&mut shots);
        self.garrison_fire_phase(&mut shots);
        self.open_topped_fire_phase(&mut shots);
        for mut shot in shots.spawned {
            if !self.splits.splits(shot.origin) {
                shot.house = None;
            }
            self.projectiles.push(shot);
        }
        for hit in shots.instant {
            let seen = self.events.len();
            let origin = Some(hit.origin);
            let centre = if hit.target == 0 {
                if let Some((x, y)) = hit.impact_at {
                    self.events.push(Event::Impact {
                        target: 0,
                        x,
                        y,
                        origin,
                        flight_from: None,
                    });
                    if hit.blast.is_none() && hit.own_blast.is_none() {
                        self.hit_wall_at_point((x, y), origin, hit.origin.damage);
                    }
                }
                hit.impact_at
            } else {
                self.apply_impact_at_with(
                    hit.target,
                    hit.damage,
                    origin,
                    None,
                    hit.impact_at,
                    hit.penetrates_bunker,
                )
            };
            let actual = self.redirect_bunker_impact(hit.target, hit.penetrates_bunker);
            if let (Some((profile, skip_owner)), Some(pos)) = (hit.own_blast, centre) {
                let spares = |_, owner| skip_owner == Some(owner);
                self.apply_profile_filtered(profile, actual, pos, origin, spares);
            } else if let (Some(key), Some(pos)) = (hit.blast, centre) {
                self.apply_blast_boosted(
                    key,
                    actual,
                    pos,
                    origin,
                    hit.boost,
                    hit.penetrates_bunker,
                );
            }
            if let Some(pos) = centre {
                self.radiate_from_weapon(hit.origin.weapon, pos);
                self.apply_splits(
                    hit.origin.shooter,
                    hit.house,
                    hit.origin.weapon,
                    hit.target,
                    pos,
                    split_budget,
                );
            }
            self.credit_kills(seen, hit.origin.shooter);
        }
        self.area_stance_phase();
        self.reap_dead_with(&suicides, None);
        self.take_minds(shots.minds);
        self.handle_bombs(shots.bombs);
    }

    /// The homing step toward the current target position, also available after load.
    /// Missing targets have no direction and will be removed by the flight phase.
    pub fn projectile_motion(&self, p: &Projectile) -> Option<(Fix, Fix)> {
        let to = p.ground.or_else(|| {
            if self.is_leap(p) {
                self.target_pos(p.target)
            } else {
                self.projectile_target_pos(p.target)
            }
        })?;
        Some(self.projectile_motion_towards(p, to))
    }

    /// Predict a step using only the destination known to the viewer.
    /// Apply acceleration to a copy so redraws cannot advance the motor.
    pub fn projectile_motion_towards(&self, p: &Projectile, to: (Fix, Fix)) -> (Fix, Fix) {
        let mut sample = *p;
        self.advance_projectile(&mut sample, to);
        (sample.x - p.x, sample.y - p.y)
    }

    /// Both display prediction and actual movement use this single step.
    /// Waiting consumes launch time without emitting a movement event.
    fn advance_projectile(&self, p: &mut Projectile, to: (Fix, Fix)) -> bool {
        let from = (p.x, p.y);
        if let Some(launch) = &mut p.launch {
            if launch.remaining > 0 {
                launch.remaining -= 1;
                return false;
            }
            let launchers = self.tables(launch.kind, launch.elite).map(|t| t.launchers);
            if let Some(next) = launchers.and_then(|l| l.powered_step(launch, p.speed, from, to)) {
                (p.x, p.y) = next;
                return next == to;
            }
        }
        let next = native::approach(p.x, p.y, to.0, to.1, p.speed);
        (p.x, p.y) = if next != to && self.rng.is_legacy() {
            native::legacy_approach(p.x, p.y, to.0, to.1, p.speed)
        } else {
            next
        };
        next == to
    }

    fn resolve_projectile_hit(
        &mut self,
        p: Projectile,
        from: (Fix, Fix),
        split_budget: &mut split::Budget,
    ) {
        let seen = self.events.len();
        if self.is_leap(&p) {
            self.strike(&p, from);
            self.credit_kills(seen, p.shooter());
            return;
        }
        let centre = self.apply_impact_at_with(
            p.target,
            p.damage,
            p.origin,
            Some(from),
            p.ground,
            p.penetrates_bunker,
        );
        let actual = self.redirect_bunker_impact(p.target, p.penetrates_bunker);
        if let Some(key) = p.blast {
            self.apply_blast_boosted(
                key,
                actual,
                (p.x, p.y),
                p.origin,
                p.boost,
                p.penetrates_bunker,
            );
        } else if let Some((at, origin)) = p.ground.zip(p.origin) {
            self.hit_wall_at_point(at, p.origin, origin.damage);
        }
        if let Some(pos) = centre {
            self.radiate_from_weapon(p.origin.and_then(|o| o.weapon), pos);
        }
        if let (Some(pos), Some(house)) = (centre, p.house) {
            self.apply_splits(
                p.owner,
                house,
                p.origin.and_then(|o| o.weapon),
                p.target,
                pos,
                split_budget,
            );
        }
        self.credit_kills(seen, p.shooter());
    }

    fn projectile_phase(&mut self, split_budget: &mut split::Budget) {
        let mut hits = Vec::new();
        let mut alive: Vec<Projectile> = Vec::new();
        for mut p in std::mem::take(&mut self.projectiles) {
            let Some(target) = p.ground.or_else(|| {
                if self.is_leap(&p) {
                    self.target_pos(p.target)
                } else {
                    self.projectile_target_pos(p.target)
                }
            }) else {
                if self.is_leap(&p) {
                    self.drop_leap(&p);
                }
                continue;
            };
            let from = (p.x, p.y);
            let arrived = self.advance_projectile(&mut p, target);
            let to = (p.x, p.y);
            let wall_hit = (p.stops_at_walls && !self.walls.cells.is_empty())
                .then(|| self.first_wall_on_segment(from, to, p.ground.and_then(walls::point_cell)))
                .flatten();
            if let Some(wall_cell) = wall_hit {
                if self.is_leap(&p) {
                    self.abort_leap_at_wall(p.owner, from);
                    continue;
                }
                let hit_pos = garrison::centre(wall_cell);
                (p.x, p.y) = hit_pos;
                p.target = 0;
                p.ground = Some(hit_pos);
                p.damage = 0;
                if from != hit_pos {
                    self.events.push(Event::ProjectileMoved {
                        from,
                        to: hit_pos,
                        origin: p.origin,
                    });
                }
                // Apply wall-breaking hits immediately so a following shell on
                // the same tick flies through the breach instead of stopping.
                self.resolve_projectile_hit(p, from, split_budget);
                continue;
            }
            if arrived || from != to {
                self.events.push(Event::ProjectileMoved {
                    from,
                    to,
                    origin: p.origin,
                });
            }
            if arrived {
                if self.walls_stop_shots()
                    && !self.walls.cells.is_empty()
                    && (p.ground.is_some() || p.blast.is_some())
                {
                    self.resolve_projectile_hit(p, from, split_budget);
                } else {
                    hits.push((p, from));
                }
            } else {
                alive.push(p);
            }
        }
        self.projectiles = alive;
        for (p, from) in hits {
            self.resolve_projectile_hit(p, from, split_budget);
        }
        self.reap_dead();
    }

    fn apply_impact(
        &mut self,
        target: u32,
        damage: i64,
        origin: Option<ShotOrigin>,
        flight_from: Option<(Fix, Fix)>,
    ) -> Option<(Fix, Fix)> {
        self.apply_impact_at(target, damage, origin, flight_from, None)
    }

    fn apply_impact_at(
        &mut self,
        target: u32,
        damage: i64,
        origin: Option<ShotOrigin>,
        flight_from: Option<(Fix, Fix)>,
        at: Option<(Fix, Fix)>,
    ) -> Option<(Fix, Fix)> {
        self.apply_impact_at_with(target, damage, origin, flight_from, at, false)
    }

    pub(crate) fn apply_impact_at_with(
        &mut self,
        target: u32,
        damage: i64,
        origin: Option<ShotOrigin>,
        flight_from: Option<(Fix, Fix)>,
        at: Option<(Fix, Fix)>,
        penetrates_bunker: bool,
    ) -> Option<(Fix, Fix)> {
        let target = self.redirect_bunker_impact(target, penetrates_bunker);
        let centre = at.or_else(|| self.projectile_target_pos(target));
        if let Some((x, y)) = centre {
            self.events.push(Event::Impact {
                target,
                x,
                y,
                origin,
                flight_from,
            });
        }
        if self.curtain_ticks(target) > 0 {
            return centre;
        }
        if self.ground_unit(target).is_some() {
            self.hit(target, Blow::new(damage, origin));
        } else if !self.force_shield.blocks(target) {
            if let Some(b) = self.buildings.iter_mut().find(|b| b.id == target) {
                self.radiation
                    .hit_building(&mut self.events, b, damage, origin);
            }
        }
        centre
    }

    fn hit(&mut self, target: u32, blow: Blow) {
        if let Ok(i) = self.units.binary_search_by_key(&target, |u| u.id) {
            self.hit_nth(i, blow);
        }
    }

    fn hit_nth(&mut self, i: usize, blow: Blow) {
        let u = &mut self.units[i];
        if u.hp > 0 && blow.damage > 0 {
            if self
                .radiation
                .blocks_weapon(u.kind, blow.origin.and_then(|o| o.weapon))
            {
                return;
            }
            self.parasites.shake(self.tick, u.id, blow);
            let damage = self.veterancy.absorbed(u, blow.damage);
            let damage = self.crates.absorbed(u, damage);
            Self::damage_unit(&mut self.events, u, damage, blow.origin);
        }
    }

    fn damage_unit(events: &mut Vec<Event>, u: &mut Unit, damage: i64, origin: Option<ShotOrigin>) {
        let target = u.id;
        u.hp -= damage;
        if let Some(dive) = &mut u.dive {
            dive.strike();
        }
        events.push(Event::Hit {
            target,
            damage,
            building_owner: None,
        });
        if u.role == Role::Harvester {
            events.push(Event::HarvesterDamaged { owner: u.owner });
        }
        if u.hp <= 0 {
            let killer = origin.map(|o| o.shooter);
            if u.begin_air_crash(killer) {
                events.push(Event::AirCrashing {
                    id: target,
                    kind: u.kind,
                    owner: u.owner,
                    x: u.x,
                    y: u.y,
                });
            } else {
                events.push(Event::FatalHit {
                    target,
                    kind: u.kind,
                    owner: u.owner,
                    facing: u.facing,
                    x: u.x,
                    y: u.y,
                    origin,
                });
            }
        }
    }

    fn hit_building(
        events: &mut Vec<Event>,
        b: &mut Building,
        damage: i64,
        origin: Option<ShotOrigin>,
    ) {
        let target = b.id;
        if b.hp > 0 && damage > 0 {
            let before = b.hp;
            b.hp -= damage;
            events.push(Event::Hit {
                target,
                damage,
                building_owner: Some(b.owner),
            });
            if b.hp > 0 {
                events.push(Event::BuildingDamaged {
                    target,
                    before,
                    after: b.hp,
                    max_hp: b.max_hp,
                });
            } else {
                let (x, y) = b.centre();
                events.push(Event::FatalHit {
                    target,
                    kind: b.kind,
                    owner: b.owner,
                    facing: 0,
                    x,
                    y,
                    origin,
                });
            }
        }
    }

    /// Aim point (leptons) for a unit or building id.
    pub fn target_pos(&self, id: u32) -> Option<(Fix, Fix)> {
        self.target_info(id).map(|t| t.pos)
    }

    /// Position (leptons) of a projectile's target, including an aircraft that
    /// entered `Falling` while the shot was already in the sky.
    fn projectile_target_pos(&self, id: u32) -> Option<(Fix, Fix)> {
        if let Some(u) = self.ground_unit(id) {
            return Some((u.x, u.y));
        }
        self.buildings
            .iter()
            .find(|b| b.id == id)
            .map(Building::centre)
    }

    fn ground_target_info(&self, pos: (Fix, Fix)) -> TargetInfo {
        TargetInfo {
            pos,
            armor: 0,
            class: self.point_target_class(pos),
        }
    }

    fn target_info(&self, id: u32) -> Option<TargetInfo> {
        if let Some(u) = self.ground_unit(id).filter(|u| !u.is_falling()) {
            return Some(TargetInfo {
                pos: (u.x, u.y),
                armor: u.armor,
                class: self.target_class_unit(u),
            });
        }
        self.buildings
            .iter()
            .find(|b| b.id == id)
            .map(|b| TargetInfo {
                pos: b.centre(),
                armor: b.armor,
                class: self.target_class_building(b),
            })
    }

    pub fn buildings(&self) -> &[Building] {
        &self.buildings
    }

    /// The player's (produced, drained) power totals.
    pub fn power(&self) -> (i64, i64) {
        self.power_of(OWNER_PLAYER)
    }

    /// (produced, drained) power totals of `owner`'s buildings.
    ///
    /// Produced power uses each building's health-scaled output
    /// (`Building::effective_power`); drained power is unscaled (#93).
    pub fn power_of(&self, owner: u8) -> (i64, i64) {
        let mut produced = 0;
        let mut drained = 0;
        for b in self.buildings.iter().filter(|b| b.owner == owner) {
            let power = b.effective_power();
            if power >= 0 {
                produced += power;
            } else {
                drained -= power;
            }
        }
        for b in self.buildings.iter().filter(|b| b.owner == owner) {
            produced += self.reactor_power(b);
        }
        if self.force_shield_blacked_out(owner) {
            produced = 0;
        }
        (produced, drained)
    }

    pub fn low_power(&self) -> bool {
        let (produced, drained) = self.power();
        drained > produced
    }

    /// Configure the rules' low-power production speeds
    /// (`MinLowPowerProductionSpeed`, `MaxLowPowerProductionSpeed`).
    pub fn set_low_power_speeds(&mut self, min: Fix, max: Fix) {
        self.low_power_speeds = (min, max);
    }

    /// Production speed multiplier: 1.0 on full power; on low power it
    /// interpolates min..max by produced/drain (production issue uses it).
    pub fn production_factor(&self) -> Fix {
        self.production_factor_of(OWNER_PLAYER)
    }

    pub fn production_factor_of(&self, owner: u8) -> Fix {
        let (produced, drained) = self.power_of(owner);
        if drained <= produced || drained == 0 {
            return Fix::ONE;
        }
        let (min, max) = self.low_power_speeds;
        // min + (max-min) * produced/drained, exact fixed-point.
        let ratio = Fix::from_raw((produced * 256 / drained) as i32);
        min + (max - min) * ratio
    }

    fn reap_dead(&mut self) {
        self.reap_dead_with(&[], None);
    }

    /// Units in `suicides` died by firing. Their blast already happened, and
    /// whoever they carried dies with them.
    fn reap_dead_with(&mut self, suicides: &[u32], movement_terrain: Option<&TerrainGrid>) {
        let dead_buildings: Vec<Building> = self
            .buildings
            .iter()
            .filter(|b| b.hp <= 0)
            .cloned()
            .collect();
        if !dead_buildings.is_empty() {
            self.buildings.retain(|b| b.hp > 0);
            for b in &dead_buildings {
                let (x, y) = b.centre();
                self.queue_death_explosion(b.id, b.kind, x, y);
                self.demolition_death(b.id, b.kind, x, y);
                self.release_structure(b);
                self.count_lost(b.id, b.owner, b.kind);
                self.events.push(Event::Died { id: b.id });
            }
        }
        let falling: Vec<u32> = self
            .units
            .iter()
            .filter(|u| u.is_falling())
            .map(|u| u.id)
            .collect();
        for id in falling {
            self.drop_attackers_of(id);
            if let Some(at) = self.ground_unit(id).map(|u| (u.x, u.y)) {
                self.leave_host(id, at, true);
            }
        }
        let lost_slaves: Vec<u32> = self
            .units
            .iter()
            .filter(|u| u.hp <= 0 && !u.is_falling())
            .filter_map(|u| u.enslaver)
            .collect();
        for master in lost_slaves {
            self.note_slave_death(master);
        }
        let dead: Vec<_> = self
            .units
            .iter()
            .filter(|u| u.hp <= 0 && !u.is_falling())
            .map(|u| {
                let at = (u.x, u.y, garrison::cell(u), u.facing);
                (u.id, u.owner, u.kind, at)
            })
            .collect();
        if dead.is_empty() {
            return;
        }
        self.units.retain(|u| u.hp > 0 || u.is_falling());
        for (id, owner, kind, (x, y, origin, facing)) in dead {
            self.count_lost(id, owner, kind);
            self.forget_refinery(id);
            self.forget_powered_unit(id);
            let suicide = suicides.contains(&id);
            if !suicide {
                self.queue_death_explosion(id, kind, x, y);
            }
            self.demolition_death(id, kind, x, y);
            self.garrisons.orders.remove(&id);
            self.engineers.orders.remove(&id);
            self.transports.orders.remove(&id);
            self.remove_bunkered_unit(id);
            if suicide {
                for guest in self.take_passengers(id) {
                    self.die_inside_carrier(guest, x, y);
                }
            } else {
                self.escape_transport(id, origin, facing, movement_terrain);
            }
            self.events.push(Event::Died { id });
            for u in &mut self.units {
                if u.attack == Some(id) {
                    u.abandon_target();
                }
            }
            self.leave_host(id, (x, y), suicide);
        }
    }

    /// Player build orders in queue order (heads first per factory).
    pub fn production(&self) -> &[BuildOrder] {
        self.production_of(OWNER_PLAYER)
    }

    pub fn production_of(&self, owner: u8) -> &[BuildOrder] {
        self.economies
            .get(&owner)
            .map_or(&[], |e| e.production.as_slice())
    }

    fn queue_produce(
        &mut self,
        owner: u8,
        factory: Factory,
        kind: u16,
        product: Product,
        cost: i64,
        ticks: u32,
    ) {
        let cost = self.support_cost(owner, factory, cost);
        let economy = self.economies.entry(owner).or_default();
        production::apply(
            &mut economy.production,
            Command::Produce {
                factory,
                kind,
                product,
                cost,
                ticks,
            },
        );
    }

    /// Cancel an order and return what was paid for it.
    fn take_back(&mut self, owner: u8, factory: Factory, kind: u16) {
        let economy = self.economies.entry(owner).or_default();
        let cancel = Command::CancelProduce { factory, kind };
        if let Some(Event::ProductionCancelled { refund }) =
            production::apply(&mut economy.production, cancel)
        {
            self.refund(owner, refund);
        }
    }

    /// Project pending queue controls without ticking, spending or changing RNG.
    /// Placement and other commands that do not touch the queue are ignored.
    pub fn production_with_pending(&self, commands: &[Command]) -> Vec<BuildOrder> {
        self.queue_preview(commands).queue().to_vec()
    }

    fn place_produced(&mut self, owner: u8, kind: u16, x: u16, y: u16) {
        let Some(i) = self
            .production_of(owner)
            .iter()
            .position(|o| o.factory.uses_yard() && o.kind == kind)
        else {
            return;
        };
        let order = self.production_of(owner)[i];
        let Product::Building(spec) = order.product else {
            return;
        };
        let Some(yard) = self.production_host(owner, Role::ConstructionYard) else {
            return;
        };
        let yard_id = yard.id;
        if !order.done() || !self.can_place_kind(owner, kind, &spec, x, y) {
            return;
        }
        self.economies.get_mut(&owner).unwrap().production.remove(i);
        self.record_built(owner, kind);
        if self.is_wall_kind(kind) {
            self.place_wall_produced(kind, x, y);
            return;
        }
        let id = self.place_structure(kind, x, y, &spec, owner);
        self.events.push(Event::Placed {
            id,
            kind,
            deployed_from: None,
            yard_id: Some(yard_id),
            vehicle_id: None,
        });
        if let Some((unit_kind, unit)) = spec.free_unit {
            if let Some(cell) = self.exit_cell(unit.loco, (x, y), (spec.w, spec.h)) {
                self.spawn_owned(unit_kind, &unit, cell, owner);
            }
        }
    }

    /// Advance queues in owner order, then fixed Factory::ALL order.
    /// Missing factories stall their own queue; blocked exits hold a unit.
    fn production_phase(&mut self) {
        let mut player_shortfall = false;
        let owners: Vec<u8> = self.economies.keys().copied().collect();
        for owner in owners {
            let factor = self.production_factor_of(owner);
            for factory in Factory::ALL {
                let Some(i) = self
                    .production_of(owner)
                    .iter()
                    .position(|o| o.factory == factory)
                else {
                    continue;
                };
                let Some((host, origin, size, rally)) = self
                    .production_host(owner, factory.role())
                    .map(|b| (b.id, b.cell, b.size, b.rally))
                else {
                    continue;
                };
                if factory == Factory::Aircraft {
                    let head_kind = self.production_of(owner)[i].kind;
                    if !self.has_free_pad_for(owner, head_kind) {
                        continue;
                    }
                }
                let economy = self.economies.get_mut(&owner).unwrap();
                let was_done = economy.production[i].done();
                let drawn = economy.production[i].advance(factor, economy.credits);
                let order = economy.production[i];
                if let Some(drawn) = drawn {
                    self.spend(owner, drawn);
                } else if owner == OWNER_PLAYER {
                    player_shortfall = true;
                }
                if !order.done() {
                    continue;
                }
                let spec = match order.product {
                    Product::Unit(spec) => spec,
                    Product::Building(_) => {
                        if !was_done && owner == OWNER_PLAYER {
                            self.events.push(Event::Ready { kind: order.kind });
                        }
                        continue;
                    }
                };
                let id = if order.factory == Factory::Aircraft {
                    let Some(id) = self.spawn_docked(owner, order.kind, &spec, host) else {
                        continue;
                    };
                    id
                } else {
                    let Some(id) = self.produce_unit(owner, &order, &spec, host, origin, size)
                    else {
                        continue;
                    };
                    // The reserved exit step runs before the unit's ordinary move
                    // target. A direct order can replace it even while leaving.
                    if let Some(cell) =
                        rally.filter(|_| spec.role == Role::Combat && spec.speed > Fix::ZERO)
                    {
                        let unit = self.units.last_mut().unwrap();
                        debug_assert_eq!(unit.id, id);
                        unit.target = Some(garrison::centre(cell));
                    }
                    id
                };
                self.economies.get_mut(&owner).unwrap().production.remove(i);
                self.record_built(owner, order.kind);
                self.events.push(Event::Produced {
                    id,
                    kind: order.kind,
                });
                if order.factory == Factory::Infantry {
                    self.clone_infantry(owner, order.kind, &spec);
                }
            }
        }
        if player_shortfall {
            self.events.push(Event::ProductionShortfall);
        }
    }

    /// Spawn a unit from `spec` at the centre of `cell` for `owner`;
    /// harvesters start their loop straight away. Returns its id.
    fn spawn_owned(&mut self, kind: u16, s: &UnitSpec, cell: (u16, u16), owner: u8) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.units.push(Unit {
            id,
            kind,
            x: Fix::from_int(i32::from(cell.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(cell.1)) + Fix::from_raw(128),
            target: None,
            speed: s.speed,
            loco: s.loco,
            facing: 128,
            path: std::collections::VecDeque::new(),
            hp: s.hp,
            max_hp: s.hp,
            armor: s.armor,
            weapon: s.weapon,
            cooldown: 0,
            experience: 0,
            boosts: 0,
            rack: None,
            burst: None,
            kept: None,
            spin: None,
            attack: None,
            passing: None,
            stationary_attack: false,
            attack_ground: None,
            guard: None,
            shots: 0,
            role: s.role,
            owner,
            cargo: 0,
            bails: 0,
            resume_ore: None,
            refinery: None,
            harvest: if s.role == Role::Harvester {
                Harvest::ToOre(u16::MAX, u16::MAX)
            } else {
                Harvest::Idle
            },
            blocked: 0,
            enslaver: None,
            capacity: 0,
            gather_ticks: 0,
            stance: None,
            pending_yard: None,
            drive_turn: None,
            drive_leg: None,
            turret_aim: None,
            landing: None,
            exit_from: None,
            rollout: None,
            flight: None,
            dive: None,
            hover_motion: None,
        });
        id
    }

    /// Add a building and mark its footprint on the grid. Returns its id.
    fn place_structure(
        &mut self,
        kind: u16,
        x: u16,
        y: u16,
        spec: &BuildingSpec,
        owner: u8,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.buildings.push(Building {
            id,
            kind,
            cell: (x, y),
            size: (spec.w, spec.h),
            hp: spec.hp,
            max_hp: spec.hp,
            armor: spec.armor,
            power: spec.power,
            owner,
            role: spec.role,
            base_normal: spec.base_normal,
            rally: None,
            packing: None,
            experience: 0,
            boosts: 0,
            slaves: spec
                .slaves
                .filter(|roster| roster.sane())
                .map(|roster| crate::SlaveMiner {
                    spec: roster,
                    reload_left: 0,
                    dead: 0,
                    regen_left: 0,
                }),
        });
        if let Some(g) = self.terrain.as_mut() {
            g.set_building(x, y, spec.w, spec.h, true);
        }
        id
    }

    /// Inspect a deployment at the vehicle's current cell. The vehicle is the
    /// only ground occupant allowed inside the deployed structure's footprint.
    fn deploy_site(
        &self,
        owner: u8,
        unit: &Unit,
        kind: u16,
        building: &BuildingSpec,
    ) -> Option<(u16, u16)> {
        if unit.kind != kind
            || unit.walking_out()
            || self.is_bunkered(unit.id)
            || self.mind.holds(unit.id)
            || self.parasite_in(unit.id).is_some()
            || self.transport_capacity(unit).is_some()
            || unit.owner != owner
            || unit.loco != terrain::Loco::Track
            || unit.hp <= 0
            || unit.max_hp <= 0
            || !matches!(building.role, Role::ConstructionYard | Role::Refinery)
        {
            return None;
        }
        let (x, y) = building.deployment_origin((
            u16::try_from(unit.x.to_int_floor()).ok()?,
            u16::try_from(unit.y.to_int_floor()).ok()?,
        ))?;
        self.clear_foundation(building, x, y, Some(unit.id))?;
        Some((x, y))
    }

    pub fn can_deploy(&self, id: u32, vehicle_kind: u16, building: &BuildingSpec) -> bool {
        self.units
            .iter()
            .find(|unit| unit.id == id)
            .and_then(|unit| self.deploy_site(OWNER_PLAYER, unit, vehicle_kind, building))
            .is_some()
    }

    fn deploy(
        &mut self,
        owner: u8,
        id: u32,
        vehicle_kind: u16,
        building_kind: u16,
        mut building: BuildingSpec,
    ) {
        let Some(index) = self.units.iter().position(|unit| unit.id == id) else {
            return;
        };
        let unit = &self.units[index];
        let Some((x, y)) = self.deploy_site(owner, unit, vehicle_kind, &building) else {
            return;
        };
        if building.role == Role::ConstructionYard
            && self.yard_turn_rate(unit) != 0
            && unit.facing != deployment::YARD_FACING
        {
            self.units[index].begin_deployment(YardOrder {
                vehicle: vehicle_kind,
                yard: building_kind,
                building,
            });
            return;
        }
        building.hp = building.hp.clamp(1, i64::from(i32::MAX));
        let hp = i128::from(building.hp) * i128::from(unit.hp.min(unit.max_hp))
            / i128::from(unit.max_hp);
        let vehicle = self.units.remove(index);
        let vehicle_id = vehicle.id;
        let id = self.place_structure(building_kind, x, y, &building, owner);
        self.move_bomb(vehicle_id, id);
        self.remember_side(vehicle_id, owner);
        let placed = self.buildings.last_mut().unwrap();
        placed.hp = (hp as i64).max(1);
        placed.experience = vehicle.experience;
        placed.boosts = vehicle.boosts;
        self.events.push(Event::Placed {
            id,
            kind: building_kind,
            deployed_from: Some(vehicle_kind),
            yard_id: None,
            vehicle_id: Some(vehicle_id),
        });
    }

    /// Cell where a packed structure's vehicle stands. The building occupies
    /// that cell until it is removed, so passability ignores structure flags.
    fn undeploy_cell(
        &self,
        building: &Building,
        kind: u16,
        vehicle: &UnitSpec,
    ) -> Option<(u16, u16)> {
        if building.kind != kind
            || building.owner != OWNER_PLAYER
            || self.mind.holds(building.id)
            || building.hp <= 0
            || building.max_hp <= 0
            || vehicle.hp <= 0
            || !matches!(building.role, Role::ConstructionYard | Role::Refinery)
        {
            return None;
        }
        let (dx, dy) = deployment::vehicle_offset(building.role, building.size);
        let x = building.cell.0.checked_add(dx)?;
        let y = building.cell.1.checked_add(dy)?;
        let grid = self.terrain.as_ref()?;
        if !grid.passable_ignoring_buildings(vehicle.loco, x, y) {
            return None;
        }
        let occupied = self.units.iter().any(|unit| {
            unit.hp > 0
                && unit.loco != terrain::Loco::Fly
                && unit.held_cell() == (i32::from(x), i32::from(y))
        });
        (!occupied).then_some((x, y))
    }

    pub fn can_undeploy(&self, id: u32, building_kind: u16, vehicle: &UnitSpec) -> bool {
        self.buildings
            .iter()
            .find(|building| building.id == id)
            .and_then(|building| self.undeploy_cell(building, building_kind, vehicle))
            .is_some()
    }

    /// Whether `owner` may put `spec`'s footprint with its top-left cell
    /// at `(x, y)`. Every cell must be on the grid, flat (no ramp, one
    /// height level), open land a tracked unit could enter (no water,
    /// cliff, wall or building), free of overlay (ore, gems, debris) and
    /// of ground units; and the footprint must come within
    /// `spec.adjacent` empty cells of a base building `owner` already has
    /// (`BaseNormal=` buildings only). The UI asks this for its ghost.
    pub fn can_place(&self, owner: u8, spec: &BuildingSpec, x: u16, y: u16) -> bool {
        let Some((x1, y1)) = self.clear_foundation(spec, x, y, None) else {
            return false;
        };
        self.near_base(owner, spec, (x, y), (x1, y1))
    }

    /// As `can_place`, for a building of `kind`. Some walls can also go on
    /// top of a damaged one.
    pub fn can_place_kind(
        &self,
        owner: u8,
        kind: u16,
        spec: &BuildingSpec,
        x: u16,
        y: u16,
    ) -> bool {
        self.can_place(owner, spec, x, y)
            || (self.can_patch_wall(kind, (x, y))
                && self.near_base(owner, spec, (x, y), (x + 1, y + 1)))
    }

    fn near_base(
        &self,
        owner: u8,
        spec: &BuildingSpec,
        (x, y): (u16, u16),
        (x1, y1): (u16, u16),
    ) -> bool {
        // Gap of up to `adjacent` cells: grow the footprint by adjacent + 1
        // and look for an overlapping base building.
        let reach = i32::from(spec.adjacent) + 1;
        let (ax0, ay0, ax1, ay1) = (
            i32::from(x) - reach,
            i32::from(y) - reach,
            i32::from(x1) + reach,
            i32::from(y1) + reach,
        );
        self.buildings.iter().any(|b| {
            let (bx, by) = (i32::from(b.cell.0), i32::from(b.cell.1));
            let (bw, bh) = (i32::from(b.size.0), i32::from(b.size.1));
            b.owner == owner
                && b.base_normal
                && bx < ax1
                && bx + bw > ax0
                && by < ay1
                && by + bh > ay0
        })
    }

    fn clear_foundation(
        &self,
        spec: &BuildingSpec,
        x: u16,
        y: u16,
        occupant: Option<u32>,
    ) -> Option<(u16, u16)> {
        let grid = self.terrain.as_ref()?;
        let (w, h) = (spec.w.max(1), spec.h.max(1));
        let (x1, y1) = (x.checked_add(w)?, y.checked_add(h)?);
        let supported = if spec.water_bound {
            grid.supports_water_foundation(x, y, w, h)
        } else {
            grid.supports_foundation(x, y, w, h)
        };
        supported.then_some(())?;
        let blocked = self.units.iter().any(|u| {
            let (ux, uy) = u.held_cell();
            Some(u.id) != occupant
                && u.loco != terrain::Loco::Fly
                && (i32::from(x)..i32::from(x1)).contains(&ux)
                && (i32::from(y)..i32::from(y1)).contains(&uy)
        });
        (!blocked).then_some((x1, y1))
    }

    fn standable_exit(
        &self,
        mover: impl Into<terrain::Mover>,
        x: i32,
        y: i32,
    ) -> Option<(u16, u16)> {
        let (x, y) = (u16::try_from(x).ok()?, u16::try_from(y).ok()?);
        let standable = match &self.terrain {
            Some(g) => g.passable(mover, x, y),
            None => true,
        };
        let taken = self
            .units
            .iter()
            .any(|u| u.held_cell() == (i32::from(x), i32::from(y)));
        (standable && !taken).then_some((x, y))
    }

    /// Free standable cell around a footprint, scanning rings outward
    /// from the cell below its bottom edge (where factories open).
    fn exit_cell(
        &self,
        loco: terrain::Loco,
        cell: (u16, u16),
        size: (u16, u16),
    ) -> Option<(u16, u16)> {
        let origin = (
            i32::from(cell.0) + i32::from(size.0) / 2,
            i32::from(cell.1) + i32::from(size.1),
        );
        for r in 0..=GOAL_SEARCH_CELLS * 2 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    if let Some(c) = self.standable_exit(loco, origin.0 + dx, origin.1 + dy) {
                        return Some(c);
                    }
                }
            }
        }
        None
    }

    pub fn credits(&self) -> i64 {
        self.credits_of(OWNER_PLAYER)
    }

    pub fn set_credits(&mut self, credits: i64) {
        self.set_credits_of(OWNER_PLAYER, credits);
    }

    pub fn credits_of(&self, owner: u8) -> i64 {
        self.economies.get(&owner).map_or(0, |e| e.credits)
    }

    pub fn set_credits_of(&mut self, owner: u8, credits: i64) {
        self.economies.entry(owner).or_default().credits = credits;
    }

    /// Install a deterministic computer controller for this scenario.
    pub fn set_ai(&mut self, ai: Option<ai::SkirmishAi>) {
        self.ai = ai.map(ai::ComputerPlayers::Single);
    }

    /// Install two computer opponents that compete with each other and the human.
    pub fn set_free_for_all_ai(
        &mut self,
        players: [ai::SkirmishAi; 2],
    ) -> Result<(), &'static str> {
        self.ai = Some(ai::ComputerPlayers::free_for_all(players)?);
        Ok(())
    }

    pub fn ai(&self) -> Option<&ai::SkirmishAi> {
        self.ai_players().first()
    }

    /// Computer opponents in deterministic owner order.
    pub fn ai_players(&self) -> &[ai::SkirmishAi] {
        self.ai.as_ref().map_or(&[], ai::ComputerPlayers::as_slice)
    }

    /// Observe pending events without consuming them before audio playback.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Events since the last drain (renderer/audio consume these).
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Read-only route preview using the same impassable-goal substitution as movement.
    /// Unit occupancy may change before the order takes effect.
    pub fn can_move_to(&self, id: u32, tx: Fix, ty: Fix) -> bool {
        self.routes().can_move_to(id, tx, ty)
    }

    fn move_on_grid(
        &mut self,
        i: usize,
        routes: &mut path::MoveRoutes<'_>,
        tx: Fix,
        ty: Fix,
        drive: movement::Drive,
    ) {
        let grid = routes.terrain();
        let (ux, uy, mover) = {
            let u = &self.units[i];
            (u.x.to_int_floor(), u.y.to_int_floor(), self.mover(u))
        };
        let centre = |c: u16| Fix::from_int(i32::from(c)) + Fix::from_raw(128);
        let start = (ux as u16, uy as u16);
        let requested = (tx.to_int_floor() as u16, ty.to_int_floor() as u16);
        let Some(mut goal) = movement::move_goal(grid.into(), mover, requested) else {
            self.units[i].target = None;
            return;
        };
        let current = self.vehicle_turn_rates.is_some();
        let u = &mut self.units[i];
        if current && u.path.back().is_some_and(|&cell| cell != goal) {
            u.path.clear();
            u.blocked = 0;
        }
        if u.path.is_empty() && start != goal {
            if let Some(route) = routes.route(mover, start, goal) {
                u.path = route.into();
            } else if !self.rng.is_legacy() && requested == goal {
                let Some(stop) = u.approach_obstruction(grid, mover, start, goal) else {
                    u.target = None;
                    return;
                };
                goal = stop;
            } else {
                u.target = None;
                return;
            }
        }
        let (tx, ty) = if goal == requested {
            (tx, ty)
        } else {
            (centre(goal.0), centre(goal.1))
        };
        if current {
            self.follow_route(i, grid, goal, (tx, ty), drive);
            return;
        }
        let Some(&(wx, wy)) = self.units[i].path.front() else {
            self.units[i].target = None;
            return;
        };
        if self.waypoint_blocked(i, grid, start, (wx, wy), goal) {
            return;
        }
        let (px, py) = (centre(wx), centre(wy));
        let factor = grid
            .speed_factor(mover, start.0, start.1)
            .unwrap_or(Fix::ONE);
        let legacy = self.rng.is_legacy();
        let approach = if legacy {
            native::legacy_approach
        } else {
            native::approach
        };
        let step = self.top_speed(&self.units[i]) * factor;
        let u = &mut self.units[i];
        u.blocked = 0;
        let (dx, dy) = (px - u.x, py - u.y);
        if dx != Fix::ZERO || dy != Fix::ZERO {
            u.facing = if legacy {
                native::legacy_facing(dx, dy)
            } else {
                native::facing(dx.raw(), dy.raw())
            };
        }
        let (nx, ny) = approach(u.x, u.y, px, py, step);
        u.x = nx;
        u.y = ny;
        if u.x == px && u.y == py {
            u.path.pop_front();
            if u.path.is_empty() {
                // Final approach to the exact target leptons.
                let (dx, dy) = (tx - u.x, ty - u.y);
                if !legacy && (dx != Fix::ZERO || dy != Fix::ZERO) {
                    u.facing = native::facing(dx.raw(), dy.raw());
                }
                let (nx, ny) = approach(u.x, u.y, tx, ty, step);
                u.x = nx;
                u.y = ny;
                if u.x == tx && u.y == ty {
                    u.target = None;
                }
            }
        }
    }

    fn occupied_cells_except(&self, i: usize) -> Vec<(u16, u16)> {
        self.units
            .iter()
            .enumerate()
            .filter(|(j, o)| *j != i && o.loco != terrain::Loco::Fly)
            .filter(|(_, o)| !self.drives_over(&self.units[i], o))
            .map(|(_, o)| garrison::cell(o))
            .collect()
    }

    fn waypoint_blocked(
        &mut self,
        i: usize,
        grid: &TerrainGrid,
        start: (u16, u16),
        (wx, wy): (u16, u16),
        goal: (u16, u16),
    ) -> bool {
        let mover = self.mover(&self.units[i]);
        let loco = mover.loco;
        // Check every holder, including other walkers sharing a destination.
        if loco != terrain::Loco::Fly {
            let walker = &self.units[i];
            // Allow a two-step route at one lepton per tick. An
            // interrupted crossing must not reserve the turn forever.
            const TURN_WAIT: u16 = 2 * Fix::ONE.raw() as u16;
            let arriving = walker.blocked < TURN_WAIT
                && walker.path.len() == 1
                && start != goal
                && self.uses_field_timing();
            let taking_place = arriving && walker.heading_for_place(goal);
            let parking = arriving && loco == terrain::Loco::Track;
            if (taking_place || parking)
                && self.units.iter().any(|other| {
                    other.owner == walker.owner
                        && other.path.len() == 2
                        && other.path.front() == Some(&goal)
                        && (parking || garrison::cell(other) == start)
                        && other
                            .path
                            .back()
                            .is_some_and(|&p| p != start && other.heading_for_place(p))
                })
            {
                // Keep a turn clear for walkers leaving together, including
                // when a vehicle approaches from outside the opening.
                self.units[i].blocked += 1;
                return true;
            }
            if let Some(holder) = self.units.iter().find(|o| {
                o.id != walker.id
                    && o.loco != terrain::Loco::Fly
                    && garrison::cell(o) == (wx, wy)
                    && !self.drives_over(walker, o)
                    && !(walker.path.len() == 1
                        && self.uses_field_timing()
                        && walker.can_stand_beside(o, goal))
            }) {
                if walker.path.len() == 1 && self.transports.same_carrier(walker.id, holder.id) {
                    self.try_boarding_detour(i, holder.id, grid);
                    return true;
                }
                if walker.path.len() == 1
                    && (self.garrisons.shares_entrance(walker, holder)
                        || (self.uses_field_timing()
                            && start != goal
                            && walker.approaching_together(holder, goal)))
                {
                    return true;
                }
                // A slow walker may take longer than the ordinary
                // replan interval to cross the destination. Keep waiting
                // while it moves on to a different place.
                if (taking_place || parking)
                    && walker.owner == holder.owner
                    && holder.path.back().is_some_and(|&p| {
                        p != goal
                            && ((taking_place && walker.blocked < BLOCKED_REPLAN_TICKS)
                                || (holder.blocked == 0
                                    && p != start
                                    && holder.heading_for_place(p)))
                    })
                {
                    self.units[i].blocked += 1;
                    return true;
                }
                let u = &mut self.units[i];
                if u.path.len() == 1 {
                    // The goal cell itself is held: arrived as near as possible.
                    u.path.clear();
                    u.target = None;
                    u.blocked = 0;
                    return true;
                }
                u.blocked = u.blocked.saturating_add(1);
                if u.blocked >= BLOCKED_REPLAN_TICKS {
                    u.blocked = 0;
                    let avoid = self.occupied_cells_except(i);
                    if let Some(p) = path::find_path_avoiding(grid, mover, start, goal, &avoid) {
                        if !p.is_empty() {
                            self.units[i].path = p.into();
                        }
                    } else {
                        self.park_near_group(i, grid, start, goal, &avoid);
                    }
                }
                return true;
            }
        }
        false
    }

    /// Draw from the active match's scenario random stream.
    pub fn next_random(&mut self) -> u64 {
        self.rng.draw_scenario()
    }

    /// Hash of everything that defines the game state.
    pub fn state_hash(&self) -> u64 {
        hash::state(self)
    }
}

/// Squared lepton distance. Legacy matches and guard arrival still use it.
fn dist2(dx: Fix, dy: Fix) -> i64 {
    let (a, b) = (i64::from(dx.raw()), i64::from(dy.raw()));
    a * a + b * b
}

/// In weapon range. New matches use the retail lepton distance. Legacy
/// matches keep the squared comparison so old combat does not move.
fn weapon_reaches(dx: Fix, dy: Fix, range: Fix, legacy: bool) -> bool {
    if legacy {
        dist2(dx, dy) <= i64::from(range.raw()) * i64::from(range.raw())
    } else {
        native::lepton_distance(dx.raw(), dy.raw()) <= range.raw()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(sim: &mut Sim, ticks: u64) -> u64 {
        sim.step(&[Command::Spawn {
            kind: 0,
            x: Fix::from_int(0),
            y: Fix::from_int(0),
            loco: terrain::Loco::Track,
            speed: Fix::from_int(4),
            hp: 100,
            armor: 0,
            weapon: None,
        }]);
        sim.step(&[Command::Move {
            id: 1,
            x: Fix::from_int(2560),
            y: Fix::from_int(1280),
        }]);
        for _ in 2..ticks {
            sim.step(&[]);
        }
        sim.state_hash()
    }

    #[test]
    fn identical_streams_hash_identically_over_10k_ticks() {
        let (mut a, mut b) = (Sim::new(42), Sim::new(42));
        assert_eq!(script(&mut a, 10_000), script(&mut b, 10_000));
        // Unit actually arrived (2560 leptons at 4/tick = 640 ticks).
        assert_eq!(a.units()[0].x, Fix::from_int(2560));
        assert_eq!(a.units()[0].target, None);
    }

    #[test]
    fn authored_command_stream_diverges_at_the_first_reordered_tick() {
        let spawn = Command::Spawn {
            kind: 0,
            x: Fix::ZERO,
            y: Fix::ZERO,
            loco: terrain::Loco::Track,
            speed: Fix::from_int(4),
            hp: 100,
            armor: 0,
            weapon: None,
        };
        let move_out = Command::Move {
            id: 1,
            x: Fix::from_int(16),
            y: Fix::ZERO,
        };
        let move_back = Command::Move {
            id: 1,
            x: Fix::ZERO,
            y: Fix::ZERO,
        };
        let stop = Command::Stop { id: 1 };
        let stream: [&[Command]; 5] = [&[spawn], &[move_out], &[], &[stop, move_back], &[]];
        let reordered_tick = 4;
        let reversed_orders = [move_back, stop];
        let mut reordered = stream;
        reordered[reordered_tick - 1] = &reversed_orders;

        let mut reference = Sim::new(42);
        let mut repeated = Sim::new(42);
        let mut changed = Sim::new(42);
        let mut first_mismatch = None;
        for (orders, changed_orders) in stream.into_iter().zip(reordered) {
            reference.step(orders);
            repeated.step(orders);
            changed.step(changed_orders);

            let tick = reference.tick();
            let hash = reference.state_hash();
            assert_eq!(
                hash,
                repeated.state_hash(),
                "repeated stream at tick {tick}"
            );
            if hash != changed.state_hash() {
                first_mismatch.get_or_insert(tick);
            }
        }

        assert_eq!(reference.tick(), 5);
        assert_eq!(first_mismatch, Some(reordered_tick as u64));
        assert_eq!(reference.units()[0].x, Fix::ZERO);
        assert_eq!(changed.units()[0].x, Fix::from_int(8));
    }

    #[test]
    fn different_seed_or_commands_diverge() {
        let (mut a, b, mut c) = (Sim::new(1), Sim::new(2), Sim::new(1));
        a.next_random();
        assert_ne!(a.state_hash(), b.state_hash());
        c.step(&[Command::Spawn {
            kind: 0,
            x: Fix::ZERO,
            y: Fix::ZERO,
            loco: terrain::Loco::Foot,
            speed: Fix::from_int(2),
            hp: 100,
            armor: 0,
            weapon: None,
        }]);
        assert_ne!(a.state_hash(), c.state_hash());
    }

    #[test]
    fn removal_and_spawn_ids_are_stable() {
        let mut sim = Sim::new(7);
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::ZERO,
                y: Fix::ZERO,
                loco: terrain::Loco::Foot,
                speed: Fix::from_int(2),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(256),
                y: Fix::ZERO,
                loco: terrain::Loco::Foot,
                speed: Fix::from_int(2),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::Remove { id: 1 },
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(512),
                y: Fix::ZERO,
                loco: terrain::Loco::Foot,
                speed: Fix::from_int(2),
                hp: 100,
                armor: 0,
                weapon: None,
            },
        ]);
        let ids: Vec<u32> = sim.units().iter().map(|u| u.id).collect();
        assert_eq!(ids, [2, 3], "ids never reused, order stable");
    }

    fn small_grid() -> TerrainGrid {
        // 6x3: cliff wall at x=3 except gap at y=1.
        let mut tiles = Vec::new();
        for y in 0..3u16 {
            for x in 0..6u16 {
                tiles.push((x, y, 0, if x == 3 && y != 1 { 15 } else { 13 }, 0));
            }
        }
        TerrainGrid::from_tiles(0, 0, 6, 3, tiles.into_iter())
    }

    #[test]
    fn unit_paths_around_obstacles_and_arrives() {
        let mut sim = Sim::new(3);
        sim.set_terrain(small_grid());
        let centre = |c: i32| Fix::from_int(c) + Fix::from_raw(128);
        sim.step(&[Command::Spawn {
            kind: 0,
            x: centre(0),
            y: centre(0),
            loco: terrain::Loco::Track,
            speed: Fix::from_int(64),
            hp: 100,
            armor: 0,
            weapon: None,
        }]);
        sim.step(&[Command::Move {
            id: 1,
            x: centre(5),
            y: centre(0),
        }]);
        for _ in 0..500 {
            sim.step(&[]);
            if sim.units()[0].target.is_none() {
                break;
            }
        }
        let u = &sim.units()[0];
        assert_eq!(
            (u.x, u.y),
            (centre(5), centre(0)),
            "arrived through the gap"
        );
        assert!(sim.tick() < 500, "did not time out");
    }

    #[test]
    fn ground_units_wait_for_occupied_cells() {
        let mut sim = Sim::new(3);
        sim.set_terrain(small_grid());
        let centre = |c: i32| Fix::from_int(c) + Fix::from_raw(128);
        // Leader parked in the gap cell; follower ordered through it.
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: centre(3),
                y: centre(1),
                loco: terrain::Loco::Track,
                speed: Fix::from_int(64),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::Spawn {
                kind: 0,
                x: centre(0),
                y: centre(1),
                loco: terrain::Loco::Track,
                speed: Fix::from_int(64),
                hp: 100,
                armor: 0,
                weapon: None,
            },
        ]);
        sim.step(&[Command::Move {
            id: 2,
            x: centre(5),
            y: centre(1),
        }]);
        for _ in 0..40 {
            sim.step(&[]);
        }
        let follower = &sim.units()[1];
        assert_ne!(
            follower.x,
            centre(5),
            "gap blocked: follower must wait, at {:?}",
            follower.x
        );
        // Free the gap; follower proceeds.
        sim.step(&[Command::Remove { id: 1 }]);
        for _ in 0..200 {
            sim.step(&[]);
            if sim.units()[0].target.is_none() {
                break;
            }
        }
        assert_eq!(sim.units()[0].x, centre(5), "arrived after the gap freed");
    }

    fn gun(damage: i64, rof: u32, range_cells: i32, speed: Fix) -> WeaponSpec {
        let mut verses = [yr_rules::Decimal::ZERO; crate::combat::ARMOR_COUNT];
        verses[0] = yr_rules::Decimal::ONE;
        WeaponSpec {
            source: None,
            damage,
            rof_ticks: rof,
            range: Fix::from_int(range_cells),
            projectile_speed: speed,
            verses,
        }
    }

    #[test]
    fn duel_kills_in_predicted_shots_with_events() {
        let mut sim = Sim::new(5);
        let w = gun(50, 10, 10, Fix::ZERO);
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::ZERO,
                y: Fix::ZERO,
                loco: terrain::Loco::Track,
                speed: Fix::from_int(4),
                hp: 200,
                armor: 0,
                weapon: Some(w),
            },
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(2),
                y: Fix::ZERO,
                loco: terrain::Loco::Track,
                speed: Fix::from_int(4),
                hp: 120,
                armor: 0,
                weapon: None,
            },
            Command::Attack { id: 1, target: 2 },
        ]);
        let mut events = Vec::new();
        for _ in 0..60 {
            sim.step(&[]);
            events.extend(sim.drain_events());
        }
        assert_eq!(sim.units().len(), 1, "target died");
        assert_eq!(sim.units()[0].shots, 3, "120hp / 50dmg = 3 shots");
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Fired { .. }))
                .count(),
            3
        );
        assert_eq!(events.last(), Some(&Event::Died { id: 2 }));
    }

    #[test]
    fn attack_move_engages_en_route_then_arrives() {
        // Arrange: attacker at 0, victim 2 cells away, destination 8 cells.
        let mut sim = Sim::new(5);
        let w = gun(50, 1, 10, Fix::ZERO);
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::ZERO,
                y: Fix::ZERO,
                loco: terrain::Loco::Track,
                speed: Fix::from_int(4),
                hp: 500,
                armor: 0,
                weapon: Some(w),
            },
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(2),
                y: Fix::ZERO,
                loco: terrain::Loco::Track,
                speed: Fix::from_int(4),
                hp: 40,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
            Command::AttackMove {
                id: 1,
                x: Fix::from_int(8),
                y: Fix::ZERO,
            },
        ]);
        // Act: run until the attacker settles at the destination.
        for _ in 0..200 {
            sim.step(&[]);
            if sim.units().len() == 1 && sim.units()[0].target.is_none() {
                break;
            }
        }
        // Assert: victim died en route and the destination was reached.
        assert_eq!(sim.units().len(), 1, "hostile engaged and killed en route");
        assert_eq!(sim.units()[0].x, Fix::from_int(8), "resumed to destination");
        assert!(sim.units()[0].shots >= 1);
    }

    #[test]
    fn orders_onto_buildings_and_shared_goals_settle_nearby() {
        // Arrange: open 12x6 grid, a 2x2 building at (8,2); three tanks
        // all ordered onto the building's centre.
        let mut sim = Sim::new(9);
        sim.set_terrain(TerrainGrid::new(0, 0, 12, 6));
        let c = |v: i32| Fix::from_int(v) + Fix::from_raw(128);
        let tank = |y: i32| Command::Spawn {
            kind: 0,
            x: c(0),
            y: c(y),
            loco: terrain::Loco::Track,
            speed: Fix::from_int(1),
            hp: 100,
            armor: 0,
            weapon: None,
        };
        sim.step(&[
            Command::PlaceBuilding {
                kind: 0,
                x: 8,
                y: 2,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: 0,
                owner: OWNER_ENEMY,
                role: Role::Combat,
            },
            tank(1),
            tank(2),
            tank(3),
        ]);
        let goal = (Fix::from_int(9), Fix::from_int(3));
        let orders: Vec<Command> = (2..=4)
            .map(|id| Command::Move {
                id,
                x: goal.0,
                y: goal.1,
            })
            .collect();
        sim.step(&orders);
        // Act
        for _ in 0..400 {
            sim.step(&[]);
        }
        // Assert: everyone stopped, off the footprint, within 3 cells.
        for u in sim.units() {
            assert!(u.target.is_none(), "unit {} settled", u.id);
            let (x, y) = (u.x.to_int_floor(), u.y.to_int_floor());
            assert!(
                !((8..10).contains(&x) && (2..4).contains(&y)),
                "unit {} inside footprint",
                u.id
            );
            assert!(
                dist2(u.x - goal.0, u.y - goal.1) <= i64::from(Fix::from_int(3).raw()).pow(2),
                "unit {} at ({x},{y})",
                u.id
            );
        }
    }

    #[test]
    fn idle_units_defend_against_hostiles_in_range_only() {
        // Arrange: idle armed defender (range 3), an enemy 2 cells away,
        // a neutral 1 cell away and a second enemy out of range (10 cells).
        let mut sim = Sim::new(6);
        let spawn = |x: i32, hp: i64, weapon| Command::Spawn {
            kind: 0,
            x: Fix::from_int(x),
            y: Fix::ZERO,
            loco: terrain::Loco::Track,
            speed: Fix::from_int(1),
            hp,
            armor: 0,
            weapon,
        };
        sim.step(&[
            spawn(0, 500, Some(gun(50, 1, 3, Fix::ZERO))),
            spawn(2, 40, None),
            spawn(1, 40, None),
            spawn(10, 40, None),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
            Command::AssignOwner {
                id: 3,
                owner: OWNER_NEUTRAL,
            },
            Command::AssignOwner {
                id: 4,
                owner: OWNER_ENEMY,
            },
        ]);
        // Act
        for _ in 0..50 {
            sim.step(&[]);
        }
        // Assert: in-range enemy killed; neutral and distant enemy untouched;
        // the defender never left its post.
        let ids: Vec<u32> = sim.units().iter().map(|u| u.id).collect();
        assert_eq!(ids, vec![1, 3, 4]);
        assert_eq!(sim.units()[0].x, Fix::ZERO);
        assert!(sim.units()[0].attack.is_none());
    }

    #[test]
    fn retail_range_reaches_254_where_squared_distance_does_not() {
        let mut verses = [yr_rules::Decimal::ZERO; crate::combat::ARMOR_COUNT];
        verses[0] = yr_rules::Decimal::ONE;
        let weapon = WeaponSpec {
            source: None,
            damage: 50,
            rof_ticks: 1,
            range: Fix::from_raw(254),
            projectile_speed: Fix::ZERO,
            verses,
        };
        let setup = [
            Command::Spawn {
                kind: 0,
                x: Fix::ZERO,
                y: Fix::ZERO,
                loco: terrain::Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: Some(weapon),
            },
            Command::Spawn {
                kind: 0,
                x: Fix::from_raw(255),
                y: Fix::from_raw(1),
                loco: terrain::Loco::Track,
                speed: Fix::ZERO,
                hp: 40,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
        ];
        let mut current = Sim::new(1);
        current.step(&setup);
        assert_eq!(current.units().len(), 1, "distance 254 is in range");
        assert!(current.units()[0].shots >= 1);

        let mut legacy = Sim::new_with_legacy_kernels(1);
        legacy.step(&setup);
        assert_eq!(legacy.units().len(), 2, "255^2 + 1 stays outside 254^2");
        assert_eq!(legacy.units()[0].shots, 0);
    }

    #[test]
    fn harvester_loop_earns_credits_and_depletes_ore() {
        let mut grid = TerrainGrid::new(0, 0, 8, 2);
        grid.set_resource(6, 0, terrain::Overlay::Ore, 40);
        let mut sim = Sim::new(4);
        sim.set_terrain(grid);
        let centre = |c: i32| Fix::from_int(c) + Fix::from_raw(128);
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: centre(0),
                y: centre(0),
                loco: terrain::Loco::Track,
                speed: Fix::from_int(256),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::Spawn {
                kind: 0,
                x: centre(1),
                y: centre(0),
                loco: terrain::Loco::Track,
                speed: Fix::from_int(256),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignRole {
                id: 1,
                role: Role::Refinery,
            },
            Command::AssignRole {
                id: 2,
                role: Role::Harvester,
            },
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::AssignOwner {
                id: 2,
                owner: OWNER_PLAYER,
            },
            Command::Harvest { id: 2 },
        ]);
        // Move the refinery marker onto the spawn area cell (0,0) is fine;
        // the harvester starts at (1,0). Run until two unloads happened.
        let mut unloads = 0;
        for _ in 0..4000 {
            sim.step(&[]);
            unloads += sim
                .drain_events()
                .iter()
                .filter(|e| matches!(e, Event::Unloaded { .. }))
                .count();
            if unloads >= 2 {
                break;
            }
        }
        assert_eq!(unloads, 2, "harvester completed two loops");
        assert_eq!(
            sim.credits(),
            2 * i64::from(HARVESTER_CAPACITY) * BAIL_ORE,
            "20 bails x 25cr per loop"
        );
        let g = sim.terrain().unwrap();
        assert_eq!(
            g.cell(6, 0).map(|c| c.resource),
            Some(0),
            "ore cell depleted"
        );
        assert_eq!(
            g.cell(6, 0).map(|c| c.overlay),
            Some(terrain::Overlay::None)
        );
    }

    #[test]
    fn harvester_unloads_beside_retail_sized_refinery() {
        let mut sim = Sim::new(1);
        let mut grid = TerrainGrid::new(0, 0, 16, 12);
        grid.set_resource(12, 8, terrain::Overlay::Ore, 40);
        sim.set_terrain(grid);
        sim.step(&[Command::PlaceBuilding {
            kind: 0,
            x: 3,
            y: 3,
            w: 4,
            h: 3,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Refinery,
        }]);
        let id = sim.spawn_owned(
            1,
            &UnitSpec {
                loco: terrain::Loco::Track,
                speed: Fix::from_raw(128),
                hp: 100,
                armor: 0,
                weapon: None,
                role: Role::Harvester,
            },
            (8, 6),
            OWNER_PLAYER,
        );
        let mut unloads = 0;
        let mut resumed = None;
        let mut observed = false;
        for _ in 0..2000 {
            sim.step(&[]);
            if let Some(copy) = &mut resumed {
                Sim::step(copy, &[]);
                assert_eq!(sim.state_hash(), copy.state_hash());
            }
            if let Some(elapsed) = sim.refinery_unloading(1) {
                observed = true;
                let u = sim.units().iter().find(|u| u.id == id).unwrap();
                let cell = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
                assert!(
                    !sim.terrain()
                        .unwrap()
                        .cell(cell.0, cell.1)
                        .unwrap()
                        .building
                );
                assert!(sim.beside_refinery(OWNER_PLAYER, cell));
                assert_eq!(sim.refinery_unloading(id), None);
                if elapsed == 10 && resumed.is_none() {
                    let hash = sim.state_hash();
                    resumed = Some(Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap());
                    assert_eq!(sim.state_hash(), hash, "observing and saving are read-only");
                }
            }
            for event in sim.drain_events() {
                if let Event::Unloaded {
                    id: unit, value, ..
                } = event
                {
                    assert_eq!(unit, id);
                    assert_eq!(value, 500);
                    unloads += 1;
                }
            }
            if unloads == 2 {
                break;
            }
        }
        assert_eq!(unloads, 2, "full-size refinery must accept both loads");
        assert!(observed && resumed.is_some());
        assert_eq!(sim.refinery_unloading(1), None);
        assert_eq!(sim.credits(), 1000);
        assert_eq!(sim.terrain().unwrap().cell(12, 8).unwrap().resource, 0);
    }

    #[test]
    fn unloading_requires_a_live_owned_refinery_at_the_perimeter() {
        let mut sim = Sim::new(1);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 12));
        let refinery = |x, owner| Command::PlaceBuilding {
            kind: 0,
            x,
            y: 3,
            w: 4,
            h: 3,
            hp: 1000,
            armor: 0,
            power: 0,
            owner,
            role: Role::Refinery,
        };
        sim.step(&[refinery(3, OWNER_PLAYER), refinery(10, OWNER_ENEMY)]);
        assert!(sim.beside_refinery(OWNER_PLAYER, (2, 3)));
        assert!(sim.beside_refinery(OWNER_PLAYER, (7, 6)));
        assert!(
            !sim.beside_refinery(OWNER_PLAYER, (5, 4)),
            "inside footprint"
        );
        assert!(!sim.beside_refinery(OWNER_PLAYER, (9, 3)), "enemy refinery");
        let id = sim.spawn_owned(1, &tank_spec(), (7, 4), OWNER_PLAYER);
        let u = sim.units.last_mut().unwrap();
        u.role = Role::Harvester;
        u.harvest = Harvest::Unloading(0);
        u.cargo = 500;
        u.bails = HARVESTER_CAPACITY;
        assert_eq!(sim.refinery_unloading(1), Some(UNLOAD_TICKS));
        assert_eq!(sim.refinery_unloading(2), None);
        sim.step(&[Command::Destroy { id: 1 }]);
        assert_eq!(
            sim.credits(),
            0,
            "destroyed refineries cannot receive credits"
        );
        assert_eq!(sim.units.last().unwrap().cargo, 500);
        assert_eq!(sim.refinery_unloading(1), None);
        for _ in 0..40 {
            sim.step(&[]);
        }
        assert_eq!(sim.units.last().unwrap().cargo, 500);
        assert_eq!(sim.credits(), 0);
        sim.step(&[refinery(3, OWNER_PLAYER)]);
        for _ in 0..40 {
            sim.step(&[]);
        }
        assert_eq!(sim.credits(), 500, "delivery resumes after rebuilding");
        assert_eq!(sim.units.iter().find(|u| u.id == id).unwrap().cargo, 0);
    }

    #[test]
    fn enemy_harvester_uses_own_refinery_and_account() {
        let mut sim = Sim::new(1);
        let mut grid = TerrainGrid::new(0, 0, 12, 4);
        grid.set_resource(9, 1, terrain::Overlay::Ore, 20);
        sim.set_terrain(grid);
        let refinery = |x, owner| Command::PlaceBuilding {
            kind: 0,
            x,
            y: 0,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner,
            role: Role::Refinery,
        };
        sim.step(&[refinery(0, OWNER_PLAYER), refinery(5, OWNER_ENEMY)]);
        assert_eq!(sim.refinery_cell(OWNER_ENEMY), Some((6, 1)));
        assert_eq!(sim.refinery_cell(OWNER_NEUTRAL), None);
        sim.spawn_owned(
            1,
            &UnitSpec {
                loco: terrain::Loco::Track,
                speed: Fix::from_raw(128),
                hp: 100,
                armor: 0,
                weapon: None,
                role: Role::Harvester,
            },
            (8, 1),
            OWNER_ENEMY,
        );
        for _ in 0..1000 {
            sim.step(&[]);
        }
        assert_eq!(sim.credits(), 0, "enemy deliveries never fund the player");
        assert_eq!(sim.credits_of(OWNER_ENEMY), 500);
        assert_eq!(sim.terrain().unwrap().cell(9, 1).unwrap().resource, 0);
    }

    #[test]
    fn buildings_power_and_footprint_lifecycle() {
        let mut sim = Sim::new(6);
        sim.set_terrain(TerrainGrid::new(0, 0, 8, 8));
        // Power plant (+200) and two consumers (-150 each via two placements).
        sim.step(&[
            Command::PlaceBuilding {
                kind: 0,
                x: 0,
                y: 0,
                w: 2,
                h: 2,
                hp: 1000,
                armor: 0,
                power: 200,
                owner: 0,
                role: Role::Combat,
            },
            Command::PlaceBuilding {
                kind: 0,
                x: 4,
                y: 0,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: -150,
                owner: 0,
                role: Role::Combat,
            },
        ]);
        assert_eq!(sim.power(), (200, 150));
        assert!(!sim.low_power());
        assert_eq!(sim.production_factor(), Fix::ONE);
        let g = sim.terrain().unwrap();
        assert!(!g.passable(terrain::Loco::Foot, 0, 0), "footprint blocks");
        // Add drain past production: low power slows production.
        sim.step(&[Command::PlaceBuilding {
            kind: 0,
            x: 4,
            y: 4,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power: -150,
            owner: 0,
            role: Role::Combat,
        }]);
        assert!(sim.low_power());
        let f = sim.production_factor();
        assert!(
            f < Fix::ONE && f >= Fix::from_raw(128),
            "low-power factor interpolates: {f:?}"
        );
        // A tank destroys the consumer at (4,4); footprint frees.
        let mut verses = [yr_rules::Decimal::ZERO; crate::combat::ARMOR_COUNT];
        verses[0] = yr_rules::Decimal::ONE;
        let w = WeaponSpec {
            source: None,
            damage: 250,
            rof_ticks: 1,
            range: Fix::from_int(20),
            projectile_speed: Fix::ZERO,
            verses,
        };
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::from_raw(128),
                y: Fix::from_int(6),
                loco: terrain::Loco::Track,
                speed: Fix::from_int(4),
                hp: 500,
                armor: 0,
                weapon: Some(w),
            },
            Command::Attack { id: 4, target: 3 },
        ]);
        let mut died = false;
        for _ in 0..50 {
            sim.step(&[]);
            died |= sim
                .drain_events()
                .iter()
                .any(|e| matches!(e, Event::Died { id: 3 }));
            if died {
                break;
            }
        }
        assert!(died, "building destroyed");
        assert!(
            sim.terrain().unwrap().passable(terrain::Loco::Foot, 4, 4),
            "footprint freed"
        );
        assert_eq!(sim.power(), (200, 150), "drain removed with the building");
    }

    #[test]
    fn flight_segments_cover_travel_and_arrival_after_restore_and_shooter_loss() {
        let mut sim = Sim::new(42);
        let mut weapon = gun(50, 100, 10, Fix::ONE);
        weapon.source = Some(123);
        let spawn = |x, weapon| Command::Spawn {
            kind: 0,
            x: Fix::from_int(x),
            y: Fix::ZERO,
            loco: terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 200,
            armor: 0,
            weapon,
        };
        sim.step(&[
            spawn(0, Some(weapon)),
            spawn(4, None),
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
            Command::Attack { id: 1, target: 2 },
        ]);
        let launch = sim.drain_events();
        assert!(launch.iter().any(|e| matches!(e, Event::ProjectileMoved { from, to, .. } if *from == (Fix::ZERO,Fix::ZERO) && *to == (Fix::ONE,Fix::ZERO))));
        let mut lost_target = sim.clone();
        lost_target.step(&[Command::Destroy { id: 2 }]);
        assert!(lost_target.projectiles().is_empty());
        assert!(!lost_target
            .drain_events()
            .iter()
            .any(|e| matches!(e, Event::ProjectileMoved { .. })));
        sim.step(&[Command::Destroy { id: 1 }]);
        sim.drain_events();
        let save = sim.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&save).unwrap();
        let mut last = (sim.projectiles()[0].x, sim.projectiles()[0].y);
        let mut hit = false;
        for _ in 0..4 {
            sim.step(&[]);
            restored.step(&[]);
            let events = sim.drain_events();
            assert_eq!(events, restored.drain_events());
            assert_eq!(sim.state_hash(), restored.state_hash());
            assert_eq!(sim.save_bytes().unwrap(), restored.save_bytes().unwrap());
            let movement = events
                .iter()
                .find_map(|e| match e {
                    Event::ProjectileMoved { from, to, origin } => Some((*from, *to, *origin)),
                    _ => None,
                })
                .unwrap();
            assert_eq!(movement.0, last);
            assert_eq!(movement.2.unwrap().weapon, Some(123));
            last = movement.1;
            if let Some(index) = events
                .iter()
                .position(|e| matches!(e, Event::Impact { .. }))
            {
                assert!(events[..index]
                    .iter()
                    .any(|e| matches!(e, Event::ProjectileMoved { .. })));
                assert_eq!(last, (Fix::from_int(4), Fix::ZERO));
                assert!(sim.projectiles().is_empty());
                hit = true;
                break;
            }
        }
        assert!(hit);
        sim.step(&[]);
        assert!(!sim
            .drain_events()
            .iter()
            .any(|e| matches!(e, Event::ProjectileMoved { .. })));
    }

    #[test]
    fn projectile_travel_delays_the_hit() {
        let mut sim = Sim::new(5);
        // 256 leptons/tick over 4 cells (1024 leptons): hits land ~4 ticks after firing.
        let w = gun(50, 1, 10, Fix::from_int(1));
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::ZERO,
                y: Fix::ZERO,
                loco: terrain::Loco::Track,
                speed: Fix::from_int(4),
                hp: 200,
                armor: 0,
                weapon: Some(w),
            },
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(4),
                y: Fix::ZERO,
                loco: terrain::Loco::Track,
                speed: Fix::from_int(4),
                hp: 40,
                armor: 0,
                weapon: None,
            },
            Command::Attack { id: 1, target: 2 },
        ]);
        sim.step(&[]);
        let first = sim.drain_events();
        assert!(
            first.iter().any(|e| matches!(e, Event::Fired { .. })),
            "fired at once: {first:?}"
        );
        assert!(
            !first.iter().any(|e| matches!(e, Event::Hit { .. })),
            "but not yet hit: {first:?}"
        );
        let mut died_at = None;
        for t in 0..30 {
            sim.step(&[]);
            if sim
                .drain_events()
                .iter()
                .any(|e| matches!(e, Event::Died { .. }))
            {
                died_at = Some(t);
                break;
            }
        }
        assert!(died_at.is_some(), "projectile eventually kills");
    }

    fn tank_spec() -> UnitSpec {
        UnitSpec {
            loco: terrain::Loco::Track,
            speed: Fix::from_int(1),
            hp: 300,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        }
    }

    #[test]
    fn factory_draws_credits_stalls_cancels_and_rolls_out() {
        let mut sim = Sim::new(9);
        sim.set_terrain(TerrainGrid::new(0, 0, 12, 12));
        sim.set_credits(150);
        let produce = |kind| Command::Produce {
            factory: Factory::Vehicle,
            kind,
            product: Product::Unit(tank_spec()),
            cost: 100,
            ticks: 10,
        };
        // No war factory yet: the order waits and draws nothing.
        sim.step(&[produce(0)]);
        for _ in 0..20 {
            sim.step(&[]);
        }
        assert_eq!((sim.credits(), sim.production()[0].progress), (150, 0));
        sim.step(&[Command::PlaceBuilding {
            kind: 0,
            x: 2,
            y: 2,
            w: 3,
            h: 3,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::WarFactory,
        }]);
        let factory_id = sim.buildings()[0].id;
        // 10 ticks at full speed; the first runs in the placement tick.
        let mut produced = Vec::new();
        for _ in 0..12 {
            sim.step(&[]);
            for e in sim.drain_events() {
                if let Event::Produced { id, kind } = e {
                    produced.push((id, kind));
                }
            }
        }
        assert_eq!(produced, vec![(factory_id + 1, 0)]);
        assert_eq!(sim.credits(), 50);
        let u = &sim.units()[0];
        assert_eq!(u.owner, OWNER_PLAYER);
        // Rolled out just below the footprint (rows 2..5), not on it.
        assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (3, 5));
        // 50 credits left: a second 100-credit build stalls halfway.
        sim.step(&[produce(1)]);
        for _ in 0..30 {
            sim.step(&[]);
        }
        let o = sim.production()[0];
        assert_eq!((o.paid, sim.credits()), (50, 0));
        assert!(o.progress < o.total());
        // Cancel refunds what was drawn.
        sim.step(&[Command::CancelProduce {
            factory: Factory::Vehicle,
            kind: 1,
        }]);
        assert!(sim.production().is_empty());
        assert_eq!(sim.credits(), 50);
    }

    #[test]
    fn production_is_deterministic_and_hashed() {
        let run = |cancel: bool| {
            let mut sim = Sim::new(3);
            sim.set_terrain(TerrainGrid::new(0, 0, 8, 8));
            sim.set_credits(1000);
            sim.step(&[
                Command::PlaceBuilding {
                    kind: 0,
                    x: 0,
                    y: 0,
                    w: 2,
                    h: 2,
                    hp: 500,
                    armor: 0,
                    power: 0,
                    owner: OWNER_PLAYER,
                    role: Role::Barracks,
                },
                Command::Produce {
                    factory: Factory::Infantry,
                    kind: 2,
                    product: Product::Unit(tank_spec()),
                    cost: 200,
                    ticks: 50,
                },
            ]);
            for t in 0..20 {
                let cmds = if cancel && t == 5 {
                    vec![Command::CancelProduce {
                        factory: Factory::Infantry,
                        kind: 2,
                    }]
                } else {
                    Vec::new()
                };
                sim.step(&cmds);
            }
            sim.state_hash()
        };
        assert_eq!(run(false), run(false));
        assert_ne!(run(false), run(true));
    }

    fn yard_at(x: u16, y: u16) -> Command {
        Command::PlaceBuilding {
            kind: 0,
            x,
            y,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::ConstructionYard,
        }
    }

    fn plant_spec() -> BuildingSpec {
        BuildingSpec {
            w: 2,
            h: 2,
            hp: 750,
            armor: 0,
            power: 200,
            role: Role::Combat,
            adjacent: 2,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        }
    }

    fn build(kind: u16, spec: BuildingSpec) -> Command {
        Command::Produce {
            factory: Factory::Building,
            kind,
            product: Product::Building(spec),
            cost: 100,
            ticks: 10,
        }
    }

    /// Yard at (2,2)-(3,3), a finished 2x2 structure of kind 7 waiting.
    fn sim_with_ready(spec: BuildingSpec) -> Sim {
        let mut sim = Sim::new(5);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        sim.set_credits(1000);
        sim.step(&[yard_at(2, 2), build(7, spec)]);
        for _ in 0..12 {
            sim.step(&[]);
        }
        sim
    }

    #[test]
    fn yard_queues_share_power_and_funds_but_keep_separate_heads() {
        let mut sim = Sim::new(5);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        let defence = Command::Produce {
            factory: Factory::Defence,
            kind: 8,
            product: Product::Building(plant_spec()),
            cost: 100,
            ticks: 10,
        };
        let orders = [
            defence,
            build(7, plant_spec()),
            defence,
            build(9, plant_spec()),
        ];
        let preview = sim.production_with_pending(&orders);
        assert_eq!(preview.len(), 2);
        // Build order is reversed. The fixed queue priority still gives
        // Structures the first payment when only one is affordable.
        sim.set_credits(10);
        sim.step(&orders);
        assert_eq!(sim.production(), preview);
        sim.step(&[yard_at(2, 2)]);
        assert_eq!(
            (sim.production()[0].paid, sim.production()[1].paid),
            (0, 10)
        );
        assert_eq!(sim.credits(), 0);
        assert_eq!(
            sim.events()
                .iter()
                .filter(|e| matches!(e, Event::ProductionShortfall))
                .count(),
            1
        );
        sim.set_credits(190);
        sim.buildings[0].power = -100;
        sim.step(&[]);
        assert_eq!(sim.production_factor(), Fix::from_raw(128));
        assert_eq!(
            (sim.production()[0].paid, sim.production()[1].paid),
            (5, 15)
        );
        let stalled = sim.production().to_vec();
        sim.step(&[Command::Destroy {
            id: sim.buildings()[0].id,
        }]);
        sim.step(&[]);
        assert_eq!(sim.production(), stalled);
        assert_eq!(sim.credits(), 180);
        sim.step(&[yard_at(2, 2)]);
        sim.drain_events();
        let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        for _ in 0..23 {
            sim.step(&[]);
            restored.step(&[]);
            assert_eq!(sim.state_hash(), restored.state_hash());
        }
        assert_eq!(sim.credits(), 0);
        assert_eq!(
            sim.drain_events(),
            [Event::Ready { kind: 7 }, Event::Ready { kind: 8 }]
        );
        let ready = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        for kind in [7, 8] {
            let mut placed = ready.clone();
            placed.step(&[Command::PlaceProduced { kind, x: 4, y: 2 }]);
            assert_eq!(placed.buildings().last().unwrap().kind, kind);
            assert_eq!(placed.production().len(), 1);
            assert_ne!(placed.production()[0].kind, kind);
            assert!(placed.production()[0].done());
        }
    }

    #[test]
    fn structure_builds_then_waits_for_placement() {
        let mut sim = Sim::new(5);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        sim.set_credits(1000);
        // No construction yard: the order waits and draws nothing.
        sim.step(&[build(7, plant_spec())]);
        sim.step(&[]);
        assert_eq!((sim.credits(), sim.production()[0].progress), (1000, 0));
        sim.step(&[yard_at(2, 2)]);
        let mut ready = 0;
        for _ in 0..30 {
            sim.step(&[]);
            for e in sim.drain_events() {
                assert!(
                    !matches!(e, Event::Produced { .. }),
                    "structures never roll out"
                );
                if e == (Event::Ready { kind: 7 }) {
                    ready += 1;
                }
            }
        }
        assert_eq!(ready, 1, "Ready fires once");
        assert_eq!(sim.credits(), 900, "full cost drawn while building");
        assert!(sim.production()[0].done(), "held at the head of the queue");
        assert_eq!(sim.buildings().len(), 1);
    }

    #[test]
    fn placement_rejects_bad_spots_and_accepts_adjacent_ground() {
        let mut sim = sim_with_ready(plant_spec());
        let place = |x, y| Command::PlaceProduced { kind: 7, x, y };
        // A neutral tank parked at (5,2).
        sim.step(&[Command::Spawn {
            kind: 1,
            x: Fix::from_int(5) + Fix::from_raw(128),
            y: Fix::from_int(2) + Fix::from_raw(128),
            loco: terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        }]);
        let spec = plant_spec();
        assert!(!sim.can_place(OWNER_PLAYER, &spec, 2, 2), "on the yard");
        assert!(!sim.can_place(OWNER_PLAYER, &spec, 5, 2), "on a unit");
        assert!(
            !sim.can_place(OWNER_PLAYER, &spec, 7, 2),
            "3 cells from the base"
        );
        assert!(
            !sim.can_place(OWNER_PLAYER, &spec, 15, 2),
            "off the grid edge"
        );
        assert!(
            !sim.can_place(OWNER_ENEMY, &spec, 6, 2),
            "not the enemy's base"
        );
        assert!(
            sim.can_place(OWNER_PLAYER, &spec, 6, 2),
            "2 empty cells away"
        );
        for bad in [place(2, 2), place(5, 2), place(7, 2), place(15, 2)] {
            sim.step(&[bad]);
        }
        sim.step(&[Command::PlaceProduced {
            kind: 8,
            x: 6,
            y: 2,
        }]);
        assert_eq!(sim.buildings().len(), 1, "every bad placement ignored");
        assert_eq!(sim.production().len(), 1);
        sim.step(&[place(6, 2)]);
        let placed: Vec<_> = sim
            .drain_events()
            .into_iter()
            .filter(|e| matches!(e, Event::Placed { kind: 7, .. }))
            .collect();
        assert_eq!(placed.len(), 1);
        assert!(sim.production().is_empty());
        let b = sim.buildings().last().unwrap();
        assert_eq!((b.cell, b.size, b.owner), ((6, 2), (2, 2), OWNER_PLAYER));
        assert_eq!(sim.power(), (200, 0));
        let g = sim.terrain().unwrap();
        assert!(g.cell(7, 3).unwrap().building, "footprint blocks movement");
    }

    #[test]
    fn ready_structures_cannot_cover_an_absent_tile() {
        let spec = plant_spec();
        let mut sim = sim_with_ready(spec);
        assert!(sim.can_place(OWNER_PLAYER, &spec, 5, 2));
        let mut grid = TerrainGrid::from_tiles(
            0,
            0,
            16,
            16,
            (0..16).flat_map(|y| {
                (0..16).filter_map(move |x| ((x, y) != (6, 3)).then_some((x, y, 0, 13, 0)))
            }),
        );
        for b in sim.buildings() {
            grid.set_building(b.cell.0, b.cell.1, b.size.0, b.size.1, true);
        }
        sim.set_terrain(grid);
        assert!(!sim.can_place(OWNER_PLAYER, &spec, 5, 2));
        sim.step(&[Command::PlaceProduced {
            kind: 7,
            x: 5,
            y: 2,
        }]);
        assert_eq!(sim.buildings().len(), 1);
        assert!(
            sim.production()[0].done(),
            "rejected placement keeps the paid structure"
        );
    }

    #[test]
    fn placement_needs_flat_clear_land_and_base_buildings() {
        let mut sim = sim_with_ready(BuildingSpec {
            base_normal: false,
            ..plant_spec()
        });
        let spec = plant_spec();
        let mut grid = sim.terrain().unwrap().clone();
        grid.set_resource(5, 2, terrain::Overlay::Ore, 3);
        grid.cell_mut(5, 5).unwrap().ramp = 1;
        grid.cell_mut(0, 1).unwrap().ground = terrain::Ground::Water;
        sim.set_terrain(grid);
        assert!(
            !sim.can_place(OWNER_PLAYER, &spec, 4, 2),
            "ore under the footprint"
        );
        assert!(!sim.can_place(OWNER_PLAYER, &spec, 4, 5), "sloped cell");
        assert!(!sim.can_place(OWNER_PLAYER, &spec, 0, 0), "water");
        // A defence (BaseNormal=no) below the yard (rows 4-5) does not
        // extend the base: row 7 is 1 cell from it but 3 from the yard.
        sim.step(&[Command::PlaceProduced {
            kind: 7,
            x: 2,
            y: 4,
        }]);
        assert_eq!(sim.buildings().len(), 2, "defence placed");
        assert!(!sim.can_place(OWNER_PLAYER, &spec, 2, 7));
        assert!(
            sim.can_place(OWNER_PLAYER, &spec, 2, 6),
            "2 cells from the yard"
        );
    }

    #[test]
    fn power_counts_only_the_owners_buildings() {
        let mut sim = Sim::new(4);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        let plant = |x, power, owner| Command::PlaceBuilding {
            kind: 0,
            x,
            y: 0,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power,
            owner,
            role: Role::Combat,
        };
        sim.step(&[
            plant(0, 200, OWNER_PLAYER),
            plant(2, -150, OWNER_PLAYER),
            plant(4, -500, OWNER_ENEMY),
            plant(6, -300, OWNER_NEUTRAL),
        ]);
        assert_eq!(sim.power(), (200, 150));
        assert_eq!(sim.power_of(OWNER_ENEMY), (0, 500));
        assert!(!sim.low_power(), "other owners' drain is not the player's");
        assert_eq!(sim.production_factor(), Fix::ONE);
    }

    #[test]
    fn damaged_generator_scales_power_and_save_load_preserves_it() {
        let mut sim = Sim::new(4);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        let place = |x, power, owner| Command::PlaceBuilding {
            kind: 0,
            x,
            y: 0,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power,
            owner,
            role: Role::Combat,
        };
        sim.step(&[
            place(0, 200, OWNER_PLAYER),
            place(2, -150, OWNER_PLAYER),
            place(4, 200, OWNER_ENEMY),
        ]);
        assert_eq!(sim.power(), (200, 150));
        assert!(!sim.low_power());
        // Half health on the player plant halves its output. The base
        // goes low-power and production slows; drain stays at 150 even
        // when the consumer itself is damaged.
        sim.buildings[0].hp = 500;
        sim.buildings[1].hp = 10;
        assert_eq!(sim.power(), (100, 150));
        assert!(sim.low_power());
        assert!(sim.production_factor() < Fix::ONE);
        // Enemy output is isolated and still at full health.
        assert_eq!(sim.power_of(OWNER_ENEMY), (200, 0));
        sim.buildings[2].hp = 250;
        assert_eq!(sim.power_of(OWNER_ENEMY), (50, 0));
        assert_eq!(sim.power(), (100, 150), "enemy damage does not leak");
        // Save/load round-trips the damaged totals and the state hash.
        let bytes = sim.save_bytes().unwrap();
        let restored = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(restored.power(), (100, 150));
        assert_eq!(restored.power_of(OWNER_ENEMY), (50, 0));
        assert_eq!(restored.state_hash(), sim.state_hash());
        // Destroying the damaged plant removes its remaining output.
        let plant_id = sim.buildings[0].id;
        sim.step(&[Command::Destroy { id: plant_id }]);
        assert_eq!(sim.power(), (0, 150));
    }

    #[test]
    fn finished_structure_cancels_for_full_refund() {
        let mut sim = sim_with_ready(plant_spec());
        assert_eq!(sim.credits(), 900);
        sim.step(&[Command::CancelProduce {
            factory: Factory::Building,
            kind: 7,
        }]);
        assert_eq!(sim.credits(), 1000);
        assert!(sim.production().is_empty());
    }

    #[test]
    fn free_unit_rolls_out_and_starts_harvesting() {
        let harvester = UnitSpec {
            role: Role::Harvester,
            ..tank_spec()
        };
        let mut sim = sim_with_ready(BuildingSpec {
            role: Role::Refinery,
            free_unit: Some((3, harvester)),
            ..plant_spec()
        });
        let mut grid = sim.terrain().unwrap().clone();
        grid.set_resource(12, 12, terrain::Overlay::Ore, 5);
        sim.set_terrain(grid);
        sim.step(&[Command::PlaceProduced {
            kind: 7,
            x: 2,
            y: 5,
        }]);
        let u = sim.units().last().expect("free unit");
        assert_eq!(
            (u.kind, u.owner, u.role),
            (3, OWNER_PLAYER, Role::Harvester)
        );
        // Rolled out below the refinery footprint (rows 5-6), not on it.
        assert!(u.y.to_int_floor() >= 7);
        let id = u.id;
        let start = sim.credits();
        for _ in 0..600 {
            sim.step(&[]);
        }
        assert!(
            sim.credits() > start,
            "harvester delivered ore to the refinery"
        );
        assert!(sim.units().iter().any(|u| u.id == id));
    }

    #[test]
    fn deploy_accepts_refinery_with_base_normal_policy_and_rejects_other_roles() {
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
        let miner_kind = 5;
        let refinery_kind = 6;
        sim.step(&[Command::Spawn {
            kind: miner_kind,
            x: Fix::from_int(10) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: terrain::Loco::Track,
            speed: Fix::from_raw(32),
            hp: 1000,
            armor: 0,
            weapon: None,
        }]);
        let id = sim.units()[0].id;
        sim.step(&[
            Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitHealth { id, health: 128 },
        ]);
        let refinery = BuildingSpec {
            w: 2,
            h: 2,
            hp: 2000,
            armor: 3,
            power: 0,
            role: Role::Refinery,
            adjacent: 2,
            base_normal: false,
            free_unit: None,
            slaves: None,
            water_bound: false,
        };
        for role in [
            Role::Combat,
            Role::WarFactory,
            Role::Barracks,
            Role::Harvester,
        ] {
            let rejected = BuildingSpec { role, ..refinery };
            assert!(!sim.can_deploy(id, miner_kind, &rejected));
            sim.step(&[Command::Deploy {
                id,
                vehicle_kind: miner_kind,
                building_kind: refinery_kind,
                building: rejected,
            }]);
            assert!(sim.buildings().is_empty());
        }
        assert!(sim.can_deploy(id, miner_kind, &refinery));
        sim.step(&[Command::Deploy {
            id,
            vehicle_kind: miner_kind,
            building_kind: refinery_kind,
            building: refinery,
        }]);
        assert!(sim.units().is_empty());
        let [building] = sim.buildings() else {
            panic!("expected one deployed refinery");
        };
        assert_eq!(
            (
                building.kind,
                building.cell,
                building.size,
                building.hp,
                building.max_hp,
                building.role,
                building.base_normal,
                building.owner,
            ),
            (
                refinery_kind,
                (9, 9),
                (2, 2),
                1000,
                2000,
                Role::Refinery,
                false,
                OWNER_PLAYER,
            )
        );
        assert!(sim.drain_events().into_iter().any(|event| matches!(
            event,
            Event::Placed {
                kind,
                deployed_from: Some(from),
                ..
            } if kind == refinery_kind && from == miner_kind
        )));
        let plant = plant_spec();
        assert!(
            !sim.can_place(OWNER_PLAYER, &plant, 11, 9),
            "a BaseNormal=no deployed refinery cannot anchor base expansion"
        );
    }

    #[test]
    fn undeploy_restores_the_vehicle_and_rejects_a_blocked_or_wrong_structure() {
        let mut sim = Sim::new(11);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        let building_kind = 4;
        let vehicle_kind = 5;
        let vehicle = UnitSpec {
            hp: 2000,
            ..tank_spec()
        };
        sim.step(&[Command::PlaceBuilding {
            kind: building_kind,
            x: 4,
            y: 6,
            w: 2,
            h: 2,
            hp: 2000,
            armor: 3,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Refinery,
        }]);
        let id = sim.buildings()[0].id;
        sim.buildings[0].hp = 500;
        let combat = Command::PlaceBuilding {
            kind: 9,
            x: 8,
            y: 8,
            w: 1,
            h: 1,
            hp: 400,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        };
        sim.step(&[combat]);
        let combat_id = sim.buildings().iter().find(|b| b.kind == 9).unwrap().id;
        assert!(!sim.can_undeploy(combat_id, 9, &vehicle));
        let blocked = sim.next_id;
        sim.step(&[Command::Spawn {
            kind: 1,
            x: Fix::from_int(5) + Fix::from_raw(128),
            y: Fix::from_int(7) + Fix::from_raw(128),
            loco: terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 50,
            armor: 0,
            weapon: None,
        }]);
        assert!(!sim.can_undeploy(id, building_kind, &vehicle));
        sim.step(&[Command::Undeploy {
            id,
            building_kind,
            vehicle_kind,
            vehicle,
            packing_ticks: 0,
            destination: None,
        }]);
        assert_eq!(sim.buildings().len(), 2);
        sim.step(&[Command::Remove { id: blocked }]);
        assert!(sim.can_undeploy(id, building_kind, &vehicle));
        sim.step(&[
            Command::Undeploy {
                id,
                building_kind,
                vehicle_kind,
                vehicle,
                packing_ticks: 0,
                destination: None,
            },
            Command::Undeploy {
                id,
                building_kind,
                vehicle_kind,
                vehicle,
                packing_ticks: 0,
                destination: None,
            },
        ]);
        assert!(sim.buildings().iter().all(|b| b.id != id));
        let [unit] = sim.units() else {
            panic!("expected the packed vehicle");
        };
        assert_eq!(
            (
                unit.kind,
                unit.owner,
                unit.hp,
                unit.max_hp,
                unit.x.to_int_floor(),
                unit.y.to_int_floor(),
            ),
            (vehicle_kind, OWNER_PLAYER, 500, 2000, 5, 7)
        );
        assert!(sim.drain_events().into_iter().any(|event| matches!(
            event,
            Event::Undeployed {
                vehicle_kind: packed,
                building_kind: from,
                ..
            } if packed == vehicle_kind && from == building_kind
        )));
        let bytes = sim.save_bytes().unwrap();
        let restored = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(restored.state_hash(), sim.state_hash());
    }

    #[test]
    fn placement_is_deterministic_and_hashed() {
        let run = |place: bool| {
            let mut sim = sim_with_ready(plant_spec());
            let cmds = if place {
                vec![Command::PlaceProduced {
                    kind: 7,
                    x: 4,
                    y: 2,
                }]
            } else {
                Vec::new()
            };
            sim.step(&cmds);
            for _ in 0..5 {
                sim.step(&[]);
            }
            sim.state_hash()
        };
        assert_eq!(run(true), run(true));
        assert_ne!(run(true), run(false));
    }
}
