//! Typed Yuri's Revenge game data from `rulesmd.ini` + `artmd.ini`.
//!
//! Pure: callers supply parsed INIs (map overrides merged with
//! [`yr_formats::IniFile::merge_from`]) and get typed technos, weapons,
//! warheads and projectiles plus a validation report. Semantics and evidence:
//! `docs/formats/rules.md`.
//!
//! Unspecified keys stay `None` ("engine default"). Engine defaults are only
//! filled in where documented, so nothing here guesses a number the original
//! game would compute differently.

pub mod ai;
mod base_defence;
mod crates;
mod gattling;
mod missile;
mod radar_events;
pub use base_defence::{BaseDefences, SideDefences};
pub use crates::{CrateRules, Powerup, PowerupRule};
pub use gattling::{Gattling, GattlingStage};
pub use missile::Missile;
pub use radar_events::{OrderRules, RadarEventKind, RadarEvents};
pub mod value;

use std::collections::{BTreeMap, HashMap};
use value::{parse_list, parse_ref};
use yr_formats::{IniFile, IniSection};

pub use ai::AiData;
pub use value::{Armor, Decimal};

/// Hover vehicle locomotor CLSID from `rulesmd.ini` (`ROBO`, `LCRF`, `SAPC`, `YHVR`).
pub const HOVER_LOCOMOTOR: &str = "{4A582742-9839-11d1-B709-00A024DDAFD1}";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TechnoKind {
    Infantry,
    Vehicle,
    Aircraft,
    Building,
}

impl TechnoKind {
    pub const ALL: [TechnoKind; 4] = [
        TechnoKind::Infantry,
        TechnoKind::Vehicle,
        TechnoKind::Aircraft,
        TechnoKind::Building,
    ];

    /// The `rulesmd.ini` type list that registers this kind.
    pub fn list_section(self) -> &'static str {
        match self {
            TechnoKind::Infantry => "InfantryTypes",
            TechnoKind::Vehicle => "VehicleTypes",
            TechnoKind::Aircraft => "AircraftTypes",
            TechnoKind::Building => "BuildingTypes",
        }
    }
}

/// Art data from the `artmd.ini` section named by `Image=` (or the ID).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtInfo {
    pub section: String,
    /// `Voxel=yes`: drawn from `<image>.VXL` (+ turret/barrel) instead of SHP.
    pub voxel: bool,
    /// `Theater=yes`: the art file carries the theater extension
    /// (e.g. `.TEM`) instead of `.SHP` (terrain objects, overlays).
    pub theater: bool,
    /// `NewTheater=yes`: the art filename's second character is replaced
    /// by the theater letter (e.g. `GACNST` -> `GTCNST.SHP`), with the
    /// generic `G` variant as fallback (buildings).
    pub new_theater: bool,
    /// `Foundation=` footprint in cells, e.g. `4x4` (buildings).
    pub foundation: Option<(u8, u8)>,
    pub height: Option<u8>,
    pub cameo: Option<String>,
    pub alt_cameo: Option<String>,
    pub remapable: Option<bool>,
    /// `IsAnimDelayedFire=yes`: play `SpecialAnim` and hold fire for `DelayedFireDelay` ticks.
    pub anim_delayed_fire: bool,
    /// `DelayedFireDelay=`: ticks a delayed-fire building waits before shooting.
    pub delayed_fire_delay: Option<i64>,
    /// `DockingOffsetN=x,y,z` lepton offsets from the structure centre, indexed by `N` (0..64).
    pub docking_offsets: BTreeMap<u8, (i32, i32, i32)>,
    /// `ToOverlay=`: overlay ID placed on the map when a wall building finishes.
    pub to_overlay: Option<String>,
    /// `DamageLevels=`: number of visual damage stages in a wall SHP sheet.
    pub damage_levels: Option<i64>,
}

/// Structure turret art from `Turret=yes` and `TurretAnim=`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildingTurret {
    /// Model or animation stem from `TurretAnim=`.
    pub anim: String,
    /// `TurretAnimIsVoxel=`: true for `.VXL`/`.HVA`, false for `.SHP`.
    pub is_voxel: bool,
    /// `TurretAnimX=`: horizontal offset in pixels from the building art anchor.
    pub x: i32,
    /// `TurretAnimY=`: vertical offset in pixels from the building art anchor.
    pub y: i32,
    /// `TurretAnimZAdjust=`: depth bias (negative draws towards the viewer).
    pub z_adjust: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechnoType {
    pub id: String,
    pub kind: TechnoKind,
    /// Position in its type list (the engine's array index).
    pub index: usize,
    /// False when listed but without a rules section (engine defaults only).
    pub defined: bool,
    pub name: Option<String>,
    /// CSF label for the display name, e.g. `Name:HTNK`.
    pub ui_name: Option<String>,
    /// Building sidebar group, e.g. `BuildCat=Combat` for defences.
    pub build_category: Option<String>,
    pub strength: Option<i64>,
    /// Building `Power=` (positive produces, negative drains).
    pub power: Option<i64>,
    /// Powered weapons require a functioning grid even if the site drains no power.
    pub powered: Option<bool>,
    /// `Overpowerable=yes`: troopers with an electric assault weapon can
    /// charge this building instead of hurting it.
    pub overpowerable: Option<bool>,
    /// `ImmuneToPsionics=`: cannot be mind controlled. Buildings default to
    /// yes, everything else to no.
    pub immune_to_psionics: bool,
    /// `ImmuneToPsionicWeapons=`: takes no damage from a warhead with
    /// `PsychicDamage=yes`. Without it `ImmuneToPsionics=` decides.
    pub immune_to_psionic_weapons: bool,
    /// `ImmuneToRadiation=`: takes no damage from `Radiation=yes` warheads or
    /// radiation sites.
    pub immune_to_radiation: bool,
    /// `Fearless=`: infantry ignores fear/prone animation transitions.
    pub fearless: bool,
    /// `SelfHealing=`: heals 1 HP every `RepairRate` minutes regardless of rank.
    pub self_healing: bool,
    /// `TypeImmune=`: takes no damage from its own type on its own side.
    pub type_immune: bool,
    /// `UndeployDelay=`: frames before it packs up on its own.
    pub undeploy_delay: Option<i64>,
    pub armor: Option<Armor>,
    pub cost: Option<i64>,
    /// `BuildLimit=`: positive caps owned plus queued, negative caps match
    /// completions, zero forbids human construction. `None` means unlimited.
    pub build_limit: Option<i64>,
    pub engineer: Option<bool>,
    /// `C4=`: plants a charge on buildings.
    pub c4: bool,
    /// `CanC4=`: a building a charge may be planted on. Default yes.
    pub can_c4: bool,
    /// `Ivan=`: its attack sticks a bomb on the target.
    pub ivan: bool,
    /// `Bombable=`: may carry a bomb. Default yes.
    pub bombable: bool,
    /// `BombSight=`: cells within which it sees other sides' bombs.
    pub bomb_sight: Option<i64>,
    /// `AttackCursorOnFriendlies=`: attacks its own side without forced fire.
    pub attack_cursor_on_friendlies: bool,
    pub capturable: Option<bool>,
    pub produce_cash_startup: Option<i64>,
    pub produce_cash_amount: Option<i64>,
    pub produce_cash_delay: Option<i64>,
    pub infantry_gain_self_heal: Option<i64>,
    pub units_gain_self_heal: Option<i64>,
    pub repairable: Option<bool>,
    pub click_repairable: Option<bool>,
    /// `Crusher=`: drives over crushable infantry.
    pub crusher: Option<bool>,
    pub omni_crusher: Option<bool>,
    pub omni_crush_resistant: Option<bool>,
    /// `Crushable=`: infantry are crushable unless they say no.
    pub crushable: Option<bool>,
    /// `DeployedCrushable=`: overrides `Crushable=` in a firing position.
    pub deployed_crushable: Option<bool>,
    /// `Trainable=`: can be promoted. Units default to yes, buildings to no.
    pub trainable: Option<bool>,
    /// `VeteranAbilities=` and `EliteAbilities=`: bonuses gained at each rank.
    /// The elite list adds to the veteran one. No list means no bonuses.
    pub veteran_abilities: Vec<String>,
    pub elite_abilities: Vec<String>,
    /// `Insignificant=` and `DontScore=`: destroying it earns nothing.
    pub insignificant: Option<bool>,
    pub dont_score: Option<bool>,
    pub unsellable: Option<bool>,
    /// `Factory=`: what a building produces (`UnitType`, `InfantryType`,
    /// `BuildingType`, `AircraftType`).
    pub factory: Option<String>,
    /// `Harvester=`: gathers ore/gems for a refinery.
    pub harvester: Option<bool>,
    pub selectable: Option<bool>,
    pub invisible_in_game: Option<bool>,
    pub occupy_pip: Option<String>,
    pub occupier: Option<bool>,
    pub passengers: Option<i64>,
    pub passenger_size: Option<i64>,
    pub size_limit: Option<i64>,
    /// `DeployTime=`: transition time in game minutes.
    pub deploy_time: Option<Decimal>,
    /// `TooBigToFitUnderBridge=`: prevents routing under bridges.
    pub too_big_to_fit_under_bridge: Option<bool>,
    /// `EnterTransportSound=`: sound cue when a passenger boards.
    pub enter_transport_sound: Option<String>,
    /// `LeaveTransportSound=`: sound cue when a passenger exits.
    pub leave_transport_sound: Option<String>,
    /// `OpenTopped=`: passengers can shoot out while riding inside.
    pub open_topped: Option<bool>,
    /// `OpenTransportWeapon=`: weapon slot (`0` primary, `1` secondary, `-1` normal) when riding inside an open-topped transport.
    pub open_transport_weapon: Option<i64>,
    /// `Bunker=`: building acts as a Tank Bunker that houses a ground vehicle.
    pub bunker: Option<bool>,
    /// `Bunkerable=`: whether a vehicle may enter a Tank Bunker.
    pub bunkerable: Option<bool>,
    /// `NumberImpassableRows=`: how many rows of a building footprint block ground movement.
    pub number_impassable_rows: Option<i64>,
    pub ground_vehicle: bool,
    pub occupy_weapon: Option<String>,
    pub elite_occupy_weapon: Option<String>,
    pub can_occupy_fire: Option<bool>,
    pub can_be_occupied: Option<bool>,
    pub max_number_occupants: Option<i64>,
    /// Vehicle `DeploysInto=`: building type created by deployment.
    pub deploys_into: Option<String>,
    /// Building `UndeploysInto=`: vehicle type created when the structure packs up.
    pub undeploys_into: Option<String>,
    pub points: Option<i64>,
    pub tech_level: Option<i64>,
    pub sight: Option<i64>,
    /// Building `SpySat=`: reveals the whole map for its owner.
    pub spy_sat: Option<bool>,
    /// Building `GapGenerator=`: shrouds ground within `GapRadiusInCells` for rivals.
    pub gap_generator: Option<bool>,
    /// Building `GapRadiusInCells=`: radius in cells of the gap shroud.
    pub gap_radius_in_cells: Option<i64>,
    /// Building `PsychicDetectionRadius=`: radius in cells for enemy order detection.
    pub psychic_detection_radius: Option<i64>,
    pub has_radial_indicator: Option<bool>,
    pub concentric_radial_indicator: Option<bool>,
    pub speed: Option<i64>,
    pub rot: Option<i64>,
    pub owner: Vec<String>,
    pub prerequisite: Vec<String>,
    /// Alternative buildings (`PrerequisiteOverride=`): owning any one
    /// satisfies the prerequisite check in place of `Prerequisite=`.
    pub prerequisite_override: Vec<String>,
    /// Countries that alone may build it (`RequiredHouses=`, e.g. the
    /// British sniper) and countries that may not (`ForbiddenHouses=`).
    pub required_houses: Vec<String>,
    pub forbidden_houses: Vec<String>,
    /// Building `Adjacent=`: how many cells from an existing base
    /// building the footprint may be placed.
    pub adjacent: Option<i64>,
    /// Building `BaseNormal=`: whether it extends the buildable area
    /// (defences and walls say `no`).
    pub base_normal: Option<bool>,
    /// Building `FreeUnit=`: spawned beside it once placed (refinery
    /// harvesters).
    pub free_unit: Option<String>,
    /// `OrePurifier=yes`: deliveries of the owner earn `PurifierBonus` more.
    pub ore_purifier: Option<bool>,
    /// `FactoryPlant=yes`: the owner pays the `*CostBonus` shares below.
    pub factory_plant: Option<bool>,
    pub infantry_cost_bonus: Option<Decimal>,
    pub units_cost_bonus: Option<Decimal>,
    pub aircraft_cost_bonus: Option<Decimal>,
    pub buildings_cost_bonus: Option<Decimal>,
    pub defenses_cost_bonus: Option<Decimal>,
    /// `Cloning=yes`: infantry the owner trains also leave this building.
    pub cloning: Option<bool>,
    /// `CreateUnitSound=`: sound name played when a unit is created here.
    pub create_unit_sound: Option<String>,
    /// `Grinding=yes`: own units sent in are destroyed for their `Soylent`.
    pub grinding: Option<bool>,
    /// `Soylent=`: credits paid when this object is ground or sold.
    pub soylent: Option<i64>,
    /// `InfantryAbsorb=yes`: own infantry may enter and add `ExtraPower`.
    pub infantry_absorb: Option<bool>,
    /// `ExtraPower=`: power each absorbed infantry adds.
    pub extra_power: Option<i64>,
    pub refinery: Option<bool>,
    /// `ResourceDestination=`: accepts delivered ore/gems (includes Yuri's
    /// Slave Miner and its deployed refinery, which omit `Refinery=yes`).
    pub resource_destination: Option<bool>,
    /// `Enslaves=`: infantry type this structure or vehicle releases to gather.
    pub enslaves: Option<String>,
    /// `SlavesNumber=`: how many of `Enslaves=` stay in the field.
    pub slaves_number: Option<i64>,
    /// `SlaveRegenRate=`: ticks before a lost slave can be replaced.
    pub slave_regen_rate: Option<i64>,
    /// `SlaveReloadRate=`: ticks between releasing slaves.
    pub slave_reload_rate: Option<i64>,
    /// Use an alternate vehicle body while all spawn slots replenish.
    pub no_spawn_alt: bool,
    pub spawns_number: Option<i64>,
    pub spawn_regen_rate: Option<i64>,
    pub spawn_reload_rate: Option<i64>,
    /// `Slaved=`: this infantry type is released by an enslaving structure.
    pub slaved: Option<bool>,
    /// `Storage=`: bails a gatherer carries, or a structure's credit cap.
    pub storage: Option<i64>,
    /// `HarvestRate=`: ticks a slave spends gathering one bail.
    pub harvest_rate: Option<i64>,
    pub construction_yard: Option<bool>,
    /// Building `Radar=`: provides a radar display while operational.
    pub radar: Option<bool>,
    /// `RadarInvisible=`: explicit exclusion from the radar display.
    pub radar_invisible: Option<bool>,
    pub wall: Option<bool>,
    /// Building `WaterBound=`: must stand on water (shipyards).
    pub water_bound: Option<bool>,
    /// `Naval=`: shipyard on BuildingTypes, naval vehicle on VehicleTypes.
    pub naval: Option<bool>,
    /// `SpeedType=`: terrain movement class (`Foot`, `Track`, `Wheel`, `Float`, `Hover`).
    pub speed_type: Option<String>,
    /// `Locomotor=`: movement CLSID (e.g. hover locomotor).
    pub locomotor: Option<String>,
    /// `MovementZone=`: pathfinding domain (`Normal`, `Amphibious`, `AmphibiousDestroyer`, etc.).
    pub movement_zone: Option<String>,
    /// `PoweredUnit=`: requires an operational `PowersUnit=` structure of the same owner.
    pub powered_unit: Option<bool>,
    /// `PowersUnit=`: vehicle type ID kept online by this structure.
    pub powers_unit: Option<String>,
    /// `TogglePower=`: with `no`, low power does not stop the structure.
    pub toggle_power: Option<bool>,
    /// `Accelerates=`: accelerates up to full speed instead of starting at full speed.
    pub accelerates: Option<bool>,
    /// `BalloonHover=`: high-altitude hovering aircraft/jumpjet (`DISK`, `ZEP`, `JUMPJET`, `LUNR`).
    pub balloon_hover: Option<bool>,
    /// `ActivateSound=`: sound played when a powered unit comes back online.
    pub activate_sound: Option<String>,
    /// `DeactivateSound=`: sound played when a powered unit shuts down.
    pub deactivate_sound: Option<String>,
    /// `VoiceSelectDeactivated=`: selection voice while a powered unit is offline.
    pub voice_select_deactivated: Option<String>,
    /// `NavalTargeting=`: what it may shoot on water, and with which weapon.
    pub naval_targeting: Option<u8>,
    /// `LandTargeting=`: land target policy (0..=2).
    pub land_targeting: Option<u8>,
    /// `Underwater=`: classifies this type as underwater for `NavalTargeting`.
    pub underwater: Option<bool>,
    /// `Cloakable=`: can be out of sight, under water for a ship.
    pub cloakable: Option<bool>,
    /// `CloakingSpeed=`: frames of each cloaking stage.
    pub cloaking_speed: Option<i64>,
    /// `Sensors=`: brings up what is cloaked next to it. Infantry have it
    /// unless they say otherwise.
    pub sensors: Option<bool>,
    /// `SensorsSight=`: cells within which its owner sees what is cloaked.
    pub sensors_sight: Option<i64>,
    /// `Organic=`: living target (defaults true for InfantryTypes, false elsewhere).
    pub organic: Option<bool>,
    /// `Unnatural=`: immune to natural animal attacks and Giant Squid grabs.
    pub unnatural: Option<bool>,
    /// `OpportunityFire=`: fires while doing something else, such as moving.
    pub opportunity_fire: Option<bool>,
    /// `Natural=yes`: cannot attack anything `Unnatural`.
    pub natural: Option<bool>,
    /// `Parasiteable=no` refuses every parasite. Unset allows them.
    pub parasiteable: Option<bool>,
    /// `SuppressionThreshold=`: a blow greater than this on the host holds
    /// a parasite of this type for a while.
    pub suppression_threshold: Option<i64>,
    /// `GuardRange=`: cells this type looks for targets when idle. On a wall,
    /// how far away a second piece fills the line between them.
    pub guard_range: Option<Decimal>,
    /// `DefaultToGuardArea=yes`: guards the ground around it when idle.
    pub default_to_guard_area: Option<bool>,
    /// `ReselectIfLimboed=yes`: comes back selected after hiding in a shot
    /// or a victim.
    pub reselect_if_limboed: Option<bool>,
    /// `UnitRepair=yes`: a structure that services vehicles.
    pub unit_repair: Option<bool>,
    pub primary: Option<String>,
    pub secondary: Option<String>,
    /// Separate from the weapon slots a unit can fire on command.
    pub death_weapon: Option<String>,
    /// `Explodes=`: fire the death weapon when this object is destroyed.
    pub explodes: Option<bool>,
    /// `DeathWeaponDamageModifier=`: scales death-weapon damage. Default 1.
    pub death_weapon_damage_modifier: Option<Decimal>,
    /// `CanPassiveAquire=`: whether an idle unit picks its own targets.
    pub can_passive_acquire: Option<bool>,
    /// `CanRetaliate=`: whether the unit fires back when hit.
    pub can_retaliate: Option<bool>,
    /// `CanApproachTarget=`: whether a unit pursues targets found on guard.
    pub can_approach_target: Option<bool>,
    /// Lengths of Deploy and Undeploy for a directional secondary weapon.
    pub firing_stance: Option<(u8, u8)>,
    /// The same lengths for a secondary weapon that is not aimed.
    pub area_stance: Option<(u8, u8)>,
    pub elite_primary: Option<String>,
    pub elite_secondary: Option<String>,
    /// An aimed mounting. Continuously spinning tops have their own motion.
    pub aimed_turret: bool,
    /// `Turret=`, which defaults to yes on structures and to no elsewhere.
    pub has_turret: bool,
    pub gunner: bool,
    /// `IsChargeTurret=`: normal and elite weapons are `Weapon1` and
    /// `EliteWeapon1`, without a gunner selecting a slot.
    pub is_charge_turret: bool,
    /// Zero-based passenger mode, independent of the turret art index.
    pub ifv_mode: Option<u8>,
    /// Zero-based numbered weapons. A missing slot leaves a gap.
    pub weapons: BTreeMap<u8, String>,
    /// Same slot numbers as `weapons`. An elite entry never fills a gap there.
    pub elite_weapons: BTreeMap<u8, String>,
    /// Set by `IsGattling=yes` with a `WeaponStages`.
    pub gattling: Option<Gattling>,
    /// How much a computer prefers this building against each kind of force.
    pub anti_infantry_value: Option<i64>,
    pub anti_armor_value: Option<i64>,
    pub anti_air_value: Option<i64>,
    /// Counts as an aircraft when a computer weighs a force.
    pub considered_aircraft: Option<bool>,
    /// Building `Helipad=`: aircraft can take off, land and reload here.
    pub helipad: Option<bool>,
    /// Building `UnitReload=`: reloads docked units that require manual reload.
    pub unit_reload: Option<bool>,
    /// Building `NumberOfDocks=`: docking slots on this structure.
    pub number_of_docks: Option<i64>,
    /// `Dock=`: building IDs this type may dock with.
    pub dock: Vec<String>,
    /// `Ammo=`: rounds carried between reloads (`-1` or absent means unlimited).
    pub ammo: Option<i64>,
    /// `InitialAmmo=`: starting rounds when produced (`-1` or absent means full).
    pub initial_ammo: Option<i64>,
    /// `ManualReload=`: reloads only while docked on a `UnitReload=yes` building.
    pub manual_reload: Option<bool>,
    /// `AirportBound=`: must land on a matching `Dock=` structure and crashes if none remain.
    pub airport_bound: Option<bool>,
    /// `Fighter=`: strafes over targets and crashes in a curve.
    pub fighter: Option<bool>,
    /// `Landable=`: allowed to land on pads or ground.
    pub landable: Option<bool>,
    /// `PreventAttackMove=`: refuses attack-move orders.
    pub prevent_attack_move: Option<bool>,
    /// `FlightLevel=`: per-type cruising altitude in leptons above ground.
    pub flight_level: Option<i64>,
    /// `PipScale=`: status pip category (`Ammo`, `Passengers`, `Tiberium`, etc.).
    pub pip_scale: Option<String>,
    /// Building `SuperWeapon=`: the superweapon this structure grants.
    pub super_weapon: Option<String>,
    /// `Image=`, defaulting to the ID.
    pub image: String,
    pub art: Option<ArtInfo>,
    /// Separate turret art for structures with `Turret=yes` and `TurretAnim=`.
    pub turret: Option<BuildingTurret>,
}

impl TechnoType {
    /// Hover vehicle using the hover locomotor or `SpeedType=Hover` with an
    /// amphibious movement zone (excludes aircraft and balloon-hover types).
    pub fn is_hover_vehicle(&self) -> bool {
        self.kind == TechnoKind::Vehicle
            && self.considered_aircraft != Some(true)
            && self.balloon_hover != Some(true)
            && (self
                .locomotor
                .as_deref()
                .is_some_and(|l| l.eq_ignore_ascii_case(HOVER_LOCOMOTOR))
                || (self
                    .speed_type
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("Hover"))
                    && self.movement_zone.as_deref().is_some_and(|z| {
                        z.eq_ignore_ascii_case("Amphibious")
                            || z.eq_ignore_ascii_case("AmphibiousDestroyer")
                    })))
    }

    /// The weapon this type uses in place of `Primary`. A charge turret
    /// uses only its first numbered weapon, so a missing `WeaponCount`,
    /// `Weapon1` or slot leaves it unarmed.
    pub fn normal_weapon(&self) -> Option<&str> {
        if self.is_charge_turret {
            self.weapons.get(&0).map(String::as_str)
        } else {
            self.primary.as_deref()
        }
    }

    /// All 163 civilian hosts in the installed rules have a negative tech level.
    pub fn civilian_garrison(&self) -> bool {
        self.kind == TechnoKind::Building
            && self.can_be_occupied == Some(true)
            && self.tech_level.is_none_or(|level| level < 0)
    }

    /// All configured firing references, including elite slots. Keep the
    /// first spelling of a shared weapon. Combat selects a specific slot.
    pub fn all_weapons(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        let named = [
            &self.primary,
            &self.secondary,
            &self.elite_primary,
            &self.elite_secondary,
            &self.occupy_weapon,
        ];
        for w in named
            .into_iter()
            .flatten()
            .chain(self.weapons.values())
            .chain(&self.elite_occupy_weapon)
            .chain(self.elite_weapons.values())
        {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(w)) {
                out.push(w);
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeaponType {
    pub id: String,
    pub defined: bool,
    pub damage: Option<i64>,
    /// Rate of fire: frames between shots.
    pub rof: Option<i64>,
    /// In cells; `-2` is the RA2 "ignore range" special value.
    pub range: Option<Decimal>,
    pub minimum_range: Option<Decimal>,
    pub speed: Option<i64>,
    pub burst: Option<i64>,
    pub missile: Option<Missile>,
    /// Fires without turning towards its target.
    pub omni_fire: bool,
    /// `Suicide=yes`: firing this weapon destroys the unit that fired it.
    pub suicide: Option<bool>,
    /// `FireInTransport=`: whether a passenger may fire this from an open-topped transport.
    pub fire_in_transport: Option<bool>,
    /// `OpenToppedAnim=`: muzzle animation used when fired from an open-topped transport.
    pub open_topped_anim: Option<String>,
    /// `RadLevel=`: radiation left by this weapon.
    pub rad_level: Option<i64>,
    /// `FireOnce=`: weapon fires once per command/deployment instead of repeating.
    pub fire_once: Option<bool>,
    /// `InfiniteMindControl=`: takes victims past its number and pays for it.
    pub infinite_mind_control: bool,
    /// `AreaFire=`: goes off where the shooter stands.
    pub area_fire: bool,
    /// `LimboLaunch=`: the shooter leaves the map and becomes the shot.
    pub limbo_launch: bool,
    /// `NeverUse=`: lends its range to acquisition and movement.
    pub never_use: bool,
    pub is_laser: Option<bool>,
    pub laser_duration: Option<i64>,
    pub laser_inner_color: Option<[u8; 3]>,
    pub laser_outer_color: Option<[u8; 3]>,
    pub laser_outer_spread: Option<[u8; 3]>,
    pub is_house_color: Option<bool>,
    pub is_electric_bolt: Option<bool>,
    pub is_alternate_color: Option<bool>,
    pub is_rad_beam: Option<bool>,
    /// `IsSonic=`: sends a sonic wave that hurts what it passes.
    pub is_sonic: Option<bool>,
    /// `AmbientDamage=`: damage to what a wave passes.
    pub ambient_damage: Option<i64>,
    /// `DecloakToFire=`: a cloaked shooter comes out before it fires.
    pub decloak_to_fire: Option<bool>,
    pub projectile: Option<String>,
    pub warhead: Option<String>,
    pub report: Vec<String>,
}

impl WeaponType {
    /// Case-insensitive FNV-1a identity for presentation provenance. Consumers
    /// reject collisions rather than assigning art from an ambiguous source.
    pub fn source_id(&self) -> u64 {
        self.id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte.to_ascii_uppercase())).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    /// A distinct identity for the elite payload of a missile weapon. The
    /// ordinary id above stays unchanged for every existing weapon.
    pub fn elite_source_id(&self) -> u64 {
        let mut hash = self.source_id();
        for byte in b"\0ELITE" {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    pub fn source_id_for(&self, elite: bool) -> u64 {
        if elite && self.has_elite_missile() {
            self.elite_source_id()
        } else {
            self.source_id()
        }
    }

    pub fn has_elite_missile(&self) -> bool {
        self.missile
            .as_ref()
            .is_some_and(|m| m.elite_damage.is_some() || m.elite_warhead.is_some())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarheadType {
    pub id: String,
    pub defined: bool,
    /// Multiplier per armor type, `Verses=` order. `None` = not specified.
    pub verses: Option<[Decimal; 11]>,
    pub cell_spread: Option<Decimal>,
    /// `CellInset=`: cells inside `CellSpread` for AI auto-deploy (unused in stock YR).
    pub cell_inset: Option<i64>,
    pub percent_at_max: Option<Decimal>,
    pub affects_allies: Option<bool>,
    pub bullets: Option<bool>,
    pub mind_control: Option<bool>,
    pub temporal: Option<bool>,
    /// `PsychicDamage=`.
    pub psychic_damage: bool,
    /// `Radiation=`: warhead damage is ignored by `ImmuneToRadiation=yes` types.
    pub radiation: bool,
    /// `PenetratesBunker=`: warhead hits the vehicle inside an occupied Tank Bunker instead of the bunker.
    pub penetrates_bunker: Option<bool>,
    pub wall: Option<bool>,
    /// `Wood=`: warhead can hurt terrain objects and wooden walls.
    pub wood: Option<bool>,
    /// `WallAbsoluteDestroyer=`: warhead breaks any wall in one hit.
    pub wall_absolute_destroyer: Option<bool>,
    /// Warheads carrying any of these never let a hit split (#1804).
    pub ivan_bomb: Option<bool>,
    pub bomb_disarm: Option<bool>,
    pub electric_assault: Option<bool>,
    pub direct_rocker: Option<bool>,
    pub parasite: Option<bool>,
    pub is_locomotor: Option<bool>,
    pub airstrike: Option<bool>,
    pub makes_disguise: Option<bool>,
    /// `Sonic=`: also takes parasites off what it hits.
    pub sonic: Option<bool>,
    pub nuke_maker: Option<bool>,
}

impl WarheadType {
    /// Multiplier against `armor`; unspecified verses count as 100%
    /// (ModEnc "Verses"; to be confirmed against the oracle).
    pub fn verse(&self, armor: Armor) -> Decimal {
        self.verses.map_or(Decimal::ONE, |v| v[armor.index()])
    }
}

/// A superweapon from `[SuperWeaponTypes]` (plus any granted by a building
/// through `SuperWeapon=`). Behaviour fields stay verbatim where the engine
/// meaning is unverified; nothing here fires a superweapon yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuperWeaponType {
    pub id: String,
    pub defined: bool,
    /// CSF label for the display name, e.g. `Name:Nuke`.
    pub ui_name: Option<String>,
    pub name: Option<String>,
    /// `Type=` engine behaviour key, verbatim (e.g. `MultiMissile`).
    pub kind: Option<String>,
    /// `Action=` cursor/action key, verbatim.
    pub action: Option<String>,
    pub is_powered: Option<bool>,
    /// `RechargeTime=` in minutes, exact decimal.
    pub recharge_time: Option<Decimal>,
    pub show_timer: Option<bool>,
    pub disableable_from_shell: Option<bool>,
    pub sidebar_image: Option<String>,
    /// `WeaponType=`: weapon delivered by missile-style superweapons.
    pub weapon_type: Option<String>,
    /// `Range=` in cells.
    pub range: Option<Decimal>,
    pub line_multiplier: Option<i64>,
    pub pre_click: Option<bool>,
    pub post_click: Option<bool>,
    /// `PreDependent=`: superweapon that must be charged first.
    pub pre_dependent: Option<String>,
    pub recharge_voice: Option<String>,
    pub charging_voice: Option<String>,
    pub impatient_voice: Option<String>,
    pub suspend_voice: Option<String>,
    /// `SpecialSound=` / `StartSound=` sound-event names, verbatim.
    pub special_sound: Option<String>,
    pub start_sound: Option<String>,
    pub flash_sidebar_tab_frames: Option<i64>,
    pub ai_defend_against: Option<bool>,
}

/// Fallback values from `soundmd.ini` `[Defaults]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoundDefaults {
    pub fshift: Option<(i64, i64)>,
    pub min_volume: Option<i64>,
    /// `Range=` in cells.
    pub range: Option<Decimal>,
    pub volume: Option<i64>,
    pub limit: Option<i64>,
    /// `Type=` delivery tokens, whitespace separated in the file.
    pub event_type: Vec<String>,
    pub priority: Option<String>,
}

/// One `soundmd.ini` sound event. `sounds` keeps the file stems verbatim,
/// including the leading `$` some entries carry; the playback meaning of
/// that marker is unverified. Numeric ranges keep the first and last value
/// written in the file (a single value reads as both bounds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundEvent {
    pub id: String,
    /// Position in registration order (`[SoundList]` first).
    pub index: usize,
    /// False when listed but without a section (engine defaults only).
    pub defined: bool,
    pub sounds: Vec<String>,
    /// `Control=` tokens, e.g. `random interrupt`.
    pub control: Vec<String>,
    pub volume: Option<i64>,
    pub priority: Option<String>,
    /// `Type=` delivery tokens, whitespace separated in the file.
    pub event_type: Vec<String>,
    /// `Range=` in cells.
    pub range: Option<Decimal>,
    pub limit: Option<i64>,
    /// `Delay=` bounds in milliseconds.
    pub delay_ms: Option<(i64, i64)>,
    /// `FShift=` percent bounds.
    pub fshift: Option<(i64, i64)>,
    pub vshift: Option<i64>,
    pub min_volume: Option<i64>,
    pub loop_count: Option<i64>,
    pub attack: Option<i64>,
    pub decay: Option<i64>,
}

/// Typed `soundmd.ini`: the `[SoundList]` registry plus `[Defaults]`.
#[derive(Debug, Clone, Default)]
pub struct SoundData {
    pub events: Registry<SoundEvent>,
    pub defaults: SoundDefaults,
    pub issues: Vec<Issue>,
}

impl SoundData {
    pub fn load(sound: &IniFile) -> SoundData {
        Self::load_with_cancel(sound, &|| false)
            .expect("sound rule loading without cancellation cannot be cancelled")
    }

    pub fn load_with_cancel(
        sound: &IniFile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, &'static str> {
        if cancelled() {
            return Err(LOAD_CANCELLED);
        }
        let mut out = SoundData::default();
        let ids = type_list_with_cancel(sound, "SoundList", &mut out.issues, cancelled)?;
        // Listed duplicates still occupy their original registration indices.
        let mut next_index = ids.len();
        for (index, id) in ids.into_iter().enumerate() {
            check_rule_batch(index, cancelled)?;
            let event = load_sound_event(sound, &id, index, &mut out.issues);
            if !out.events.insert(&id, event) {
                out.issues.push(issue(
                    Severity::Note,
                    "SoundList",
                    format!("{id} listed twice; first kept"),
                ));
            }
        }
        // Unlisted sections follow the explicit list in source order.
        for (index, sec) in sound.sections.iter().enumerate() {
            check_rule_batch(index, cancelled)?;
            if sec.name.eq_ignore_ascii_case("SoundList")
                || sec.name.eq_ignore_ascii_case("Defaults")
                || out.events.contains(&sec.name)
            {
                continue;
            }
            let event = load_sound_event(sound, &sec.name, next_index, &mut out.issues);
            out.events.insert(&sec.name, event);
            next_index += 1;
        }
        out.defaults = load_sound_defaults(sound);
        if cancelled() {
            return Err(LOAD_CANCELLED);
        }
        Ok(out)
    }

    /// Effective `Volume=` percentage for a sound event. The event's own
    /// value wins; `[Defaults]` supplies the value for every event that
    /// does not declare one. `None` means neither declares a volume.
    pub fn volume(&self, id: &str) -> Option<i64> {
        self.events
            .get(id)
            .and_then(|event| event.volume)
            .or(self.defaults.volume)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectileType {
    pub id: String,
    pub defined: bool,
    pub arcing: Option<bool>,
    pub inviso: Option<bool>,
    pub flak_scatter: Option<bool>,
    pub anti_air: Option<bool>,
    pub anti_ground: Option<bool>,
    /// `SubjectToWalls=`: whether wall overlays block or intercept this projectile.
    pub subject_to_walls: Option<bool>,
    pub image: Option<String>,
    /// `ShrapnelWeapon=`: weapon fired from the point of impact (#1804).
    pub shrapnel_weapon: Option<String>,
    /// `ShrapnelCount=`: how many split shots leave the impact.
    pub shrapnel_count: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Legal and present in retail data, but worth knowing (e.g. a listed
    /// type without a section).
    Note,
    /// Likely a data bug: an unparseable value or a dangling reference.
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    pub section: String,
    pub message: String,
}

/// Ordered registry: insertion order plus case-insensitive lookup.
#[derive(Debug, Clone)]
pub struct Registry<T> {
    items: Vec<T>,
    index: HashMap<String, usize>,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Registry {
            items: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<T> Registry<T> {
    pub fn get(&self, id: &str) -> Option<&T> {
        self.index
            .get(&id.to_ascii_uppercase())
            .map(|&i| &self.items[i])
    }

    pub fn contains(&self, id: &str) -> bool {
        self.index.contains_key(&id.to_ascii_uppercase())
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn insert(&mut self, id: &str, item: T) -> bool {
        let key = id.to_ascii_uppercase();
        if self.index.contains_key(&key) {
            return false;
        }
        self.items.push(item);
        self.index.insert(key, self.items.len() - 1);
        true
    }
}

/// Movement and placement are separate keys in each land section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LandRule {
    pub foot: Option<Decimal>,
    pub track: Option<Decimal>,
    pub hover: Option<Decimal>,
    pub buildable: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LandRules {
    pub clear: LandRule,
    pub rough: LandRule,
    pub road: LandRule,
    pub water: LandRule,
    pub beach: LandRule,
    pub tiberium: LandRule,
    pub rock: LandRule,
}

impl LandRules {
    /// Read from the merged rules so the map can change a single key.
    pub fn load(ini: &IniFile) -> Self {
        let land = |name| {
            let section = ini.section(name);
            let speed = |key| {
                section?
                    .get(key)
                    .and_then(Decimal::parse)
                    .filter(|v| (Decimal::ZERO..=Decimal::ONE).contains(v))
            };
            LandRule {
                foot: speed("Foot"),
                track: speed("Track"),
                hover: speed("Hover"),
                buildable: section.and_then(|s| s.get_bool("Buildable")),
            }
        };
        Self {
            clear: land("Clear"),
            rough: land("Rough"),
            road: land("Road"),
            water: land("Water"),
            beach: land("Beach"),
            tiberium: land("Tiberium"),
            rock: land("Rock"),
        }
    }
}

/// Game-wide tuning from the general, combat and audiovisual sections.
/// `None` means the retail file does not specify it (engine default,
/// deliberately not guessed here).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Globals {
    pub land: LandRules,
    pub condition_red: Option<Decimal>,
    pub occupy_damage_multiplier: Option<Decimal>,
    pub occupy_rof_multiplier: Option<Decimal>,
    pub occupy_weapon_range: Option<Decimal>,
    pub bunker_damage_multiplier: Option<Decimal>,
    pub bunker_rof_multiplier: Option<Decimal>,
    pub bunker_weapon_range_bonus: Option<Decimal>,
    pub open_topped_range_bonus: Option<Decimal>,
    pub open_topped_damage_multiplier: Option<Decimal>,
    pub open_topped_warp_distance: Option<Decimal>,
    /// `[General] VeteranRatio`: multiple of its own value a unit must destroy
    /// for each level.
    pub veteran_ratio: Option<Decimal>,
    pub veteran_cap: Option<i64>,
    /// Multipliers for damage dealt, top speed and the firing interval.
    /// Damage taken is divided by `VeteranArmor`.
    pub veteran_combat: Option<Decimal>,
    pub veteran_speed: Option<Decimal>,
    pub veteran_rof: Option<Decimal>,
    pub veteran_armor: Option<Decimal>,
    pub build_speed: Option<Decimal>,
    pub buildup_time: Option<Decimal>,
    pub low_power_penalty_modifier: Option<Decimal>,
    pub min_low_power_production_speed: Option<Decimal>,
    pub max_low_power_production_speed: Option<Decimal>,
    pub wall_build_speed_coefficient: Option<Decimal>,
    pub refund_percent: Option<Decimal>,
    pub repair_percent: Option<Decimal>,
    pub repair_rate: Option<Decimal>,
    /// `[General] NormalTargetingDelay`: frames between two looks around for
    /// a target.
    pub normal_targeting_delay: Option<i64>,
    pub orders: OrderRules,
    pub radar_events: RadarEvents,
    /// `[General] CloakDelay`: game minutes a cloaked thing stays out once
    /// it has come out.
    pub cloak_delay: Option<Decimal>,
    /// `[General] CloakingStages`: steps from seen to cloaked.
    pub cloaking_stages: Option<i64>,
    /// Delay in game minutes between passenger exits, from `[Unload] Rate`.
    pub unload_rate: Option<Decimal>,
    /// `[General] FlightLevel`: default cruising altitude for aircraft in leptons.
    pub flight_level: Option<i64>,
    /// `[General] HoverHeight`: hover elevation above ground in leptons.
    pub hover_height: Option<i64>,
    /// `[General] HoverDampen`: damping factor on hover vertical bob.
    pub hover_dampen: Option<Decimal>,
    /// `[General] HoverBob`: minutes per vertical hover bob cycle.
    pub hover_bob: Option<Decimal>,
    /// `[General] HoverBoost`: speed multiplier on straightaway stretches.
    pub hover_boost: Option<Decimal>,
    /// `[General] HoverAcceleration`: minutes to accelerate to full speed.
    pub hover_acceleration: Option<Decimal>,
    /// `[General] HoverBrake`: minutes to decelerate to a stop.
    pub hover_brake: Option<Decimal>,
    /// `[General] Wake`: animation played behind non-infantry non-underwater movers on water.
    pub wake: Option<String>,
    /// `[General] ReloadRate`: game minutes per ammo round on a reloading pad.
    pub reload_rate: Option<Decimal>,
    /// `[General] PadAircraft`: aircraft types that dock at helipads.
    pub pad_aircraft: Vec<String>,
    /// `[General] SeparateAircraft`: whether helipads omit a free bundled aircraft.
    pub separate_aircraft: Option<bool>,
    pub repair_step: Option<i64>,
    /// Game minutes between two of those steps on a repair depot.
    pub urepair_rate: Option<Decimal>,
    pub self_heal_infantry_frames: Option<i64>,
    pub self_heal_infantry_amount: Option<i64>,
    pub self_heal_unit_frames: Option<i64>,
    pub self_heal_unit_amount: Option<i64>,
    /// `[General] AISafeDistance`: Chebyshev cells from the lowest id enemy
    /// building where script action 53 gathers. Retail rules use 20. The
    /// integer is stored when it parses. It is never an allocation size.
    /// The sim seats only values from 1 to 64 (`docs/formats/ai.md`).
    pub ai_safe_distance: Option<i64>,
    /// `[General] AITriggerSuccessWeightDelta`. Retail rules use 20. Added
    /// when a team that ran script action 49,0 dissolves. Stored when the
    /// text is an integer. It is never an allocation size.
    pub ai_trigger_success_weight_delta: Option<i64>,
    /// `[General] AITriggerFailureWeightDelta`. Retail rules use -50. Added
    /// when a team dissolves without action 49,0.
    pub ai_trigger_failure_weight_delta: Option<i64>,
    /// `[General] AITriggerTrackRecordCoefficient`. Retail rules use 1.
    /// Scales the failure history term. Kept when it parses as a decimal.
    pub ai_trigger_track_record_coefficient: Option<Decimal>,
    pub base_defences: BaseDefences,
    /// `[General] PrismType=`: the one building type that lends its shot.
    pub prism_type: Option<String>,
    /// `[General] PurifierBonus`: fraction an ore purifier adds to a delivery.
    pub purifier_bonus: Option<Decimal>,
    /// `[General] PrismSupportModifier=`: damage each helper adds, as a
    /// fraction of the firing tower's weapon damage.
    pub prism_support_modifier: Option<Decimal>,
    /// `[General] PrismSupportMax=`: most helpers for one shot.
    pub prism_support_max: Option<i64>,
    /// `[General] PrismSupportDelay=`: ticks a helper cannot fire after helping.
    pub prism_support_delay: Option<i64>,
    /// `[General] PrismSupportDuration=`: frames a support beam shows.
    pub prism_support_duration: Option<i64>,
    /// `[General] PrismSupportHeight=`: leptons above the firing tower a
    /// support beam ends at.
    pub prism_support_height: Option<i64>,
    /// `[CombatDamage] OverloadCount=`, `OverloadDamage=` and
    /// `OverloadFrames=`: victims held, damage and frames between hits.
    pub overload_count: Vec<i64>,
    pub overload_damage: Vec<i64>,
    pub overload_frames: Vec<i64>,
    /// `[CombatDamage] ControlledAnimationType=`: plays over a victim.
    pub controlled_animation_type: Option<String>,
    /// `[CombatDamage] MindControlAttackLineFrames=`: how long everybody
    /// sees the line to a new victim.
    pub mind_control_attack_line_frames: Option<i64>,
    /// `[CombatDamage] C4Delay=` in minutes and `C4Warhead=`.
    pub c4_delay: Option<Decimal>,
    pub c4_warhead: Option<String>,
    /// `[CombatDamage] IvanWarhead=`, `IvanDamage=` and `IvanTimedDelay=`:
    /// the blast of a stuck bomb and its fuse in frames.
    pub ivan_warhead: Option<String>,
    pub ivan_damage: Option<i64>,
    pub ivan_timed_delay: Option<i64>,
    /// `[CombatDamage] CanDetonateTimeBomb=` and `CanDetonateDeathBomb=`.
    pub can_detonate_time_bomb: bool,
    pub can_detonate_death_bomb: bool,
    /// `[CombatDamage] IvanIconFlickerRate=` in frames.
    pub ivan_icon_flicker_rate: Option<i64>,
    /// `[AudioVisual] BombTickingSound=` and `BombAttachSound=`.
    pub bomb_ticking_sound: Option<String>,
    pub bomb_attach_sound: Option<String>,
    pub ore_growth_rate: Option<Decimal>,
    pub tiberium_grows: Option<bool>,
    pub tiberium_spreads: Option<bool>,
    pub harvester_immune: Option<bool>,
    pub destroyable_bridges: Option<bool>,
    pub ballistic_scatter: Option<Decimal>,
    pub bridge_strength: Option<i64>,
    pub atom_damage: Option<i64>,
    pub ion_cannon_damage: Option<i64>,
    pub iron_curtain_duration: Option<i64>,
    pub iron_curtain_color: Option<i64>,
    pub iron_curtain_invoke_anim: Option<String>,
    pub weapon_nullify_anim: Option<String>,
    pub psychic_reveal_radius: Option<i64>,
    /// `[General] ForceShieldRadius` in cells.
    pub force_shield_radius: Option<i64>,
    /// `[General] ForceShieldDuration` in frames.
    pub force_shield_duration: Option<i64>,
    /// `[General] ForceShieldBlackoutDuration` in frames.
    pub force_shield_blackout_duration: Option<i64>,
    /// `[General] ForceShieldInvokeAnim` animation name.
    pub force_shield_invoke_anim: Option<String>,
    /// `[General] ForceShieldPlayFadeSoundTime` in frames before cover ends.
    pub force_shield_play_fade_sound_time: Option<i64>,
    /// `[AudioVisual] ForceShieldColor`, zero-based index into `[ColorAdd]`.
    pub force_shield_color: Option<i64>,
    /// `[ColorAdd]` RGB565 entries in first-seen key order. Invalid entries
    /// stay `None` so later indices keep their slot.
    pub color_add: Vec<Option<[u8; 3]>>,
    /// `[Radiation]` site lifetime, application, decay, tint and warhead settings.
    pub rad_duration_multiple: Option<i64>,
    pub rad_application_delay: Option<i64>,
    pub rad_level_max: Option<i64>,
    pub rad_level_delay: Option<i64>,
    pub rad_light_delay: Option<i64>,
    pub rad_level_factor: Option<Decimal>,
    pub rad_light_factor: Option<Decimal>,
    pub rad_tint_factor: Option<Decimal>,
    /// `[Radiation] RadColor` as RGB.
    pub rad_color: Option<[u8; 3]>,
    pub rad_site_warhead: Option<String>,
    /// `[AudioVisual] ChronoBeamColor` as RGB.
    pub chrono_beam_color: Option<[u8; 3]>,
    /// Generic `Prerequisite=` tokens and the buildings that satisfy them,
    /// from `PrerequisitePower=` etc. (`POWER`, `FACTORY`, `BARRACKS`,
    /// `RADAR`, `TECH`, `PROC`; `PROC` also takes `PrerequisiteProcAlternate`).
    pub prerequisite_groups: Vec<(String, Vec<String>)>,
    /// Type IDs explicitly listed by `PrerequisiteProcAlternate=`.
    pub prerequisite_proc_alternates: Vec<String>,
}

/// Skirmish defaults from `[MultiplayerDialogSettings]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkirmishDefaults {
    pub money: Option<i64>,
    pub min_money: Option<i64>,
    pub max_money: Option<i64>,
    pub unit_count: Option<i64>,
    pub tech_level: Option<i64>,
    pub fog_of_war: Option<bool>,
}

/// A playable house/country from `[Sides]` (GDI/Nod/ThirdSide/...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct House {
    pub id: String,
    /// The `[Sides]` list it belongs to (e.g. `GDI`, `Nod`, `ThirdSide`).
    pub side: String,
    pub color: Option<String>,
    /// `(hue, saturation, value)` 0-255 from `[Colors]`.
    pub color_hsv: Option<(i64, i64, i64)>,
    /// Art prefix letter (art `Suffix=`), e.g. `Allied`/`Soviet`.
    pub suffix: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Rules {
    pub infantry: Registry<TechnoType>,
    pub vehicles: Registry<TechnoType>,
    pub aircraft: Registry<TechnoType>,
    pub buildings: Registry<TechnoType>,
    pub weapons: Registry<WeaponType>,
    pub warheads: Registry<WarheadType>,
    pub projectiles: Registry<ProjectileType>,
    pub superweapons: Registry<SuperWeaponType>,
    pub globals: Globals,
    pub skirmish: SkirmishDefaults,
    pub crates: CrateRules,
    pub houses: Registry<House>,
    pub issues: Vec<Issue>,
}

pub const LOAD_CANCELLED: &str = "Rules loading cancelled";

fn check_rule_batch(index: usize, cancelled: &dyn Fn() -> bool) -> Result<(), &'static str> {
    if (index + 1).is_multiple_of(64) && cancelled() {
        return Err(LOAD_CANCELLED);
    }
    Ok(())
}

impl Rules {
    pub fn load(rules: &IniFile, art: &IniFile) -> Rules {
        Self::load_with_cancel(rules, art, &|| false)
            .expect("Rules loading without cancellation cannot be cancelled")
    }

    /// Build typed registries in their usual order, checking before every 64th
    /// entry in each list. A cancelled load returns no rules.
    pub fn load_with_cancel(
        rules: &IniFile,
        art: &IniFile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, &'static str> {
        let mut out = Rules::default();
        for kind in TechnoKind::ALL {
            for (index, id) in type_list(rules, kind.list_section(), &mut out.issues)
                .into_iter()
                .enumerate()
            {
                check_rule_batch(index, cancelled)?;
                let t = load_techno(rules, art, &id, kind, index, &mut out.issues);
                let reg = out.registry_mut(kind);
                if !reg.insert(&id, t) {
                    out.issues.push(issue(
                        Severity::Note,
                        kind.list_section(),
                        format!("{id} listed twice; first kept"),
                    ));
                }
            }
        }

        // Weapons exist when referenced (there is no weapon type list).
        let mut refs: Vec<(String, String)> = TechnoKind::ALL
            .iter()
            .flat_map(|&k| out.registry(k).iter())
            .flat_map(|t| {
                t.all_weapons()
                    .into_iter()
                    .map(|w| (w.to_string(), t.id.clone()))
            })
            .collect();
        // Append destruction-only weapons after all firing slots. They
        // cannot introduce a new owner for a spawned missile.
        let firing = refs.len();
        refs.extend(
            out.technos()
                .filter_map(|t| Some((t.death_weapon.clone()?, t.id.clone()))),
        );
        for (index, (w, user)) in refs.iter().enumerate() {
            check_rule_batch(index, cancelled)?;
            if out.weapons.contains(w) {
                continue;
            }
            let weapon = load_weapon(rules, w);
            if !weapon.defined {
                out.issues.push(issue(
                    Severity::Warning,
                    user,
                    format!("weapon {w} has no section"),
                ));
            }
            out.weapons.insert(w, weapon);
        }

        out.resolve_missiles(rules, &refs[..firing], cancelled)?;

        // Warheads: the [Warheads] list, then any referenced by weapons or [Radiation].
        let mut warhead_ids = type_list(rules, "Warheads", &mut out.issues);
        if let Some(rad_wh) = reference(rules.section("Radiation"), "RadSiteWarhead") {
            warhead_ids.push(rad_wh);
        }
        warhead_ids.extend(out.weapons.iter().filter_map(|w| w.warhead.clone()));
        warhead_ids.extend(
            out.weapons
                .iter()
                .filter_map(|w| Some(w.missile.as_ref()?.warhead.clone())),
        );
        warhead_ids.extend(
            out.weapons
                .iter()
                .filter_map(|w| w.missile.as_ref()?.elite_warhead.clone()),
        );
        for (index, id) in warhead_ids.into_iter().enumerate() {
            check_rule_batch(index, cancelled)?;
            if !out.warheads.contains(&id) {
                let wh = load_warhead(rules, &id, &mut out.issues);
                out.warheads.insert(&id, wh);
            }
        }

        let projectile_ids: Vec<String> = out
            .weapons
            .iter()
            .filter_map(|w| w.projectile.clone())
            .collect();
        for (index, id) in projectile_ids.into_iter().enumerate() {
            check_rule_batch(index, cancelled)?;
            if !out.projectiles.contains(&id) {
                let p = load_projectile(rules, &id);
                if !p.defined {
                    out.issues.push(issue(
                        Severity::Warning,
                        &id,
                        "projectile has no section".into(),
                    ));
                }
                out.projectiles.insert(&id, p);
            }
        }

        // Split weapons (#1804) are referenced by projectiles rather than
        // technos, so follow the chain until every fragment is registered.
        let mut queue: Vec<String> = out
            .projectiles
            .iter()
            .filter_map(|p| p.shrapnel_weapon.clone())
            .collect();
        while let Some(id) = queue.pop() {
            if out.weapons.contains(&id) {
                continue;
            }
            let weapon = load_weapon(rules, &id);
            if let Some(wid) = &weapon.warhead {
                if !out.warheads.contains(wid) {
                    let wh = load_warhead(rules, wid, &mut out.issues);
                    out.warheads.insert(wid, wh);
                }
            }
            if let Some(pid) = &weapon.projectile {
                if !out.projectiles.contains(pid) {
                    let p = load_projectile(rules, pid);
                    if let Some(next) = &p.shrapnel_weapon {
                        queue.push(next.clone());
                    }
                    out.projectiles.insert(pid, p);
                }
            }
            out.weapons.insert(&id, weapon);
        }

        // Superweapons: the [SuperWeaponTypes] list, then any granted by
        // buildings through `SuperWeapon=` (ChronoWarpSpecial only arrives
        // this way in retail).
        let mut super_ids = type_list(rules, "SuperWeaponTypes", &mut out.issues);
        super_ids.extend(
            TechnoKind::ALL
                .iter()
                .flat_map(|&k| out.registry(k).iter())
                .filter_map(|t| t.super_weapon.clone()),
        );
        for (index, id) in super_ids.into_iter().enumerate() {
            check_rule_batch(index, cancelled)?;
            if !out.superweapons.contains(&id) {
                let sw = load_superweapon(rules, &id, &mut out.issues);
                out.superweapons.insert(&id, sw);
            }
        }
        out.globals = load_globals(rules);
        out.skirmish = load_skirmish(rules);
        out.crates = crates::load(rules, &out.vehicles);
        out.houses = load_houses(rules, cancelled)?;
        Ok(out)
    }

    pub fn registry(&self, kind: TechnoKind) -> &Registry<TechnoType> {
        match kind {
            TechnoKind::Infantry => &self.infantry,
            TechnoKind::Vehicle => &self.vehicles,
            TechnoKind::Aircraft => &self.aircraft,
            TechnoKind::Building => &self.buildings,
        }
    }

    fn registry_mut(&mut self, kind: TechnoKind) -> &mut Registry<TechnoType> {
        match kind {
            TechnoKind::Infantry => &mut self.infantry,
            TechnoKind::Vehicle => &mut self.vehicles,
            TechnoKind::Aircraft => &mut self.aircraft,
            TechnoKind::Building => &mut self.buildings,
        }
    }

    /// Buildings that satisfy a generic prerequisite token such as
    /// `POWER`; `None` when `token` names a concrete type instead.
    pub fn prerequisite_group(&self, token: &str) -> Option<&[String]> {
        self.globals
            .prerequisite_groups
            .iter()
            .find(|(t, _)| t.eq_ignore_ascii_case(token))
            .map(|(_, ids)| ids.as_slice())
    }

    /// Resolve a presentation source id to its weapon and whether it names
    /// the elite missile payload. Ambiguous ids yield no weapon.
    pub fn weapon_for_source(&self, source: u64) -> Option<(&WeaponType, bool)> {
        let mut found = None;
        for w in self.weapons.iter() {
            let elite = if w.source_id() == source {
                false
            } else if w.has_elite_missile() && w.elite_source_id() == source {
                true
            } else {
                continue;
            };
            if found.is_some() {
                return None;
            }
            found = Some((w, elite));
        }
        found
    }

    pub fn unique_source(&self, source: u64) -> bool {
        self.weapon_for_source(source).is_some()
    }

    /// Presentation source ID for `[Radiation] RadSiteWarhead`, distinct from
    /// every weapon source ID.
    pub fn rad_site_source_id(&self) -> Option<u64> {
        let id = self.globals.rad_site_warhead.as_deref()?;
        if !self.warheads.get(id).is_some_and(|w| w.defined) {
            return None;
        }
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in b"RADSITE\0" {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        for byte in id.bytes() {
            hash ^= u64::from(byte.to_ascii_uppercase());
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        (!self.unique_source(hash)).then_some(hash)
    }

    /// Look a techno up in any of the four registries.
    pub fn techno(&self, id: &str) -> Option<&TechnoType> {
        TechnoKind::ALL
            .iter()
            .find_map(|&k| self.registry(k).get(id))
    }

    pub fn technos(&self) -> impl Iterator<Item = &TechnoType> {
        TechnoKind::ALL
            .into_iter()
            .flat_map(move |k| self.registry(k).iter())
    }

    /// Resolved `[AudioVisual] ForceShieldColor` entry from `[ColorAdd]` as
    /// validated RGB565 channels `(0..=31, 0..=63, 0..=31)`.
    pub fn force_shield_color_add(&self) -> Option<[u8; 3]> {
        let index = usize::try_from(self.globals.force_shield_color?).ok()?;
        self.globals.color_add.get(index).copied().flatten()
    }
}

/// Sound event names and fade threshold for the match's Force Shield.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForceShieldAudio {
    pub start_sound: Option<String>,
    pub fade_sound: Option<String>,
    pub fade_time: Option<u32>,
}

/// Resolve Force Shield sound settings from merged rules without hard-coding
/// the superweapon section name or sound event names.
pub fn force_shield_audio(rules: &IniFile, kinds: &[String]) -> ForceShieldAudio {
    let is_force_shield = |sec: &IniSection| {
        sec.get("Type")
            .is_some_and(|t| t.trim().eq_ignore_ascii_case("ForceShield"))
    };
    let section = kinds
        .iter()
        .filter_map(|kind| reference(rules.section(kind), "SuperWeapon"))
        .filter_map(|id| rules.section(&id))
        .find(|sec| is_force_shield(sec))
        .or_else(|| {
            let mut issues = Vec::new();
            type_list(rules, "SuperWeaponTypes", &mut issues)
                .into_iter()
                .filter_map(|id| rules.section(&id))
                .find(|sec| is_force_shield(sec))
        });
    let fade_time = int(rules.section("General"), "ForceShieldPlayFadeSoundTime")
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&t| t > 0);
    ForceShieldAudio {
        start_sound: reference(section, "StartSound"),
        fade_sound: reference(section, "SpecialSound"),
        fade_time,
    }
}

pub(crate) fn issue(severity: Severity, section: &str, message: String) -> Issue {
    Issue {
        severity,
        section: section.to_string(),
        message,
    }
}

/// Values of a type-list section in engine order. A reused index keeps its
/// first position but takes the last value (later lines overwrite).
pub(crate) fn type_list(rules: &IniFile, section: &str, issues: &mut Vec<Issue>) -> Vec<String> {
    type_list_with_cancel(rules, section, issues, &|| false)
        .expect("type list loading without cancellation cannot be cancelled")
}

fn type_list_with_cancel(
    rules: &IniFile,
    section: &str,
    issues: &mut Vec<Issue>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<String>, &'static str> {
    let Some(sec) = rules.section(section) else {
        issues.push(issue(
            Severity::Warning,
            section,
            "type list missing".into(),
        ));
        return Ok(Vec::new());
    };
    let mut keys: Vec<String> = Vec::new();
    let mut values: HashMap<String, String> = HashMap::new();
    for (index, (k, v)) in sec.entries.iter().enumerate() {
        check_rule_batch(index, cancelled)?;
        let key = k.to_ascii_uppercase();
        if values.insert(key.clone(), v.trim().to_string()).is_some() {
            issues.push(issue(
                Severity::Note,
                section,
                format!("index {k} reused; last value wins"),
            ));
        } else {
            keys.push(key);
        }
    }
    let mut ids = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        check_rule_batch(index, cancelled)?;
        ids.extend(parse_ref(&values[key]));
    }
    Ok(ids)
}

fn int(sec: Option<&IniSection>, key: &str) -> Option<i64> {
    sec?.get_i64(key)
}

fn rgb(sec: Option<&IniSection>, key: &str) -> Option<[u8; 3]> {
    let raw = sec?.get(key)?.split(';').next()?;
    let mut parts = raw.split(',');
    let mut next = || parts.next()?.trim().parse::<u8>().ok();
    let color = [next()?, next()?, next()?];
    parts.next().is_none().then_some(color)
}

/// Shared health threshold for damage smoke and building hit sounds.
pub fn condition_yellow(rules: &IniFile) -> Option<Decimal> {
    let value = rules.value("AudioVisual", "ConditionYellow")?;
    // Bound the whole part before the shared exact-decimal conversion.
    let number = value
        .trim()
        .strip_suffix('%')
        .unwrap_or(value.trim())
        .trim();
    let whole = number
        .strip_prefix('+')
        .unwrap_or(number)
        .split('.')
        .next()?;
    if !whole.is_empty() && whole.parse::<u64>().ok()? > 100 {
        return None;
    }
    let threshold = Decimal::parse(value)?;
    (threshold > Decimal::ZERO && threshold <= Decimal::ONE).then_some(threshold)
}

fn dec(sec: Option<&IniSection>, key: &str) -> Option<Decimal> {
    Decimal::parse(sec?.get(key)?)
}

fn reference(sec: Option<&IniSection>, key: &str) -> Option<String> {
    parse_ref(sec?.get(key)?)
}

fn string(sec: Option<&IniSection>, key: &str) -> Option<String> {
    sec?.get(key).map(str::to_string)
}

fn list(sec: Option<&IniSection>, key: &str) -> Vec<String> {
    sec.and_then(|s| s.get(key))
        .map(parse_list)
        .unwrap_or_default()
}

fn load_techno(
    rules: &IniFile,
    art: &IniFile,
    id: &str,
    kind: TechnoKind,
    index: usize,
    issues: &mut Vec<Issue>,
) -> TechnoType {
    let sec = rules.section(id);
    if sec.is_none() {
        issues.push(issue(
            Severity::Note,
            id,
            format!("listed in [{}] but has no section", kind.list_section()),
        ));
    }
    let armor = sec.and_then(|s| s.get("Armor")).map(|text| {
        let a = Armor::parse(text);
        if a.is_none() {
            issues.push(issue(
                Severity::Warning,
                id,
                format!("unknown Armor={text}"),
            ));
        }
        a
    });
    let mut weapons = BTreeMap::new();
    let mut elite_weapons = BTreeMap::new();
    if let Some(s) = sec {
        let count = s.get_i64("WeaponCount").unwrap_or(0).clamp(0, 64) as u8;
        for n in 1..=count {
            if let Some(w) = reference(Some(s), &format!("Weapon{n}")) {
                weapons.insert(n - 1, w);
            }
            if let Some(w) = reference(Some(s), &format!("EliteWeapon{n}")) {
                elite_weapons.insert(n - 1, w);
            }
        }
    }
    let image = reference(sec, "Image").unwrap_or_else(|| id.to_string());
    let art_sec = art.section(&image);
    let (firing_stance, area_stance) = (|| {
        let section = sec?;
        if kind != TechnoKind::Infantry
            || section.get_bool("Deployer") != Some(true)
            || section.get_bool("DeployFire") != Some(true)
        {
            return None;
        }
        let seq = art.section(art_sec?.get("Sequence")?.trim())?;
        let clip = |key: &str| {
            let mut fields = seq.get(key)?.split(',').map(str::trim);
            let start = fields.next()?.parse::<u16>().ok()?;
            let count = fields.next()?.parse::<u8>().ok()?;
            let stride = fields.next()?.parse::<u16>().ok()?;
            start
                .checked_add(stride.checked_mul(7)?)?
                .checked_add(count.into())?;
            (count > 0).then_some((count, stride))
        };
        let lengths = (clip("Deploy")?.0, clip("Undeploy")?.0);
        // Area powers also set DeployFire but lack directional firing poses.
        let aimed = clip("Deployed")?.1 != 0 && clip("DeployedFire").is_some_and(|c| c.1 != 0);
        Some(if aimed {
            (Some(lengths), None)
        } else {
            (None, Some(lengths))
        })
    })()
    .unwrap_or_default();
    let art_info = art_sec.map(|a| ArtInfo {
        section: a.name.clone(),
        voxel: a.get_bool("Voxel").unwrap_or(false),
        theater: a.get_bool("Theater").unwrap_or(false),
        new_theater: a.get_bool("NewTheater").unwrap_or(false),
        height: a.get("Height").and_then(|v| v.trim().parse().ok()),
        foundation: a.get("Foundation").and_then(|v| {
            let (w, h) = v.trim().split_once(['x', 'X'])?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        }),
        cameo: reference(Some(a), "Cameo"),
        alt_cameo: reference(Some(a), "AltCameo"),
        remapable: a.get_bool("Remapable"),
        anim_delayed_fire: a.get_bool("IsAnimDelayedFire").unwrap_or(false),
        delayed_fire_delay: a.get_i64("DelayedFireDelay"),
        docking_offsets: load_docking_offsets(a),
        to_overlay: reference(Some(a), "ToOverlay"),
        damage_levels: int(Some(a), "DamageLevels"),
    });
    if sec.is_some() && art_info.is_none() {
        issues.push(issue(
            Severity::Note,
            id,
            format!("no artmd.ini section [{image}]"),
        ));
    }
    TechnoType {
        id: id.to_string(),
        kind,
        index,
        defined: sec.is_some(),
        name: string(sec, "Name"),
        ui_name: string(sec, "UIName"),
        build_category: string(sec, "BuildCat"),
        strength: int(sec, "Strength"),
        power: int(sec, "Power"),
        powered: sec.and_then(|s| s.get_bool("Powered")),
        overpowerable: sec.and_then(|s| s.get_bool("Overpowerable")),
        immune_to_psionics: sec
            .and_then(|s| s.get_bool("ImmuneToPsionics"))
            .unwrap_or(kind == TechnoKind::Building),
        immune_to_psionic_weapons: (sec.and_then(|s| s.get_bool("ImmuneToPsionicWeapons")))
            .or_else(|| sec?.get_bool("ImmuneToPsionics"))
            .unwrap_or(kind == TechnoKind::Building),
        immune_to_radiation: sec.and_then(|s| s.get_bool("ImmuneToRadiation")) == Some(true),
        fearless: sec.and_then(|s| s.get_bool("Fearless")) == Some(true),
        self_healing: sec.and_then(|s| s.get_bool("SelfHealing")) == Some(true),
        type_immune: sec.and_then(|s| s.get_bool("TypeImmune")) == Some(true),
        undeploy_delay: int(sec, "UndeployDelay"),
        armor: armor.flatten(),
        cost: int(sec, "Cost"),
        build_limit: int(sec, "BuildLimit"),
        engineer: sec.and_then(|x| x.get_bool("Engineer")),
        c4: sec.and_then(|x| x.get_bool("C4")) == Some(true),
        can_c4: sec.and_then(|x| x.get_bool("CanC4")) != Some(false),
        ivan: sec.and_then(|x| x.get_bool("Ivan")) == Some(true),
        bombable: sec.and_then(|x| x.get_bool("Bombable")) != Some(false),
        bomb_sight: int(sec, "BombSight"),
        attack_cursor_on_friendlies: sec.and_then(|x| x.get_bool("AttackCursorOnFriendlies"))
            == Some(true),
        capturable: sec.and_then(|x| x.get_bool("Capturable")),
        produce_cash_startup: int(sec, "ProduceCashStartup"),
        produce_cash_amount: int(sec, "ProduceCashAmount"),
        produce_cash_delay: int(sec, "ProduceCashDelay"),
        infantry_gain_self_heal: int(sec, "InfantryGainSelfHeal"),
        units_gain_self_heal: int(sec, "UnitsGainSelfHeal"),
        repairable: sec.and_then(|x| x.get_bool("Repairable")),
        click_repairable: sec.and_then(|x| x.get_bool("ClickRepairable")),
        crusher: sec.and_then(|x| x.get_bool("Crusher")),
        omni_crusher: sec.and_then(|x| x.get_bool("OmniCrusher")),
        omni_crush_resistant: sec.and_then(|x| x.get_bool("OmniCrushResistant")),
        crushable: sec.and_then(|x| x.get_bool("Crushable")),
        deployed_crushable: sec.and_then(|x| x.get_bool("DeployedCrushable")),
        trainable: sec.and_then(|x| x.get_bool("Trainable")),
        veteran_abilities: list(sec, "VeteranAbilities"),
        elite_abilities: list(sec, "EliteAbilities"),
        insignificant: sec.and_then(|x| x.get_bool("Insignificant")),
        dont_score: sec.and_then(|x| x.get_bool("DontScore")),
        unsellable: sec.and_then(|x| x.get_bool("Unsellable")),
        factory: string(sec, "Factory"),
        harvester: sec.and_then(|x| x.get_bool("Harvester")),
        selectable: sec.and_then(|s| s.get_bool("Selectable")),
        invisible_in_game: sec.and_then(|s| s.get_bool("InvisibleInGame")),
        occupy_pip: reference(sec, "OccupyPip"),
        occupy_weapon: reference(sec, "OccupyWeapon"),
        elite_occupy_weapon: reference(sec, "EliteOccupyWeapon"),
        can_occupy_fire: sec.and_then(|x| x.get_bool("CanOccupyFire")),
        occupier: sec.and_then(|x| x.get_bool("Occupier")),
        passengers: int(sec, "Passengers"),
        passenger_size: int(sec, "Size"),
        size_limit: int(sec, "SizeLimit"),
        deploy_time: dec(sec, "DeployTime"),
        too_big_to_fit_under_bridge: sec.and_then(|x| x.get_bool("TooBigToFitUnderBridge")),
        enter_transport_sound: reference(sec, "EnterTransportSound"),
        leave_transport_sound: reference(sec, "LeaveTransportSound"),
        open_topped: sec.and_then(|x| x.get_bool("OpenTopped")),
        open_transport_weapon: int(sec, "OpenTransportWeapon"),
        bunker: sec.and_then(|x| x.get_bool("Bunker")),
        bunkerable: sec.and_then(|x| x.get_bool("Bunkerable")),
        number_impassable_rows: int(sec, "NumberImpassableRows"),
        ground_vehicle: kind == TechnoKind::Vehicle
            && sec.is_some_and(|s| {
                s.get_bool("Naval") != Some(true)
                    && s.get_bool("ConsideredAircraft") != Some(true)
                    && s.get("MovementZone").is_none_or(|v| {
                        v.eq_ignore_ascii_case("Normal") || v.eq_ignore_ascii_case("CrusherAll")
                    })
            }),
        can_be_occupied: sec.and_then(|x| x.get_bool("CanBeOccupied")),
        max_number_occupants: int(sec, "MaxNumberOccupants"),
        firing_stance,
        area_stance,
        deploys_into: reference(sec, "DeploysInto"),
        undeploys_into: reference(sec, "UndeploysInto"),
        points: int(sec, "Points"),
        tech_level: int(sec, "TechLevel"),
        sight: int(sec, "Sight"),
        spy_sat: sec.and_then(|x| x.get_bool("SpySat")),
        gap_generator: sec.and_then(|x| x.get_bool("GapGenerator")),
        gap_radius_in_cells: int(sec, "GapRadiusInCells"),
        psychic_detection_radius: int(sec, "PsychicDetectionRadius"),
        has_radial_indicator: sec.and_then(|x| x.get_bool("HasRadialIndicator")),
        concentric_radial_indicator: sec.and_then(|x| x.get_bool("ConcentricRadialIndicator")),
        speed: int(sec, "Speed"),
        rot: int(sec, "ROT"),
        owner: list(sec, "Owner"),
        prerequisite: list(sec, "Prerequisite"),
        prerequisite_override: list(sec, "PrerequisiteOverride"),
        required_houses: list(sec, "RequiredHouses"),
        forbidden_houses: list(sec, "ForbiddenHouses"),
        adjacent: int(sec, "Adjacent"),
        base_normal: sec.and_then(|x| x.get_bool("BaseNormal")),
        free_unit: reference(sec, "FreeUnit"),
        ore_purifier: sec.and_then(|x| x.get_bool("OrePurifier")),
        factory_plant: sec.and_then(|x| x.get_bool("FactoryPlant")),
        infantry_cost_bonus: sec
            .and_then(|s| s.get("InfantryCostBonus"))
            .and_then(Decimal::parse),
        units_cost_bonus: sec
            .and_then(|s| s.get("UnitsCostBonus"))
            .and_then(Decimal::parse),
        aircraft_cost_bonus: sec
            .and_then(|s| s.get("AircraftCostBonus"))
            .and_then(Decimal::parse),
        buildings_cost_bonus: sec
            .and_then(|s| s.get("BuildingsCostBonus"))
            .and_then(Decimal::parse),
        defenses_cost_bonus: sec
            .and_then(|s| s.get("DefensesCostBonus"))
            .and_then(Decimal::parse),
        cloning: sec.and_then(|x| x.get_bool("Cloning")),
        create_unit_sound: reference(sec, "CreateUnitSound"),
        grinding: sec.and_then(|x| x.get_bool("Grinding")),
        soylent: int(sec, "Soylent"),
        infantry_absorb: sec.and_then(|x| x.get_bool("InfantryAbsorb")),
        extra_power: int(sec, "ExtraPower"),
        refinery: sec.and_then(|x| x.get_bool("Refinery")),
        resource_destination: sec.and_then(|x| x.get_bool("ResourceDestination")),
        enslaves: reference(sec, "Enslaves"),
        slaves_number: int(sec, "SlavesNumber"),
        slave_regen_rate: int(sec, "SlaveRegenRate"),
        slave_reload_rate: int(sec, "SlaveReloadRate"),
        no_spawn_alt: sec.and_then(|s| s.get_bool("NoSpawnAlt")) == Some(true),
        spawns_number: int(sec, "SpawnsNumber"),
        spawn_regen_rate: int(sec, "SpawnRegenRate"),
        spawn_reload_rate: int(sec, "SpawnReloadRate"),
        slaved: sec.and_then(|x| x.get_bool("Slaved")),
        storage: int(sec, "Storage"),
        harvest_rate: int(sec, "HarvestRate"),
        construction_yard: sec.and_then(|x| x.get_bool("ConstructionYard")),
        radar: sec.and_then(|x| x.get_bool("Radar")),
        radar_invisible: sec.and_then(|x| x.get_bool("RadarInvisible")),
        wall: sec.and_then(|x| x.get_bool("Wall")),
        water_bound: sec.and_then(|x| x.get_bool("WaterBound")),
        naval: sec.and_then(|x| x.get_bool("Naval")),
        speed_type: reference(sec, "SpeedType"),
        locomotor: reference(sec, "Locomotor"),
        movement_zone: reference(sec, "MovementZone"),
        powered_unit: sec.and_then(|x| x.get_bool("PoweredUnit")),
        powers_unit: reference(sec, "PowersUnit"),
        toggle_power: sec.and_then(|x| x.get_bool("TogglePower")),
        accelerates: sec.and_then(|x| x.get_bool("Accelerates")),
        balloon_hover: sec.and_then(|x| x.get_bool("BalloonHover")),
        activate_sound: reference(sec, "ActivateSound"),
        deactivate_sound: reference(sec, "DeactivateSound"),
        voice_select_deactivated: reference(sec, "VoiceSelectDeactivated"),
        // ModEnc: every value without a meaning of its own acts like 5.
        naval_targeting: int(sec, "NavalTargeting").map(|v| u8::try_from(v).unwrap_or(5)),
        land_targeting: int(sec, "LandTargeting").and_then(|v| u8::try_from(v).ok()),
        underwater: sec.and_then(|x| x.get_bool("Underwater")),
        cloakable: sec.and_then(|x| x.get_bool("Cloakable")),
        cloaking_speed: int(sec, "CloakingSpeed"),
        sensors: sec.and_then(|x| x.get_bool("Sensors")),
        sensors_sight: int(sec, "SensorsSight"),
        organic: sec.and_then(|x| x.get_bool("Organic")),
        unnatural: sec.and_then(|x| x.get_bool("Unnatural")),
        opportunity_fire: sec.and_then(|x| x.get_bool("OpportunityFire")),
        natural: sec.and_then(|x| x.get_bool("Natural")),
        parasiteable: sec.and_then(|x| x.get_bool("Parasiteable")),
        suppression_threshold: int(sec, "SuppressionThreshold"),
        guard_range: dec(sec, "GuardRange"),
        default_to_guard_area: sec.and_then(|x| x.get_bool("DefaultToGuardArea")),
        reselect_if_limboed: sec.and_then(|x| x.get_bool("ReselectIfLimboed")),
        unit_repair: sec.and_then(|x| x.get_bool("UnitRepair")),
        primary: reference(sec, "Primary"),
        secondary: reference(sec, "Secondary"),
        death_weapon: reference(sec, "DeathWeapon"),
        explodes: sec.and_then(|x| x.get_bool("Explodes")),
        death_weapon_damage_modifier: dec(sec, "DeathWeaponDamageModifier"),
        can_passive_acquire: sec.and_then(|x| x.get_bool("CanPassiveAquire")),
        can_retaliate: sec.and_then(|x| x.get_bool("CanRetaliate")),
        can_approach_target: sec.and_then(|x| x.get_bool("CanApproachTarget")),
        elite_primary: reference(sec, "ElitePrimary"),
        elite_secondary: reference(sec, "EliteSecondary"),
        aimed_turret: sec.and_then(|s| s.get_bool("Turret")) == Some(true)
            && sec.and_then(|s| s.get_bool("TurretSpins")) != Some(true),
        has_turret: sec
            .and_then(|s| s.get_bool("Turret"))
            .unwrap_or(kind == TechnoKind::Building),
        gunner: sec.and_then(|s| s.get_bool("Gunner")) == Some(true),
        is_charge_turret: sec.and_then(|s| s.get_bool("IsChargeTurret")) == Some(true),
        ifv_mode: int(sec, "IFVMode").and_then(|n| n.try_into().ok()),
        weapons,
        elite_weapons,
        gattling: gattling::load(sec),
        anti_infantry_value: int(sec, "AntiInfantryValue"),
        anti_armor_value: int(sec, "AntiArmorValue"),
        anti_air_value: int(sec, "AntiAirValue"),
        considered_aircraft: sec.and_then(|s| s.get_bool("ConsideredAircraft")),
        helipad: sec.and_then(|s| s.get_bool("Helipad")),
        unit_reload: sec.and_then(|s| s.get_bool("UnitReload")),
        number_of_docks: int(sec, "NumberOfDocks"),
        dock: list(sec, "Dock"),
        ammo: int(sec, "Ammo"),
        initial_ammo: int(sec, "InitialAmmo"),
        manual_reload: sec.and_then(|s| s.get_bool("ManualReload")),
        airport_bound: sec.and_then(|s| s.get_bool("AirportBound")),
        fighter: sec.and_then(|s| s.get_bool("Fighter")),
        landable: sec.and_then(|s| s.get_bool("Landable")),
        prevent_attack_move: sec.and_then(|s| s.get_bool("PreventAttackMove")),
        flight_level: int(sec, "FlightLevel"),
        pip_scale: reference(sec, "PipScale"),
        super_weapon: reference(sec, "SuperWeapon"),
        image,
        art: art_info,
        turret: building_turret(kind, sec, art_sec),
    }
}

/// ModEnc: a turret is drawn only when the structure's art sets
/// `NewTheater=yes`. All eight installed types do.
fn building_turret(
    kind: TechnoKind,
    sec: Option<&IniSection>,
    art: Option<&IniSection>,
) -> Option<BuildingTurret> {
    if kind != TechnoKind::Building || art?.get_bool("NewTheater") != Some(true) {
        return None;
    }
    let sec = sec?;
    if sec.get_bool("Turret") != Some(true) {
        return None;
    }
    let anim = sec.get("TurretAnim")?.trim();
    if anim.is_empty()
        || anim.len() > 64
        || !anim
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return None;
    }
    let coord = |key: &str, limit: i32| match sec.get(key) {
        None => Some(0),
        Some(raw) => raw
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|v| v.checked_abs().is_some_and(|a| a <= limit)),
    };
    Some(BuildingTurret {
        anim: anim.to_string(),
        is_voxel: sec.get_bool("TurretAnimIsVoxel").unwrap_or(false),
        x: coord("TurretAnimX", 512)?,
        y: coord("TurretAnimY", 512)?,
        z_adjust: coord("TurretAnimZAdjust", 4096)?,
    })
}

fn load_docking_offsets(sec: &IniSection) -> BTreeMap<u8, (i32, i32, i32)> {
    const MAX_DOCKS: u8 = 64;
    const MAX_OFFSET: i32 = 32_768;
    let mut offsets = BTreeMap::new();
    for slot in 0..MAX_DOCKS {
        let Some(raw) = sec.get(&format!("DockingOffset{slot}")) else {
            continue;
        };
        let raw = raw.split(';').next().unwrap_or_default();
        let mut parts = raw.split(',').map(str::trim);
        let mut coord = || {
            parts
                .next()?
                .parse::<i32>()
                .ok()
                .filter(|v| v.checked_abs().is_some_and(|a| a <= MAX_OFFSET))
        };
        if let (Some(x), Some(y), Some(z), None) = (coord(), coord(), coord(), parts.next()) {
            offsets.insert(slot, (x, y, z));
        }
    }
    offsets
}

fn load_weapon(rules: &IniFile, id: &str) -> WeaponType {
    let sec = rules.section(id);
    WeaponType {
        id: id.to_string(),
        defined: sec.is_some(),
        damage: int(sec, "Damage"),
        rof: int(sec, "ROF"),
        range: dec(sec, "Range"),
        minimum_range: dec(sec, "MinimumRange"),
        speed: int(sec, "Speed"),
        burst: int(sec, "Burst"),
        missile: None,
        omni_fire: sec.and_then(|s| s.get_bool("OmniFire")) == Some(true),
        suicide: sec.and_then(|s| s.get_bool("Suicide")),
        fire_in_transport: sec.and_then(|s| s.get_bool("FireInTransport")),
        open_topped_anim: reference(sec, "OpenToppedAnim"),
        rad_level: int(sec, "RadLevel"),
        fire_once: sec.and_then(|s| s.get_bool("FireOnce")),
        is_sonic: sec.and_then(|s| s.get_bool("IsSonic")),
        ambient_damage: int(sec, "AmbientDamage"),
        decloak_to_fire: sec.and_then(|s| s.get_bool("DecloakToFire")),
        area_fire: sec.and_then(|s| s.get_bool("AreaFire")) == Some(true),
        limbo_launch: sec.and_then(|s| s.get_bool("LimboLaunch")) == Some(true),
        never_use: sec.and_then(|s| s.get_bool("NeverUse")) == Some(true),
        infinite_mind_control: sec.and_then(|s| s.get_bool("InfiniteMindControl")) == Some(true),
        is_laser: sec.and_then(|s| s.get_bool("IsLaser")),
        laser_duration: int(sec, "LaserDuration"),
        laser_inner_color: rgb(sec, "LaserInnerColor"),
        laser_outer_color: rgb(sec, "LaserOuterColor"),
        laser_outer_spread: rgb(sec, "LaserOuterSpread"),
        is_house_color: sec.and_then(|s| s.get_bool("IsHouseColor")),
        is_electric_bolt: sec.and_then(|s| s.get_bool("IsElectricBolt")),
        is_alternate_color: sec.and_then(|s| s.get_bool("IsAlternateColor")),
        is_rad_beam: sec.and_then(|s| s.get_bool("IsRadBeam")),
        projectile: reference(sec, "Projectile"),
        warhead: reference(sec, "Warhead"),
        report: sec
            .and_then(|s| s.get("Report"))
            .map(parse_list)
            .unwrap_or_default(),
    }
}

fn load_warhead(rules: &IniFile, id: &str, issues: &mut Vec<Issue>) -> WarheadType {
    let sec = rules.section(id);
    if sec.is_none() {
        issues.push(issue(
            Severity::Warning,
            id,
            "warhead has no section".into(),
        ));
    }
    let verses = sec.and_then(|s| s.get("Verses")).and_then(|text| {
        let parts: Vec<Option<Decimal>> = text.split(',').map(Decimal::parse).collect();
        if parts.len() != 11 || parts.iter().any(Option::is_none) {
            issues.push(issue(
                Severity::Warning,
                id,
                format!("Verses needs 11 values, got {text}"),
            ));
            return None;
        }
        let mut v = [Decimal::ONE; 11];
        for (slot, p) in v.iter_mut().zip(parts) {
            *slot = p.unwrap_or(Decimal::ONE);
        }
        Some(v)
    });
    WarheadType {
        id: id.to_string(),
        defined: sec.is_some(),
        verses,
        cell_spread: dec(sec, "CellSpread"),
        cell_inset: int(sec, "CellInset"),
        percent_at_max: dec(sec, "PercentAtMax"),
        affects_allies: sec.and_then(|s| s.get_bool("AffectsAllies")),
        bullets: sec.and_then(|s| s.get_bool("Bullets")),
        mind_control: sec.and_then(|s| s.get_bool("MindControl")),
        temporal: sec.and_then(|s| s.get_bool("Temporal")),
        psychic_damage: sec.and_then(|s| s.get_bool("PsychicDamage")) == Some(true),
        radiation: sec.and_then(|s| s.get_bool("Radiation")) == Some(true),
        penetrates_bunker: sec.and_then(|s| s.get_bool("PenetratesBunker")),
        wall: sec.and_then(|s| s.get_bool("Wall")),
        wood: sec.and_then(|s| s.get_bool("Wood")),
        wall_absolute_destroyer: sec.and_then(|s| s.get_bool("WallAbsoluteDestroyer")),
        ivan_bomb: sec.and_then(|s| s.get_bool("IvanBomb")),
        bomb_disarm: sec.and_then(|s| s.get_bool("BombDisarm")),
        electric_assault: sec.and_then(|s| s.get_bool("ElectricAssault")),
        direct_rocker: sec.and_then(|s| s.get_bool("DirectRocker")),
        parasite: sec.and_then(|s| s.get_bool("Parasite")),
        is_locomotor: sec.and_then(|s| s.get_bool("IsLocomotor")),
        airstrike: sec.and_then(|s| s.get_bool("Airstrike")),
        makes_disguise: sec.and_then(|s| s.get_bool("MakesDisguise")),
        sonic: sec.and_then(|s| s.get_bool("Sonic")),
        nuke_maker: sec.and_then(|s| s.get_bool("NukeMaker")),
    }
}

fn load_projectile(rules: &IniFile, id: &str) -> ProjectileType {
    let sec = rules.section(id);
    let flag = |k: &str| sec.and_then(|s| s.get_bool(k));
    ProjectileType {
        id: id.to_string(),
        defined: sec.is_some(),
        arcing: flag("Arcing"),
        inviso: flag("Inviso"),
        flak_scatter: flag("FlakScatter"),
        anti_air: flag("AA"),
        anti_ground: flag("AG"),
        subject_to_walls: flag("SubjectToWalls"),
        image: reference(sec, "Image"),
        shrapnel_weapon: reference(sec, "ShrapnelWeapon"),
        shrapnel_count: int(sec, "ShrapnelCount"),
    }
}

fn load_superweapon(rules: &IniFile, id: &str, issues: &mut Vec<Issue>) -> SuperWeaponType {
    let sec = rules.section(id);
    if sec.is_none() {
        issues.push(issue(
            Severity::Warning,
            id,
            "superweapon has no section".into(),
        ));
    }
    let flag = |k: &str| sec.and_then(|s| s.get_bool(k));
    SuperWeaponType {
        id: id.to_string(),
        defined: sec.is_some(),
        ui_name: string(sec, "UIName"),
        name: string(sec, "Name"),
        kind: string(sec, "Type"),
        action: string(sec, "Action"),
        is_powered: flag("IsPowered"),
        recharge_time: dec(sec, "RechargeTime"),
        show_timer: flag("ShowTimer"),
        disableable_from_shell: flag("DisableableFromShell"),
        sidebar_image: reference(sec, "SidebarImage"),
        weapon_type: reference(sec, "WeaponType"),
        range: dec(sec, "Range"),
        line_multiplier: int(sec, "LineMultiplier"),
        pre_click: flag("PreClick"),
        post_click: flag("PostClick"),
        pre_dependent: reference(sec, "PreDependent"),
        recharge_voice: reference(sec, "RechargeVoice"),
        charging_voice: reference(sec, "ChargingVoice"),
        impatient_voice: reference(sec, "ImpatientVoice"),
        suspend_voice: reference(sec, "SuspendVoice"),
        special_sound: reference(sec, "SpecialSound"),
        start_sound: reference(sec, "StartSound"),
        flash_sidebar_tab_frames: int(sec, "FlashSidebarTabFrames"),
        ai_defend_against: flag("AIDefendAgainst"),
    }
}

/// Whitespace-separated tokens of `key` (sound `Control=`/`Type=`/`Sounds=`).
fn tokens(sec: Option<&IniSection>, key: &str) -> Vec<String> {
    sec.and_then(|s| s.get(key))
        .map(|v| v.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

/// First and last integer written for `key`; one value reads as both bounds.
fn int_bounds(sec: Option<&IniSection>, key: &str) -> Option<(i64, i64)> {
    let values: Vec<i64> = sec
        .and_then(|s| s.get(key))?
        .split_whitespace()
        .filter_map(|t| t.parse().ok())
        .collect();
    Some((*values.first()?, *values.last()?))
}

fn load_sound_event(
    sound: &IniFile,
    id: &str,
    index: usize,
    issues: &mut Vec<Issue>,
) -> SoundEvent {
    let sec = sound.section(id);
    if sec.is_none() {
        issues.push(issue(
            Severity::Note,
            id,
            "listed in [SoundList] but has no section".into(),
        ));
    }
    SoundEvent {
        id: id.to_string(),
        index,
        defined: sec.is_some(),
        sounds: tokens(sec, "Sounds"),
        control: tokens(sec, "Control"),
        volume: int(sec, "Volume"),
        priority: string(sec, "Priority"),
        event_type: tokens(sec, "Type"),
        range: dec(sec, "Range"),
        limit: int(sec, "Limit"),
        delay_ms: int_bounds(sec, "Delay"),
        fshift: int_bounds(sec, "FShift"),
        vshift: int(sec, "VShift").or_else(|| int(sec, "Vshift")),
        // One retail section spells the key `MinVol=`; accept both.
        min_volume: int(sec, "MinVolume").or_else(|| int(sec, "MinVol")),
        loop_count: int(sec, "Loop"),
        attack: int(sec, "Attack"),
        decay: int(sec, "Decay"),
    }
}

fn load_sound_defaults(sound: &IniFile) -> SoundDefaults {
    let sec = sound.section("Defaults");
    SoundDefaults {
        fshift: int_bounds(sec, "FShift"),
        min_volume: int(sec, "MinVolume"),
        range: dec(sec, "Range"),
        volume: int(sec, "Volume"),
        limit: int(sec, "Limit"),
        event_type: tokens(sec, "Type"),
        priority: string(sec, "Priority"),
    }
}

fn load_globals(rules: &IniFile) -> Globals {
    let g = rules.section("General");
    let c = rules.section("CombatDamage");
    let dec = |s: Option<&IniSection>, k: &str| s.and_then(|x| x.get(k)).and_then(Decimal::parse);
    let int = |s: Option<&IniSection>, k: &str| s.and_then(|x| x.get_i64(k));
    let boolean = |s: Option<&IniSection>, k: &str| s.and_then(|x| x.get_bool(k));
    let ints = |s, k: &str| list(s, k).iter().map_while(|v| v.parse().ok()).collect();
    let (radar_events, orders) = radar_events::load(rules);
    Globals {
        land: LandRules::load(rules),
        occupy_damage_multiplier: dec(c, "OccupyDamageMultiplier"),
        occupy_rof_multiplier: dec(c, "OccupyROFMultiplier"),
        occupy_weapon_range: dec(c, "OccupyWeaponRange"),
        bunker_damage_multiplier: dec(c, "BunkerDamageMultiplier"),
        bunker_rof_multiplier: dec(c, "BunkerROFMultiplier"),
        bunker_weapon_range_bonus: dec(c, "BunkerWeaponRangeBonus"),
        open_topped_range_bonus: dec(c, "OpenToppedRangeBonus"),
        open_topped_damage_multiplier: dec(c, "OpenToppedDamageMultiplier"),
        open_topped_warp_distance: dec(c, "OpenToppedWarpDistance"),
        veteran_ratio: dec(g, "VeteranRatio"),
        veteran_cap: int(g, "VeteranCap"),
        veteran_combat: dec(g, "VeteranCombat"),
        veteran_speed: dec(g, "VeteranSpeed"),
        veteran_rof: dec(g, "VeteranROF"),
        veteran_armor: dec(g, "VeteranArmor"),
        condition_red: dec(rules.section("AudioVisual"), "ConditionRed")
            .filter(|v| (Decimal::ZERO..=Decimal::ONE).contains(v)),
        build_speed: dec(g, "BuildSpeed"),
        buildup_time: dec(g, "BuildupTime"),
        low_power_penalty_modifier: dec(g, "LowPowerPenaltyModifier"),
        min_low_power_production_speed: dec(g, "MinLowPowerProductionSpeed"),
        max_low_power_production_speed: dec(g, "MaxLowPowerProductionSpeed"),
        wall_build_speed_coefficient: dec(g, "WallBuildSpeedCoefficient"),
        refund_percent: dec(g, "RefundPercent"),
        repair_percent: dec(g, "RepairPercent"),
        repair_rate: dec(g, "RepairRate"),
        normal_targeting_delay: int(g, "NormalTargetingDelay"),
        orders,
        radar_events,
        cloak_delay: dec(g, "CloakDelay"),
        cloaking_stages: int(g, "CloakingStages"),
        unload_rate: dec(rules.section("Unload"), "Rate"),
        flight_level: int(g, "FlightLevel"),
        hover_height: int(g, "HoverHeight"),
        hover_dampen: dec(g, "HoverDampen"),
        hover_bob: dec(g, "HoverBob"),
        hover_boost: dec(g, "HoverBoost"),
        hover_acceleration: dec(g, "HoverAcceleration"),
        hover_brake: dec(g, "HoverBrake"),
        wake: reference(g, "Wake"),
        reload_rate: dec(g, "ReloadRate"),
        pad_aircraft: list(g, "PadAircraft"),
        separate_aircraft: boolean(g, "SeparateAircraft"),
        repair_step: int(g, "RepairStep"),
        urepair_rate: dec(g, "URepairRate"),
        self_heal_infantry_frames: int(g, "SelfHealInfantryFrames"),
        self_heal_infantry_amount: int(g, "SelfHealInfantryAmount"),
        self_heal_unit_frames: int(g, "SelfHealUnitFrames"),
        self_heal_unit_amount: int(g, "SelfHealUnitAmount"),
        ai_safe_distance: int(g, "AISafeDistance"),
        ai_trigger_success_weight_delta: int(g, "AITriggerSuccessWeightDelta"),
        ai_trigger_failure_weight_delta: int(g, "AITriggerFailureWeightDelta"),
        ai_trigger_track_record_coefficient: dec(g, "AITriggerTrackRecordCoefficient"),
        base_defences: base_defence::load(rules),
        purifier_bonus: dec(g, "PurifierBonus"),
        prism_type: reference(g, "PrismType"),
        prism_support_modifier: dec(g, "PrismSupportModifier"),
        prism_support_max: int(g, "PrismSupportMax"),
        prism_support_delay: int(g, "PrismSupportDelay"),
        prism_support_duration: int(g, "PrismSupportDuration"),
        prism_support_height: int(g, "PrismSupportHeight"),
        overload_count: ints(c, "OverloadCount"),
        overload_damage: ints(c, "OverloadDamage"),
        overload_frames: ints(c, "OverloadFrames"),
        controlled_animation_type: reference(c, "ControlledAnimationType"),
        mind_control_attack_line_frames: int(c, "MindControlAttackLineFrames"),
        c4_delay: dec(c, "C4Delay"),
        c4_warhead: reference(c, "C4Warhead"),
        ivan_warhead: reference(c, "IvanWarhead"),
        ivan_damage: int(c, "IvanDamage"),
        ivan_timed_delay: int(c, "IvanTimedDelay"),
        can_detonate_time_bomb: boolean(c, "CanDetonateTimeBomb") == Some(true),
        can_detonate_death_bomb: boolean(c, "CanDetonateDeathBomb") == Some(true),
        ivan_icon_flicker_rate: int(c, "IvanIconFlickerRate"),
        bomb_ticking_sound: reference(rules.section("AudioVisual"), "BombTickingSound"),
        bomb_attach_sound: reference(rules.section("AudioVisual"), "BombAttachSound"),
        ore_growth_rate: dec(g, "GrowthRate"),
        tiberium_grows: boolean(g, "TiberiumGrows"),
        tiberium_spreads: boolean(g, "TiberiumSpreads"),
        harvester_immune: boolean(c, "HarvesterImmune"),
        destroyable_bridges: boolean(c, "DestroyableBridges"),
        ballistic_scatter: dec(c, "BallisticScatter"),
        bridge_strength: int(c, "BridgeStrength"),
        atom_damage: int(c, "AtomDamage"),
        ion_cannon_damage: int(c, "IonCannonDamage"),
        iron_curtain_duration: int(c, "IronCurtainDuration"),
        iron_curtain_color: int(rules.section("AudioVisual"), "IronCurtainColor"),
        iron_curtain_invoke_anim: reference(g, "IronCurtainInvokeAnim"),
        weapon_nullify_anim: reference(g, "WeaponNullifyAnim"),
        psychic_reveal_radius: int(c, "PsychicRevealRadius"),
        force_shield_radius: int(g, "ForceShieldRadius"),
        force_shield_duration: int(g, "ForceShieldDuration"),
        force_shield_blackout_duration: int(g, "ForceShieldBlackoutDuration"),
        force_shield_invoke_anim: reference(g, "ForceShieldInvokeAnim"),
        force_shield_play_fade_sound_time: int(g, "ForceShieldPlayFadeSoundTime"),
        force_shield_color: int(rules.section("AudioVisual"), "ForceShieldColor"),
        color_add: load_color_add(rules),
        rad_duration_multiple: int(rules.section("Radiation"), "RadDurationMultiple"),
        rad_application_delay: int(rules.section("Radiation"), "RadApplicationDelay"),
        rad_level_max: int(rules.section("Radiation"), "RadLevelMax"),
        rad_level_delay: int(rules.section("Radiation"), "RadLevelDelay"),
        rad_light_delay: int(rules.section("Radiation"), "RadLightDelay"),
        rad_level_factor: dec(rules.section("Radiation"), "RadLevelFactor"),
        rad_light_factor: dec(rules.section("Radiation"), "RadLightFactor"),
        rad_tint_factor: dec(rules.section("Radiation"), "RadTintFactor"),
        rad_color: rgb(rules.section("Radiation"), "RadColor"),
        rad_site_warhead: reference(rules.section("Radiation"), "RadSiteWarhead"),
        chrono_beam_color: rgb(rules.section("AudioVisual"), "ChronoBeamColor"),
        prerequisite_proc_alternates: list(g, "PrerequisiteProcAlternate"),
        prerequisite_groups: PREREQUISITE_GROUPS
            .iter()
            .map(|(token, keys)| {
                let ids = keys.iter().flat_map(|k| list(g, k)).collect();
                (token.to_string(), ids)
            })
            .collect(),
    }
}

fn parse_color_add_rgb565(text: &str) -> Option<[u8; 3]> {
    let mut parts = text.split(',');
    let r: u8 = parts.next()?.trim().parse().ok()?;
    let g: u8 = parts.next()?.trim().parse().ok()?;
    let b: u8 = parts.next()?.trim().parse().ok()?;
    (parts.next().is_none() && r <= 31 && g <= 63 && b <= 31).then_some([r, g, b])
}

fn load_color_add(rules: &IniFile) -> Vec<Option<[u8; 3]>> {
    let Some(sec) = rules.section("ColorAdd") else {
        return Vec::new();
    };
    let mut keys: HashMap<String, usize> = HashMap::new();
    let mut values: Vec<Option<[u8; 3]>> = Vec::new();
    for (k, v) in &sec.entries {
        let key = k.to_ascii_uppercase();
        let parsed = parse_color_add_rgb565(v);
        if let Some(&index) = keys.get(&key) {
            values[index] = parsed;
        } else if values.len() < 256 {
            keys.insert(key, values.len());
            values.push(parsed);
        }
    }
    values
}

/// `[General]` keys behind each generic prerequisite token.
const PREREQUISITE_GROUPS: [(&str, &[&str]); 6] = [
    ("POWER", &["PrerequisitePower"]),
    ("FACTORY", &["PrerequisiteFactory"]),
    ("BARRACKS", &["PrerequisiteBarracks"]),
    ("RADAR", &["PrerequisiteRadar"]),
    ("TECH", &["PrerequisiteTech"]),
    ("PROC", &["PrerequisiteProc", "PrerequisiteProcAlternate"]),
];

fn load_skirmish(rules: &IniFile) -> SkirmishDefaults {
    let s = rules.section("MultiplayerDialogSettings");
    let int = |k: &str| s.and_then(|x| x.get_i64(k));
    SkirmishDefaults {
        money: int("Money"),
        min_money: int("MinMoney"),
        max_money: int("MaxMoney"),
        unit_count: int("UnitCount"),
        tech_level: int("TechLevel"),
        fog_of_war: s.and_then(|section| section.get_bool("FogOfWar")),
    }
}

fn load_houses(
    rules: &IniFile,
    cancelled: &dyn Fn() -> bool,
) -> Result<Registry<House>, &'static str> {
    let mut out = Registry::default();
    let Some(sides) = rules.section("Sides") else {
        return Ok(out);
    };
    let colors = rules.section("Colors");
    for side in ["GDI", "Nod", "ThirdSide", "Civilian", "Mutant"] {
        let Some(list) = sides.get(side) else {
            continue;
        };
        for (index, id) in parse_list(list).into_iter().enumerate() {
            check_rule_batch(index, cancelled)?;
            let sec = rules.section(&id);
            let color = reference(sec, "Color");
            let color_hsv = color.as_ref().and_then(|name| {
                let v = colors?.get(name)?;
                let mut it = v
                    .split(';')
                    .next()?
                    .split(',')
                    .map(|p| p.trim().parse::<i64>().ok());
                Some((it.next()??, it.next()??, it.next()??))
            });
            let house = House {
                side: side.to_string(),
                color,
                color_hsv,
                suffix: reference(sec, "Suffix"),
                id: id.clone(),
            };
            out.insert(&id, house);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_docking_offset_and_the_depot_step_are_read_and_wild_values_are_not() {
        let rules = IniFile::parse(
            "[General]\nURepairRate=.016\n[BuildingTypes]\n0=A\n1=B\n2=C\n3=D\n\
             [A]\n[B]\n[C]\n[D]\n",
        );
        let art = IniFile::parse(
            "[A]\nDockingOffset0=384,-128,0 ; east\n[B]\nDockingOffset0=99999,0,0\n\
             [C]\nDockingOffset0=128\n[D]\n",
        );
        let rules = Rules::load(&rules, &art);
        let offset = |id| {
            rules
                .techno(id)
                .unwrap()
                .art
                .as_ref()
                .unwrap()
                .docking_offsets
                .get(&0)
                .copied()
        };
        assert_eq!(offset("A"), Some((384, -128, 0)));
        assert_eq!(offset("B"), None);
        assert_eq!(offset("C"), None);
        assert_eq!(offset("D"), None);
        assert_eq!(rules.globals.urepair_rate, Decimal::parse(".016"));
    }

    #[test]
    fn support_keys_parse_as_written() {
        let rules = Rules::load(
            &IniFile::parse(
                "[General]\nPurifierBonus=.25\n[BuildingTypes]\n0=PURE\n1=PLANT\n2=VATS\n3=GRND\n4=BIO\n\
[PURE]\nOrePurifier=yes\nPowered=true\n\
[PLANT]\nFactoryPlant=yes\nInfantryCostBonus=1\nUnitsCostBonus=0.75\nAircraftCostBonus=1\nBuildingsCostBonus=1\nDefensesCostBonus=1\n\
[VATS]\nCloning=yes\nCreateUnitSound=CloningVatsCreate\n\
[GRND]\nGrinding=yes\nSoylent=300\n\
[BIO]\nInfantryAbsorb=yes\nPassengers=5\nExtraPower=100\n",
            ),
            &IniFile::parse(""),
        );
        assert_eq!(
            rules.globals.purifier_bonus,
            Some(Decimal::parse(".25").unwrap())
        );
        assert_eq!(rules.techno("PURE").unwrap().ore_purifier, Some(true));
        let plant = rules.techno("PLANT").unwrap();
        assert_eq!(plant.factory_plant, Some(true));
        assert_eq!(
            plant.units_cost_bonus,
            Some(Decimal::parse("0.75").unwrap())
        );
        assert_eq!(rules.techno("VATS").unwrap().cloning, Some(true));
        assert_eq!(
            rules.techno("VATS").unwrap().create_unit_sound.as_deref(),
            Some("CloningVatsCreate")
        );
        assert_eq!(rules.techno("GRND").unwrap().grinding, Some(true));
        assert_eq!(rules.techno("GRND").unwrap().soylent, Some(300));
        let bio = rules.techno("BIO").unwrap();
        assert_eq!(bio.infantry_absorb, Some(true));
        assert_eq!(bio.passengers, Some(5));
        assert_eq!(bio.extra_power, Some(100));
        let plain = Rules::load(
            &IniFile::parse("[BuildingTypes]\n0=X\n[X]\n"),
            &IniFile::parse(""),
        );
        assert_eq!(plain.techno("X").unwrap().ore_purifier, None);
        assert_eq!(plain.globals.purifier_bonus, None);
    }

    const RULES: &str = "\
[InfantryTypes]
1=E1
[VehicleTypes]
1=HTNK
2=GHOST
1=MTNK
3=HTNK
[AircraftTypes]
[BuildingTypes]
1=GACSPH
[Warheads]
1=AP
[E1]
Strength=125
Armor=Flak
Primary=M60
[HTNK]
Name=Rhino Tank
Strength=400
Armor=Heavy
Primary=105mm
Cost=900
Owner=Russians,Confederation
[MTNK]
Strength=300
Armor=heavy
Primary=105mm
Image=GTNK
[M60]
Damage=15
ROF=20
Range=5.75
Projectile=Invisible
Warhead=SA
[105mm]
Damage=65
ROF=65
Range=5.75
Projectile=Cannon
Warhead=AP
[AP]
Verses=25%,25%,25%,90%,75%,75%,50%,25%,25%,100%,100%
CellSpread=.3
[SA]
Verses=100%,80%
[Cannon]
Image=120mm
AG=yes
[SuperWeaponTypes]
1=NukeSpecial
2=GhostSpecial
[GACSPH]
SuperWeapon=ChronoWarpSpecial
[NukeSpecial]
UIName=Name:Nuke
Name=N U K E !!!
Type=MultiMissile
Action=Nuke
IsPowered=true
RechargeTime=10
ShowTimer=yes
DisableableFromShell=yes
SidebarImage=NukeIcon
WeaponType=NukeCarrier
Range=7
LineMultiplier=2
RechargeVoice=00-I154
[ChronoWarpSpecial]
Type=ChronoWarp
PostClick=yes
PreDependent=ChronoSphereSpecial
IsPowered=false
RechargeTime=1
";

    const SOUND: &str = "\
[Defaults]
MinVolume=50
Range=10
Volume=80
Limit=5
Type= NORMAL SCREEN UNSHROUD
Priority=NORMAL
[SoundList]
1=GISelect
2=GhostSound
3=GISelect
[GISelect]
Sounds= $igisea $igiseb
Control= random
Volume=85
Delay= 400
FShift= -5 5
VShift=10
";

    const ART: &str = "[HTNK]\nVoxel=yes\nCameo=HTNKICON\n[GTNK]\nVoxel=yes\n";

    #[test]
    fn elite_slots_extend_the_weapon_chain_without_reordering_or_repeating_ids() {
        let ini = IniFile::parse(
            "[VehicleTypes]\n0=Carrier\n[Carrier]\nPrimary=Basic\nOccupyWeapon=Inside\n\
             WeaponCount=4\nWeapon3=Tube\nEliteWeapon1=tUBE\nEliteWeapon3=Ray\n\
             EliteWeapon4=RAY\nEliteOccupyWeapon=Window\nDeathWeapon=Blast\n\
             [Basic]\n[Inside]\n[Tube]\n[Window]\n[Ray]\nProjectile=Beam\nWarhead=Heat\n\
             Report=Zap\n[Beam]\n[Heat]\n[Blast]",
        );
        let rules = Rules::load(&ini, &IniFile::default());
        let carrier = rules.techno("Carrier").unwrap();
        assert_eq!(
            carrier.all_weapons(),
            ["Basic", "Inside", "Tube", "Window", "Ray"]
        );
        assert_eq!(rules.weapons.len(), 6);
        let ray = rules.weapons.get("ray").unwrap();
        assert_eq!(ray.report, ["Zap"]);
        assert!(rules.projectiles.get("Beam").unwrap().defined);
        assert!(rules.warheads.get("heat").unwrap().defined);
    }

    #[test]
    fn elite_slots_keep_gaps_and_obey_the_merged_count() {
        let mut ini = IniFile::parse(
            "[VehicleTypes]\n0=A\n1=B\n2=C\n[A]\nWeaponCount=3\nWeapon2=Plain\n\
             EliteWeapon0=Bad\nEliteWeapon1=Old\nEliteWeapon2=Old\nEliteWeapon3=Old\n\
             EliteWeapon4=Only\nEliteWeapon64=End\nEliteWeapon65=Bad\nEliteOccupyWeapon=Old\n\
             [B]\nWeaponCount=-1\nEliteWeapon1=Bad\n[C]\nWeaponCount=1\nEliteWeapon2=Bad\n\
             [Plain]\n[Only]\n[End]",
        );
        ini.merge_from(&IniFile::parse(
            "[a]\nWeaponCount=9223372036854775807\neliteweapon1=NoNe\nEliteWeapon2=\n\
             EliteWeapon3=Only\nEliteOccupyWeapon=none",
        ));
        let rules = Rules::load(&ini, &IniFile::default());
        let a = rules.techno("A").unwrap();
        assert_eq!(a.weapons, BTreeMap::from([(1, "Plain".into())]));
        assert_eq!(
            a.elite_weapons,
            BTreeMap::from([(2, "Only".into()), (3, "Only".into()), (63, "End".into())])
        );
        assert!(a.elite_occupy_weapon.is_none());
        assert_eq!(a.all_weapons(), ["Plain", "Only", "End"]);
        assert!(rules.techno("B").unwrap().elite_weapons.is_empty());
        assert!(rules.techno("C").unwrap().elite_weapons.is_empty());
        assert_eq!(rules.weapons.len(), 3);
    }

    #[test]
    fn a_charge_turret_uses_weapon_one_as_its_normal_weapon() {
        let ini = IniFile::parse(
            "[VehicleTypes]\n0=Prism\n1=Tank\n2=Gap\n3=Wild\n4=Bad\n\
             [Prism]\nWeaponCount=1\nWeapon1=Comet\nEliteWeapon1=SuperComet\n\
             IsChargeTurret=true\n\
             [Tank]\nPrimary=Gun\nWeaponCount=1\nWeapon1=Comet\nIsChargeTurret=no\n\
             [Gap]\nPrimary=Gun\nWeaponCount=0\nWeapon1=Comet\nIsChargeTurret=yes\n\
             [Wild]\nPrimary=Gun\nWeaponCount=9223372036854775807\nWeapon1=Comet\n\
             IsChargeTurret=yes\n[Bad]\nPrimary=Gun\nWeaponCount=-1\nWeapon1=Comet\n\
             IsChargeTurret=yes\n[Comet]\nDamage=100\nROF=100\nRange=10\n\
             [SuperComet]\nDamage=150\nROF=100\nRange=10\n[Gun]\nDamage=5\n",
        );
        let rules = Rules::load(&ini, &IniFile::default());
        let prism = rules.techno("Prism").unwrap();
        assert!(prism.is_charge_turret);
        assert_eq!(prism.primary, None);
        assert_eq!(prism.weapons.get(&0).map(String::as_str), Some("Comet"));
        assert_eq!(
            prism.elite_weapons.get(&0).map(String::as_str),
            Some("SuperComet")
        );
        assert_eq!(prism.normal_weapon(), Some("Comet"));
        assert_eq!(rules.techno("Tank").unwrap().normal_weapon(), Some("Gun"));
        assert_eq!(rules.techno("Gap").unwrap().normal_weapon(), None);
        assert_eq!(rules.techno("Wild").unwrap().normal_weapon(), Some("Comet"));
        assert_eq!(rules.techno("Bad").unwrap().normal_weapon(), None);
        // Case and whitespace follow the existing reference parsing.
        let mixed = Rules::load(
            &IniFile::parse(
                "[VehicleTypes]\n0=SREF\n[SREF]\nweaponcount=1\nweapon1= cOmEt \n\
                 ischargeturret=yes\n[Comet]\nDamage=100\n",
            ),
            &IniFile::default(),
        );
        assert_eq!(mixed.techno("SREF").unwrap().normal_weapon(), Some("cOmEt"));
        assert_eq!(mixed.techno("SREF").unwrap().elite_weapons.get(&0), None);
    }

    #[test]
    fn destruction_only_weapon_resolves_after_firing_slots() {
        let ini = IniFile::parse(
            "[VehicleTypes]\n0=A\n1=B\n[A]\nDeathWeapon=Pulse\n[B]\nPrimary=Gun\n\
             [Gun]\nDamage=20\n[Pulse]\nDamage=40\nWarhead=Shock\n[Shock]\nCellSpread=2",
        );
        let rules = Rules::load(&ini, &IniFile::default());
        let vehicle = rules.techno("A").unwrap();
        assert!(vehicle.all_weapons().is_empty());
        assert_eq!(vehicle.death_weapon.as_deref(), Some("Pulse"));
        assert_eq!(vehicle.explodes, None);
        assert_eq!(vehicle.death_weapon_damage_modifier, None);
        assert_eq!(rules.weapons.iter().next().unwrap().id, "Gun");
        assert_eq!(rules.weapons.get("Pulse").unwrap().damage, Some(40));
        let flagged = Rules::load(
            &IniFile::parse(
                "[BuildingTypes]\n0=Drum\n[Drum]\nExplodes=yes\nDeathWeapon=Pulse\n\
                 DeathWeaponDamageModifier=.5\n[Pulse]\nDamage=40\nWarhead=Shock\n\
                 [Shock]\nCellSpread=2",
            ),
            &IniFile::default(),
        );
        let drum = flagged.techno("Drum").unwrap();
        assert_eq!(drum.explodes, Some(true));
        assert_eq!(drum.death_weapon_damage_modifier, Decimal::parse(".5"));
        assert!(rules.warheads.contains("SHOCK"));
    }

    fn load() -> Rules {
        Rules::load(&IniFile::parse(RULES), &IniFile::parse(ART))
    }

    #[test]
    fn rough_foot_accepts_percentages_and_fractional_map_overrides() {
        for (raw, expected) in [
            ("100%", Some(Decimal::ONE)),
            ("0.5", Some(Decimal::HALF)),
            ("0%", Some(Decimal::ZERO)),
            ("-5%", None),
            ("invalid", None),
        ] {
            let ini = IniFile::parse(&format!("[Rough]\nFoot={raw}"));
            assert_eq!(load_globals(&ini).land.rough.foot, expected);
        }
    }

    #[test]
    fn land_rates_keep_zero_separate_from_missing_or_invalid_keys() {
        let ini = IniFile::parse(
            "[Clear]\nTrack=0\nBuildable=no\n[Rough]\n;Track=60%\nTrack=100%\n[Road]\nFoot=25%\nTrack=0.5",
        );
        let land = load_globals(&ini).land;
        assert_eq!(land.clear.track, Some(Decimal::ZERO));
        assert_eq!(land.clear.foot, None);
        assert_eq!(land.rough.track, Some(Decimal::ONE));
        assert_eq!(land.road.foot, Some(Decimal::QUARTER));
        assert_eq!(land.road.track, Some(Decimal::HALF));
        assert_eq!(land.clear.buildable, Some(false));
        for raw in ["101%", "-1%", "invalid"] {
            let ini = IniFile::parse(&format!("[Rough]\nTrack={raw}"));
            assert_eq!(LandRules::load(&ini).rough.track, None);
        }
    }

    #[test]
    fn type_lists_follow_engine_order() {
        let r = load();
        let ids: Vec<&str> = r.vehicles.iter().map(|t| t.id.as_str()).collect();
        // index 1 reused -> MTNK takes HTNK's slot; HTNK again at 3 is new.
        assert_eq!(ids, ["MTNK", "GHOST", "HTNK"]);
        assert_eq!(r.vehicles.get("htnk").unwrap().index, 2);
        assert!(!r.vehicles.get("GHOST").unwrap().defined);
    }

    #[test]
    fn techno_fields_and_art() {
        let r = load();
        let h = r.techno("HTNK").unwrap();
        assert_eq!(
            (h.strength, h.armor, h.cost),
            (Some(400), Some(Armor::Heavy), Some(900))
        );
        assert_eq!(h.owner, ["Russians", "Confederation"]);
        let art = h.art.as_ref().unwrap();
        assert!(art.voxel);
        assert_eq!(art.cameo.as_deref(), Some("HTNKICON"));
        assert_eq!(
            r.techno("MTNK").unwrap().art.as_ref().unwrap().section,
            "GTNK"
        );
        assert_eq!(r.techno("E1").unwrap().armor, Some(Armor::Flak));
    }

    #[test]
    fn weapon_chain_and_damage() {
        let r = load();
        let w = r.weapons.get("105mm").unwrap();
        assert_eq!(w.range.unwrap().to_leptons(), 1472);
        let wh = r.warheads.get(w.warhead.as_deref().unwrap()).unwrap();
        assert_eq!(wh.verse(Armor::Light).mul_int(w.damage.unwrap()), 58); // 65 * 90%
        assert_eq!(wh.cell_spread.unwrap().units(), 300_000);
        assert!(r.projectiles.get("Cannon").unwrap().anti_ground.unwrap());
    }

    #[test]
    fn issues_report_data_problems() {
        let r = load();
        let has = |sev, sec: &str, needle: &str| {
            r.issues
                .iter()
                .any(|i| i.severity == sev && i.section == sec && i.message.contains(needle))
        };
        assert!(has(Severity::Note, "GHOST", "no section"));
        assert!(has(Severity::Note, "VehicleTypes", "index 1 reused"));
        assert!(has(Severity::Warning, "SA", "Verses needs 11"));
        assert!(has(
            Severity::Warning,
            "Invisible",
            "projectile has no section"
        ));
        // Unspecified verses fall back to 100%.
        assert_eq!(
            r.warheads.get("SA").unwrap().verse(Armor::Flak),
            Decimal::ONE
        );
    }

    #[test]
    fn superweapons_from_list_and_building_grants() {
        let r = load();
        let ids: Vec<&str> = r.superweapons.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["NukeSpecial", "GhostSpecial", "ChronoWarpSpecial"]);
        let nuke = r.superweapons.get("nukespecial").unwrap();
        assert!(nuke.defined);
        assert_eq!(nuke.kind.as_deref(), Some("MultiMissile"));
        assert_eq!(nuke.weapon_type.as_deref(), Some("NukeCarrier"));
        assert_eq!(nuke.recharge_time, Decimal::parse("10"));
        assert_eq!(nuke.is_powered, Some(true));
        assert_eq!(nuke.range.map(|d| d.to_leptons()), Some(1792));
        assert!(!r.superweapons.get("GhostSpecial").unwrap().defined);
        assert!(r.issues.iter().any(|i| i.severity == Severity::Warning
            && i.section == "GhostSpecial"
            && i.message.contains("superweapon has no section")));
        // The building grant registers ChronoWarpSpecial and resolves back.
        assert_eq!(
            r.techno("GACSPH").unwrap().super_weapon.as_deref(),
            Some("ChronoWarpSpecial")
        );
        let warp = r.superweapons.get("ChronoWarpSpecial").unwrap();
        assert_eq!(warp.pre_dependent.as_deref(), Some("ChronoSphereSpecial"));
        assert_eq!(warp.post_click, Some(true));
    }

    #[test]
    fn sound_events_defaults_and_missing_sections() {
        let s = SoundData::load(&IniFile::parse(SOUND));
        assert_eq!(s.events.len(), 2); // GISelect listed twice, kept once.
        let gi = s.events.get("giselect").unwrap();
        assert!(gi.defined);
        assert_eq!(gi.sounds, ["$igisea", "$igiseb"]);
        assert_eq!(gi.control, ["random"]);
        assert_eq!(gi.volume, Some(85));
        assert_eq!(gi.delay_ms, Some((400, 400)));
        assert_eq!(gi.fshift, Some((-5, 5)));
        assert_eq!(gi.vshift, Some(10));
        assert!(!s.events.get("GhostSound").unwrap().defined);
        assert!(s.issues.iter().any(|i| i.section == "GhostSound"
            && i.message
                .contains("listed in [SoundList] but has no section")));
        assert_eq!(s.defaults.volume, Some(80));
        assert_eq!(s.defaults.limit, Some(5));
        assert_eq!(s.defaults.event_type, ["NORMAL", "SCREEN", "UNSHROUD"]);
        assert_eq!(s.defaults.priority.as_deref(), Some("NORMAL"));
    }

    #[test]
    fn sound_volume_prefers_the_event_then_the_defaults() {
        let s = SoundData::load(&IniFile::parse(SOUND));
        assert_eq!(s.volume("GISelect"), Some(85));
        // An event without its own volume takes the `[Defaults]` value.
        assert_eq!(s.volume("GhostSound"), Some(80));
        // An unknown event has no event volume but still inherits the default.
        assert_eq!(s.volume("AbsentSound"), Some(80));
        let without = SoundData::load(&IniFile::parse("[Select]\nSounds=a\n"));
        assert_eq!(without.volume("Select"), None);
    }

    #[test]
    fn ai_safe_distance_keeps_a_parsed_integer_and_drops_hostile_text() {
        let rules = Rules::load(
            &IniFile::parse("[General]\nAISafeDistance=20 ;gs gathering\n"),
            &IniFile::parse(""),
        );
        assert_eq!(rules.globals.ai_safe_distance, Some(20));

        let missing = Rules::load(
            &IniFile::parse("[General]\nBuildSpeed=.7\n"),
            &IniFile::parse(""),
        );
        assert_eq!(missing.globals.ai_safe_distance, None);

        // A value that does not fit in an integer is absent. It is not a size.
        let hostile = Rules::load(
            &IniFile::parse("[General]\nAISafeDistance=999999999999999999999\n"),
            &IniFile::parse(""),
        );
        assert_eq!(hostile.globals.ai_safe_distance, None);
        let garbage = Rules::load(
            &IniFile::parse("[General]\nAISafeDistance=20abc\n"),
            &IniFile::parse(""),
        );
        assert_eq!(garbage.globals.ai_safe_distance, None);

        // An extreme integer is stored and left for the sim to reject.
        let wide = Rules::load(
            &IniFile::parse("[General]\nAISafeDistance=9223372036854775807\n"),
            &IniFile::parse(""),
        );
        assert_eq!(wide.globals.ai_safe_distance, Some(i64::MAX));

        let mut base = IniFile::parse("[General]\nAISafeDistance=20\n");
        base.merge_from(&IniFile::parse("[General]\nAISafeDistance=12\n"));
        let map = Rules::load(&base, &IniFile::parse(""));
        assert_eq!(map.globals.ai_safe_distance, Some(12));
    }

    #[test]
    fn ai_trigger_weight_deltas_keep_parsed_numbers_and_drop_hostile_text() {
        let rules = Rules::load(
            &IniFile::parse(
                "[General]\nAITriggerSuccessWeightDelta=20 ;5\nAITriggerFailureWeightDelta=-50 ; -20\nAITriggerTrackRecordCoefficient=1\n",
            ),
            &IniFile::parse(""),
        );
        assert_eq!(rules.globals.ai_trigger_success_weight_delta, Some(20));
        assert_eq!(rules.globals.ai_trigger_failure_weight_delta, Some(-50));
        assert_eq!(
            rules.globals.ai_trigger_track_record_coefficient,
            Some(Decimal::ONE)
        );

        let missing = Rules::load(
            &IniFile::parse("[General]\nBuildSpeed=.7\n"),
            &IniFile::parse(""),
        );
        assert_eq!(missing.globals.ai_trigger_success_weight_delta, None);
        assert_eq!(missing.globals.ai_trigger_failure_weight_delta, None);
        assert_eq!(missing.globals.ai_trigger_track_record_coefficient, None);

        let hostile = Rules::load(
            &IniFile::parse(
                "[General]\nAITriggerSuccessWeightDelta=20abc\nAITriggerFailureWeightDelta=nope\nAITriggerTrackRecordCoefficient=1.2.3\n",
            ),
            &IniFile::parse(""),
        );
        assert_eq!(hostile.globals.ai_trigger_success_weight_delta, None);
        assert_eq!(hostile.globals.ai_trigger_failure_weight_delta, None);
        assert_eq!(hostile.globals.ai_trigger_track_record_coefficient, None);

        let wide = Rules::load(
            &IniFile::parse(
                "[General]\nAITriggerSuccessWeightDelta=9223372036854775807\nAITriggerFailureWeightDelta=-9223372036854775808\nAITriggerTrackRecordCoefficient=999999999999999999999\n",
            ),
            &IniFile::parse(""),
        );
        assert_eq!(wide.globals.ai_trigger_success_weight_delta, Some(i64::MAX));
        assert_eq!(wide.globals.ai_trigger_failure_weight_delta, Some(i64::MIN));
        assert_eq!(wide.globals.ai_trigger_track_record_coefficient, None);

        let mut base = IniFile::parse("[General]\nAITriggerSuccessWeightDelta=20\n");
        base.merge_from(&IniFile::parse(
            "[General]\nAITriggerSuccessWeightDelta=5\n",
        ));
        let map = Rules::load(&base, &IniFile::parse(""));
        assert_eq!(map.globals.ai_trigger_success_weight_delta, Some(5));
    }

    #[test]
    fn force_shield_presentation_rules_resolve_color_add_and_reject_hostile_values() {
        let mut base = IniFile::parse(
            "[BuildingTypes]\n0=LAB\n[LAB]\nSuperWeapon=ShieldSw\n\
             [ShieldSw]\nType=ForceShield\nStartSound=ShieldStart\nSpecialSound=ShieldFade\n\
             [General]\nForceShieldInvokeAnim=MYANIM\nForceShieldPlayFadeSoundTime=75\n\
             [AudioVisual]\nForceShieldColor=2\n\
             [ColorAdd]\nNone=0,0,0\nBad=99,0,0\nBlue=0,0,24\n",
        );
        let rules = Rules::load(&base, &IniFile::default());
        assert_eq!(
            rules.globals.force_shield_invoke_anim.as_deref(),
            Some("MYANIM")
        );
        assert_eq!(rules.globals.force_shield_play_fade_sound_time, Some(75));
        assert_eq!(rules.globals.force_shield_color, Some(2));
        assert_eq!(
            rules.globals.color_add,
            [Some([0, 0, 0]), None, Some([0, 0, 24])]
        );
        assert_eq!(rules.force_shield_color_add(), Some([0, 0, 24]));
        assert_eq!(
            force_shield_audio(&base, &["LAB".into()]),
            ForceShieldAudio {
                start_sound: Some("ShieldStart".into()),
                fade_sound: Some("ShieldFade".into()),
                fade_time: Some(75),
            }
        );

        // Map override updates the existing [ColorAdd] slot without shifting indices.
        base.merge_from(&IniFile::parse("[ColorAdd]\nBlue=1,2,30\n"));
        let overridden = Rules::load(&base, &IniFile::default());
        assert_eq!(overridden.force_shield_color_add(), Some([1, 2, 30]));

        // Hostile indices and out-of-range RGB565 channels yield None.
        for bad_index in ["-1", "3", "999999999999", "oops"] {
            let mut ini = base.clone();
            ini.merge_from(&IniFile::parse(&format!(
                "[AudioVisual]\nForceShieldColor={bad_index}\n"
            )));
            assert_eq!(
                Rules::load(&ini, &IniFile::default()).force_shield_color_add(),
                None,
                "{bad_index}"
            );
        }
        for bad_rgb in [
            "32,0,0", "0,64,0", "0,0,32", "-1,0,0", "0,0", "0,0,0,0", "x,y,z",
        ] {
            let ini = IniFile::parse(&format!(
                "[AudioVisual]\nForceShieldColor=0\n[ColorAdd]\nFirst={bad_rgb}\n"
            ));
            assert_eq!(
                Rules::load(&ini, &IniFile::default()).force_shield_color_add(),
                None,
                "{bad_rgb}"
            );
        }
        // Invalid fade time and empty/none anim or sound names stay absent.
        let empty = IniFile::parse(
            "[General]\nForceShieldInvokeAnim=none\nForceShieldPlayFadeSoundTime=0\n\
             [SuperWeaponTypes]\n0=Sw\n[Sw]\nType=ForceShield\nStartSound=none\nSpecialSound=\n",
        );
        let parsed = Rules::load(&empty, &IniFile::default());
        assert_eq!(parsed.globals.force_shield_invoke_anim, None);
        assert_eq!(
            force_shield_audio(&empty, &[]),
            ForceShieldAudio {
                start_sound: None,
                fade_sound: None,
                fade_time: None,
            }
        );
    }

    #[test]
    fn mind_control_fields_take_their_defaults_by_kind() {
        let rules = Rules::load(
            &IniFile::parse(
                "[BuildingTypes]\n0=Hut\n1=Lab\n[InfantryTypes]\n0=Man\n1=Dog\n\
                 [Hut]\nPrimary=Wave\n[Lab]\nImmuneToPsionics=no\n[Man]\nPrimary=Ray\n\
                 [Dog]\nImmuneToPsionics=yes\n[Wave]\nInfiniteMindControl=yes\n[Ray]\nDamage=1\n\
                 [CombatDamage]\nOverloadCount=3, 6\nOverloadDamage=0,50,x,9\n\
                 ControlledAnimationType=RING\nMindControlAttackLineFrames=20\n",
            ),
            &IniFile::default(),
        );
        let immune = |id: &str| rules.techno(id).unwrap().immune_to_psionics;
        assert_eq!(
            ["Hut", "Lab", "Man", "Dog"].map(immune),
            [true, false, false, true]
        );
        assert!(rules.weapons.get("Wave").unwrap().infinite_mind_control);
        assert!(!rules.weapons.get("Ray").unwrap().infinite_mind_control);
        let g = &rules.globals;
        assert_eq!(
            (&g.overload_count[..], &g.overload_damage[..]),
            (&[3, 6][..], &[0, 50][..])
        );
        assert!(g.overload_frames.is_empty());
        assert_eq!(g.controlled_animation_type.as_deref(), Some("RING"));
        assert_eq!(g.mind_control_attack_line_frames, Some(20));
    }

    #[test]
    fn charge_and_bomb_keys_parse_with_their_defaults() {
        let rules = Rules::load(
            &IniFile::parse(
                "[InfantryTypes]\n0=Seal\n1=Bomber\n[BuildingTypes]\n0=Crate\n\
                 [Seal]\nC4=yes\n[Bomber]\nIvan=yes\nAttackCursorOnFriendlies=yes\nBombSight=4\n\
                 [Crate]\nCanC4=no\nBombable=no\n\
                 [CombatDamage]\nC4Delay=.03\nC4Warhead=Blow\nIvanWarhead=Bang\nIvanDamage=450\n\
                 IvanTimedDelay=450\nCanDetonateTimeBomb=yes\nCanDetonateDeathBomb=no\n\
                 IvanIconFlickerRate=8\n\
                 [AudioVisual]\nBombTickingSound=Tick\nBombAttachSound=Stick\n",
            ),
            &IniFile::default(),
        );
        let seal = rules.techno("Seal").unwrap();
        assert_eq!(
            (seal.c4, seal.can_c4, seal.ivan, seal.bombable),
            (true, true, false, true)
        );
        assert_eq!(
            (seal.bomb_sight, seal.attack_cursor_on_friendlies),
            (None, false)
        );
        let bomber = rules.techno("Bomber").unwrap();
        assert_eq!((bomber.ivan, bomber.bomb_sight), (true, Some(4)));
        assert!(bomber.attack_cursor_on_friendlies);
        let crate_ = rules.techno("Crate").unwrap();
        assert!(!crate_.can_c4 && !crate_.bombable);
        let g = &rules.globals;
        assert_eq!(g.c4_delay, Decimal::parse(".03"));
        assert_eq!(g.c4_warhead.as_deref(), Some("Blow"));
        assert_eq!(g.ivan_warhead.as_deref(), Some("Bang"));
        assert_eq!((g.ivan_damage, g.ivan_timed_delay), (Some(450), Some(450)));
        assert_eq!(
            (g.can_detonate_time_bomb, g.can_detonate_death_bomb),
            (true, false)
        );
        assert_eq!(g.ivan_icon_flicker_rate, Some(8));
        assert_eq!(g.bomb_ticking_sound.as_deref(), Some("Tick"));
        assert_eq!(g.bomb_attach_sound.as_deref(), Some("Stick"));
    }

    #[test]
    fn a_secondary_weapon_without_aimed_frames_is_an_area_stance() {
        let load = |sequence: &str| {
            Rules::load(
                &IniFile::parse(
                    "[InfantryTypes]\n0=Mage\n1=Dog\n[Warheads]\n0=Hum\n1=Bang\n\
                     [Mage]\nDeployer=yes\nDeployFire=yes\nSecondary=Wave\nUndeployDelay=75\n\
                     TypeImmune=yes\nImmuneToPsionics=yes\nImmuneToPsionicWeapons=no\n\
                     [Dog]\nImmuneToPsionics=yes\n[Wave]\nAreaFire=yes\nWarhead=Hum\n\
                     [Hum]\nPsychicDamage=yes\nAffectsAllies=no\n[Bang]\nVerses=100%\n",
                ),
                &IniFile::parse(&format!("[Mage]\nSequence=S\n[S]\n{sequence}")),
            )
        };
        let area = load("Deploy=0,7,0\nDeployed=7,2,0\nUndeploy=9,6,0\n");
        let mage = area.techno("Mage").unwrap();
        assert_eq!((mage.firing_stance, mage.area_stance), (None, Some((7, 6))));
        assert_eq!(mage.undeploy_delay, Some(75));
        assert!(mage.type_immune && mage.immune_to_psionics && !mage.immune_to_psionic_weapons);
        let dog = area.techno("Dog").unwrap();
        assert!(dog.immune_to_psionic_weapons && !dog.type_immune);
        assert!(area.weapons.get("Wave").unwrap().area_fire);
        let warhead = |id| area.warheads.get(id).unwrap();
        let (hum, bang) = (warhead("Hum"), warhead("Bang"));
        assert_eq!(
            (hum.psychic_damage, hum.affects_allies),
            (true, Some(false))
        );
        assert_eq!((bang.psychic_damage, bang.affects_allies), (false, None));
        let aimed = load("Deploy=0,7,0\nDeployed=7,1,1\nDeployedFire=15,1,1\nUndeploy=23,6,0\n");
        let mage = aimed.techno("Mage").unwrap();
        assert_eq!((mage.firing_stance, mage.area_stance), (Some((7, 6)), None));
        assert_eq!(
            load("Deploy=0,7,0\n").techno("Mage").unwrap().area_stance,
            None
        );
    }

    #[test]
    fn beam_weapon_warhead_and_global_fields_parse_valid_and_drop_hostile_values() {
        let rules = Rules::load(
            &IniFile::parse(
                "[VehicleTypes]
0=A
1=B
2=C
3=D
[A]
Primary=FixedLaser
Secondary=HouseLaser
[B]
Primary=BoltAlt
[C]
Primary=RadShot
Secondary=ChronoShot
[D]
Primary=HostileBeam
[FixedLaser]
IsLaser=yes
LaserDuration=15
LaserInnerColor=216, 0, 184 ; magenta
LaserOuterColor=80,0,88
LaserOuterSpread=20,40,40
IsHouseColor=no
[HouseLaser]
IsLaser=true
IsHouseColor=true
[BoltAlt]
IsElectricBolt=true
IsAlternateColor=true
[RadShot]
IsRadBeam=yes
Warhead=RadWH
[ChronoShot]
IsRadBeam=yes
Warhead=ChronoWH
[HostileBeam]
IsLaser=maybe
LaserDuration=999999999999999999999
LaserInnerColor=256,0,0
LaserOuterColor=-1,0,0
LaserOuterSpread=1,2
IsHouseColor=2
IsElectricBolt=maybe
IsAlternateColor=maybe
IsRadBeam=maybe
Warhead=HostileWH
[RadWH]
Temporal=no
[ChronoWH]
Temporal=yes
[HostileWH]
Temporal=maybe
[Radiation]
RadColor=0,255,0 ; green
[AudioVisual]
ChronoBeamColor=128,200,255
",
            ),
            &IniFile::default(),
        );
        let fixed = rules.weapons.get("FixedLaser").unwrap();
        assert_eq!(fixed.is_laser, Some(true));
        assert_eq!(fixed.laser_duration, Some(15));
        assert_eq!(fixed.laser_inner_color, Some([216, 0, 184]));
        assert_eq!(fixed.laser_outer_color, Some([80, 0, 88]));
        assert_eq!(fixed.laser_outer_spread, Some([20, 40, 40]));
        assert_eq!(fixed.is_house_color, Some(false));

        let house = rules.weapons.get("HouseLaser").unwrap();
        assert_eq!(house.is_laser, Some(true));
        assert_eq!(house.laser_duration, None);
        assert_eq!(house.is_house_color, Some(true));

        let bolt = rules.weapons.get("BoltAlt").unwrap();
        assert_eq!(bolt.is_electric_bolt, Some(true));
        assert_eq!(bolt.is_alternate_color, Some(true));

        let rad = rules.weapons.get("RadShot").unwrap();
        assert_eq!(rad.is_rad_beam, Some(true));
        assert_eq!(rules.warheads.get("RadWH").unwrap().temporal, Some(false));
        assert_eq!(rules.warheads.get("ChronoWH").unwrap().temporal, Some(true));

        assert_eq!(rules.globals.rad_color, Some([0, 255, 0]));
        assert_eq!(rules.globals.chrono_beam_color, Some([128, 200, 255]));

        let bad = rules.weapons.get("HostileBeam").unwrap();
        assert_eq!(bad.is_laser, None);
        assert_eq!(bad.laser_duration, None);
        assert_eq!(bad.laser_inner_color, None);
        assert_eq!(bad.laser_outer_color, None);
        assert_eq!(bad.laser_outer_spread, None);
        assert_eq!(bad.is_house_color, None);
        assert_eq!(bad.is_electric_bolt, None);
        assert_eq!(bad.is_alternate_color, None);
        assert_eq!(bad.is_rad_beam, None);
        assert_eq!(rules.warheads.get("HostileWH").unwrap().temporal, None);

        let bad_globals = Rules::load(
            &IniFile::parse(
                "[Radiation]\nRadColor=0,255,0,1\n[AudioVisual]\nChronoBeamColor=abc,0,0\n",
            ),
            &IniFile::default(),
        );
        assert_eq!(bad_globals.globals.rad_color, None);
        assert_eq!(bad_globals.globals.chrono_beam_color, None);
    }

    #[test]
    fn build_limit_reads_signed_and_hostile_values() {
        let rules = Rules::load(
            &IniFile::parse(
                "[BuildingTypes]
0=ONE
1=ZERO
2=UNSET
[InfantryTypes]
0=NEG
1=HUGE
[VehicleTypes]
0=TINY
1=BAD
[AircraftTypes]
0=OVER
[ONE]
BuildLimit=1
[ZERO]
BuildLimit=0
[UNSET]
Cost=500
[NEG]
BuildLimit=-3
[HUGE]
BuildLimit=9223372036854775807
[TINY]
BuildLimit=-9223372036854775808
[BAD]
BuildLimit=unlimited
[OVER]
BuildLimit=99999999999999999999999999
",
            ),
            &IniFile::default(),
        );
        assert_eq!(rules.techno("ONE").unwrap().build_limit, Some(1));
        assert_eq!(rules.techno("ZERO").unwrap().build_limit, Some(0));
        assert_eq!(rules.techno("UNSET").unwrap().build_limit, None);
        assert_eq!(rules.techno("NEG").unwrap().build_limit, Some(-3));
        assert_eq!(rules.techno("HUGE").unwrap().build_limit, Some(i64::MAX));
        assert_eq!(rules.techno("TINY").unwrap().build_limit, Some(i64::MIN));
        assert_eq!(rules.techno("BAD").unwrap().build_limit, None);
        assert_eq!(rules.techno("OVER").unwrap().build_limit, None);
    }

    #[test]
    fn building_turret_parses_valid_specs_and_rejects_hostile_values() {
        let rules = Rules::load(
            &IniFile::parse(
                "[BuildingTypes]\n0=GUN\n1=SHP\n2=OFF\n3=EMPTY\n4=LONG\n5=PATH\n\
                 6=HUGEX\n7=HUGEY\n8=HUGEZ\n9=BADX\n10=ONEART\n11=NOKEY\n12=NOART\n\
                 [VehicleTypes]\n0=TANK\n\
                 [GUN]\nTurret=yes\nTurretAnim=GTGCANTUR\nTurretAnimIsVoxel=true\n\
                 TurretAnimX=3\nTurretAnimY=28\nTurretAnimZAdjust=-60\n\
                 [SHP]\nTurret=yes\nTurretAnim=PILLTUR\n\
                 [OFF]\nTurret=no\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\n\
                 [EMPTY]\nTurret=yes\nTurretAnim=   \nTurretAnimIsVoxel=yes\n\
                 [LONG]\nTurret=yes\nTurretAnim=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\nTurretAnimIsVoxel=yes\n\
                 [PATH]\nTurret=yes\nTurretAnim=../LASER\nTurretAnimIsVoxel=yes\n\
                 [HUGEX]\nTurret=yes\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\nTurretAnimX=513\n\
                 [HUGEY]\nTurret=yes\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\nTurretAnimY=-999999\n\
                 [HUGEZ]\nTurret=yes\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\nTurretAnimZAdjust=-4097\n\
                 [BADX]\nTurret=yes\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\nTurretAnimX=nope\n\
                 [ONEART]\nTurret=yes\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\n\
                 [NOKEY]\nTurret=yes\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\n\
                 [NOART]\nTurret=yes\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\n\
                 [TANK]\nTurret=yes\nTurretAnim=LASER\nTurretAnimIsVoxel=yes\n",
            ),
            &IniFile::parse(
                &([
                    "GUN", "SHP", "OFF", "EMPTY", "LONG", "PATH", "HUGEX", "HUGEY", "HUGEZ",
                    "BADX", "TANK",
                ]
                .map(|id| format!("[{id}]\nNewTheater=yes\n"))
                .concat()
                    + ("[ONEART]\nNewTheater=no\n[NOKEY]\nFoundation=1x1\n")),
            ),
        );
        assert_eq!(
            rules.techno("GUN").unwrap().turret,
            Some(BuildingTurret {
                anim: "GTGCANTUR".into(),
                is_voxel: true,
                x: 3,
                y: 28,
                z_adjust: -60,
            })
        );
        assert_eq!(
            rules.techno("SHP").unwrap().turret,
            Some(BuildingTurret {
                anim: "PILLTUR".into(),
                is_voxel: false,
                x: 0,
                y: 0,
                z_adjust: 0,
            })
        );
        for rejected in [
            "OFF", "EMPTY", "LONG", "PATH", "HUGEX", "HUGEY", "HUGEZ", "BADX", "TANK", "ONEART",
            "NOKEY", "NOART",
        ] {
            assert_eq!(rules.techno(rejected).unwrap().turret, None, "{rejected}");
        }
    }

    #[test]
    fn art_reads_delayed_fire_flags_and_defaults() {
        let rules = Rules::load(
            &IniFile::parse(
                "[BuildingTypes]\n0=Tower\n1=Coil\n2=Plain\n3=Off\n\
                 [Tower]\nImage=GAPRIS\n[Coil]\nImage=NATSLA\n[Plain]\n[Off]\n",
            ),
            &IniFile::parse(
                "[GAPRIS]\nIsAnimDelayedFire=yes\nDelayedFireDelay=28\n\
                 [NATSLA]\nIsAnimDelayedFire=true\nDelayedFireDelay=60\n\
                 [Plain]\nFoundation=1x1\n\
                 [Off]\nIsAnimDelayedFire=no\nDelayedFireDelay=28\n",
            ),
        );
        let check = |id: &str| {
            let art = rules.techno(id).unwrap().art.as_ref().unwrap();
            (art.anim_delayed_fire, art.delayed_fire_delay)
        };
        assert_eq!(check("Tower"), (true, Some(28)));
        assert_eq!(check("Coil"), (true, Some(60)));
        assert_eq!(check("Plain"), (false, None));
        assert_eq!(check("Off"), (false, Some(28)));
    }

    #[test]
    fn reads_suicide_discipline_transport_radiation_and_ally_flags() {
        let rules = Rules::load(
            &IniFile::parse(
                "[InfantryTypes]\n0=Bomber\n1=Plain\n\
                 [Bomber]\nCanPassiveAquire=no\nCanRetaliate=no\nPrimary=Bomb\n\
                 [Plain]\nPrimary=Rifle\n\
                 [Bomb]\nDamage=225\nROF=10\nRange=1.5\nSuicide=yes\nFireInTransport=no\nRadLevel=100\nWarhead=Boom\n\
                 [Rifle]\nDamage=15\nROF=20\nRange=4\nWarhead=PlainWH\n\
                 [Boom]\nAffectsAllies=no\n[PlainWH]\n",
            ),
            &IniFile::default(),
        );
        let bomber = rules.techno("Bomber").unwrap();
        assert_eq!(bomber.can_passive_acquire, Some(false));
        assert_eq!(bomber.can_retaliate, Some(false));
        let plain = rules.techno("Plain").unwrap();
        assert_eq!(plain.can_passive_acquire, None);
        assert_eq!(plain.can_retaliate, None);
        let bomb = rules.weapons.get("Bomb").unwrap();
        assert_eq!(bomb.suicide, Some(true));
        assert_eq!(bomb.fire_in_transport, Some(false));
        assert_eq!(bomb.rad_level, Some(100));
        let rifle = rules.weapons.get("Rifle").unwrap();
        assert_eq!(rifle.suicide, None);
        assert_eq!(rifle.fire_in_transport, None);
        assert_eq!(rifle.rad_level, None);
        assert_eq!(
            rules.warheads.get("Boom").unwrap().affects_allies,
            Some(false)
        );
        assert_eq!(rules.warheads.get("PlainWH").unwrap().affects_allies, None);
    }

    #[test]
    fn reads_vision_building_keys_and_defaults() {
        let rules = Rules::load(
            &IniFile::parse(
                "[BuildingTypes]\n0=SAT\n1=GAP\n2=PSI\n3=PLAIN\n\
                 [SAT]\nSpySat=yes\nPowered=true\n\
                 [GAP]\nGapGenerator=yes\nGapRadiusInCells=10\nPowered=true\n\
                 [PSI]\nPsychicDetectionRadius=15\nPowered=true\n\
                 [PLAIN]\nSight=4\n",
            ),
            &IniFile::default(),
        );
        let sat = rules.techno("SAT").unwrap();
        assert_eq!(sat.spy_sat, Some(true));
        assert_eq!(sat.gap_generator, None);
        assert_eq!(sat.gap_radius_in_cells, None);
        assert_eq!(sat.psychic_detection_radius, None);
        assert_eq!(sat.powered, Some(true));
        let gap = rules.techno("GAP").unwrap();
        assert_eq!(gap.gap_generator, Some(true));
        assert_eq!(gap.gap_radius_in_cells, Some(10));
        assert_eq!(gap.spy_sat, None);
        let psi = rules.techno("PSI").unwrap();
        assert_eq!(psi.psychic_detection_radius, Some(15));
        assert_eq!(psi.gap_generator, None);
        let plain = rules.techno("PLAIN").unwrap();
        assert_eq!(plain.spy_sat, None);
        assert_eq!(plain.gap_generator, None);
        assert_eq!(plain.gap_radius_in_cells, None);
        assert_eq!(plain.psychic_detection_radius, None);
    }

    #[test]
    fn reads_naval_and_speed_type_keys() {
        let rules = Rules::load(
            &IniFile::parse(
                "[BuildingTypes]\n0=GAYARD\n1=GAWEAP\n\
                 [VehicleTypes]\n0=DEST\n1=LCRF\n2=MTNK\n\
                 [GAYARD]\nFactory=UnitType\nNaval=yes\nWaterBound=yes\n\
                 [GAWEAP]\nFactory=UnitType\n\
                 [DEST]\nNaval=yes\nSpeedType=Float\n\
                 [LCRF]\nNaval=yes\nSpeedType=Hover\n\
                 [MTNK]\nSpeed=6\n",
            ),
            &IniFile::default(),
        );
        let yard = rules.techno("GAYARD").unwrap();
        assert_eq!(yard.naval, Some(true));
        assert_eq!(yard.water_bound, Some(true));
        assert_eq!(yard.speed_type, None);
        let weap = rules.techno("GAWEAP").unwrap();
        assert_eq!(weap.naval, None);
        assert_eq!(weap.water_bound, None);
        let dest = rules.techno("DEST").unwrap();
        assert_eq!(dest.naval, Some(true));
        assert_eq!(dest.speed_type.as_deref(), Some("Float"));
        let lcrf = rules.techno("LCRF").unwrap();
        assert_eq!(lcrf.naval, Some(true));
        assert_eq!(lcrf.speed_type.as_deref(), Some("Hover"));
        let mtnk = rules.techno("MTNK").unwrap();
        assert_eq!(mtnk.naval, None);
        assert_eq!(mtnk.speed_type, None);
    }

    #[test]
    fn reads_naval_targeting_and_classification_keys() {
        let rules = Rules::load(
            &IniFile::parse(
                "[VehicleTypes]\n0=SUB\n1=BSUB\n2=SQD\n3=MTNK\n\
                 [SUB]\nNaval=yes\nUnderwater=yes\nNavalTargeting=5\nLandTargeting=1\n\
                 [BSUB]\nNaval=yes\nUnderwater=yes\nUnnatural=yes\nNavalTargeting=7\nLandTargeting=2\n\
                 [SQD]\nNaval=yes\nUnderwater=yes\nOrganic=yes\nNavalTargeting=3\nLandTargeting=1\n\
                 [MTNK]\nSpeed=6\n",
            ),
            &IniFile::default(),
        );
        let sub = rules.techno("SUB").unwrap();
        assert_eq!(sub.underwater, Some(true));
        assert_eq!(sub.naval_targeting, Some(5));
        assert_eq!(sub.land_targeting, Some(1));
        assert_eq!(sub.organic, None);
        assert_eq!(sub.unnatural, None);
        let bsub = rules.techno("BSUB").unwrap();
        assert_eq!(bsub.unnatural, Some(true));
        assert_eq!(bsub.naval_targeting, Some(7));
        assert_eq!(bsub.land_targeting, Some(2));
        let sqd = rules.techno("SQD").unwrap();
        assert_eq!(sqd.organic, Some(true));
        assert_eq!(sqd.naval_targeting, Some(3));
        let mtnk = rules.techno("MTNK").unwrap();
        assert_eq!(mtnk.underwater, None);
        assert_eq!(mtnk.naval_targeting, None);
        assert_eq!(mtnk.land_targeting, None);
    }

    #[test]
    fn reads_aircraft_helipad_and_docking_offset_rules() {
        let rules = Rules::load(
            &IniFile::parse(
                "[General]\nFlightLevel=1500\nReloadRate=.3\nPadAircraft=ORCA,BEAG\nSeparateAircraft=yes\n\
                 [BuildingTypes]\n0=GAAIRC\n1=HOSTILE\n\
                 [AircraftTypes]\n0=ORCA\n1=CUSTOM\n\
                 [GAAIRC]\nFactory=AircraftType\nHelipad=yes\nUnitReload=yes\nNumberOfDocks=4\n\
                 [HOSTILE]\nHelipad=yes\nNumberOfDocks=-5\n\
                 [ORCA]\nImage=FALC\nDock=GAAIRC,AMRADR\nAmmo=1\nAirportBound=yes\nFighter=yes\n\
                 Landable=yes\nPreventAttackMove=yes\nPipScale=Ammo\n\
                 [CUSTOM]\nAmmo=3\nInitialAmmo=1\nManualReload=no\nFlightLevel=900\n",
            ),
            &IniFile::parse(
                "[GAAIRC]\nFoundation=3x2\nDockingOffset0=0,-128,0\nDockingOffset1=0,128,0\n\
                 DockingOffset2=256,-128,0\nDockingOffset3=256,128,0\n\
                 [HOSTILE]\nFoundation=2x2\nDockingOffset0=bad,1,2\nDockingOffset1=100,200\n\
                 DockingOffset2=999999999999,0,0\nDockingOffset64=1,2,3\n",
            ),
        );
        assert_eq!(rules.globals.flight_level, Some(1500));
        assert_eq!(
            rules.globals.reload_rate,
            Some(Decimal::parse(".3").unwrap())
        );
        assert_eq!(rules.globals.pad_aircraft, ["ORCA", "BEAG"]);
        assert_eq!(rules.globals.separate_aircraft, Some(true));

        let pad = rules.techno("GAAIRC").unwrap();
        assert_eq!(pad.helipad, Some(true));
        assert_eq!(pad.unit_reload, Some(true));
        assert_eq!(pad.number_of_docks, Some(4));
        let docks = &pad.art.as_ref().unwrap().docking_offsets;
        assert_eq!(docks.len(), 4);
        assert_eq!(docks.get(&0), Some(&(0, -128, 0)));
        assert_eq!(docks.get(&1), Some(&(0, 128, 0)));
        assert_eq!(docks.get(&2), Some(&(256, -128, 0)));
        assert_eq!(docks.get(&3), Some(&(256, 128, 0)));

        let hostile = rules.techno("HOSTILE").unwrap();
        assert_eq!(hostile.number_of_docks, Some(-5));
        assert!(hostile.art.as_ref().unwrap().docking_offsets.is_empty());

        let orca = rules.techno("ORCA").unwrap();
        assert_eq!(orca.dock, ["GAAIRC", "AMRADR"]);
        assert_eq!(orca.ammo, Some(1));
        assert_eq!(orca.initial_ammo, None);
        assert_eq!(orca.manual_reload, None);
        assert_eq!(orca.airport_bound, Some(true));
        assert_eq!(orca.fighter, Some(true));
        assert_eq!(orca.landable, Some(true));
        assert_eq!(orca.prevent_attack_move, Some(true));
        assert_eq!(orca.flight_level, None);
        assert_eq!(orca.pip_scale.as_deref(), Some("Ammo"));

        let custom = rules.techno("CUSTOM").unwrap();
        assert_eq!(custom.ammo, Some(3));
        assert_eq!(custom.initial_ammo, Some(1));
        assert_eq!(custom.manual_reload, Some(false));
        assert_eq!(custom.flight_level, Some(900));
    }

    #[test]
    fn reads_wall_building_art_and_warhead_keys() {
        let rules = Rules::load(
            &IniFile::parse(
                "[General]\nWallBuildSpeedCoefficient=3.0\n\
                 [BuildingTypes]\n0=WALLA\n\
                 [Warheads]\n0=AP\n1=FIRE\n2=NUKE\n3=SA\n\
                 [WALLA]\nWall=yes\nGuardRange=5\nAdjacent=8\nBaseNormal=no\nStrength=300\nArmor=concrete\nCost=100\nRepairable=false\n\
                 [AP]\nWall=yes\nWood=yes\n\
                 [FIRE]\nWood=yes\n\
                 [NUKE]\nWood=yes\nWallAbsoluteDestroyer=yes\n\
                 [SA]\nBullets=yes\n",
            ),
            &IniFile::parse(
                "[WALLA]\nFoundation=1x1\nToOverlay=WALLA\nDamageLevels=3\nNewTheater=yes\n",
            ),
        );
        assert_eq!(
            rules.globals.wall_build_speed_coefficient,
            Decimal::parse("3.0")
        );
        let wall = rules.techno("WALLA").unwrap();
        assert_eq!(wall.wall, Some(true));
        assert_eq!(wall.guard_range.map(|v| v.trunc()), Some(5));
        assert_eq!(wall.adjacent, Some(8));
        assert_eq!(wall.base_normal, Some(false));
        assert_eq!(wall.repairable, Some(false));
        let art = wall.art.as_ref().unwrap();
        assert_eq!(art.to_overlay.as_deref(), Some("WALLA"));
        assert_eq!(art.damage_levels, Some(3));
        assert!(art.new_theater);
        let ap = rules.warheads.get("AP").unwrap();
        assert_eq!(
            (ap.wall, ap.wood, ap.wall_absolute_destroyer),
            (Some(true), Some(true), None)
        );
        let fire = rules.warheads.get("FIRE").unwrap();
        assert_eq!(
            (fire.wall, fire.wood, fire.wall_absolute_destroyer),
            (None, Some(true), None)
        );
        let nuke = rules.warheads.get("NUKE").unwrap();
        assert_eq!(
            (nuke.wall, nuke.wood, nuke.wall_absolute_destroyer),
            (None, Some(true), Some(true))
        );
        let sa = rules.warheads.get("SA").unwrap();
        assert_eq!(
            (sa.wall, sa.wood, sa.wall_absolute_destroyer),
            (None, None, None)
        );
    }

    #[test]
    fn subject_to_walls_parses_as_written() {
        let rules = Rules::load(
            &IniFile::parse(
                "[VehicleTypes]\n0=A\n1=B\n2=C\n\
                 [A]\nPrimary=W1\n[B]\nPrimary=W2\n[C]\nPrimary=W3\n\
                 [W1]\nProjectile=P1\nWarhead=WH\n\
                 [W2]\nProjectile=P2\nWarhead=WH\n\
                 [W3]\nProjectile=P3\nWarhead=WH\n\
                 [P1]\nInviso=yes\nSubjectToWalls=yes\n\
                 [P2]\nInviso=no\nSubjectToWalls=no\n\
                 [P3]\nInviso=yes\n\
                 [WH]\n",
            ),
            &IniFile::parse(""),
        );
        assert_eq!(
            rules.projectiles.get("P1").unwrap().subject_to_walls,
            Some(true)
        );
        assert_eq!(
            rules.projectiles.get("P2").unwrap().subject_to_walls,
            Some(false)
        );
        assert_eq!(rules.projectiles.get("P3").unwrap().subject_to_walls, None);
    }

    #[test]
    fn radiation_section_and_desolator_flags_parse_as_written() {
        let rules = Rules::load(
            &IniFile::parse(
                "[Radiation]\n\
                 RadDurationMultiple=2\n\
                 RadApplicationDelay=12\n\
                 RadLevelMax=400\n\
                 RadLevelDelay=60\n\
                 RadLightDelay=80\n\
                 RadLevelFactor=0.25\n\
                 RadLightFactor=0.15\n\
                 RadTintFactor=0.9\n\
                 RadColor=10,200,30\n\
                 RadSiteWarhead=FalloutWH\n\
                 [Warheads]\n0=FalloutWH\n1=BeamWH\n\
                 [InfantryTypes]\n0=HAZMAT\n1=GRUNT\n\
                 [HAZMAT]\n\
                 Primary=Ray\nSecondary=Pulse\n\
                 Deployer=yes\nDeployFire=yes\n\
                 ImmuneToRadiation=yes\nFearless=yes\nSelfHealing=yes\n\
                 [GRUNT]\nPrimary=Ray\n\
                 [Ray]\nDamage=50\nROF=20\nRange=5\nWarhead=BeamWH\nIsRadBeam=yes\n\
                 [Pulse]\nDamage=1\nROF=40\nRange=3\nAreaFire=yes\nFireOnce=no\nRadLevel=300\nWarhead=FalloutWH\n\
                 [FalloutWH]\nRadiation=yes\nCellSpread=6\nCellInset=2\n\
                 Verses=100%,100%,100%,50%,10%,10%,0%,0%,0%,100%,100%\n\
                 [BeamWH]\nRadiation=yes\n",
            ),
            &IniFile::parse(
                "[HAZMAT]\nSequence=HazSeq\n\
                 [HazSeq]\nDeploy=10,4,0\nDeployed=14,1,0\nDeployedFire=15,3,0\nUndeploy=0,1,1\n",
            ),
        );
        let g = &rules.globals;
        assert_eq!(g.rad_duration_multiple, Some(2));
        assert_eq!(g.rad_application_delay, Some(12));
        assert_eq!(g.rad_level_max, Some(400));
        assert_eq!(g.rad_level_delay, Some(60));
        assert_eq!(g.rad_light_delay, Some(80));
        assert_eq!(g.rad_level_factor, Decimal::parse("0.25"));
        assert_eq!(g.rad_light_factor, Decimal::parse("0.15"));
        assert_eq!(g.rad_tint_factor, Decimal::parse("0.9"));
        assert_eq!(g.rad_color, Some([10, 200, 30]));
        assert_eq!(g.rad_site_warhead.as_deref(), Some("FalloutWH"));
        assert!(rules.rad_site_source_id().is_some());

        let haz = rules.techno("HAZMAT").unwrap();
        assert!(haz.immune_to_radiation);
        assert!(haz.fearless);
        assert!(haz.self_healing);
        assert_eq!(haz.firing_stance, None);
        assert_eq!(haz.area_stance, Some((4, 1)));

        let grunt = rules.techno("GRUNT").unwrap();
        assert!(!grunt.immune_to_radiation);
        assert!(!grunt.fearless);
        assert!(!grunt.self_healing);

        let pulse = rules.weapons.get("Pulse").unwrap();
        assert_eq!(pulse.rad_level, Some(300));
        assert!(pulse.area_fire);
        assert_eq!(pulse.fire_once, Some(false));
        assert_eq!(rules.weapons.get("Ray").unwrap().fire_once, None);

        let wh = rules.warheads.get("FalloutWH").unwrap();
        assert!(wh.radiation);
        assert_eq!(wh.cell_inset, Some(2));
    }

    #[test]
    fn open_topped_and_tank_bunker_keys_parse_as_written() {
        let rules = Rules::load(
            &IniFile::parse(
                "[CombatDamage]\n\
                 BunkerDamageMultiplier=1.3\n\
                 BunkerROFMultiplier=1.3\n\
                 BunkerWeaponRangeBonus=2\n\
                 OpenToppedRangeBonus=2\n\
                 OpenToppedDamageMultiplier=1.2\n\
                 OpenToppedWarpDistance=7\n\
                 [BuildingTypes]\n0=BNK\n\
                 [VehicleTypes]\n0=FORT\n1=NOPE\n\
                 [InfantryTypes]\n0=G1\n1=G2\n\
                 [BNK]\nBunker=yes\nNumberImpassableRows=0\nNumberOfDocks=1\n\
                 [FORT]\nOpenTopped=yes\nPassengers=5\nSizeLimit=2\nPrimary=W1\n\
                 [NOPE]\nBunkerable=no\nPrimary=W2\n\
                 [G1]\nOpenTransportWeapon=1\nPrimary=W1\nSecondary=W2\n\
                 [G2]\nOpenTransportWeapon=0\nPrimary=W2\n\
                 [W1]\nDamage=20\nROF=15\nRange=5\nWarhead=WH1\nOpenToppedAnim=FLASH\n\
                 [W2]\nDamage=10\nROF=20\nRange=3\nWarhead=WH2\nFireInTransport=no\n\
                 [WH1]\nPenetratesBunker=yes\n\
                 [WH2]\n",
            ),
            &IniFile::parse(""),
        );
        let g = &rules.globals;
        assert_eq!(g.bunker_damage_multiplier, Decimal::parse("1.3"));
        assert_eq!(g.bunker_rof_multiplier, Decimal::parse("1.3"));
        assert_eq!(g.bunker_weapon_range_bonus, Decimal::parse("2"));
        assert_eq!(g.open_topped_range_bonus, Decimal::parse("2"));
        assert_eq!(g.open_topped_damage_multiplier, Decimal::parse("1.2"));
        assert_eq!(g.open_topped_warp_distance, Decimal::parse("7"));
        let bnk = rules.techno("BNK").unwrap();
        assert_eq!(bnk.bunker, Some(true));
        assert_eq!(bnk.number_impassable_rows, Some(0));
        assert_eq!(bnk.number_of_docks, Some(1));
        let fort = rules.techno("FORT").unwrap();
        assert_eq!(fort.open_topped, Some(true));
        assert_eq!(fort.bunkerable, None);
        assert_eq!(rules.techno("NOPE").unwrap().bunkerable, Some(false));
        assert_eq!(rules.techno("G1").unwrap().open_transport_weapon, Some(1));
        assert_eq!(rules.techno("G2").unwrap().open_transport_weapon, Some(0));
        let w1 = rules.weapons.get("W1").unwrap();
        assert_eq!(w1.open_topped_anim.as_deref(), Some("FLASH"));
        assert_eq!(w1.fire_in_transport, None);
        let w2 = rules.weapons.get("W2").unwrap();
        assert_eq!(w2.open_topped_anim, None);
        assert_eq!(w2.fire_in_transport, Some(false));
        assert_eq!(
            rules.warheads.get("WH1").unwrap().penetrates_bunker,
            Some(true)
        );
        assert_eq!(rules.warheads.get("WH2").unwrap().penetrates_bunker, None);
    }

    #[test]
    fn hover_and_powered_unit_keys_parse_as_written() {
        let rules = Rules::load(
            &IniFile::parse(
                "[General]\n\
                 HoverHeight=120\n\
                 HoverDampen=40%\n\
                 HoverBob=.04\n\
                 HoverBoost=150%\n\
                 HoverAcceleration=.02\n\
                 HoverBrake=.03\n\
                 Wake=WAKE1\n\
                 [Clear]\nFoot=100%\nTrack=100%\nHover=50%\n\
                 [Road]\nFoot=100%\nTrack=100%\nHover=75%\n\
                 [Water]\nHover=100%\n\
                 [Beach]\nHover=75%\n\
                 [Tiberium]\nHover=50%\n\
                 [Rock]\nHover=0%\n\
                 [BuildingTypes]\n0=CTRL\n\
                 [VehicleTypes]\n0=BOT\n1=RAFT\n2=UFO\n\
                 [CTRL]\nPowersUnit=BOT\nPowered=true\nTogglePower=yes\n\
                 [BOT]\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\n\
                 MovementZone=AmphibiousDestroyer\n\
                 PoweredUnit=yes\nAccelerates=false\n\
                 ActivateSound= BotOnline\nDeactivateSound= BotOffline\n\
                 VoiceSelectDeactivated=BotOffSelect\n\
                 [RAFT]\nSpeedType=Hover\nNaval=yes\nMovementZone=Amphibious\n\
                 [UFO]\nSpeedType=Hover\nBalloonHover=yes\nConsideredAircraft=yes\n",
            ),
            &IniFile::parse(""),
        );
        let g = &rules.globals;
        assert_eq!(g.hover_height, Some(120));
        assert_eq!(g.hover_dampen, Decimal::parse("40%"));
        assert_eq!(g.hover_bob, Decimal::parse(".04"));
        assert_eq!(g.hover_boost, Decimal::parse("150%"));
        assert_eq!(g.hover_acceleration, Decimal::parse(".02"));
        assert_eq!(g.hover_brake, Decimal::parse(".03"));
        assert_eq!(g.wake.as_deref(), Some("WAKE1"));
        assert_eq!(g.land.clear.hover, Decimal::parse("50%"));
        assert_eq!(g.land.road.hover, Decimal::parse("75%"));
        assert_eq!(g.land.water.hover, Decimal::parse("100%"));
        assert_eq!(g.land.beach.hover, Decimal::parse("75%"));
        assert_eq!(g.land.tiberium.hover, Decimal::parse("50%"));
        assert_eq!(g.land.rock.hover, Decimal::parse("0%"));

        let ctrl = rules.techno("CTRL").unwrap();
        assert_eq!(ctrl.powers_unit.as_deref(), Some("BOT"));
        assert_eq!(ctrl.powered, Some(true));
        assert_eq!(ctrl.toggle_power, Some(true));

        let bot = rules.techno("BOT").unwrap();
        assert!(bot.is_hover_vehicle());
        assert_eq!(bot.locomotor.as_deref(), Some(HOVER_LOCOMOTOR));
        assert_eq!(bot.movement_zone.as_deref(), Some("AmphibiousDestroyer"));
        assert_eq!(bot.powered_unit, Some(true));
        assert_eq!(bot.accelerates, Some(false));
        assert_eq!(bot.activate_sound.as_deref(), Some("BotOnline"));
        assert_eq!(bot.deactivate_sound.as_deref(), Some("BotOffline"));
        assert_eq!(
            bot.voice_select_deactivated.as_deref(),
            Some("BotOffSelect")
        );

        let raft = rules.techno("RAFT").unwrap();
        assert!(raft.is_hover_vehicle());
        assert_eq!(raft.naval, Some(true));

        let ufo = rules.techno("UFO").unwrap();
        assert!(!ufo.is_hover_vehicle());
    }

    #[test]
    fn hover_transport_keys_parse_as_written() {
        let rules = Rules::load(
            &IniFile::parse(
                "[VehicleTypes]\n0=CRAFT\n\
                 [CRAFT]\nPassengers=12\nSizeLimit=6\nSize=16\n\
                 OpenTopped=no\nPipScale=Passengers\nDeployTime=.022\n\
                 TooBigToFitUnderBridge=true\nMovementZone=Amphibious\n\
                 SpeedType=Hover\nNaval=yes\n\
                 EnterTransportSound=EnterTransport\n\
                 LeaveTransportSound=ExitTransport\n",
            ),
            &IniFile::parse(""),
        );
        let craft = rules.techno("CRAFT").unwrap();
        assert!(craft.is_hover_vehicle());
        assert_eq!(craft.passengers, Some(12));
        assert_eq!(craft.size_limit, Some(6));
        assert_eq!(craft.passenger_size, Some(16));
        assert_eq!(craft.open_topped, Some(false));
        assert_eq!(craft.pip_scale.as_deref(), Some("Passengers"));
        assert_eq!(craft.deploy_time, Decimal::parse(".022"));
        assert_eq!(craft.too_big_to_fit_under_bridge, Some(true));
        assert_eq!(craft.movement_zone.as_deref(), Some("Amphibious"));
        assert_eq!(
            craft.enter_transport_sound.as_deref(),
            Some("EnterTransport")
        );
        assert_eq!(
            craft.leave_transport_sound.as_deref(),
            Some("ExitTransport")
        );
    }
}
