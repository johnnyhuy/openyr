//! Versioned snapshots of authoritative state. Byte conversion only, no I/O.

use crate::{BuildOrder, Product, Sim, UnitSpec, WeaponSpec};
use std::fmt;
use std::io::{self, Read};

const MAGIC: &[u8; 8] = b"OYRSIM\0\0";
pub const VERSION: u32 = 6;
const VERSION_WITH_TWO_VIEWPOINTS: u32 = 5;
const VERSION_WITHOUT_EXPLORATION: u32 = 4;
pub const MAX_SAVE_BYTES: usize = 64 * 1024 * 1024;
const DECODE_CHUNK_BYTES: usize = 64 * 1024;
pub(crate) const MAX_STAT: i64 = i32::MAX as i64;
const MAX_COORD: i32 = 1 << 24;
const MAX_VERSE_UNITS: i64 = 1_000_000_000;
// Applied flight damage includes the largest supported armor multiplier.
pub(crate) const MAX_PROJECTILE_DAMAGE: i64 =
    MAX_STAT * MAX_VERSE_UNITS / yr_rules::Decimal::ONE.units();

#[derive(Debug)]
pub struct SaveError(pub(crate) String);

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SaveError {}

pub(crate) fn require(ok: bool, message: &str) -> Result<(), SaveError> {
    if ok {
        Ok(())
    } else {
        Err(SaveError(format!("invalid save: {message}")))
    }
}

fn invalid_save_json(error: serde_json::Error) -> SaveError {
    SaveError(format!("invalid save JSON: {error}"))
}

fn loading_cancelled() -> SaveError {
    SaveError("Loading cancelled".into())
}

struct SnapshotInput<'a> {
    remaining: &'a [u8],
    until_check: usize,
    cancelled: &'a dyn Fn() -> bool,
}

impl Read for SnapshotInput<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.remaining.is_empty() || buffer.is_empty() {
            return Ok(0);
        }
        if self.until_check == 0 {
            if (self.cancelled)() {
                self.remaining = &[];
                return Err(io::Error::other("Loading cancelled"));
            }
            self.until_check = DECODE_CHUNK_BYTES;
        }
        let limit = self.until_check.min(buffer.len());
        let read = self.remaining.read(&mut buffer[..limit])?;
        self.until_check -= read;
        Ok(read)
    }
}

/// Whether a saved match knows its walls, without loading it. Anything that
/// is not a save counts as a match without them.
pub fn names_walls(bytes: &[u8]) -> bool {
    #[derive(serde::Deserialize)]
    struct Named {
        walls: Option<serde::de::IgnoredAny>,
    }
    (bytes.get(12..))
        .and_then(|json| serde_json::from_slice::<Named>(json).ok())
        .is_some_and(|named| named.walls.is_some())
}

impl Sim {
    /// Preserve the setup fingerprint used by pre-provenance match saves.
    /// This projection is only for compatibility keys, never normal snapshots.
    pub fn setup_fingerprint_bytes(&self) -> Result<Vec<u8>, SaveError> {
        let mut setup = self.clone();
        if let Some(grid) = &mut setup.terrain {
            grid.reset_movement();
        }
        setup.exploration = None;
        setup.vehicle_turn_rates = None;
        setup.support = Default::default();
        setup.parasites = Default::default();
        setup.walls = Default::default();
        setup.radiation = Default::default();
        setup.docks = Default::default();
        setup.garrisons = Default::default();
        setup.engineers = Default::default();
        setup.demolitions = Default::default();
        setup.transports = Default::default();
        setup.vehicle_transports = Default::default();
        setup.open_topped = Default::default();
        setup.bunkers = Default::default();
        setup.launchers = Default::default();
        setup.minimum_ranges = Default::default();
        setup.bursts = Default::default();
        setup.blasts = Default::default();
        setup.target_rules = Default::default();
        setup.naval = Default::default();
        setup.fleet = Default::default();
        setup.diving = Default::default();
        setup.sonic = Default::default();
        setup.air = Default::default();
        setup.defences = Default::default();
        setup.crushing = Default::default();
        setup.explosions = Default::default();
        setup.veterancy = Default::default();
        setup.elites = Default::default();
        setup.charge_turrets = Default::default();
        setup.prism_support = Default::default();
        setup.overpower = Default::default();
        setup.mind = Default::default();
        setup.gattlings = Default::default();
        for building in &mut setup.buildings {
            building.experience = 0;
            // Saves from before shipyards knew one kind of vehicle factory.
            if building.role == crate::Role::Shipyard {
                building.role = crate::Role::WarFactory;
            }
        }
        setup.force_shield = Default::default();
        setup.powers = None;
        setup.build_limits = Default::default();
        setup.player_queue_capacity = None;
        setup.suicides = Default::default();
        setup.ground_fire = false;
        setup.reachable_ore = false;
        setup.attack_move_ranges = None;
        setup.stationary_guards = None;
        setup.passing_fire = None;
        setup.hover = Default::default();
        setup.powered = Default::default();
        for unit in &mut setup.units {
            unit.dive = None;
            unit.hover_motion = None;
            // The same goes for ships and hover vehicles that the map itself puts down.
            if matches!(
                unit.loco,
                crate::terrain::Loco::Ship | crate::terrain::Loco::Hover
            ) {
                unit.loco = crate::terrain::Loco::Track;
            }
            unit.rack = None;
            unit.burst = None;
            unit.spin = None;
            unit.landing = None;
            unit.exit_from = None;
            unit.rollout = None;
            unit.drive_turn = None;
            unit.drive_leg = None;
            unit.turret_aim = None;
            unit.stationary_attack = false;
            unit.passing = None;
            unit.kept = None;
            unit.attack_ground = None;
            unit.refinery = None;
            unit.experience = 0;
            unit.flight = None;
            if let Some(weapon) = &mut unit.weapon {
                weapon.source = None;
            }
        }
        for projectile in &mut setup.projectiles {
            projectile.origin = None;
            projectile.blast = None;
            projectile.house = None;
            projectile.ground = None;
            projectile.stops_at_walls = false;
            projectile.boost = crate::ShotBoost::None;
            projectile.penetrates_bunker = false;
        }
        if let Some(ai) = &mut setup.ai {
            ai.project_legacy_setup();
        }
        for economy in setup.economies.values_mut() {
            for order in &mut economy.production {
                order.product = order.product.without_weapon_source();
            }
        }
        setup.events.retain(|event| {
            !matches!(
                event,
                crate::Event::Impact { .. }
                    | crate::Event::ProjectileMoved { .. }
                    | crate::Event::HarvesterDamaged { .. }
                    | crate::Event::DefenceWindUp { .. }
                    | crate::Event::WallPlaced { .. }
                    | crate::Event::WallDestroyed { .. }
                    | crate::Event::WallFlattened { .. }
                    | crate::Event::OpenToppedFired { .. }
                    | crate::Event::BunkerWalls { .. }
                    | crate::Event::UnitPowerChanged { .. }
            )
        });
        let mut bytes = setup.save_bytes()?;
        bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
        Ok(bytes)
    }

    /// Snapshot without advancing a tick, drawing RNG or draining events.
    /// Fixed-point and decimal values are encoded as their raw integers.
    pub fn save_bytes(&self) -> Result<Vec<u8>, SaveError> {
        self.validate_save()?;
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&self.snapshot_version().to_le_bytes());
        serde_json::to_writer(&mut bytes, self).map_err(|e| SaveError(e.to_string()))?;
        require(bytes.len() <= MAX_SAVE_BYTES, "snapshot exceeds 64 MiB")?;
        Ok(bytes)
    }

    /// Restore a complete snapshot. Reject the version before decoding state.
    /// JSON arrays grow from actual elements, never a claimed header count.
    pub fn from_save_bytes(bytes: &[u8]) -> Result<Self, SaveError> {
        Self::decode_snapshot(bytes, |payload| {
            serde_json::from_slice(payload).map_err(invalid_save_json)
        })
    }

    /// Decode an in-memory snapshot while checking cancellation at 64 KiB boundaries.
    pub fn from_save_bytes_with_cancel(
        bytes: &[u8],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, SaveError> {
        Self::decode_snapshot(bytes, |payload| {
            let input = SnapshotInput {
                remaining: payload,
                until_check: 0,
                cancelled,
            };
            let reader = io::BufReader::with_capacity(DECODE_CHUNK_BYTES, input);
            let sim = serde_json::from_reader(reader).map_err(|error| {
                // The in-memory reader's only I/O error is cancellation.
                if error.is_io() {
                    loading_cancelled()
                } else {
                    invalid_save_json(error)
                }
            })?;
            if cancelled() {
                return Err(loading_cancelled());
            }
            Ok(sim)
        })
    }

    fn decode_snapshot(
        bytes: &[u8],
        decode: impl FnOnce(&[u8]) -> Result<Self, SaveError>,
    ) -> Result<Self, SaveError> {
        require(bytes.len() <= MAX_SAVE_BYTES, "snapshot exceeds 64 MiB")?;
        require(bytes.len() >= 12, "truncated simulation header")?;
        require(&bytes[..8] == MAGIC, "not an OpenYR simulation snapshot")?;
        let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        if !(1..=VERSION).contains(&version) {
            return Err(SaveError(format!(
                "unsupported simulation save version {version}; expected 1 through {VERSION}"
            )));
        }
        let mut sim = decode(&bytes[12..])?;
        require(
            version.max(VERSION_WITHOUT_EXPLORATION) == sim.snapshot_version(),
            "exploration payload does not match simulation save version",
        )?;
        sim.validate_save()?;
        sim.look_for_boats();
        Ok(sim)
    }

    fn snapshot_version(&self) -> u32 {
        match &self.exploration {
            Some(state) if state.has_third_viewpoint() => VERSION,
            Some(_) => VERSION_WITH_TWO_VIEWPOINTS,
            None => VERSION_WITHOUT_EXPLORATION,
        }
    }

    /// After checking the saved state hash, recover the player's queue
    /// from the matched catalogue. Early saves used Building on both pages.
    pub fn restore_yard_queues(
        &mut self,
        is_defence: impl Fn(u16) -> bool,
    ) -> Result<(), SaveError> {
        use crate::Factory;
        let Some(economy) = self.economies.get_mut(&crate::OWNER_PLAYER) else {
            return Ok(());
        };
        let mut defence = None;
        for (index, order) in economy.production.iter().enumerate() {
            if !order.factory.uses_yard() {
                continue;
            }
            if is_defence(order.kind) {
                require(defence.is_none(), "duplicate defence order")?;
                defence = Some(index);
            } else {
                require(
                    order.factory != Factory::Defence,
                    "unexpected defence order",
                )?;
            }
        }
        if let Some(index) = defence {
            economy.production[index].factory = Factory::Defence;
        }
        Ok(())
    }

    pub(crate) fn validate_save(&self) -> Result<(), SaveError> {
        // Leave ample headroom for ordinary tick/id increments after loading.
        require(self.tick < u64::MAX / 2, "tick out of range")?;
        require(self.rng.indices_in_range(), "random index out of range")?;
        require(
            self.next_id > 0 && self.next_id < u32::MAX / 2,
            "next id out of range",
        )?;
        require(
            self.low_power_speeds.0.raw() > 0
                && self.low_power_speeds.0 <= self.low_power_speeds.1
                && self.low_power_speeds.1 <= crate::Fix::ONE,
            "invalid low-power speeds",
        )?;
        if let Some(rates) = self.vehicle_turn_rates() {
            require(
                !self.uses_legacy_kernels() && rates.len() <= usize::from(u16::MAX) + 1,
                "invalid vehicle turn rates",
            )?;
            require(
                self.turret_kinds()
                    .and_then(|kinds| kinds.last())
                    .is_none_or(|&k| usize::from(k) < rates.len()),
                "invalid turret kind",
            )?;
            // Every match that lets its vehicles aim has the newest clock.
            require(
                !self.aims_vehicles()
                    || self.uses_yard_turns()
                        && self.uses_measured_steering() == rates.contains(&5),
                "invalid vehicle aim",
            )?;
        }
        if let Some(g) = &self.terrain {
            g.validate_save()?;
        }
        if let Some(exploration) = &self.exploration {
            let Some(grid) = &self.terrain else {
                return Err(SaveError(
                    "invalid save: exploration requires terrain".into(),
                ));
            };
            exploration.validate(grid)?;
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut landings = std::collections::BTreeSet::new();
        let mut departures = std::collections::BTreeSet::new();
        require(
            self.units.windows(2).all(|p| p[0].id < p[1].id),
            "unit ids not ordered or next id stale",
        )?;
        for u in self.units.iter().chain(self.contained_units()) {
            self.validate_rack(u)?;
            self.validate_burst(u)?;
            self.validate_vehicle_aim(u)?;
            require(
                u.turret_aim
                    .is_none_or(|aim| self.has_turret(u) && u.facing != aim),
                "invalid turret heading",
            )?;
            require(
                u.id > 0 && u.id < self.next_id && ids.insert(u.id),
                "unit ids not ordered or next id stale",
            )?;
            if let Some(position) = &u.stance {
                require(
                    position.valid(u)
                        && self
                            .units
                            .binary_search_by_key(&u.id, |unit| unit.id)
                            .is_ok(),
                    "invalid infantry stance",
                )?;
            }
            point((u.x, u.y))?;
            if u.drive_turn.is_some() || u.drive_leg.is_some() {
                require(
                    self.uses_field_timing()
                        && matches!(
                            u.loco,
                            crate::terrain::Loco::Track | crate::terrain::Loco::Hover
                        )
                        && self
                            .vehicle_turn_rates()
                            .and_then(|rates| rates.get(usize::from(u.kind)))
                            .is_some_and(|&rate| rate > 0)
                        && u.drive_turn != Some(u.facing)
                        && !u.walking_out()
                        && !u.deploying()
                        && !self.transports.unloading.contains(&u.id)
                        && !self.turning_to_unload(u.id)
                        && self.ground_unit(u.id).is_some(),
                    "invalid vehicle steering",
                )?;
            }
            if let Some(waypoint) = u.drive_leg {
                point(waypoint)?;
                // An unreachable destination can resolve to the centre of
                // the current tile, with no further cells in the path.
                let cell = u
                    .path
                    .front()
                    .copied()
                    .unwrap_or_else(|| crate::garrison::cell(u));
                require(
                    !u.steering()
                        && u.can_hold_course()
                        && u.attack.is_none_or(|id| self.target_pos(id).is_some())
                        && (u.x, u.y) != waypoint
                        && u.course_drift(waypoint)
                        && (u.target == Some(waypoint)
                            || self.terrain.is_some() && crate::garrison::centre(cell) == waypoint),
                    "invalid vehicle waypoint",
                )?;
            }
            if let Some(order) = &u.pending_yard {
                require(
                    self.yard_turn_rate(u) > 0
                        && u.kind == order.vehicle
                        && order.vehicle != order.yard
                        && order.building.role == crate::Role::ConstructionYard
                        && u.loco == crate::terrain::Loco::Track
                        && u.target.is_none()
                        && u.guard.is_none()
                        && u.attack.is_none()
                        && u.path.is_empty()
                        && u.facing != crate::deployment::YARD_FACING,
                    "invalid pending yard deployment",
                )?;
                product(Product::Building(order.building))?;
            }
            if let Some(carrier) = u.exit_from {
                require(
                    carrier > 0
                        && carrier < self.next_id
                        && carrier != u.id
                        && departures.insert(carrier)
                        && u.landing.is_some()
                        && self.passenger_size(u).is_some(),
                    "invalid transport exit",
                )?;
            }
            if let Some(ramp) = u.rollout {
                let (dx, dy) = ramp.door;
                let (x, y) = crate::garrison::centre(ramp.door);
                let host = self
                    .buildings
                    .binary_search_by_key(&ramp.factory, |b| b.id)
                    .ok()
                    .map(|i| &self.buildings[i]);
                require(
                    ramp.factory > 0
                        && ramp.factory < u.id
                        && departures.insert(ramp.factory)
                        && u.exit_from.is_none()
                        && u.enslaver.is_none()
                        && !u.deploying()
                        && matches!(
                            u.loco,
                            crate::terrain::Loco::Track | crate::terrain::Loco::Hover
                        )
                        && u.speed > crate::Fix::ZERO
                        && matches!(u.role, crate::Role::Combat | crate::Role::Harvester)
                        && dx >= 4
                        && dy >= 1
                        && host.is_none_or(|b| {
                            b.role == crate::Role::WarFactory
                                && b.size == (5, 3)
                                && b.cell == (dx - 4, dy - 1)
                        })
                        && u.landing.is_some_and(|cell| {
                            let dest = crate::garrison::centre(cell);
                            dx.checked_add(1) == Some(cell.0)
                                && dy.abs_diff(cell.1) <= 1
                                && (u.x, u.y) != dest
                                && landings.insert(cell)
                                && if u.x < x {
                                    (x - u.x).raw() <= 512 && u.y == y
                                } else {
                                    u.x <= dest.0 && (y.min(dest.1)..=y.max(dest.1)).contains(&u.y)
                                }
                                && self.terrain.as_ref().is_some_and(|g| {
                                    g.rolls_from_factory()
                                        && g.cell(dx, dy).is_some()
                                        && g.passable(self.mover(u), cell.0, cell.1)
                                })
                        }),
                    "invalid factory rollout",
                )?;
            } else if let Some(cell) = u.landing.filter(|_| self.docked_at(u.id).is_none()) {
                let (x, y) = crate::garrison::centre(cell);
                // A carrier can stop anywhere within its cell. Barracks
                // start at the centre of the door and always head forwards.
                let nearby = if u.disembarking() {
                    u.x.to_int_floor().abs_diff(i32::from(cell.0)) <= 1
                        && u.y.to_int_floor().abs_diff(i32::from(cell.1)) <= 1
                } else {
                    (x - u.x).raw().unsigned_abs() <= 256 && (0..=256).contains(&(y - u.y).raw())
                };
                let vehicle_exit = u.disembarking() && self.uses_vehicle_transports();
                require(
                    (u.loco == crate::terrain::Loco::Foot
                        || (vehicle_exit
                            && matches!(
                                u.loco,
                                crate::terrain::Loco::Track | crate::terrain::Loco::Hover
                            )))
                        && u.speed > crate::Fix::ZERO
                        && (u.role == crate::Role::Combat
                            || (vehicle_exit && u.role == crate::Role::Harvester))
                        && u.enslaver.is_none()
                        && nearby
                        && (x, y) != (u.x, u.y)
                        && landings.insert(cell)
                        && self.terrain.as_ref().is_some_and(|g| {
                            (u.disembarking() || g.walks_from_door())
                                && g.cell(cell.0, cell.1)
                                    .is_some_and(|c| c.ground != crate::terrain::Ground::Water)
                                && g.passable(
                                    if vehicle_exit {
                                        self.mover(u)
                                    } else {
                                        u.loco.into()
                                    },
                                    cell.0,
                                    cell.1,
                                )
                        }),
                    "invalid reserved exit",
                )?;
            }
            for p in [u.target, u.guard].into_iter().flatten() {
                point(p)?;
            }
            if let Some(target) = u.passing {
                // It may have died or changed sides since it was chosen.
                require(
                    self.fires_in_passing(u)
                        && target != u.id
                        && (1..self.next_id).contains(&target),
                    "invalid target in passing",
                )?;
            }
            if u.stationary_attack {
                require(
                    self.guard_holds_position(u) && u.attack.is_some(),
                    "invalid stationary guard attack",
                )?;
            }
            if let Some(pos) = u.attack_ground {
                point(pos)?;
                require(
                    !self.uses_legacy_kernels()
                        && self.ground_unit(u.id).is_some()
                        && u.attack.is_none()
                        && u.guard.is_none()
                        && u.pending_yard.is_none()
                        && self.can_attack_ground(u, pos),
                    "invalid ground attack order",
                )?;
            }
            require(
                (0..=MAX_COORD).contains(&u.speed.raw()),
                "unit speed out of range",
            )?;
            if u.is_falling() {
                require(
                    u.hp == 0
                        && u.max_hp > 0
                        && u.max_hp <= MAX_STAT
                        && usize::from(u.armor) < crate::combat::ARMOR_COUNT,
                    "falling unit health out of range",
                )?;
            } else {
                health(u.hp, u.max_hp, u.armor)?;
            }
            require(u.shots < u32::MAX / 2, "shot counter out of range")?;
            if let Some(w) = u.weapon {
                weapon(w)?;
            }
            require((0..=MAX_STAT).contains(&u.cargo), "cargo out of range")?;
            require(
                u.bails <= crate::HARVESTER_CAPACITY,
                "too many carried bails",
            )?;
            require(
                u.capacity <= crate::HARVESTER_CAPACITY,
                "gather capacity out of range",
            )?;
            if u.capacity > 0 {
                require(u.bails <= u.capacity, "too many carried bails")?;
            }
            if let crate::Harvest::Waiting(left) = u.harvest {
                require(
                    self.reachable_ore
                        && u.role == crate::Role::Harvester
                        && (1..=crate::harvest::ORE_WAIT_TICKS).contains(&left),
                    "invalid wait for reachable ore",
                )?;
            }
            if let Some((x, y)) = u.resume_ore {
                let active = match u.harvest {
                    crate::Harvest::ToOre(..) | crate::Harvest::Loading(_) => true,
                    crate::Harvest::ToRefinery(..) | crate::Harvest::Unloading(_) => u.bails > 0,
                    crate::Harvest::Idle | crate::Harvest::Waiting(_) => false,
                };
                require(
                    u.role == crate::Role::Harvester
                        && active
                        && self
                            .terrain
                            .as_ref()
                            .is_some_and(|g| g.cell(x, y).is_some()),
                    "invalid deposit after delivery",
                )?;
            }
            if let Some(refinery) = u.refinery {
                require(
                    self.uses_nearest_refinery()
                        && u.role == crate::Role::Harvester
                        && u.enslaver.is_none()
                        && u.bails > 0
                        && matches!(
                            u.harvest,
                            crate::Harvest::ToRefinery(..) | crate::Harvest::Unloading(_)
                        )
                        && self
                            .live_refinery(u.owner, refinery)
                            .is_some_and(|(origin, size)| {
                                !matches!(u.harvest, crate::Harvest::Unloading(_))
                                    || crate::beside_footprint(
                                        origin,
                                        size,
                                        crate::garrison::cell(u),
                                    )
                            }),
                    "invalid chosen refinery",
                )?;
            }
            require(u.gather_ticks <= 10_000, "gather interval out of range")?;
            for &(x, y) in &u.path {
                require(
                    self.terrain
                        .as_ref()
                        .is_some_and(|g| g.cell(x, y).is_some()),
                    "path outside terrain",
                )?;
            }
        }
        let mut previous = 0;
        for b in &self.buildings {
            require(
                b.id > previous && b.id < self.next_id && ids.insert(b.id),
                "building ids not ordered, duplicate or next id stale",
            )?;
            previous = b.id;
            health(b.hp, b.max_hp, b.armor)?;
            require(
                (-MAX_STAT..=MAX_STAT).contains(&b.power),
                "power out of range",
            )?;
            let (x, y) = b.cell;
            let (w, h) = b.size;
            require(w > 0 && h > 0, "empty building footprint")?;
            let end_x = x.checked_add(w - 1);
            let end_y = y.checked_add(h - 1);
            require(
                end_x.is_some() && end_y.is_some(),
                "building footprint overflows",
            )?;
            if let Some(g) = &self.terrain {
                require(
                    (y..=end_y.unwrap())
                        .all(|cy| (x..=end_x.unwrap()).all(|cx| g.cell(cx, cy).is_some())),
                    "building outside terrain",
                )?;
            }
            if let Some(cell) = b.rally {
                require(self.keeps_rally_at(b, cell), "invalid rally point")?;
            }
            if let Some(order) = &b.packing {
                require(
                    b.role == crate::Role::ConstructionYard
                        && b.owner == crate::OWNER_PLAYER
                        && order.vehicle_kind != b.kind
                        && order
                            .last_tick
                            .checked_sub(self.tick)
                            .is_some_and(|age| age < u64::from(u32::MAX))
                        && self.terrain.as_ref().is_some_and(|grid| {
                            order
                                .destination
                                .is_none_or(|(x, y)| grid.cell(x, y).is_some())
                        }),
                    "invalid yard packing order",
                )?;
                unit(order.vehicle)?;
            }
            if let Some(slaves) = b.slaves {
                require(slaves.spec.sane(), "invalid slave roster")?;
                require(
                    slaves.dead <= slaves.spec.count,
                    "slave losses out of range",
                )?;
                require(
                    slaves.reload_left <= slaves.spec.reload,
                    "slave reload out of range",
                )?;
                require(
                    slaves.regen_left <= slaves.spec.regen,
                    "slave regen out of range",
                )?;
                unit(slaves.spec.unit)?;
            }
        }
        for u in &self.units {
            if let Some(master) = u.enslaver {
                require(
                    self.buildings
                        .iter()
                        .any(|b| b.id == master && b.slaves.is_some()),
                    "slave master missing",
                )?;
            }
        }
        self.validate_support()?;
        self.validate_parasites()?;
        self.validate_walls()?;
        self.validate_radiation()?;
        self.validate_docks()?;
        self.validate_garrisons()?;
        self.validate_engineers()?;
        self.validate_demolitions()?;
        self.validate_transports()?;
        self.validate_open_topped()?;
        self.validate_bunkers()?;
        self.launchers.validate()?;
        self.minimum_ranges.validate()?;
        self.validate_attack_move_ranges()?;
        require(
            !self.uses_stationary_guards() || !self.uses_legacy_kernels(),
            "legacy match has stationary guards",
        )?;
        self.validate_passing_fire()?;
        self.bursts.validate()?;
        self.blasts.validate(&self.veterancy)?;
        self.target_rules.validate()?;
        self.naval.validate()?;
        self.validate_fleet()?;
        self.validate_diving()?;
        self.validate_sonic()?;
        self.validate_air()?;
        // The stage table first, so the defence checks can trust its slots.
        self.validate_gattlings()?;
        self.validate_defences()?;
        self.validate_crushing()?;
        self.validate_explosions()?;
        self.validate_veterancy()?;
        self.validate_elites()?;
        self.charge_turrets.validate()?;
        self.prism_support.validate()?;
        self.overpower.validate()?;
        self.validate_mind_control()?;
        self.validate_force_shield()?;
        self.validate_powers()?;
        self.validate_vision()?;
        self.validate_build_limits()?;
        if let Some(capacity) = self.player_queue_capacity {
            require(
                !self.uses_legacy_kernels() && capacity.get() <= 1 << 31,
                "invalid player queue capacity",
            )?;
            let orders = self.production();
            for factory in crate::Factory::ALL.into_iter().filter(|f| !f.uses_yard()) {
                require(
                    orders
                        .iter()
                        .filter(|order| order.factory == factory)
                        .nth(capacity.get() as usize)
                        .is_none(),
                    "player production queue exceeds capacity",
                )?;
            }
        }
        self.validate_splits()?;
        self.suicides.validate(self.uses_legacy_kernels())?;
        for (&id, job) in &self.repairs {
            let b = self.buildings.iter().find(|b| {
                b.id == id && b.owner == crate::OWNER_PLAYER && b.hp > 0 && b.hp < b.max_hp
            });
            require(b.is_some(), "repair target is absent or ineligible")?;
            require(job.spec.valid(), "invalid repair recipe")?;
            require(
                job.remaining > 0 && job.remaining <= job.spec.interval,
                "invalid repair countdown",
            )?;
            let denominator = i128::from(b.unwrap().max_hp) * 1_000_000;
            require(
                job.remainder >= 0 && i128::from(job.remainder) < denominator,
                "invalid repair fraction",
            )?;
        }
        require(
            !self.ground_fire || !self.uses_legacy_kernels(),
            "ordinary ground fire in an earlier kernel",
        )?;
        for p in &self.projectiles {
            if let Some(pos) = p.ground {
                require(
                    self.ground_fire
                        && p.target == 0
                        && p.origin.is_some()
                        && p.damage == 0
                        && p.speed > crate::Fix::ZERO
                        && self.ground_point_valid(pos),
                    "invalid projectile ground target",
                )?;
            }
            if p.stops_at_walls {
                require(
                    self.walls_stop_shots()
                        && p.speed > crate::Fix::ZERO
                        && self.weapon_subject_to_walls(p.origin.and_then(|o| o.weapon))
                        // A plane may have taken off since the shot.
                        && !self.ground_unit(p.target).is_some_and(|u| {
                            u.loco == crate::terrain::Loco::Fly && u.flight.is_none()
                        }),
                    "invalid wall-stopped projectile",
                )?;
            }
            if let Some(origin) = p.origin {
                require(
                    (-MAX_STAT..=MAX_STAT).contains(&origin.damage),
                    "shot source damage out of range",
                )?;
                require(origin.shooter == p.owner, "shot source owner mismatch")?;
            }
            require(
                p.house.is_some() == self.splits.splits(p.origin),
                "shot house without a split",
            )?;
            point((p.x, p.y))?;
            self.validate_missile(p)?;
            self.validate_blast(p)?;
            require(
                (0..=crate::combat::MAX_PROJECTILE_SPEED).contains(&p.speed.raw()),
                "projectile speed out of range",
            )?;
            require(
                (-MAX_PROJECTILE_DAMAGE..=MAX_PROJECTILE_DAMAGE).contains(&p.damage),
                "projectile damage out of range",
            )?;
        }
        for (&owner, e) in &self.economies {
            for (&factory, &id) in &e.primary {
                require(
                    factory == factory.setup_host()
                        && self.buildings.iter().any(|b| {
                            b.owner == owner
                                && b.role == factory.role()
                                && id.is_none_or(|id| b.id == id)
                        }),
                    "invalid primary factory",
                )?;
            }
            require((0..=MAX_STAT).contains(&e.credits), "credits out of range")?;
            let mut yard = [false; 2];
            for o in &e.production {
                order(o)?;
                if o.factory.uses_yard() {
                    let occupied = &mut yard[usize::from(o.factory == crate::Factory::Defence)];
                    require(!*occupied, "duplicate yard order")?;
                    *occupied = true;
                }
            }
        }
        if let Some(ai) = &self.ai {
            ai.validate_save(self)?;
        }
        self.validate_hover()?;
        self.validate_powered()?;
        Ok(())
    }
}

pub(crate) fn point(p: (crate::Fix, crate::Fix)) -> Result<(), SaveError> {
    require(
        (-MAX_COORD..=MAX_COORD).contains(&p.0.raw())
            && (-MAX_COORD..=MAX_COORD).contains(&p.1.raw()),
        "coordinate out of range",
    )
}

fn health(hp: i64, max_hp: i64, armor: u8) -> Result<(), SaveError> {
    require(
        hp > 0 && hp <= max_hp && max_hp <= MAX_STAT,
        "health out of range",
    )?;
    require(
        usize::from(armor) < crate::combat::ARMOR_COUNT,
        "armour out of range",
    )
}

pub(crate) fn weapon(w: WeaponSpec) -> Result<(), SaveError> {
    require(
        (-MAX_STAT..=MAX_STAT).contains(&w.damage),
        "weapon damage out of range",
    )?;
    require(
        (0..=crate::combat::MAX_WEAPON_RANGE).contains(&w.range.raw())
            && (0..=crate::combat::MAX_PROJECTILE_SPEED).contains(&w.projectile_speed.raw()),
        "weapon range/speed out of range",
    )?;
    require(verses(&w.verses), "damage multiplier out of range")
}

pub(crate) fn verses(all: &[yr_rules::Decimal]) -> bool {
    (all.iter()).all(|v| (-MAX_VERSE_UNITS..=MAX_VERSE_UNITS).contains(&v.units()))
}

fn unit(u: UnitSpec) -> Result<(), SaveError> {
    health(u.hp, u.hp, u.armor)?;
    require(
        (0..=MAX_COORD).contains(&u.speed.raw()),
        "product speed out of range",
    )?;
    if let Some(w) = u.weapon {
        weapon(w)?;
    }
    Ok(())
}

pub(crate) fn product(p: Product) -> Result<(), SaveError> {
    match p {
        Product::Unit(u) => unit(u),
        Product::Building(b) => {
            health(b.hp, b.hp, b.armor)?;
            require(
                b.w > 0 && b.h > 0 && b.w <= 256 && b.h <= 256,
                "product footprint out of range",
            )?;
            require(
                (-MAX_STAT..=MAX_STAT).contains(&b.power),
                "product power out of range",
            )?;
            if let Some((_, u)) = b.free_unit {
                unit(u)?;
            }
            if let Some(slaves) = b.slaves {
                require(slaves.sane(), "invalid slave roster")?;
                unit(slaves.unit)?;
            }
            Ok(())
        }
    }
}

pub(crate) fn order(o: &BuildOrder) -> Result<(), SaveError> {
    product(o.product)?;
    require(!o.held || !o.done(), "completed build cannot be held")?;
    require(
        (0..=MAX_STAT).contains(&o.cost) && o.ticks > 0,
        "build cost/time out of range",
    )?;
    require(
        o.progress >= 0 && o.progress <= o.total() && o.paid >= 0 && o.paid <= o.cost,
        "build payment/progress out of range",
    )?;
    require(
        matches!(
            (o.factory, o.product),
            (
                crate::Factory::Building | crate::Factory::Defence,
                Product::Building(_)
            ) | (
                crate::Factory::Vehicle
                    | crate::Factory::Infantry
                    | crate::Factory::Naval
                    | crate::Factory::Aircraft,
                Product::Unit(_)
            )
        ),
        "product in wrong queue",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_does_not_advance_tick_rng_or_drain_events() {
        let mut sim = Sim::new(u64::MAX);
        sim.next_random();
        sim.events.push(crate::Event::Died { id: 1 });
        let before = sim.state_hash();
        let bytes = sim.save_bytes().unwrap();
        assert_eq!(before, sim.state_hash());
        let mut restored = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(before, restored.state_hash());
        assert_eq!(sim.drain_events(), restored.drain_events());
        assert_eq!(sim.next_random(), restored.next_random());
        assert_eq!(
            bytes,
            Sim::from_save_bytes(&bytes).unwrap().save_bytes().unwrap()
        );
    }

    #[test]
    fn old_single_integer_rng_keeps_full_state_and_snapshot_bytes() {
        let seed = 0x1234_5678_9abc_def0;
        let bytes = Sim::new(seed).save_bytes().unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        json["rng"] = serde_json::json!({ "state": seed });
        let mut legacy = bytes[..12].to_vec();
        legacy.extend(serde_json::to_vec(&json).unwrap());
        let mut loaded = Sim::from_save_bytes(&legacy).unwrap();
        let mut expected = Sim::new_with_legacy_kernels(seed);
        assert!(loaded.uses_legacy_kernels());
        assert_eq!(loaded.state_hash(), expected.state_hash());
        assert_eq!(loaded.save_bytes().unwrap(), expected.save_bytes().unwrap());
        assert_eq!(loaded.next_random(), crate::Rng::new(seed).next_u64());
        expected.next_random();
        assert_eq!(loaded.save_bytes().unwrap(), expected.save_bytes().unwrap());

        let spawn = crate::Command::Spawn {
            kind: 0,
            x: crate::Fix::ONE,
            y: crate::Fix::ONE,
            loco: crate::terrain::Loco::Track,
            speed: crate::Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        };
        let motion = crate::Command::Move {
            id: 1,
            x: crate::Fix::from_int(5),
            y: crate::Fix::from_int(5),
        };
        loaded.step(&[spawn, motion]);
        assert_eq!(
            (loaded.units()[0].x, loaded.units()[0].y),
            (crate::Fix::from_int(2), crate::Fix::from_int(2))
        );
        let saved = loaded.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&saved).unwrap();
        restored.step(&[]);
        loaded.step(&[]);
        assert_eq!(loaded.save_bytes().unwrap(), restored.save_bytes().unwrap());
        println!(
            "A legacy seed kept its SplitMix draw, diagonal step and exact resumed save bytes."
        );
    }

    #[test]
    fn snapshot_decode_can_stop_between_input_chunks_and_retry_exactly() {
        let mut sim = Sim::new(42);
        sim.set_terrain(crate::TerrainGrid::new(0, 0, 128, 128));
        let bytes = sim.save_bytes().unwrap();
        assert!(bytes.len() > 3 * 64 * 1024);

        let checks = std::cell::Cell::new(0);
        let cancel = || {
            checks.set(checks.get() + 1);
            checks.get() == 3
        };
        let Err(error) = Sim::from_save_bytes_with_cancel(&bytes, &cancel) else {
            panic!("decode must observe cancellation");
        };
        assert_eq!(error.to_string(), "Loading cancelled");
        assert_eq!(checks.get(), 3);

        let retry = Sim::from_save_bytes_with_cancel(&bytes, &|| false).unwrap();
        assert_eq!(retry.state_hash(), sim.state_hash());
        assert_eq!(retry.save_bytes().unwrap(), bytes);
        println!(
            "Cancelled while decoding an authored {}-byte snapshot. Retry preserved the hash and every byte.",
            bytes.len()
        );

        let truncated = &bytes[..bytes.len() - 1];
        let error = Sim::from_save_bytes_with_cancel(truncated, &|| false).unwrap_err();
        assert!(error.to_string().starts_with("invalid save JSON:"));
        assert!(Sim::from_save_bytes_with_cancel(&bytes[..11], &|| panic!(
            "invalid header must be rejected before decoding"
        ))
        .is_err());
    }

    #[test]
    fn hostile_headers_and_grid_shapes_fail_before_use() {
        let bytes = Sim::new(1).save_bytes().unwrap();
        for end in [0, 7, 8, 11, 12, bytes.len() - 1] {
            assert!(Sim::from_save_bytes(&bytes[..end]).is_err());
        }
        let mut future = bytes.clone();
        future[8..12].copy_from_slice(&99u32.to_le_bytes());
        assert!(Sim::from_save_bytes(&future)
            .unwrap_err()
            .to_string()
            .contains("version 99"));
        let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        json["terrain"] = serde_json::json!({"origin_x": 0, "origin_y": 0, "width": u64::MAX, "height": u64::MAX, "cells": []});
        let mut bad = bytes[..12].to_vec();
        bad.extend(serde_json::to_vec(&json).unwrap());
        assert!(Sim::from_save_bytes(&bad).is_err());
        json["terrain"]["width"] = 2.into();
        json["terrain"]["height"] = 2.into();
        bad.truncate(12);
        bad.extend(serde_json::to_vec(&json).unwrap());
        assert!(Sim::from_save_bytes(&bad)
            .unwrap_err()
            .to_string()
            .contains("terrain"));
    }

    #[test]
    fn private_motion_combat_and_harvest_state_survives_a_snapshot() {
        use crate::{terrain::Loco, Command, Fix, Harvest, Role};
        let mut sim = Sim::new(123);
        sim.set_terrain(crate::TerrainGrid::new(0, 0, 16, 16));
        sim.step(&[Command::Spawn {
            kind: 9,
            x: Fix::ONE,
            y: Fix::ONE,
            loco: Loco::Track,
            speed: Fix::from_raw(32),
            hp: 500,
            armor: 5,
            weapon: None,
        }]);
        let u = &mut sim.units[0];
        u.target = Some((Fix::from_int(10), Fix::ONE));
        u.guard = Some((Fix::from_int(12), Fix::ONE));
        u.path.extend([(2, 1), (3, 1)]);
        u.blocked = 7;
        u.attack = Some(77); // A dead target is legal until the next combat phase.
        u.cooldown = 13;
        u.shots = 19;
        u.cargo = 250;
        u.bails = 10;
        u.role = Role::Harvester;
        sim.projectiles.push(crate::Projectile {
            blast: None,
            launch: None,
            origin: None,
            x: Fix::ONE,
            y: Fix::ONE,
            owner: 1,
            house: None,
            target: 77,
            ground: None,
            damage: 65,
            speed: Fix::from_raw(16),
            stops_at_walls: false,
            boost: crate::ShotBoost::None,
            penetrates_bunker: false,
        });
        sim.terrain
            .as_mut()
            .unwrap()
            .set_resource(5, 5, crate::terrain::Overlay::Gem, 17);
        sim.terrain.as_ref().unwrap().hash(); // Cached fingerprints are rebuilt.
        for harvest in [
            Harvest::Idle,
            Harvest::ToOre(5, 5),
            Harvest::Loading(11),
            Harvest::ToRefinery(2, 2),
            Harvest::Unloading(23),
        ] {
            sim.units[0].harvest = harvest;
            let bytes = sim.save_bytes().unwrap();
            let mut restored = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(sim.state_hash(), restored.state_hash());
            assert_eq!(sim.units, restored.units);
            assert_eq!(bytes, restored.save_bytes().unwrap());
            let mut uninterrupted = sim.clone();
            for _ in 0..30 {
                uninterrupted.step(&[]);
                restored.step(&[]);
                assert_eq!(uninterrupted.state_hash(), restored.state_hash());
            }
        }
        let bytes = sim.save_bytes().unwrap();
        for (field, value) in [
            ("shots", serde_json::json!(u32::MAX)),
            ("id", serde_json::json!(sim.next_id_peek())),
            ("x", serde_json::json!(1.5)),
        ] {
            let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
            json["units"][0][field] = value;
            let mut bad = bytes[..12].to_vec();
            bad.extend(serde_json::to_vec(&json).unwrap());
            assert!(
                Sim::from_save_bytes(&bad).is_err(),
                "accepted invalid {field}"
            );
        }
    }
}
