//! Combat art follows simulation events. Saves retain recent visible cues.

pub(crate) mod history;
mod muzzle;
pub(crate) mod particles;
pub(crate) use muzzle::Gun;
pub use particles::{Particles, TrailLaunch};

use crate::session::Session;
use std::collections::BTreeMap;
use yr_render::sprites::SpriteBank;
use yr_sim::{Event, Fix};

const MAX_EFFECTS: usize = 256;
pub const MAX_BEAMS: usize = 256;
const MAX_TRAILS: usize = 512;
const MAX_SMOKE: usize = 128;

pub struct DamageSmoke {
    pub emitter: u32,
    kind: u16,
    pub particle: String,
    pub x: Fix,
    pub y: Fix,
    pub born: u64,
}

/// Vertical screen offset in native pixels for an airborne altitude in leptons.
pub(crate) fn altitude_offset_y(altitude: i32) -> f32 {
    -yr_render::lift(altitude.max(0))
}

#[derive(Clone, Copy)]
pub struct Trail {
    /// Live contact for the final segment only. Saves retain the world endpoint.
    pub impact_target: Option<u32>,
    /// Altitude in leptons of an airborne target struck by this segment.
    pub end_altitude: i32,
    /// The firing unit may already be gone. Older saves only identify the weapon.
    pub shooter: Option<u32>,
    /// Only the first visible segment needs the launch and prior distance.
    pub launch: Option<TrailLaunch>,
    /// Display displacements in native pixels for the two endpoints.
    pub offsets: [(f32, f32); 2],
    pub source: u64,
    pub from: (Fix, Fix),
    pub to: (Fix, Fix),
    pub born: u64,
    pub style: yr_render::LineTrail,
}

/// The expected start of the next movement, including its launcher.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Joint(u64, u64, (Fix, Fix), Option<u32>);

impl Joint {
    fn predecessor<T>(self, ends: &BTreeMap<Self, T>) -> Self {
        // A line loaded from an earlier save can meet a new movement.
        // Only a record without a shooter can act as a fallback.
        let legacy = Self(self.0, self.1, self.2, None);
        if self.3.is_some() && ends.contains_key(&legacy) && !ends.contains_key(&self) {
            legacy
        } else {
            self
        }
    }
}

impl Trail {
    fn start(&self) -> Joint {
        Joint(self.born, self.source, self.from, self.shooter)
    }

    fn next(&self) -> Joint {
        Joint(
            self.born.saturating_add(1),
            self.source,
            self.to,
            self.shooter,
        )
    }

    pub fn color(&self, tick: u64) -> Option<[u8; 3]> {
        self.style.color_at(tick.checked_sub(self.born)?)
    }
}

#[derive(Clone)]
struct Entity {
    kind_id: u16,
    kind: String,
    x: Fix,
    y: Fix,
    altitude: i32,
    facing: u8,
    owner: u8,
    garrison_owner: Option<u8>,
    foundation: Option<Foundation>,
}

/// Retained structure bounds keep its combat art above its own body while
/// still allowing foreground neighbours to occlude it after destruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Foundation {
    pub cell: (u16, u16),
    pub size: (u16, u16),
}

impl Foundation {
    fn centre(self) -> (Fix, Fix) {
        let axis = |c: u16, w: u16| Fix::from_raw(i32::from(c) * 256 + i32::from(w) * 128);
        (
            axis(self.cell.0, self.size.0),
            axis(self.cell.1, self.size.1),
        )
    }

    fn area(self) -> u64 {
        u64::from(self.size.0) * u64::from(self.size.1)
    }

    // The jitter stays inside its cell. Record only samples the player
    // could see, even if the centre of the foundation is behind shroud.
    fn samples(self) -> impl Iterator<Item = (u64, u64, u64)> {
        let area = self.area();
        let count = area.min(64);
        let width = u64::from(self.size.0);
        (0..count).map(move |i| {
            let cell = i * area / count;
            (1u64 << i, cell % width, cell / width)
        })
    }

    fn visible_samples(self, sight: crate::visibility::Sight<'_>) -> u64 {
        self.samples()
            .filter(|&(_, dx, dy)| {
                sight.cell(
                    i32::from(self.cell.0) + dx as i32,
                    i32::from(self.cell.1) + dy as i32,
                )
            })
            .fold(0, |mask, (bit, _, _)| mask | bit)
    }
}

#[derive(Clone)]
pub struct Effect {
    /// Live muzzle flashes follow the firing unit for the release tick.
    pub shooter: Option<u32>,
    /// Only a direct hit can follow a unit during the contact tick.
    pub impact_target: Option<u32>,
    /// Flash offset in native pixels, independent of window lighting.
    pub offset: (f32, f32),
    /// Native pixels from the building canvas centre for an occupied window.
    pub window: Option<(i16, i16)>,
    pub name: String,
    pub x: Fix,
    pub y: Fix,
    pub born: u64,
    pub foundation: Option<Foundation>,
}

impl Effect {
    pub fn display_position(&self, session: Option<&Session>) -> (f32, f32) {
        unit_position(
            session,
            self.born,
            self.impact_target.or(self.shooter),
            (self.x, self.y),
        )
    }
}

impl Trail {
    pub fn display_end(&self, session: Option<&Session>) -> (f32, f32) {
        unit_position(session, self.born, self.impact_target, self.to)
    }
}

/// Keep the exact pose through depth sorting. Rounding down by even a
/// fraction of a lepton can put a hit behind its own vehicle.
fn unit_position(
    session: Option<&Session>,
    born: u64,
    target: Option<u32>,
    site: (Fix, Fix),
) -> (f32, f32) {
    let world = (site.0.raw() as f32 / 256., site.1.raw() as f32 / 256.);
    let Some((s, id)) = session.zip(target) else {
        return world;
    };
    if born != s.sim.tick() {
        return world;
    }
    let sight = s.sight();
    let Some(crate::visibility::Contact::Unit(u)) = sight.contact(id) else {
        return world;
    };
    if (u.x, u.y) != site || !sight.point(site.0, site.1) {
        return world;
    }
    let ((x, y), _) = s.animations.pose(u);
    if sight.cell(x.floor() as i32, y.floor() as i32) {
        (x, y)
    } else {
        world
    }
}

pub struct InfantryDeath {
    pub kind: String,
    pub sequence: u8,
    pub facing: u8,
    pub owner: u8,
    pub x: Fix,
    pub y: Fix,
    pub born: u64,
}

/// The clip at the muzzle of this gun, by the weapon that fired.
fn muzzle_flash(
    session: &Session,
    bank: &SpriteBank,
    kind: u16,
    facing: u8,
    gun: Gun,
) -> Option<String> {
    if let Some(weapon) = session.particle_sources.muzzles.elite_weapon(kind, gun) {
        return bank.weapon_flash(weapon, facing);
    }
    let name = session.kinds.get(usize::from(kind))?;
    bank.muzzle_effect_for_mode(name, facing, gun.mode, gun.secondary)
}

/// The clip at a window, for a soldier of this kind who is an elite or not.
fn window_flash(
    session: &Session,
    bank: &SpriteBank,
    building: &str,
    (kind, elite): (u16, bool),
    slot: u8,
) -> Option<(String, (i16, i16))> {
    if let Some(weapon) = session.particle_sources.muzzles.elite_window(kind, elite) {
        return bank.window_flash(building, weapon, slot);
    }
    let infantry = session.kinds.get(usize::from(kind))?;
    bank.occupant_effect(building, infantry, slot)
}

/// The Dolphin's waves on their way, as rippling lines to where each front
/// has got. Colour and width are choices, not yet compared with the original.
pub fn sonic_beams(sim: &yr_sim::Sim) -> Vec<Beam> {
    (sim.sonic_waves())
        .map(|w| Beam {
            shooter: w.shooter,
            owner: w.owner,
            from: w.from,
            window_cell: None,
            from_offset: (0., 0.),
            to: w.tip,
            to_offset: (0., 0.),
            from_foundation: None,
            to_foundation: None,
            born: sim.tick().saturating_sub(w.age.into()),
            style: yr_render::BeamStyle::RadBeam {
                color: [140, 205, 255],
                duration: 2 * u64::from(yr_sim::WAVE_TICKS),
                amplitude: 96,
            },
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Beam {
    pub shooter: u32,
    pub owner: u8,
    pub from: (Fix, Fix),
    /// Building foundation cell when fired from a garrison window with an art offset.
    pub window_cell: Option<(u16, u16)>,
    pub from_offset: (f32, f32),
    pub to: (Fix, Fix),
    /// Screen offset from `to`, for a beam that ends above the ground.
    pub to_offset: (f32, f32),
    pub from_foundation: Option<Foundation>,
    pub to_foundation: Option<Foundation>,
    pub born: u64,
    pub style: yr_render::BeamStyle,
}

impl Beam {
    /// Ground footprint used by painter order. Uses the segment midpoint,
    /// promoted to a shooter or target foundation when the midpoint falls
    /// inside that structure so beams leave or hit its face instead of hiding
    /// behind its own roof.
    pub fn footprint(&self) -> yr_render::depth::Footprint {
        let mid = |a: Fix, b: Fix| ((i64::from(a.raw()) + i64::from(b.raw())) / 2) as f32 / 256.0;
        let (mx, my) = (mid(self.from.0, self.to.0), mid(self.from.1, self.to.1));
        let contains = |f: Foundation| {
            let (fx, fy) = (f32::from(f.cell.0), f32::from(f.cell.1));
            let (fw, fh) = (f32::from(f.size.0), f32::from(f.size.1));
            mx >= fx && mx <= fx + fw && my >= fy && my <= fy + fh
        };
        if let Some(f) = [self.to_foundation, self.from_foundation]
            .into_iter()
            .flatten()
            .find(|&f| contains(f))
        {
            return yr_render::depth::Footprint {
                x: f32::from(f.cell.0),
                y: f32::from(f.cell.1),
                w: f32::from(f.size.0),
                h: f32::from(f.size.1),
            };
        }
        yr_render::depth::Footprint {
            x: mx,
            y: my,
            w: 0.0,
            h: 0.0,
        }
    }
}

fn segment_has_sight(
    sight: crate::visibility::Sight<'_>,
    from: (Fix, Fix),
    to: (Fix, Fix),
) -> bool {
    let (fx, fy) = (from.0.raw() as f64 / 256.0, from.1.raw() as f64 / 256.0);
    let (tx, ty) = (to.0.raw() as f64 / 256.0, to.1.raw() as f64 / 256.0);
    let span = (tx - fx).abs().max((ty - fy).abs());
    let steps = ((span * 2.0).ceil() as usize).clamp(1, 512);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let wx = fx + (tx - fx) * t;
        let wy = fy + (ty - fy) * t;
        if sight.cell(wx.floor() as i32, wy.floor() as i32) {
            return true;
        }
    }
    false
}

#[derive(Default)]
pub struct EffectScene {
    entities: BTreeMap<u32, Entity>,
    last_force_shield_tick: Option<u64>,
    pub active: Vec<Effect>,
    pub beams: Vec<Beam>,
    pub deaths: Vec<InfantryDeath>,
}

impl EffectScene {
    pub fn remember(&mut self, session: &Session) {
        let sight = session.sight();
        self.entities = session
            .sim
            .units()
            .iter()
            .map(|u| {
                (
                    u.id,
                    u.kind,
                    u.x,
                    u.y,
                    sight.altitude(u),
                    u.weapon_facing(),
                    u.owner,
                    None,
                    None,
                )
            })
            .chain(session.sim.buildings().iter().map(|b| {
                let (x, y) = b.centre();
                (
                    b.id,
                    b.kind,
                    x,
                    y,
                    0,
                    session.sim.defence_facing(b.id).unwrap_or(0),
                    b.owner,
                    crate::animation::garrison_owner(&session.sim, b),
                    Some(Foundation {
                        cell: b.cell,
                        size: b.size,
                    }),
                )
            }))
            .filter_map(
                |(id, kind, x, y, altitude, facing, owner, garrison_owner, foundation)| {
                    Some((
                        id,
                        Entity {
                            kind_id: kind,
                            kind: session.kinds.get(usize::from(kind))?.clone(),
                            x,
                            y,
                            altitude,
                            facing,
                            owner,
                            garrison_owner,
                            foundation,
                        },
                    ))
                },
            )
            .collect();
    }

    pub fn update(&mut self, session: &Session, events: &[Event], bank: &mut SpriteBank) {
        self.update_with_bank(session, events, Some(bank));
    }

    pub fn update_with_bank(
        &mut self,
        session: &Session,
        events: &[Event],
        mut bank: Option<&mut SpriteBank>,
    ) {
        let tick = session.sim.tick();
        self.beams
            .retain(|b| tick >= b.born && b.style.alive(tick - b.born));
        if let Some(bank) = bank.as_deref_mut() {
            self.active
                .retain(|e| tick < e.born || bank.effect_alive(&e.name, tick - e.born));
            self.deaths.retain(|d| {
                tick >= d.born && bank.infantry_death_alive(&d.kind, d.sequence, tick - d.born)
            });
        }
        // Current poses win for survivors; previous poses preserve entities
        // which fire and die in the same tick. Refresh the table afterwards.
        let mut entities = self.entities.clone();
        // Ships and hovercraft that moved leave a wake.
        let sailing: Vec<u32> = (session.sim.units().iter())
            .filter(|u| session.shows_wake(u))
            .filter(|u| (entities.get(&u.id)).is_some_and(|e| (e.x, e.y) != (u.x, u.y)))
            .map(|u| u.id)
            .collect();
        self.remember(session);
        entities.extend(self.entities.iter().map(|(&id, e)| (id, e.clone())));
        // An aircraft crash impacts at its final ground coordinates rather than
        // its previous falling tick's position.
        for event in events {
            if let Event::AirCrashed { id, kind, x, y } = *event {
                if let Some(entity) = entities.get_mut(&id) {
                    entity.x = x;
                    entity.y = y;
                    entity.altitude = 0;
                } else if let Some(name) = session.kinds.get(usize::from(kind)) {
                    entities.insert(
                        id,
                        Entity {
                            kind_id: kind,
                            kind: name.clone(),
                            x,
                            y,
                            altitude: 0,
                            facing: 0,
                            owner: yr_sim::OWNER_NEUTRAL,
                            garrison_owner: None,
                            foundation: None,
                        },
                    );
                }
            }
        }
        self.record_beams(session, &entities, events, bank.as_deref());
        let Some(bank) = bank else {
            return;
        };
        let mut fatal_hits = BTreeMap::new();
        let mut impact_shooters = std::collections::BTreeSet::new();
        for event in events {
            if let Event::BombExploded { x, y, altitude } = *event {
                if let Some(fx) =
                    (session.particle_sources.bomb.as_ref()).filter(|_| session.sight().point(x, y))
                {
                    self.push(
                        bank,
                        Effect {
                            shooter: None,
                            impact_target: None,
                            offset: (0., altitude_offset_y(altitude)),
                            window: None,
                            name: fx.name.clone(),
                            x,
                            y,
                            born: tick,
                            foundation: None,
                        },
                    );
                }
                continue;
            }
            if let Event::CrateOpened { powerup, x, y, .. } = *event {
                let rule = session.particle_sources.crates.powerup(powerup);
                let name =
                    (rule.and_then(|r| r.anim.clone())).filter(|_| session.sight().point(x, y));
                if let Some(name) = name {
                    self.push(
                        bank,
                        Effect {
                            shooter: None,
                            impact_target: None,
                            offset: (0., 0.),
                            window: None,
                            name,
                            x,
                            y,
                            born: tick,
                            foundation: None,
                        },
                    );
                }
                continue;
            }
            if let Event::Impact { target, x, y, .. } | Event::SplitImpact { target, x, y, .. } =
                *event
            {
                if session.sim.curtain_ticks(target) > 0 {
                    if let Some(fx) = session
                        .particle_sources
                        .deflect
                        .as_ref()
                        .filter(|_| session.sight().point(x, y))
                    {
                        let alt = entities.get(&target).map_or(0, |e| e.altitude);
                        self.push(
                            bank,
                            Effect {
                                shooter: None,
                                impact_target: Some(target),
                                offset: (0., altitude_offset_y(alt)),
                                window: None,
                                name: fx.name.clone(),
                                x,
                                y,
                                born: tick,
                                foundation: entities.get(&target).and_then(|e| e.foundation),
                            },
                        );
                    }
                    continue;
                }
            }
            if let Event::GarrisonFired {
                building,
                kind,
                slot,
                elite,
                ..
            } = *event
            {
                let Some(host) = entities.get(&building) else {
                    continue;
                };
                let Some(foundation) = host.foundation else {
                    continue;
                };
                if !session.sight().point(host.x, host.y) {
                    continue;
                }
                let flash = window_flash(session, bank, &host.kind, (kind, elite), slot);
                if let Some((name, offset)) = flash {
                    self.push(
                        bank,
                        Effect {
                            shooter: None,
                            impact_target: None,
                            offset: (0., 0.),
                            name,
                            window: Some(offset),
                            x: host.x,
                            y: host.y,
                            born: tick,
                            foundation: Some(foundation),
                        },
                    );
                }
                continue;
            }
            if let Event::OpenToppedFired {
                carrier,
                kind,
                slot,
                secondary,
                elite,
                ..
            } = *event
            {
                let Some(host) = entities.get(&carrier) else {
                    continue;
                };
                if !session.sight().point(host.x, host.y) {
                    continue;
                }
                let gun = Gun {
                    mode: None,
                    secondary,
                    elite,
                };
                // `Anim` of the weapon goes before its `OpenToppedAnim`.
                let sources = &session.particle_sources;
                let flash = muzzle_flash(session, bank, kind, host.facing, gun).or_else(|| {
                    let source = sources.muzzles.source(kind, gun)?;
                    sources.open_topped_flash(source).map(str::to_owned)
                });
                if let Some(name) = flash {
                    let tilt = session.vehicle_tilt_at(
                        carrier,
                        host.kind_id,
                        (host.x, host.y),
                        host.altitude,
                    );
                    let offset = session.particle_sources.muzzles.alternate_point(
                        host.kind_id,
                        host.facing,
                        slot,
                        tilt,
                    );
                    self.push(
                        bank,
                        Effect {
                            shooter: Some(carrier),
                            impact_target: None,
                            offset,
                            name,
                            window: None,
                            x: host.x,
                            y: host.y,
                            born: tick,
                            foundation: None,
                        },
                    );
                }
                continue;
            }
            if let Event::ProjectileMoved { from, to, origin } = *event {
                if from != to {
                    if let Some((source, trailer)) = origin
                        .and_then(|o| o.weapon)
                        .and_then(|source| Some((source, bank.projectile_trailer(source)?)))
                        .filter(|(_, t)| tick.is_multiple_of(u64::from(t.interval)))
                    {
                        let offset = session
                            .flight_layer()
                            .0
                            .iter()
                            .find(|sh| {
                                sh.source == source && (sh.position == to || sh.position == from)
                            })
                            .map_or((0., 0.), |sh| sh.offset);
                        self.push(
                            bank,
                            Effect {
                                shooter: None,
                                impact_target: None,
                                offset,
                                window: None,
                                name: trailer.name,
                                x: from.0,
                                y: from.1,
                                born: tick,
                                foundation: None,
                            },
                        );
                    }
                }
                continue;
            }
            if let Event::WallDestroyed { x, y, kind } = *event {
                if !session.sight().cell(i32::from(x), i32::from(y)) {
                    continue;
                }
                if let Some(name) = session
                    .kinds
                    .get(usize::from(kind))
                    .and_then(|id| bank.destruction_effect(id))
                {
                    let (cx, cy) = (
                        yr_sim::Fix::from_int(i32::from(x)) + yr_sim::Fix::from_raw(128),
                        yr_sim::Fix::from_int(i32::from(y)) + yr_sim::Fix::from_raw(128),
                    );
                    self.push(
                        bank,
                        Effect {
                            shooter: None,
                            impact_target: None,
                            offset: (0., 0.),
                            window: None,
                            name,
                            x: cx,
                            y: cy,
                            born: tick,
                            foundation: None,
                        },
                    );
                }
                continue;
            }
            if let Event::FatalHit {
                target,
                kind,
                owner,
                facing,
                x,
                y,
                origin,
            } = *event
            {
                if owner != yr_sim::OWNER_PLAYER && !session.sight().point(x, y) {
                    continue;
                }
                if let Some(name) = session.kinds.get(usize::from(kind)) {
                    let alt = entities.get(&target).map_or(0, |e| e.altitude);
                    fatal_hits.entry(target).or_insert((
                        Entity {
                            kind_id: kind,
                            kind: name.clone(),
                            x,
                            y,
                            altitude: alt,
                            facing,
                            owner,
                            garrison_owner: None,
                            foundation: None,
                        },
                        origin,
                    ));
                }
                continue;
            }
            // Split targets explode with the split weapon's own warhead
            // art, at the split target and never at the parent impact.
            if let Event::SplitImpact {
                target,
                x,
                y,
                origin: Some(origin),
                ..
            } = *event
            {
                if let Some(name) = origin
                    .weapon
                    .and_then(|weapon| bank.impact_effect(weapon, origin.damage))
                {
                    let alt = (target != 0)
                        .then(|| entities.get(&target).map(|e| e.altitude))
                        .flatten()
                        .unwrap_or(0);
                    self.push(
                        bank,
                        Effect {
                            shooter: None,
                            impact_target: (target != 0).then_some(target),
                            offset: (0., altitude_offset_y(alt)),
                            window: None,
                            name,
                            x,
                            y,
                            born: tick,
                            foundation: None,
                        },
                    );
                }
                continue;
            }
            if let Event::Impact {
                target,
                x,
                y,
                origin: Some(origin),
                ..
            } = *event
            {
                impact_shooters.insert(origin.shooter);
                if let Some(name) = origin
                    .weapon
                    .and_then(|weapon| bank.impact_effect(weapon, origin.damage))
                {
                    let alt = (target != 0)
                        .then(|| entities.get(&target).map(|e| e.altitude))
                        .flatten()
                        .unwrap_or(0);
                    self.push(
                        bank,
                        Effect {
                            shooter: None,
                            impact_target: (target != 0).then_some(target),
                            offset: (0., altitude_offset_y(alt)),
                            window: None,
                            name,
                            x,
                            y,
                            born: tick,
                            foundation: (target != 0)
                                .then(|| entities.get(&target).and_then(|e| e.foundation))
                                .flatten(),
                        },
                    );
                }
                continue;
            }
            let (id, fired) = match *event {
                Event::Fired {
                    shooter,
                    mode,
                    secondary,
                    follow_up,
                    elite,
                    ..
                } if !session.sight().concealed(shooter) => {
                    let gun = Gun {
                        mode,
                        secondary,
                        elite,
                    };
                    (shooter, Some((gun, follow_up)))
                }
                Event::Died { id } => (id, None),
                _ => continue,
            };
            if fired.is_none() {
                if session.sim.explodes_on_death() && !impact_shooters.contains(&id) {
                    if let Some(entity) = entities.get(&id) {
                        if let Some(name) = bank.death_weapon_effect(&entity.kind) {
                            self.push(
                                bank,
                                Effect {
                                    shooter: None,
                                    impact_target: None,
                                    offset: (0., 0.),
                                    window: None,
                                    name,
                                    x: entity.x,
                                    y: entity.y,
                                    born: tick,
                                    foundation: entity.foundation,
                                },
                            );
                        }
                    }
                }
                if let Some((victim, sequence)) =
                    fatal_hits.remove(&id).and_then(|(victim, origin)| {
                        let source = origin?.weapon?;
                        let sequence = bank.infantry_death_sequence(&victim.kind, source)?;
                        Some((victim, sequence))
                    })
                {
                    if self.deaths.len() == MAX_EFFECTS {
                        self.deaths.remove(0);
                    }
                    self.deaths.push(InfantryDeath {
                        kind: victim.kind,
                        sequence,
                        facing: victim.facing,
                        owner: victim.owner,
                        x: victim.x,
                        y: victim.y,
                        born: tick,
                    });
                    continue;
                }
            }
            let Some(entity) = entities.get(&id) else {
                continue;
            };
            if let (None, Some(foundation)) = (fired, entity.foundation) {
                let site = history::Site {
                    id,
                    kind: entity.kind.as_str(),
                    foundation,
                };
                let seen = foundation.visible_samples(session.sight());
                self.building_blasts(site, tick, tick, seen, bank);
                continue;
            }
            let sinks = || session.sight().sinks(entity.kind_id, entity.x, entity.y);
            let name = match fired {
                Some((gun, _)) => muzzle_flash(session, bank, entity.kind_id, entity.facing, gun),
                // A ship that goes under does so without an explosion.
                None if sinks() => None,
                None => bank.destruction_effect(&entity.kind),
            };
            if let Some(name) = name {
                let mut offset = fired
                    .and_then(|(gun, follow_up)| {
                        session.particle_sources.muzzles.point(
                            entity.kind_id,
                            entity.facing,
                            gun,
                            follow_up,
                            if entity.foundation.is_some() {
                                [0; 2]
                            } else {
                                session.vehicle_tilt_at(
                                    id,
                                    entity.kind_id,
                                    (entity.x, entity.y),
                                    entity.altitude,
                                )
                            },
                        )
                    })
                    .map_or((0., 0.), |(_, p)| p);
                if fired.is_some() {
                    offset.1 += altitude_offset_y(entity.altitude);
                }
                self.push(
                    bank,
                    Effect {
                        shooter: (fired.is_some() && entity.foundation.is_none()).then_some(id),
                        impact_target: None,
                        offset,
                        window: None,
                        name,
                        x: entity.x,
                        y: entity.y,
                        born: tick,
                        foundation: entity.foundation,
                    },
                );
            }
        }
        if self.last_force_shield_tick.replace(tick) != Some(tick) {
            if let (Some(wake), Some(grid)) = (session.wake_anim(), session.sim.terrain()) {
                let sight = session.sight();
                // A ship that goes down leaves them for as long as it lasts.
                let sinking = crate::sinking::wrecks(session)
                    .into_iter()
                    .filter(|(wreck, _)| (tick - wreck.born).is_multiple_of(4))
                    .map(|(wreck, _)| (wreck.x, wreck.y));
                let sailing = (session.sim.units().iter())
                    .filter(|u| sailing.contains(&u.id) && sight.unit(u))
                    .filter(|u| (tick + u64::from(u.id)).is_multiple_of(4))
                    .map(|u| (u.x, u.y));
                for (x, y) in sailing.chain(sinking) {
                    if crate::visibility::on_water(Some(grid), x, y) {
                        self.push(
                            bank,
                            Effect {
                                shooter: None,
                                impact_target: None,
                                offset: (0.0, 0.0),
                                window: None,
                                name: wake.to_owned(),
                                x,
                                y,
                                born: tick,
                                foundation: None,
                            },
                        );
                    }
                }
            }
            if let Some(fx) = &session.particle_sources.curtain {
                for shot in session
                    .sim
                    .power_shots()
                    .iter()
                    .filter(|s| s.power == yr_sim::Power::Curtain)
                {
                    let (x, y) = shot.cell;
                    if !session.sight().cell(x.into(), y.into()) {
                        continue;
                    }
                    let centre = |n: u16| Fix::from_int(n.into()) + Fix::from_raw(128);
                    self.push(
                        bank,
                        Effect {
                            shooter: None,
                            impact_target: None,
                            offset: (0., 0.),
                            window: None,
                            name: fx.name.clone(),
                            x: centre(x),
                            y: centre(y),
                            born: tick,
                            foundation: None,
                        },
                    );
                }
            }
            for shot in session.sim.force_shield_shots() {
                if !session
                    .sight()
                    .cell(i32::from(shot.cell.0), i32::from(shot.cell.1))
                {
                    continue;
                }
                let Some(name) = bank.force_shield_invoke_anim().map(str::to_owned) else {
                    continue;
                };
                let covers = |cell: (u16, u16), size: (u16, u16)| {
                    shot.cell.0 >= cell.0
                        && shot.cell.0 < cell.0.saturating_add(size.0)
                        && shot.cell.1 >= cell.1
                        && shot.cell.1 < cell.1.saturating_add(size.1)
                };
                let foundation = session
                    .sim
                    .buildings()
                    .iter()
                    .find(|b| b.owner == shot.owner && b.hp > 0 && covers(b.cell, b.size))
                    .map(|b| Foundation {
                        cell: b.cell,
                        size: b.size,
                    })
                    .or_else(|| {
                        entities.values().find_map(|e| {
                            let f = e.foundation?;
                            (e.owner == shot.owner && covers(f.cell, f.size)).then_some(f)
                        })
                    });
                let cx = Fix::from_int(i32::from(shot.cell.0)) + Fix::from_raw(128);
                let cy = Fix::from_int(i32::from(shot.cell.1)) + Fix::from_raw(128);
                self.push(
                    bank,
                    Effect {
                        shooter: None,
                        impact_target: None,
                        offset: (0.0, 0.0),
                        window: None,
                        name,
                        x: cx,
                        y: cy,
                        born: tick,
                        foundation,
                    },
                );
            }
        }
    }

    /// Stagger the blasts over the lost footprint. A private stream keeps
    /// presentation choices independent of simulation draws and frame rate.
    fn building_blasts(
        &mut self,
        site: history::Site<&str>,
        tick: u64,
        now: u64,
        seen: u64,
        bank: &mut SpriteBank,
    ) {
        if seen == 0 {
            return;
        }
        let clips = bank.building_explosions(site.kind);
        if clips.is_empty() {
            return;
        }
        let foundation = site.foundation;
        let mut rng = yr_sim::Rng::new(tick ^ (u64::from(site.id) << 32));
        for (bit, dx, dy) in foundation.samples() {
            let mut coordinate = |origin: u16, offset: u64| {
                let centre = (i32::from(origin) + offset as i32) * 256 + 128;
                Fix::from_raw(centre + rng.below(129) as i32 - 64)
            };
            let x = coordinate(foundation.cell.0, dx);
            let y = coordinate(foundation.cell.1, dy);
            let clip = &clips[rng.below(clips.len() as u64) as usize];
            let born = tick.saturating_add(rng.below(4));
            // Consume all draws, including hidden and expired samples, so
            // later cells get the same clip and delay on either path.
            if seen & bit == 0 || (born < now && !bank.effect_alive(clip, now - born)) {
                continue;
            }
            self.push(
                bank,
                Effect {
                    shooter: None,
                    impact_target: None,
                    offset: (0., 0.),
                    window: None,
                    name: clip.clone(),
                    x,
                    y,
                    born,
                    foundation: Some(foundation),
                },
            );
        }
    }

    fn record_beams(
        &mut self,
        session: &Session,
        entities: &BTreeMap<u32, Entity>,
        events: &[Event],
        bank: Option<&SpriteBank>,
    ) {
        let tick = session.sim.tick();
        let sight = session.sight();
        let mut impact_by_weapon: BTreeMap<(u32, u64, u32), (Fix, Fix)> = BTreeMap::new();
        let mut impact_by_pair: BTreeMap<(u32, u32), (Fix, Fix)> = BTreeMap::new();
        for event in events {
            if let Event::Impact {
                target,
                x,
                y,
                origin: Some(origin),
                flight_from: None,
            } = *event
            {
                if let Some(weapon) = origin.weapon {
                    impact_by_weapon.insert((origin.shooter, weapon, target), (x, y));
                }
                impact_by_pair.insert((origin.shooter, target), (x, y));
            }
        }
        let target_point = |shooter: u32, source: u64, target: u32| {
            impact_by_weapon
                .get(&(shooter, source, target))
                .copied()
                .or_else(|| impact_by_pair.get(&(shooter, target)).copied())
                .or_else(|| entities.get(&target).map(|e| (e.x, e.y)))
        };
        for event in events {
            match *event {
                Event::Fired {
                    shooter,
                    target,
                    mode,
                    secondary,
                    follow_up,
                    elite,
                } => {
                    let Some(entity) = entities.get(&shooter) else {
                        continue;
                    };
                    let gun = Gun {
                        mode,
                        secondary,
                        elite,
                    };
                    let Some(source) = session.particle_sources.muzzles.source(entity.kind_id, gun)
                    else {
                        continue;
                    };
                    let Some(style) = session.particle_sources.beam(source) else {
                        continue;
                    };
                    let Some(to) = target_point(shooter, source, target) else {
                        continue;
                    };
                    let from = (entity.x, entity.y);
                    if !segment_has_sight(sight, from, to) {
                        continue;
                    }
                    // A helping tower aims at the top of the one it helps. The
                    // installed art gives it no firing point for that weapon,
                    // so the beam leaves where its own shot would.
                    let helps = secondary && session.sim.lends_prism_shot(entity.kind_id);
                    let muzzle = |gun| {
                        session.particle_sources.muzzles.point(
                            entity.kind_id,
                            entity.facing,
                            gun,
                            follow_up,
                            if entity.foundation.is_some() {
                                [0; 2]
                            } else {
                                session.vehicle_tilt_at(
                                    shooter,
                                    entity.kind_id,
                                    (entity.x, entity.y),
                                    entity.altitude,
                                )
                            },
                        )
                    };
                    let mut from_offset = muzzle(gun)
                        .or_else(|| {
                            let secondary = false;
                            muzzle(Gun { secondary, ..gun }).filter(|_| helps)
                        })
                        .map_or((0., 0.), |(_, p)| p);
                    from_offset.1 += altitude_offset_y(entity.altitude);
                    let mut to_offset = if helps {
                        session.particle_sources.prism_support()
                    } else {
                        (0., 0.)
                    };
                    let target_alt = entities.get(&target).map_or(0, |e| e.altitude);
                    to_offset.1 += altitude_offset_y(target_alt);
                    self.push_beam(Beam {
                        shooter,
                        owner: entity.owner,
                        from,
                        window_cell: None,
                        from_offset,
                        to,
                        to_offset,
                        from_foundation: entity.foundation,
                        to_foundation: entities.get(&target).and_then(|e| e.foundation),
                        born: tick,
                        style,
                    });
                }
                Event::SplitImpact {
                    target,
                    x,
                    y,
                    from,
                    origin: Some(origin),
                } => {
                    let Some(source) = origin.weapon else {
                        continue;
                    };
                    let Some(style) = session.particle_sources.beam(source) else {
                        continue;
                    };
                    let to = (x, y);
                    if !segment_has_sight(sight, from, to) {
                        continue;
                    }
                    let target_alt = (target != 0)
                        .then(|| entities.get(&target).map(|e| e.altitude))
                        .flatten()
                        .unwrap_or(0);
                    self.push_beam(Beam {
                        shooter: origin.shooter,
                        owner: entities.get(&origin.shooter).map_or(0, |e| e.owner),
                        from,
                        window_cell: None,
                        from_offset: (0., 0.),
                        to,
                        to_offset: (0., altitude_offset_y(target_alt)),
                        from_foundation: None,
                        to_foundation: (target != 0)
                            .then(|| entities.get(&target).and_then(|e| e.foundation))
                            .flatten(),
                        born: tick,
                        style,
                    });
                }
                Event::GarrisonFired {
                    building,
                    shooter,
                    kind,
                    slot,
                    target,
                    elite,
                } => {
                    let Some(host) = entities.get(&building) else {
                        continue;
                    };
                    let Some(source) = session.particle_sources.muzzles.window_source(kind, elite)
                    else {
                        continue;
                    };
                    let Some(style) = session.particle_sources.beam(source) else {
                        continue;
                    };
                    let Some(to) = target_point(shooter, source, target) else {
                        continue;
                    };
                    let from = (host.x, host.y);
                    if !segment_has_sight(sight, from, to) {
                        continue;
                    }
                    let (window_cell, from_offset) = match (
                        host.foundation,
                        bank.and_then(|b| b.occupant_offset(&host.kind, slot)),
                    ) {
                        (Some(f), Some((ox, oy))) => (Some(f.cell), (f32::from(ox), f32::from(oy))),
                        _ => (None, (0., 0.)),
                    };
                    let target_alt = entities.get(&target).map_or(0, |e| e.altitude);
                    self.push_beam(Beam {
                        shooter,
                        owner: host.garrison_owner.unwrap_or(host.owner),
                        from,
                        window_cell,
                        from_offset,
                        to,
                        to_offset: (0., altitude_offset_y(target_alt)),
                        from_foundation: host.foundation,
                        to_foundation: entities.get(&target).and_then(|e| e.foundation),
                        born: tick,
                        style,
                    });
                }
                Event::OpenToppedFired {
                    carrier,
                    shooter,
                    kind,
                    slot,
                    secondary,
                    target,
                    elite,
                } => {
                    let Some(host) = entities.get(&carrier) else {
                        continue;
                    };
                    let gun = Gun {
                        mode: None,
                        secondary,
                        elite,
                    };
                    let Some(source) = session.particle_sources.muzzles.source(kind, gun) else {
                        continue;
                    };
                    let Some(style) = session.particle_sources.beam(source) else {
                        continue;
                    };
                    let Some(to) = target_point(shooter, source, target) else {
                        continue;
                    };
                    let from = (host.x, host.y);
                    if !segment_has_sight(sight, from, to) {
                        continue;
                    }
                    let tilt = session.vehicle_tilt_at(
                        carrier,
                        host.kind_id,
                        (host.x, host.y),
                        host.altitude,
                    );
                    let from_offset = session.particle_sources.muzzles.alternate_point(
                        host.kind_id,
                        host.facing,
                        slot,
                        tilt,
                    );
                    let target_alt = entities.get(&target).map_or(0, |e| e.altitude);
                    self.push_beam(Beam {
                        shooter,
                        owner: host.owner,
                        from,
                        window_cell: None,
                        from_offset,
                        to,
                        to_offset: (0., altitude_offset_y(target_alt)),
                        from_foundation: None,
                        to_foundation: (target != 0)
                            .then(|| entities.get(&target).and_then(|e| e.foundation))
                            .flatten(),
                        born: tick,
                        style,
                    });
                }
                _ => {}
            }
        }
    }

    fn push_beam(&mut self, beam: Beam) {
        if self.beams.len() == MAX_BEAMS {
            self.beams.remove(0);
        }
        self.beams.push(beam);
    }

    fn push(&mut self, bank: &mut SpriteBank, effect: Effect) {
        if !bank.effect_alive(&effect.name, 0) {
            return;
        }
        if self.active.len() == MAX_EFFECTS {
            self.active.remove(0);
        }
        self.active.push(effect);
    }
}

#[cfg(test)]
mod tests;
