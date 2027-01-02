//! FNV-1a 64-bit state hasher (deterministic across platforms/runs).

pub struct Hasher {
    h: u64,
}

impl Hasher {
    pub fn new() -> Hasher {
        Hasher {
            h: 0xcbf2_9ce4_8422_2325,
        }
    }

    pub fn write_u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.h ^= u64::from(b);
            self.h = self.h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    pub fn write_i64(&mut self, v: i64) {
        self.write_u64(v as u64);
    }

    pub fn finish(&self) -> u64 {
        self.h
    }
}

impl crate::WeaponSpec {
    pub(crate) fn hash(&self, h: &mut Hasher) {
        // Optional source IDs select presentation art. In a match with
        // split shots a source also names the weapon a hit splits into,
        // which the split table hashes itself, source included.
        h.write_i64(self.damage);
        h.write_u64(u64::from(self.rof_ticks));
        h.write_i64(i64::from(self.range.raw()));
        h.write_i64(i64::from(self.projectile_speed.raw()));
        for verse in self.verses {
            h.write_i64(verse.units());
        }
    }
}

impl crate::UnitSpec {
    pub(crate) fn hash(&self, h: &mut Hasher) {
        h.write_u64(self.loco as u64);
        h.write_i64(i64::from(self.speed.raw()));
        h.write_i64(self.hp);
        h.write_u64(u64::from(self.armor));
        weapon(h, self.weapon);
        h.write_u64(self.role as u64);
    }
}

impl crate::Product {
    pub(crate) fn hash(&self, h: &mut Hasher) {
        match self {
            Self::Unit(u) => {
                h.write_u64(0);
                u.hash(h);
            }
            Self::Building(b) => {
                h.write_u64(1);
                h.write_u64(u64::from(b.w));
                h.write_u64(u64::from(b.h));
                h.write_i64(b.hp);
                h.write_u64(u64::from(b.armor));
                h.write_i64(b.power);
                h.write_u64(b.role as u64);
                h.write_u64(u64::from(b.adjacent));
                h.write_u64(u64::from(b.base_normal));
                h.write_u64(u64::from(b.free_unit.is_some()));
                if let Some((kind, unit)) = b.free_unit {
                    h.write_u64(u64::from(kind));
                    unit.hash(h);
                }
                if let Some(slaves) = b.slaves {
                    h.write_u64(0x534C4156);
                    h.write_u64(u64::from(slaves.kind));
                    slaves.unit.hash(h);
                    h.write_u64(u64::from(slaves.count));
                    h.write_u64(u64::from(slaves.reload));
                    h.write_u64(u64::from(slaves.regen));
                    h.write_u64(u64::from(slaves.capacity));
                    h.write_u64(u64::from(slaves.gather_ticks));
                }
                if b.water_bound {
                    h.write_u64(u64::from_be_bytes(*b"WATERBLD"));
                }
            }
        }
    }
}

fn weapon(h: &mut Hasher, w: Option<crate::WeaponSpec>) {
    h.write_u64(u64::from(w.is_some()));
    if let Some(w) = w {
        w.hash(h);
    }
}

fn point(h: &mut Hasher, p: Option<(crate::Fix, crate::Fix)>) {
    h.write_u64(u64::from(p.is_some()));
    if let Some((x, y)) = p {
        h.write_i64(i64::from(x.raw()));
        h.write_i64(i64::from(y.raw()));
    }
}

pub(crate) fn unit(h: &mut Hasher, u: &crate::Unit) {
    h.write_u64(u64::from(u.id));
    h.write_u64(u64::from(u.kind));
    point(h, Some((u.x, u.y)));
    point(h, u.target);
    point(h, u.guard);
    h.write_i64(i64::from(u.speed.raw()));
    h.write_u64(u.loco as u64);
    h.write_u64(u64::from(u.facing));
    if let Some(heading) = u.turret_aim {
        h.write_u64(u64::from_be_bytes(*b"AIMANGLE"));
        h.write_u64(u64::from(heading));
    }
    if let Some(heading) = u.drive_turn {
        h.write_u64(u64::from_be_bytes(*b"DRIVETRN"));
        h.write_u64(u64::from(heading));
    }
    if u.drive_leg.is_some() {
        h.write_u64(u64::from_be_bytes(*b"DRIVELEG"));
        point(h, u.drive_leg);
    }
    if let Some((x, y)) = u.landing {
        h.write_u64(u64::from_be_bytes(*b"LANDCELL"));
        h.write_u64(u64::from(x));
        h.write_u64(u64::from(y));
    }
    if let Some(ramp) = u.rollout {
        h.write_u64(u64::from_be_bytes(*b"ROLLFROM"));
        h.write_u64(ramp.factory.into());
        h.write_u64(ramp.door.0.into());
        h.write_u64(ramp.door.1.into());
    }
    if let Some(carrier) = u.exit_from {
        h.write_u64(u64::from_be_bytes(*b"EXITFROM"));
        h.write_u64(carrier.into());
    }
    if let Some(position) = &u.stance {
        position.hash(h);
    }
    if let Some(order) = &u.pending_yard {
        order.hash(h);
    }
    h.write_u64(u.path.len() as u64);
    for &(x, y) in &u.path {
        h.write_u64(u64::from(x));
        h.write_u64(u64::from(y));
    }
    h.write_i64(u.hp);
    h.write_i64(u.max_hp);
    h.write_u64(u64::from(u.armor));
    weapon(h, u.weapon);
    h.write_u64(u64::from(u.cooldown));
    crate::veterancy::hash_experience(h, u.experience);
    crate::crates::hash_boosts(h, u.boosts);
    if let Some(burst) = u.burst {
        burst.hash(h);
    }
    if let Some(rack) = &u.rack {
        rack.hash(h);
    }
    if let Some(spin) = u.spin {
        spin.hash(h);
    }
    h.write_u64(u.attack.map_or(0, u64::from));
    if let Some(target) = u.passing {
        h.write_u64(u64::from_be_bytes(*b"PASSATCK"));
        h.write_u64(target.into());
    }
    if let Some(dive) = &u.dive {
        dive.hash(h);
    }
    if u.stationary_attack {
        h.write_u64(u64::from_be_bytes(*b"GUARDATK"));
    }
    if let Some((x, y)) = u.attack_ground {
        h.write_u64(u64::from_be_bytes(*b"ATKGRND1"));
        h.write_i64(i64::from(x.raw()));
        h.write_i64(i64::from(y.raw()));
    }
    if let Some(target) = u.kept {
        h.write_u64(u64::from_be_bytes(*b"TEAMKEPT"));
        h.write_u64(target.into());
    }
    h.write_u64(u64::from(u.shots));
    h.write_u64(u.role as u64);
    h.write_u64(u64::from(u.owner));
    h.write_i64(u.cargo);
    h.write_u64(u64::from(u.bails));
    match u.harvest {
        crate::Harvest::Idle => h.write_u64(0),
        crate::Harvest::ToOre(x, y) => {
            h.write_u64(1);
            h.write_u64(u64::from(x));
            h.write_u64(u64::from(y));
        }
        crate::Harvest::Loading(t) => {
            h.write_u64(2);
            h.write_u64(u64::from(t));
        }
        crate::Harvest::ToRefinery(x, y) => {
            h.write_u64(3);
            h.write_u64(u64::from(x));
            h.write_u64(u64::from(y));
        }
        crate::Harvest::Unloading(t) => {
            h.write_u64(4);
            h.write_u64(u64::from(t));
        }
        crate::Harvest::Waiting(t) => {
            h.write_u64(5);
            h.write_u64(u64::from(t));
        }
    }
    if let Some((x, y)) = u.resume_ore {
        h.write_u64(0x4f5245);
        h.write_u64(u64::from(x));
        h.write_u64(u64::from(y));
    }
    if let Some(refinery) = u.refinery {
        h.write_u64(u64::from_be_bytes(*b"REFINERY"));
        h.write_u64(u64::from(refinery));
    }
    h.write_u64(u64::from(u.blocked));
    if u.enslaver.is_some() || u.capacity != 0 || u.gather_ticks != 0 {
        h.write_u64(0x534C4156);
        h.write_u64(u.enslaver.map_or(0, u64::from));
        h.write_u64(u64::from(u.capacity));
        h.write_u64(u64::from(u.gather_ticks));
    }
    if let Some(flight) = u.flight.as_deref() {
        flight.hash(h);
    }
    if let Some(hover_motion) = u.hover_motion {
        hover_motion.hash(h);
    }
}

pub(crate) fn state(sim: &crate::Sim) -> u64 {
    let mut h = Hasher::new();
    h.write_u64(sim.tick);
    sim.rng.write_hash(&mut h);
    h.write_u64(u64::from(sim.next_id));
    h.write_u64(u64::from(sim.terrain.is_some()));
    h.write_u64(sim.terrain.as_ref().map_or(0, crate::TerrainGrid::hash));
    h.write_i64(i64::from(sim.low_power_speeds.0.raw()));
    h.write_i64(i64::from(sim.low_power_speeds.1.raw()));
    h.write_u64(sim.units.len() as u64);
    for u in &sim.units {
        unit(&mut h, u);
    }
    sim.engineers.hash(&mut h);
    sim.demolitions.hash(&mut h);
    sim.transports.hash(&mut h, !sim.vehicle_transports.empty());
    sim.vehicle_transports.hash(&mut h);
    sim.launchers.hash(&mut h);
    sim.minimum_ranges.hash(&mut h);
    sim.bursts.hash(&mut h);
    sim.blasts.hash(&mut h);
    sim.target_rules.hash(&mut h);
    sim.naval.hash(&mut h);
    sim.diving.hash(&mut h);
    sim.sonic.hash(&mut h);
    sim.hover.hash(&mut h);
    sim.powered.hash(&mut h);
    sim.air.hash(&mut h);
    sim.defences.hash(&mut h);
    if !sim.garrisons.empty() {
        h.write_u64(0x484f_5354);
        h.write_u64(sim.garrisons.types.len() as u64);
        for t in &sim.garrisons.types {
            h.write_u64(match t {
                crate::GarrisonType::Ineligible => 0,
                crate::GarrisonType::Infantry => 1,
                crate::GarrisonType::Building(n) => 2 + u64::from(*n),
                crate::GarrisonType::Bunker(n) => 258 + u64::from(*n),
            });
        }
        if let Some(red) = sim.garrisons.condition_red {
            h.write_u64(0x524544);
            h.write_u64(red.units() as u64);
        }
        if let Some(rules) = &sim.garrisons.fire {
            rules.hash(&mut h);
            h.write_u64(sim.garrisons.volleys.len() as u64);
            for (&id, volley) in &sim.garrisons.volleys {
                h.write_u64(u64::from(id));
                h.write_u64(u64::from(volley.next));
                h.write_u64(u64::from(volley.remaining));
                h.write_u64(u64::from(volley.target.unwrap_or(0)));
            }
        }
        h.write_u64(sim.garrisons.orders.len() as u64);
        for (&id, &host) in &sim.garrisons.orders {
            h.write_u64(u64::from(id));
            h.write_u64(u64::from(host));
        }
        h.write_u64(sim.garrisons.inside.len() as u64);
        for (&host, group) in &sim.garrisons.inside {
            h.write_u64(u64::from(host));
            h.write_u64(group.len() as u64);
            for u in group {
                unit(&mut h, u);
            }
        }
    }
    h.write_u64(sim.economies.len() as u64);
    for (&owner, e) in &sim.economies {
        h.write_u64(u64::from(owner));
        h.write_i64(e.credits);
        for (&factory, &id) in &e.primary {
            h.write_u64(0x5052_494d);
            h.write_u64(factory as u64);
            h.write_u64(u64::from(id.unwrap_or(0)));
        }
        h.write_u64(e.production.len() as u64);
        for o in &e.production {
            h.write_u64(o.factory as u64);
            h.write_u64(u64::from(o.kind));
            o.product.hash(&mut h);
            h.write_i64(o.cost);
            h.write_u64(u64::from(o.ticks));
            h.write_i64(o.progress);
            h.write_i64(o.paid);
        }
    }
    h.write_u64(sim.buildings.len() as u64);
    for b in &sim.buildings {
        h.write_u64(u64::from(b.id));
        h.write_u64(u64::from(b.kind));
        h.write_u64(u64::from(b.cell.0));
        h.write_u64(u64::from(b.cell.1));
        h.write_u64(u64::from(b.size.0));
        h.write_u64(u64::from(b.size.1));
        h.write_i64(b.hp);
        h.write_i64(b.max_hp);
        h.write_u64(u64::from(b.armor));
        h.write_i64(b.power);
        h.write_u64(u64::from(b.owner));
        h.write_u64(b.role as u64);
        h.write_u64(u64::from(b.base_normal));
        if let Some((x, y)) = b.rally {
            h.write_u64(0x52414c4c);
            h.write_u64(u64::from(x));
            h.write_u64(u64::from(y));
        }
        if let Some(order) = &b.packing {
            h.write_u64(0x5041434b);
            h.write_u64(order.last_tick);
            h.write_u64(u64::from(order.vehicle_kind));
            order.vehicle.hash(&mut h);
            h.write_u64(
                order
                    .destination
                    .map_or(0, |(x, y)| 1 + (u64::from(x) << 16) + u64::from(y)),
            );
        }
        if let Some(slaves) = b.slaves {
            h.write_u64(0x534C4156);
            h.write_u64(u64::from(slaves.spec.kind));
            h.write_u64(u64::from(slaves.spec.count));
            h.write_u64(u64::from(slaves.spec.capacity));
            h.write_u64(u64::from(slaves.spec.gather_ticks));
            h.write_u64(u64::from(slaves.spec.reload));
            h.write_u64(u64::from(slaves.spec.regen));
            h.write_u64(u64::from(slaves.reload_left));
            h.write_u64(u64::from(slaves.dead));
            h.write_u64(u64::from(slaves.regen_left));
        }
        crate::veterancy::hash_experience(&mut h, b.experience);
        crate::crates::hash_boosts(&mut h, b.boosts);
    }
    h.write_u64(sim.projectiles.len() as u64);
    for p in &sim.projectiles {
        // Shot provenance is saved for impact art but does not affect motion.
        point(&mut h, Some((p.x, p.y)));
        h.write_u64(u64::from(p.owner));
        h.write_u64(u64::from(p.target));
        if let Some(pos) = p.ground {
            h.write_u64(u64::from_be_bytes(*b"SHOTCELL"));
            point(&mut h, Some(pos));
        }
        h.write_i64(p.damage);
        h.write_i64(i64::from(p.speed.raw()));
        // A flying shot whose weapon can split decides future play
        // through the source and house it carries, so both are hashed.
        // Any other shot keeps the earlier hash exactly.
        if let Some(house) = p.house {
            h.write_u64(p.origin.and_then(|o| o.weapon).unwrap_or(0));
            h.write_u64(house.into());
        }
        if let Some(key) = p.blast {
            key.hash(&mut h);
        }
        if let Some(launch) = p.launch {
            launch.hash(&mut h);
        }
        if p.stops_at_walls {
            h.write_u64(u64::from_be_bytes(*b"WALLSTOP"));
        }
        if p.boost != crate::ShotBoost::None {
            h.write_u64(u64::from_be_bytes(*b"SHOTBST1"));
            h.write_u64(p.boost as u64);
        }
        if p.penetrates_bunker {
            h.write_u64(u64::from_be_bytes(*b"PENBNK01"));
        }
    }
    h.write_u64(sim.ai_players().len() as u64);
    for ai in sim.ai_players() {
        ai.hash(&mut h);
    }
    // Events are presentation output. Draining them cannot change future play.
    // Empty service state preserves pre-service hashes and old saves.
    if !sim.repairs.is_empty() {
        h.write_u64(0x524550414952);
        h.write_u64(sim.repairs.len() as u64);
        for (&id, job) in &sim.repairs {
            h.write_u64(u64::from(id));
            h.write_i64(job.spec.cost);
            h.write_i64(job.spec.percent.units());
            h.write_i64(job.spec.step);
            h.write_u64(u64::from(job.spec.interval));
            h.write_u64(u64::from(job.remaining));
            h.write_i64(job.remainder);
        }
    }
    // Preserve historical hashes when no queue is explicitly suspended.
    if sim
        .economies
        .values()
        .any(|e| e.production.iter().any(|o| o.held))
    {
        h.write_u64(0x484f4c44);
        for (&owner, e) in &sim.economies {
            for (index, _) in e.production.iter().enumerate().filter(|(_, o)| o.held) {
                h.write_u64(u64::from(owner));
                h.write_u64(index as u64);
            }
        }
    }
    if let Some(exploration) = &sim.exploration {
        exploration.hash(&mut h);
    }
    if let Some(rates) = sim.vehicle_turn_rates() {
        h.write_u64(if sim.uses_yard_turns() {
            0x5941_5244
        } else if sim.uses_field_timing() {
            0x0046_4945_4c44
        } else if sim.calibrated_vehicle_timing() {
            0x5041_4345
        } else {
            0x5455_524e
        });
        h.write_u64(rates.len() as u64);
        for &rate in rates {
            h.write_u64(u64::from(rate));
        }
    }
    if sim.uses_measured_steering() {
        h.write_u64(u64::from_be_bytes(*b"STEER005"));
    }
    if sim.uses_nearest_refinery() {
        h.write_u64(u64::from_be_bytes(*b"REFNEAR1"));
    }
    if let Some(ranges) = &sim.attack_move_ranges {
        h.write_u64(u64::from_be_bytes(*b"ATKMVRNG"));
        h.write_u64(ranges.len() as u64);
        for (&kind, &range) in ranges {
            h.write_u64(kind.into());
            h.write_i64(range.raw().into());
        }
    }
    sim.hash_passing_fire(&mut h);
    sim.hash_orders(&mut h);
    if let Some(kinds) = &sim.stationary_guards {
        h.write_u64(u64::from_be_bytes(*b"GUARDPOS"));
        h.write_u64(kinds.len() as u64);
        for &kind in kinds {
            h.write_u64(kind.into());
        }
    }
    if sim.uses_reachable_ore() {
        h.write_u64(u64::from_be_bytes(*b"REACHORE"));
    }
    if let Some(kinds) = sim.turret_kinds() {
        h.write_u64(u64::from_be_bytes(*b"TURRETS1"));
        h.write_u64(kinds.len() as u64);
        for &kind in kinds {
            h.write_u64(u64::from(kind));
        }
    }
    if let Some(weapons) = sim.free_aim() {
        h.write_u64(u64::from_be_bytes(*b"AIMFIRST"));
        h.write_u64(weapons.len() as u64);
        for &source in weapons {
            h.write_u64(source);
        }
    }
    sim.crushing.hash(&mut h);
    sim.explosions.hash(&mut h);
    sim.veterancy.hash(&mut h);
    sim.elites.hash(&mut h);
    sim.charge_turrets.hash(&mut h);
    sim.prism_support.hash(&mut h);
    sim.overpower.hash(&mut h);
    sim.mind.hash(&mut h);
    sim.gattlings.hash(&mut h);
    sim.force_shield.hash(&mut h);
    if let Some(p) = &sim.powers {
        p.hash(&mut h);
    }
    sim.build_limits.hash(&mut h);
    sim.splits.hash(&mut h);
    sim.suicides.hash(&mut h);
    if sim.uses_ground_fire() {
        h.write_u64(u64::from_be_bytes(*b"GRNDFIRE"));
    }
    sim.support.hash(&mut h);
    sim.parasites.hash(&mut h);
    sim.walls.hash(&mut h);
    sim.fleet.hash(&mut h);
    sim.radiation.hash(&mut h);
    sim.open_topped.hash(&mut h);
    sim.bunkers.hash(&mut h);
    sim.docks.hash(&mut h);
    if let Some(s) = &sim.scores {
        s.hash(&mut h);
    }
    sim.crates.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn owners_weapons_path_tails_and_harvest_clocks_change_hashes() {
        let mut sim = Sim::new(1);
        sim.step(&[Command::Spawn {
            kind: 0,
            x: Fix::ZERO,
            y: Fix::ZERO,
            loco: terrain::Loco::Track,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        }]);
        sim.units[0].path.extend([(1, 0), (2, 0)]);
        let reference = sim.state_hash();
        let different = |edit: fn(&mut Sim)| {
            let mut s = sim.clone();
            edit(&mut s);
            assert_ne!(reference, s.state_hash());
        };
        different(|s| s.units[0].owner = OWNER_ENEMY);
        different(|s| s.units[0].role = Role::Harvester);
        different(|s| s.units[0].harvest = Harvest::Loading(3));
        different(|s| *s.units[0].path.back_mut().unwrap() = (3, 0));
        different(|s| {
            s.units[0].weapon = Some(WeaponSpec {
                source: None,
                damage: 20,
                rof_ticks: 2,
                range: Fix::ONE,
                projectile_speed: Fix::ONE,
                verses: [yr_rules::Decimal::ONE; combat::ARMOR_COUNT],
            })
        });
        let before = sim.state_hash();
        sim.drain_events();
        assert_eq!(
            before,
            sim.state_hash(),
            "presentation output is not authoritative"
        );
    }

    #[test]
    fn projectile_payload_and_queued_specs_change_hashes() {
        let mut sim = Sim::new(1);
        sim.projectiles.push(Projectile {
            blast: None,
            launch: None,
            origin: None,
            x: Fix::ZERO,
            y: Fix::ZERO,
            owner: 1,
            house: None,
            target: 2,
            ground: None,
            damage: 50,
            speed: Fix::ONE,
            stops_at_walls: false,
            boost: ShotBoost::None,
            penetrates_bunker: false,
        });
        let before = sim.state_hash();
        let mut changed = sim.clone();
        changed.projectiles[0].target = 3;
        assert_ne!(before, changed.state_hash());
        changed = sim.clone();
        changed.projectiles[0].damage = 51;
        assert_ne!(before, changed.state_hash());
        let unit = UnitSpec {
            loco: terrain::Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        };
        sim.queue_produce(
            OWNER_PLAYER,
            Factory::Infantry,
            0,
            Product::Unit(unit),
            100,
            10,
        );
        let before = sim.state_hash();
        changed = sim.clone();
        changed.economies.get_mut(&OWNER_PLAYER).unwrap().production[0].product =
            Product::Unit(UnitSpec { hp: 200, ..unit });
        assert_ne!(before, changed.state_hash());
        changed = sim.clone();
        changed.economies.get_mut(&OWNER_PLAYER).unwrap().production[0].ticks += 1;
        assert_ne!(before, changed.state_hash());
    }

    #[test]
    fn terrain_origin_shape_and_mutable_cell_edits_change_hashes() {
        let a = TerrainGrid::new(0, 0, 4, 4);
        assert_ne!(a.hash(), TerrainGrid::new(1, 0, 4, 4).hash());
        assert_ne!(a.hash(), TerrainGrid::new(0, 0, 2, 8).hash());
        let mut b = a.clone();
        b.cell_mut(0, 0).unwrap().ramp = 1;
        assert_ne!(a.hash(), b.hash());
    }
}
