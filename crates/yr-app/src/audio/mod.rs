//! App-side retail audio: INI event routing, PCM mixing and native output.
//! Audio never consumes the simulation RNG or changes a command/state hash.

mod bank;
mod front;
mod history;
pub mod mixer;
mod output;

pub use bank::SoundBank;
pub use front::{FrontAudioLoad, PreparedFrontAudio};
pub use history::SoundHistory;
pub use output::LiveOutput;

use crate::effects::Gun;
use crate::match_config::{GameSpeed, Side};
use crate::session::{Outcome, Session};
use bank::{Cue, MatchTheme};
use mixer::{Bus, Mixer};
use std::collections::BTreeMap;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use yr_assets::AssetFs;
use yr_rules::TechnoKind;
use yr_sim::{Command, Event, Factory, Rank, Sim, OWNER_PLAYER};

pub const CAPTURE_RATE: u32 = 44100;

struct Entity {
    kind: String,
    kind_index: u16,
    owner: u8,
    is_building: bool,
    first_occupant_owner: Option<u8>,
    shield_ticks: u32,
    in_sight: bool,
    motion: Option<Motion>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum MovementCue {
    Depart,
    Resume,
}

struct Motion {
    position: (yr_sim::Fix, yr_sim::Fix),
    facing: u8,
    travelling: bool,
    resuming: bool,
    sound: Option<mixer::MovementSound>,
    pan: mixer::MovementPan,
}

impl Motion {
    fn observe(
        &mut self,
        u: &yr_sim::Unit,
        visible: bool,
        was_visible: bool,
        engine_turn: bool,
    ) -> Option<MovementCue> {
        let position = (u.x, u.y);
        let resuming = std::mem::take(&mut self.resuming);
        let moved = self.position != position
            || engine_turn
            || u.steering()
            || (u.deploying() && self.facing != u.facing);
        // Keep a trip through a bend, but release it when blocked or stopped.
        let turning = (u.target.is_some() || u.rollout_started()) && self.facing != u.facing;
        let start = moved && !self.travelling;
        self.travelling = moved || (self.travelling && turning);
        self.position = position;
        self.facing = u.facing;
        if !visible || !self.travelling {
            if let Some(sound) = self.sound.take() {
                if visible && was_visible {
                    sound.stop();
                }
            }
            return None;
        }
        // A vehicle entering sight can resume a loop without replaying its start.
        if !was_visible || resuming {
            Some(MovementCue::Resume)
        } else {
            start.then_some(MovementCue::Depart)
        }
    }
}

impl Entity {
    fn damage_sound<'a>(
        &self,
        rules: &'a yr_formats::IniFile,
        crossed: bool,
    ) -> Option<(&'a str, usize)> {
        match (rules.value(&self.kind, "DamageSound"), crossed) {
            // A rifle hit on the metal barricade started two independently
            // pitched samples. A colour change suppressed both starts.
            (Some(name), false) => Some((name, 2)),
            (None, true) => Some((rules.value("AudioVisual", "BuildingDamageSound")?, 1)),
            _ => None,
        }
    }

    /// A crushed soldier plays its own cue instead of the ordinary death.
    /// An explicit empty value is silent. A missing one is not a cue.
    fn crush_sound<'a>(&self, rules: &'a yr_formats::IniFile) -> Option<&'a str> {
        rules.value(&self.kind, "CrushSound")
    }

    /// A ship heavy enough goes down to `SinkingSound` instead of dying to
    /// `DieSound`.
    fn sinking_sound<'a>(
        &self,
        rules: &'a yr_formats::IniFile,
        terrain: Option<&yr_sim::TerrainGrid>,
    ) -> Option<&'a str> {
        if self.is_building || !crate::sinking::sinks(rules, &self.kind) {
            return None;
        }
        let (x, y) = self.motion.as_ref()?.position;
        if !crate::visibility::on_water(terrain, x, y) {
            return None;
        }
        (rules.value(&self.kind, "SinkingSound"))
            .or_else(|| rules.value("AudioVisual", "SinkingSound"))
    }

    fn death_sound<'a>(&self, rules: &'a yr_formats::IniFile) -> Option<&'a str> {
        match rules.value(&self.kind, "DieSound") {
            None if self.is_building => rules.value("AudioVisual", "BuildingDieSound"),
            sound => sound,
        }
    }
}

fn creation_sound<'a>(
    rules: &'a yr_formats::IniFile,
    id: &str,
    class: Option<TechnoKind>,
) -> Option<&'a str> {
    rules
        .value(id, "CreateSound")
        .or_else(|| {
            let key = match class? {
                TechnoKind::Infantry => "CreateInfantrySound",
                TechnoKind::Vehicle => "CreateUnitSound",
                TechnoKind::Aircraft => "CreateAircraftSound",
                TechnoKind::Building => return None,
            };
            rules.value("AudioVisual", key)
        })
        .filter(|name| !name.is_empty())
}

/// Announce the first hit after four seconds without damage to this target group.
fn attack_warning_due(next_warning: &mut u64, tick: u64) -> bool {
    let due = tick >= *next_warning;
    *next_warning = tick.saturating_add(60);
    due
}

enum Output {
    Live(LiveOutput),
    Capture(Recorder),
}

/// Presentation state only. Retain the last observation of a shooter that
/// fires and is reaped on the same tick, along with the type for death sounds.
pub struct AudioScene {
    bank: SoundBank,
    match_theme: Option<MatchTheme>,
    upcoming_theme: Option<(MatchTheme, Cue)>,
    theme_selection: u64,
    output: Output,
    entities: BTreeMap<u32, Entity>,
    ranks: BTreeMap<u32, Rank>,
    cooldowns: BTreeMap<String, u64>,
    next_base_warning: u64,
    next_miner_warning: u64,
    credits: i64,
    radar_enabled: bool,
    satellite_online: bool,
    low_power: bool,
    force_shield: yr_rules::ForceShieldAudio,
    force_shield_ready: bool,
    last_force_shield_tick: Option<u64>,
    /// The ticking of each bomb the player can see.
    bombs: BTreeMap<u32, mixer::MovementSound>,
    production_shortfall: bool,
    outcome: Outcome,
    error: Option<String>,
}

/// The menu loader prepares the bank and opening tracks before the window
/// accepts the match and starts playback.
pub struct PreparedMatchAudio {
    bank: SoundBank,
    first: Option<(MatchTheme, Cue)>,
    upcoming: Option<(MatchTheme, Cue)>,
}

impl PreparedMatchAudio {
    pub fn prepare(
        dir: &str,
        map: &yr_formats::IniFile,
        side: Side,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        if cancelled() {
            return Err("Loading cancelled".into());
        }
        // Audio resolves its samples against the base namespace, independent
        // of the theater archive mounted for the battlefield.
        let fs = AssetFs::open_with_cancel(Path::new(dir), cancelled).map_err(|e| e.to_string())?;
        let rules = fs
            .read_ini_with_cancel("RULESMD.INI", cancelled)?
            .unwrap_or_default()
            .merge_with_cancel(map, cancelled)
            .map_err(|e| e.to_string())?;
        if cancelled() {
            return Err("Loading cancelled".into());
        }
        let bank = SoundBank::with_rules_and_cancel(fs, rules, side, cancelled)?;
        let first = bank
            .theme_after_with_cancel(None, cancelled)
            .map_err(|_| "Loading cancelled")?;
        let upcoming = first
            .as_ref()
            .map(|(track, _)| bank.theme_after_with_cancel(Some(track), cancelled))
            .transpose()
            .map_err(|_| "Loading cancelled")?
            .flatten();
        if cancelled() {
            return Err("Loading cancelled".into());
        }
        Ok(Self {
            bank,
            first,
            upcoming,
        })
    }

    pub fn start(
        self,
        session: &Session,
        levels: [u8; 3],
        muted: bool,
    ) -> Result<AudioScene, String> {
        let output = LiveOutput::open()?;
        output.set_volumes(levels);
        output.set_muted(muted);
        let mut scene = AudioScene::for_match(self.bank, session, Output::Live(output));
        if let Some((track, cue)) = self.first {
            scene.play_theme(session.sim.tick(), track, cue, self.upcoming);
        }
        Ok(scene)
    }
}

impl AudioScene {
    pub fn live(dir: &str, map: &str, session: &Session) -> Result<Self, String> {
        Self::new(dir, map, session, Output::Live(LiveOutput::open()?))
    }

    pub fn capture(dir: &str, map: &str, session: &Session, out: &str) -> Result<Self, String> {
        Self::new(
            dir,
            map,
            session,
            Output::Capture(Recorder::new(Path::new(out)).map_err(|e| e.to_string())?),
        )
    }

    fn new(dir: &str, map: &str, session: &Session, output: Output) -> Result<Self, String> {
        let fs = AssetFs::open(Path::new(dir)).map_err(|e| e.to_string())?;
        let bank = SoundBank::new(fs, map, session.match_config.players[0].country.side());
        let mut scene = Self::for_match(bank, session, output);
        scene.next_theme(session.sim.tick());
        Ok(scene)
    }

    fn for_match(bank: SoundBank, session: &Session, output: Output) -> Self {
        let mut scene = Self::empty(bank, output);
        scene.bank.history.clone_from(&session.sound_history);
        scene.credits = session.displayed_credits();
        scene.radar_enabled = session.radar.enabled();
        scene.satellite_online = session.sim.satellite_online(OWNER_PLAYER);
        scene.low_power = session.sim.low_power();
        scene.force_shield = yr_rules::force_shield_audio(&scene.bank.rules, &session.kinds);
        scene.force_shield_ready = session.sim.force_shield_ready(OWNER_PLAYER);
        scene.remember(session, true, &[], &|_| 0.0);
        scene.update_ranks(&session.sim);
        scene
    }

    /// Capture choices at the save boundary, including commands between ticks.
    pub fn sound_history(&self) -> &SoundHistory {
        &self.bank.history
    }

    pub fn theme_name(&self) -> Option<&str> {
        self.match_theme.as_ref().map(|track| track.name.as_str())
    }

    pub fn next_theme(&mut self, tick: u64) -> bool {
        let candidate = if self.match_theme.is_some() {
            self.upcoming_theme.clone()
        } else {
            self.bank.theme_after(None)
        };
        let Some((track, cue)) = candidate else {
            return false;
        };
        let upcoming = self.bank.theme_after(Some(&track));
        self.play_theme(tick, track, cue, upcoming)
    }

    fn play_theme(
        &mut self,
        tick: u64,
        track: MatchTheme,
        mut cue: Cue,
        upcoming: Option<(MatchTheme, Cue)>,
    ) -> bool {
        let selection = self.theme_selection.wrapping_add(1).max(1);
        cue.playback.music_end = upcoming.as_ref().map(|_| selection);
        if !self.emit(tick, cue) {
            return false;
        }
        self.match_theme = Some(track);
        self.upcoming_theme = upcoming;
        self.theme_selection = selection;
        true
    }

    pub fn poll_music(&mut self, tick: u64) {
        if let Output::Live(output) = &self.output {
            // A manual change can already be queued when the old voice ends.
            // The worker keeps the notification available if submission is full.
            if self.upcoming_theme.is_some() && output.music_end() == self.theme_selection {
                self.next_theme(tick);
            }
        }
    }

    /// The match is over, so its music gives way to the score theme.
    pub fn score_theme(&mut self, tick: u64) {
        let Some((mut cue, repeats)) = self.bank.score_theme() else {
            return;
        };
        let selection = self.theme_selection.wrapping_add(1).max(1);
        // Music without an end mark starts over by itself.
        cue.playback.music_end = (!repeats).then_some(selection);
        if self.emit(tick, cue) {
            self.upcoming_theme = None;
            self.theme_selection = selection;
        }
    }

    /// Play the configured sound for an accepted menu button activation.
    pub fn menu_click(&mut self, tick: u64) {
        let event = self
            .bank
            .rules
            .value("AudioVisual", "GUIMainButtonSound")
            .unwrap_or("MenuClick")
            .to_owned();
        if !event.is_empty() {
            self.effect(tick, &event);
        }
    }

    pub fn placement_rejected(&mut self, tick: u64) {
        self.event(tick, "EVA_CannotDeployHere", Bus::Eva, 15);
    }

    pub fn stop_order(&mut self, tick: u64) {
        self.audio_visual_effect(tick, "StopSound");
    }

    /// `key` names the sound in `[AudioVisual]`, such as `GuardSound`.
    pub fn keyboard_order(&mut self, tick: u64, key: &str) {
        self.audio_visual_effect(tick, key);
    }

    fn effect(&mut self, tick: u64, name: &str) {
        self.spatial_effect(tick, name, 0.0);
    }

    fn spatial_effect(&mut self, tick: u64, name: &str, pan: f32) {
        if let Some(mut cue) = self.bank.cue(name, Bus::Effect) {
            cue.playback.pan = pan;
            self.emit(tick, cue);
        }
    }

    fn audio_visual_effect(&mut self, tick: u64, key: &str) {
        self.audio_visual_effect_at(tick, key, 0.0);
    }

    fn audio_visual_effect_at(&mut self, tick: u64, key: &str, pan: f32) {
        if let Some(name) = self.bank.rules.value("AudioVisual", key).map(str::to_owned) {
            self.spatial_effect(tick, &name, pan);
        }
    }

    /// `BombTickingSound=` loops for as long as a bomb shows. Dropping its
    /// handle silences it.
    fn update_ticking(
        &mut self,
        session: &Session,
        tick: u64,
        pan: &impl Fn(u32, Option<u8>) -> f32,
    ) {
        let shown: std::collections::BTreeSet<u32> = (crate::bombs::icons(session).iter())
            .map(|i| i.carrier)
            .collect();
        self.bombs.retain(|carrier, _| shown.contains(carrier));
        let Some(name) =
            (self.bank.rules.value("AudioVisual", "BombTickingSound")).map(str::to_owned)
        else {
            return;
        };
        for carrier in shown {
            if self.bombs.contains_key(&carrier) {
                continue;
            }
            if let Some((mut cue, handle)) = self.bank.sustained(&name) {
                cue.playback.pan = pan(carrier, None);
                if self.emit(tick, cue) {
                    self.bombs.insert(carrier, handle);
                }
            }
        }
    }

    fn update_ranks(&mut self, sim: &Sim) {
        if !sim.promotes_units() {
            self.ranks.clear();
            return;
        }

        // Passengers and occupants keep their IDs when they go inside,
        // including passengers inside a nested carrier.
        let units = sim.units().iter().chain(sim.contained_units());
        let ranks: BTreeMap<_, _> = units
            .filter(|u| u.owner == OWNER_PLAYER)
            .map(|u| (u.id, sim.rank(u)))
            .chain(
                sim.buildings()
                    .iter()
                    .filter(|b| b.owner == OWNER_PLAYER)
                    .map(|b| (b.id, sim.building_rank(b))),
            )
            .collect();
        for (&id, &rank) in &ranks {
            // An object first observed after loading, creating or capturing
            // it has no earlier local rank to announce.
            if !self.ranks.get(&id).is_some_and(|&previous| rank > previous) {
                continue;
            }
            let key = match rank {
                Rank::Veteran => "UpgradeVeteranSound",
                Rank::Elite => "UpgradeEliteSound",
                Rank::Rookie => continue,
            };
            self.audio_visual_effect(sim.tick(), key);
        }
        self.ranks = ranks;
    }

    fn update_credits(&mut self, tick: u64, credits: i64) {
        let previous = std::mem::replace(&mut self.credits, credits);
        let index = match credits.cmp(&previous) {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            std::cmp::Ordering::Equal => return,
        };
        let name = self
            .bank
            .rules
            .value("AudioVisual", "CreditTicks")
            .and_then(|pair| pair.split(',').nth(index))
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        if let Some(name) = name {
            self.effect(tick, &name);
        }
    }

    pub fn front_live(dir: &str) -> Result<Self, String> {
        let assets = AssetFs::open(Path::new(dir)).map_err(|error| error.to_string())?;
        Self::front_live_with_assets(assets, [10; 3], false)
    }

    pub fn front_live_with_assets(
        assets: AssetFs,
        levels: [u8; 3],
        muted: bool,
    ) -> Result<Self, String> {
        PreparedFrontAudio::prepare(assets).start(levels, muted)
    }

    fn empty(bank: SoundBank, output: Output) -> Self {
        Self {
            bank,
            match_theme: None,
            upcoming_theme: None,
            theme_selection: 0,
            output,
            entities: BTreeMap::new(),
            ranks: BTreeMap::new(),
            cooldowns: BTreeMap::new(),
            next_base_warning: 0,
            next_miner_warning: 0,
            credits: 0,
            radar_enabled: false,
            satellite_online: false,
            low_power: false,
            force_shield: Default::default(),
            force_shield_ready: false,
            last_force_shield_tick: None,
            bombs: BTreeMap::new(),
            production_shortfall: false,
            outcome: Outcome::Ongoing,
            error: None,
        }
    }

    fn remember(
        &mut self,
        session: &Session,
        initial: bool,
        events: &[Event],
        pan: &impl Fn(u32) -> f32,
    ) {
        let sim = &session.sim;
        for u in sim.units() {
            let Some(kind) = session.kinds.get(usize::from(u.kind)) else {
                continue;
            };
            let visible = session.sight().unit(u);
            let entry = self.entities.entry(u.id);
            let entity = match entry {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    // Only the initial scene can resume a saved trip. A new
                    // vehicle may already have an order while still turning.
                    let resuming = initial
                        && if u.rolling_out_of().is_some() {
                            u.rollout_started()
                        } else {
                            u.target.is_some()
                                || u.steering()
                                || u.deploying()
                                || sim.turning_to_unload(u.id)
                        };
                    let entity = e.insert(Entity {
                        kind: kind.clone(),
                        kind_index: u.kind,
                        owner: u.owner,
                        is_building: false,
                        first_occupant_owner: None,
                        shield_ticks: 0,
                        in_sight: visible,
                        motion: Some(Motion {
                            position: (u.x, u.y),
                            facing: u.facing,
                            travelling: resuming,
                            resuming,
                            sound: None,
                            pan: Default::default(),
                        }),
                    });
                    // A packed yard can begin steering on its creation tick.
                    if initial || !u.steering() {
                        continue;
                    }
                    entity
                }
            };
            entity.owner = u.owner;
            let was_visible = std::mem::replace(&mut entity.in_sight, visible);
            if let Some(motion) = &mut entity.motion {
                let restoring = motion.resuming && was_visible;
                // Pursuit and attack-move recalculate the heading each tick
                // without latching a steering order. In-range aim has no route.
                let driving = sim.uses_field_timing()
                    && matches!(
                        u.loco,
                        yr_sim::terrain::Loco::Track | yr_sim::terrain::Loco::Hover
                    )
                    && u.target.is_some()
                    && u.rolling_out_of().is_none()
                    && !u.disembarking();
                let engine_turn = motion.facing != u.facing
                    && (driving
                        || sim.turning_to_unload(u.id)
                        // An instant turn can finish on the passenger's exit tick.
                        || events.iter().any(|event| {
                            matches!(
                                event,
                                Event::Passenger { carrier, entered: false, .. } if *carrier == u.id
                            )
                        }));
                if let Some(action) = motion.observe(u, visible, was_visible, engine_turn) {
                    // Rebuilding an audible loop after loading must leave
                    // the next sample and pitch for the next new event.
                    let saved = restoring.then(|| self.bank.history.clone());
                    let cue = self.bank.movement(kind, &mut motion.sound, action);
                    if let Some(history) = saved {
                        self.bank.history = history;
                    }
                    if let Some(mut cue) = cue {
                        motion.pan.attach(&mut cue.playback.sequence);
                        motion.pan.update(|| pan(u.id));
                        self.emit(sim.tick(), cue);
                        continue;
                    }
                }
                if visible {
                    motion.pan.update(|| pan(u.id));
                }
            }
        }
        let mut fade_pan = None;
        for b in sim.buildings() {
            let Some(kind) = session.kinds.get(usize::from(b.kind)) else {
                continue;
            };
            // A shared bunker stays neutral even when a local unit enters it.
            let first_owner = sim.occupants(b.id).first().map(|u| u.owner);
            let shield_ticks = sim.building_shield_ticks(b.id);
            let in_sight = session.sight().building(b);
            let previous = self.entities.insert(
                b.id,
                Entity {
                    kind: kind.clone(),
                    kind_index: b.kind,
                    owner: b.owner,
                    is_building: true,
                    first_occupant_owner: first_owner,
                    shield_ticks,
                    in_sight,
                    motion: None,
                },
            );
            // Seed the state on reload. Remember hidden arrivals too, so a
            // scout revealing an occupied site cannot replay its entry cue.
            if initial {
                continue;
            }
            if b.owner == OWNER_PLAYER && fade_pan.is_none() {
                if let Some(fade_time) = self.force_shield.fade_time {
                    let before = previous.as_ref().map_or(0, |e| e.shield_ticks);
                    // Ares Force Shield page: SpecialSound plays
                    // ForceShieldPlayFadeSoundTime frames before cover ends.
                    if before > fade_time && shield_ticks == fade_time {
                        let visible_cell = (0..b.size.1).any(|dy| {
                            (0..b.size.0).any(|dx| {
                                session.sight().cell(
                                    i32::from(b.cell.0) + i32::from(dx),
                                    i32::from(b.cell.1) + i32::from(dy),
                                )
                            })
                        });
                        if visible_cell {
                            fade_pan = Some(pan(b.id));
                        }
                    }
                }
            }
            match (previous.and_then(|e| e.first_occupant_owner), first_owner) {
                // Only the side opening the site hears entry. A later local
                // arrival into a shared bunker does not open it again.
                (None, Some(OWNER_PLAYER)) => {
                    if in_sight {
                        self.audio_visual_effect_at(
                            sim.tick(),
                            "BuildingGarrisonedSound",
                            pan(b.id),
                        );
                    }
                    self.event(sim.tick(), "EVA_StructureGarrisoned", Bus::Eva, 0);
                }
                (Some(OWNER_PLAYER), None) => {
                    self.event(sim.tick(), "EVA_StructureAbandoned", Bus::Eva, 0);
                }
                _ => {}
            }
        }
        if let (Some(balance), Some(name)) = (fade_pan, self.force_shield.fade_sound.clone()) {
            self.spatial_effect(sim.tick(), &name, balance);
        }
    }

    fn emit(&mut self, tick: u64, cue: Cue) -> bool {
        match &mut self.output {
            Output::Live(output) => output.play(cue.playback),
            Output::Capture(recorder) => {
                if let Err(e) = recorder.cue(tick, cue) {
                    self.error.get_or_insert(e.to_string());
                    return false;
                }
                true
            }
        }
    }

    fn event(&mut self, tick: u64, name: &str, bus: Bus, cooldown: u64) {
        if self.cooldowns.get(name).is_some_and(|until| tick < *until) {
            return;
        }
        if let Some(cue) = self.bank.cue(name, bus) {
            self.cooldowns
                .insert(name.into(), tick.saturating_add(cooldown));
            self.emit(tick, cue);
        }
    }

    fn voice(&mut self, tick: u64, id: u32, bus: Bus, keys: &[&str]) {
        let Some(entity) = self.entities.get(&id) else {
            return;
        };
        if entity.owner != OWNER_PLAYER {
            return;
        }
        let name = keys
            .iter()
            .find_map(|key| self.bank.rules.value(&entity.kind, key))
            .map(str::to_owned);
        if let Some(name) = name {
            self.event(tick, &name, bus, 3);
        }
    }

    pub fn select(&mut self, session: &Session, ids: impl IntoIterator<Item = u32>) {
        if let Some(id) = ids.into_iter().find(|id| {
            self.entities
                .get(id)
                .is_some_and(|e| e.owner == OWNER_PLAYER)
        }) {
            let keys: &[&str] = if session.sim.is_deactivated(id) {
                &["VoiceSelectDeactivated", "VoiceSelect"]
            } else {
                &["VoiceSelect"]
            };
            self.voice(session.sim.tick(), id, Bus::Selection, keys);
        }
    }

    /// Limit each group of new selections before drawing random samples.
    /// The mixer also accounts for voices already playing.
    pub fn select_added(&mut self, session: &Session, added: impl IntoIterator<Item = u32>) {
        let mut counts = BTreeMap::new();
        let mut submitted = 0;
        for id in added {
            let Some(entity) = self.entities.get(&id).filter(|e| e.owner == OWNER_PLAYER) else {
                continue;
            };
            let name = if session.sim.is_deactivated(id) {
                self.bank
                    .rules
                    .value(&entity.kind, "VoiceSelectDeactivated")
                    .or_else(|| self.bank.rules.value(&entity.kind, "VoiceSelect"))
            } else {
                self.bank.rules.value(&entity.kind, "VoiceSelect")
            };
            let Some(name) = name else {
                continue;
            };
            if let Some(limit) = self.bank.effect_limit(name) {
                let count = counts.entry(limit.event_index).or_insert(0);
                if *count >= limit.max_voices {
                    continue;
                }
                *count += 1;
            }
            let name = name.to_owned();
            if let Some(cue) = self.bank.cue(&name, Bus::Selection) {
                self.emit(session.sim.tick(), cue);
                submitted += 1;
                if submitted == mixer::MAX_VOICES {
                    break;
                }
            }
        }
    }

    /// One acknowledgement per group order, with independent EVA queueing.
    pub fn commands(&mut self, session: &Session, commands: &[Command]) {
        let tick = session.sim.tick();
        if let Some((id, keys)) = commands.iter().find_map(|cmd| {
            let pair = match *cmd {
                Command::Engineer { id, .. } | Command::EnterBuilding { id, .. } => {
                    Some((id, &["VoiceCapture", "VoiceEnter", "VoiceMove"][..]))
                }
                Command::Board { id, .. } => Some((id, &["VoiceEnter", "VoiceMove"][..])),
                // G and X have a sound of their own. A click is an order to go.
                Command::Move { id, .. }
                | Command::RepairVehicle { id, .. }
                | Command::Guard { id, post: Some(_) } => Some((id, &["VoiceMove"][..])),
                Command::Harvest { id } | Command::HarvestAt { id, .. } => {
                    Some((id, &["VoiceHarvest", "VoiceMove"][..]))
                }
                Command::Attack { id, target } if session.sim.attack_uses_secondary(id, target) => {
                    Some((id, &["VoiceSecondaryWeaponAttack", "VoiceAttack"][..]))
                }
                Command::Attack { id, .. }
                | Command::AttackGround { id, .. }
                | Command::AttackMove { id, .. } => Some((id, &["VoiceAttack"][..])),
                _ => None,
            };
            pair.filter(|&(id, _)| !session.sim.is_deactivated(id))
        }) {
            self.voice(tick, id, Bus::Response, keys);
        }
        if !commands
            .iter()
            .any(|cmd| matches!(cmd, Command::Produce { .. }))
        {
            return;
        }
        let mut preview = session.sim.queue_preview(&[]);
        for &cmd in commands {
            let queued = preview.apply(cmd);
            if let Command::Produce { factory, .. } = cmd {
                let role = factory.role();
                if queued
                    && session
                        .sim
                        .buildings()
                        .iter()
                        .any(|b| b.owner == OWNER_PLAYER && b.role == role)
                {
                    let name = if factory == Factory::Infantry {
                        "EVA_Training"
                    } else {
                        "EVA_Building"
                    };
                    self.event(tick, name, Bus::Eva, 15);
                }
            }
        }
    }

    /// Call after stepping and draining events, before the next sim tick.
    pub fn update(&mut self, session: &Session, events: &[Event]) {
        self.update_with_pan(session, events, |_, _| 0.0);
    }

    /// Sample the host at playback time. A shot from inside a building
    /// also supplies the occupant's firing slot.
    pub fn update_with_pan(
        &mut self,
        session: &Session,
        events: &[Event],
        pan: impl Fn(u32, Option<u8>) -> f32,
    ) {
        self.update_spatial(session, events, &pan, |target, _, _| pan(target, None));
    }

    /// Use the recorded contact point even if the victim has already been removed.
    pub fn update_spatial(
        &mut self,
        session: &Session,
        events: &[Event],
        pan: impl Fn(u32, Option<u8>) -> f32,
        impact_pan: impl Fn(u32, yr_sim::Fix, yr_sim::Fix) -> f32,
    ) {
        self.remember(session, false, events, &|id| pan(id, None));
        let tick = session.sim.tick();
        let mut crushed = Vec::new();
        let mut impact_shooters = std::collections::BTreeSet::new();
        let mut wall_placed = false;
        for event in events {
            match *event {
                Event::Submerging { id, x, y } | Event::Surfacing { id, x, y } => {
                    let names = self.bank.rules.value("AudioVisual", "CloakSound");
                    let names = names.filter(|_| session.sight().point(x, y));
                    if let Some(names) = names.map(str::to_owned) {
                        for name in names.split(',').map(str::trim) {
                            self.spatial_effect(tick, name, impact_pan(id, x, y));
                        }
                    }
                }
                Event::Impact { target, x, y, .. } | Event::SplitImpact { target, x, y, .. }
                    if session.sim.curtain_ticks(target) > 0 =>
                {
                    if let Some(name) = session
                        .particle_sources
                        .deflect
                        .as_ref()
                        .and_then(|fx| fx.report.as_deref())
                        .filter(|_| session.sight().point(x, y))
                    {
                        self.spatial_effect(tick, name, impact_pan(target, x, y));
                    }
                }
                // Each arrival has one Impact even if the blast causes many Hits.
                Event::Impact {
                    target,
                    x,
                    y,
                    origin: Some(origin),
                    ..
                } if session.sight().point(x, y) => {
                    impact_shooters.insert(origin.shooter);
                    if let Some(report) = session.particle_sources.impact_report(origin) {
                        self.spatial_effect(tick, report, impact_pan(target, x, y));
                    }
                }
                Event::Impact {
                    origin: Some(origin),
                    ..
                } => {
                    impact_shooters.insert(origin.shooter);
                }
                // Split shots play their own weapon's report at the split
                // target, never at the parent impact.
                Event::SplitImpact {
                    target,
                    x,
                    y,
                    origin: Some(origin),
                    ..
                } if session.sight().point(x, y) => {
                    if let Some(report) = session.particle_sources.weapon_report(origin) {
                        self.spatial_effect(tick, report, impact_pan(target, x, y));
                    }
                }
                Event::Hit {
                    building_owner: Some(OWNER_PLAYER),
                    ..
                } => {
                    if !attack_warning_due(&mut self.next_base_warning, tick) {
                        continue;
                    }
                    self.audio_visual_effect(tick, "BaseUnderAttackSound");
                    self.event(tick, "EVA_OurBaseIsUnderAttack", Bus::Eva, 0);
                }
                Event::HarvesterDamaged {
                    owner: OWNER_PLAYER,
                } => {
                    if attack_warning_due(&mut self.next_miner_warning, tick) {
                        self.event(tick, "EVA_OreMinerUnderAttack", Bus::Eva, 0);
                    }
                }
                Event::Passenger {
                    kind,
                    entered,
                    carrier,
                } => {
                    let key = if entered {
                        "EnterTransportSound"
                    } else {
                        "LeaveTransportSound"
                    };
                    if let Some(name) = session
                        .kinds
                        .get(usize::from(kind))
                        .and_then(|id| self.bank.rules.value(id, key))
                        .map(str::to_owned)
                    {
                        self.spatial_effect(tick, &name, pan(carrier, None));
                    }
                }
                Event::BuildingDamaged {
                    target,
                    before,
                    after,
                    max_hp,
                } => {
                    let Some(entity) = self.entities.get(&target).filter(|e| e.in_sight) else {
                        continue;
                    };
                    let red = session.sim.condition_red().mul_int(max_hp);
                    let yellow = self.bank.condition_yellow.mul_int(max_hp);
                    let crossed = [red, yellow.max(red)]
                        .into_iter()
                        .any(|limit| before > limit && after <= limit);
                    let Some((name, count)) = entity.damage_sound(&self.bank.rules, crossed) else {
                        continue;
                    };
                    let name = name.to_owned();
                    let balance = pan(target, None);
                    for _ in 0..count {
                        self.spatial_effect(tick, &name, balance);
                    }
                }
                Event::BombAttached { carrier, .. }
                    if crate::bombs::icons(session)
                        .iter()
                        .any(|i| i.carrier == carrier) =>
                {
                    let balance = pan(carrier, None);
                    self.audio_visual_effect_at(tick, "BombAttachSound", balance);
                }
                // The charge is the planter's `Secondary=`; its report marks
                // the planting.
                Event::ChargePlanted { planter, .. } => {
                    let report = (self.entities.get(&planter))
                        .filter(|e| e.in_sight)
                        .and_then(|e| self.bank.rules.value(&e.kind, "Secondary"))
                        .and_then(|weapon| self.bank.rules.value(weapon, "Report"))
                        .map(str::to_owned);
                    if let Some(name) = report {
                        self.spatial_effect(tick, &name, pan(planter, None));
                    }
                }
                Event::CrateOpened { powerup, x, y, .. } if session.sight().point(x, y) => {
                    let rule = session.particle_sources.crates.powerup(powerup);
                    if let Some(name) = rule.and_then(|r| r.sound.as_deref()) {
                        self.spatial_effect(tick, name, impact_pan(0, x, y));
                    }
                }
                Event::BombExploded { x, y, .. } if session.sight().point(x, y) => {
                    let fx = session.particle_sources.bomb.as_ref();
                    if let Some(name) = fx.and_then(|fx| fx.report.as_deref()) {
                        self.spatial_effect(tick, name, impact_pan(0, x, y));
                    }
                }
                Event::MindControlled { victim: id, .. }
                | Event::MindReleased { id }
                | Event::MindOverloaded { id }
                    if self.entities.get(&id).is_some_and(|e| e.in_sight) =>
                {
                    let key = match event {
                        Event::MindControlled { .. } => "YuriMindControlSound",
                        Event::MindReleased { .. } => "MindClearedSound",
                        _ => "MasterMindOverloadDeathSound",
                    };
                    self.audio_visual_effect_at(tick, key, pan(id, None));
                }
                Event::ProductionHeld => self.event(tick, "EVA_OnHold", Bus::Eva, 0),
                Event::ProductionCancelled { .. } => self.event(tick, "EVA_Canceled", Bus::Eva, 0),
                Event::Cheered => self.audio_visual_effect(tick, "CheerSound"),
                Event::BuildingCaptured { kind, .. } => {
                    let name = session
                        .kinds
                        .get(usize::from(kind))
                        .and_then(|id| self.bank.rules.value(id, "CaptureEvaEvent"))
                        .unwrap_or("EVA_BuildingCaptured")
                        .to_owned();
                    self.event(tick, &name, Bus::Eva, 0);
                }
                Event::RepairStarted { id } | Event::RepairCancelled { id } => {
                    self.audio_visual_effect_at(tick, "GenericClick", pan(id, None));
                    if matches!(event, Event::RepairStarted { .. }) {
                        self.event(tick, "EVA_Repairing", Bus::Eva, 15);
                    }
                }
                // The announcer only speaks of the player's own vehicles.
                Event::DockStarted { id, .. } | Event::UnitRepaired { id, .. }
                    if self
                        .entities
                        .get(&id)
                        .is_some_and(|e| e.owner == OWNER_PLAYER) =>
                {
                    let line = if matches!(event, Event::DockStarted { .. }) {
                        "EVA_Repairing"
                    } else {
                        "EVA_UnitRepaired"
                    };
                    self.event(tick, line, Bus::Eva, 15);
                }
                Event::EngineerRepaired { id } => {
                    self.audio_visual_effect_at(tick, "BuildingRepairedSound", pan(id, None))
                }
                Event::Sold { .. } => {
                    self.audio_visual_effect(tick, "SellSound");
                    self.event(tick, "EVA_StructureSold", Bus::Eva, 15);
                }
                Event::StanceChanged { id, deploying } => {
                    let Some(entity) = self.entities.get(&id).filter(|e| e.in_sight) else {
                        continue;
                    };
                    let key = if deploying {
                        "DeploySound"
                    } else {
                        "UndeploySound"
                    };
                    if let Some(name) = self.bank.rules.value(&entity.kind, key).map(str::to_owned)
                    {
                        self.effect(tick, &name);
                    }
                }
                Event::UnitPowerChanged {
                    id,
                    kind,
                    x,
                    y,
                    active,
                } if session.sight().point(x, y) => {
                    let Some(name_id) = session.kinds.get(usize::from(kind)) else {
                        continue;
                    };
                    let key = if active {
                        "ActivateSound"
                    } else {
                        "DeactivateSound"
                    };
                    if let Some(sound) = self.bank.rules.value(name_id, key).map(str::to_owned) {
                        self.spatial_effect(tick, &sound, impact_pan(id, x, y));
                    }
                }
                Event::DefenceWindUp { shooter, .. } => {
                    let Some(entity) = self.entities.get(&shooter).filter(|e| e.in_sight) else {
                        continue;
                    };
                    let damaged = session
                        .sim
                        .buildings()
                        .binary_search_by_key(&shooter, |b| b.id)
                        .ok()
                        .is_some_and(|i| {
                            let b = &session.sim.buildings()[i];
                            i128::from(b.hp) * 2 <= i128::from(b.max_hp)
                        });
                    if let Some(report) = session
                        .particle_sources
                        .wind_up_report(entity.kind_index, damaged)
                    {
                        let balance = pan(shooter, None);
                        for name in report.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                            self.spatial_effect(tick, name, balance);
                        }
                    }
                }
                Event::BunkerWalls { building, up, .. } => {
                    if self.entities.get(&building).is_some_and(|e| e.in_sight) {
                        let key = if up {
                            "BunkerWallsUpSound"
                        } else {
                            "BunkerWallsDownSound"
                        };
                        self.audio_visual_effect_at(tick, key, pan(building, None));
                    }
                }
                Event::Fired { shooter, .. }
                | Event::GarrisonFired {
                    building: shooter, ..
                }
                | Event::OpenToppedFired {
                    carrier: shooter, ..
                } => {
                    let Some(entity) = self.entities.get(&shooter).filter(|e| e.in_sight) else {
                        continue;
                    };
                    let rules = &self.bank.rules;
                    // An elite names its own weapon in some slots.
                    let muzzles = &session.particle_sources.muzzles;
                    let elite = match *event {
                        Event::GarrisonFired { kind, elite, .. } => {
                            muzzles.elite_window(kind, elite)
                        }
                        Event::OpenToppedFired {
                            kind,
                            secondary,
                            elite,
                            ..
                        } => muzzles.elite_weapon(
                            kind,
                            Gun {
                                mode: None,
                                secondary,
                                elite,
                            },
                        ),
                        Event::Fired {
                            mode,
                            secondary,
                            elite,
                            ..
                        } => {
                            let gun = Gun {
                                mode,
                                secondary,
                                elite,
                            };
                            muzzles.elite_weapon(entity.kind_index, gun)
                        }
                        _ => None,
                    };
                    let weapon = if elite.is_some() {
                        elite
                    } else if let Event::GarrisonFired { kind, .. } = *event {
                        let Some(infantry) = session.kinds.get(usize::from(kind)) else {
                            continue;
                        };
                        rules
                            .value(infantry, "OccupyWeapon")
                            .or_else(|| rules.value(infantry, "Primary"))
                    } else if let Event::OpenToppedFired {
                        kind, secondary, ..
                    } = *event
                    {
                        let Some(infantry) = session.kinds.get(usize::from(kind)) else {
                            continue;
                        };
                        rules.value(infantry, if secondary { "Secondary" } else { "Primary" })
                    } else if let Event::Fired {
                        secondary: true, ..
                    } = *event
                    {
                        rules.value(&entity.kind, "Secondary")
                    } else if let Event::Fired {
                        mode: Some(mode), ..
                    } = *event
                    {
                        rules.value(&entity.kind, &format!("Weapon{}", u16::from(mode) + 1))
                    } else {
                        rules.value(&entity.kind, "Primary")
                    };
                    let missile = match *event {
                        Event::Fired {
                            mode: None,
                            secondary,
                            elite,
                            ..
                        } if !entity.is_building => {
                            (session.sim).missile_source(entity.kind_index, secondary, elite)
                        }
                        _ => None,
                    };
                    // An explicit Report, including a silent map override,
                    // takes precedence over the missile's own launch cue.
                    if let Some(report) = weapon
                        .and_then(|w| rules.value(w, "Report"))
                        .or_else(|| {
                            missile.and_then(|id| session.particle_sources.launch_sound(id))
                        })
                        .map(str::to_owned)
                    {
                        // A unit can die on the tick it fires. Its last
                        // position needs no search through the match.
                        let position = entity.motion.as_ref().map(|m| m.position);
                        let balance = match (*event, position) {
                            (Event::GarrisonFired { slot, .. }, _) => pan(shooter, Some(slot)),
                            (_, Some((x, y))) => impact_pan(shooter, x, y),
                            _ => pan(shooter, None),
                        };
                        for name in report.split(',').map(str::trim) {
                            self.spatial_effect(tick, name, balance);
                        }
                    }
                }
                Event::Produced { id, kind } => {
                    let index = usize::from(kind);
                    let sound = session
                        .kinds
                        .get(index)
                        .and_then(|id| {
                            let class = session.kind_classes.get(index).copied().flatten();
                            creation_sound(&self.bank.rules, id, class)
                        })
                        .map(str::to_owned);
                    if let Some(name) = sound {
                        self.effect(tick, &name);
                    }
                    if self
                        .entities
                        .get(&id)
                        .is_some_and(|e| e.owner == OWNER_PLAYER)
                    {
                        self.event(tick, "EVA_UnitReady", Bus::Eva, 15);
                    }
                }
                Event::Absorbed {
                    building, entered, ..
                } => {
                    if self.entities.get(&building).is_some_and(|e| e.in_sight) {
                        let key = if entered {
                            "EnterBioReactorSound"
                        } else {
                            "LeaveBioReactorSound"
                        };
                        self.audio_visual_effect(tick, key);
                    }
                }
                Event::Ground { building, .. } => {
                    if self.entities.get(&building).is_some_and(|e| e.in_sight) {
                        self.audio_visual_effect(tick, "EnterGrinderSound");
                    }
                }
                Event::Cloned { vats, .. } => {
                    if !self.entities.get(&vats).is_some_and(|e| e.in_sight) {
                        continue;
                    }
                    let sound = self
                        .entities
                        .get(&vats)
                        .and_then(|e| self.bank.rules.value(&e.kind, "CreateUnitSound"))
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned);
                    if let Some(name) = sound {
                        self.effect(tick, &name);
                    }
                }
                Event::Ready { .. } => {
                    self.event(tick, "EVA_ConstructionComplete", Bus::Eva, 15);
                }
                Event::Placed {
                    id, deployed_from, ..
                } => {
                    if !self.entities.get(&id).is_some_and(|entity| entity.in_sight) {
                        continue;
                    }
                    let sound = match deployed_from {
                        Some(kind) => session
                            .kinds
                            .get(usize::from(kind))
                            .and_then(|id| self.bank.rules.value(id, "DeploySound")),
                        None => self.bank.rules.value("AudioVisual", "BuildingSlam"),
                    };
                    if let Some(name) = sound.filter(|name| !name.is_empty()).map(str::to_owned) {
                        self.effect(tick, &name);
                    }
                }
                Event::WallPlaced { x, y, .. } => {
                    if wall_placed || !session.sight().cell(i32::from(x), i32::from(y)) {
                        continue;
                    }
                    wall_placed = true;
                    if let Some(name) = self
                        .bank
                        .rules
                        .value("AudioVisual", "BuildingSlam")
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned)
                    {
                        self.effect(tick, &name);
                    }
                }
                Event::WallDestroyed { x, y, kind } => {
                    if !session.sight().cell(i32::from(x), i32::from(y)) {
                        continue;
                    }
                    let sound = session
                        .kinds
                        .get(usize::from(kind))
                        .and_then(|id| self.bank.rules.value(id, "DieSound"))
                        .or_else(|| self.bank.rules.value("AudioVisual", "BuildingDieSound"));
                    if let Some(name) = sound.filter(|name| !name.is_empty()).map(str::to_owned) {
                        self.effect(tick, &name);
                    }
                }
                Event::WallFlattened { x, y, kind, by } => {
                    if !session.sight().cell(i32::from(x), i32::from(y)) {
                        continue;
                    }
                    let sound = session
                        .kinds
                        .get(usize::from(kind))
                        .and_then(|id| self.bank.rules.value(id, "CrushSound"))
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned);
                    if let Some(name) = sound {
                        let centre = |n: u16| yr_sim::Fix::from_raw(i32::from(n) * 256 + 128);
                        self.spatial_effect(tick, &name, impact_pan(by, centre(x), centre(y)));
                    }
                }
                Event::YardMoveOrdered { vehicle_kind } => {
                    if let Some(name) = session
                        .kinds
                        .get(usize::from(vehicle_kind))
                        .and_then(|kind| self.bank.rules.value(kind, "VoiceMove"))
                        .map(str::to_owned)
                    {
                        self.event(tick, &name, Bus::Response, 3);
                    }
                }
                Event::Undeployed { building_kind, .. } => {
                    let sound = session
                        .kinds
                        .get(usize::from(building_kind))
                        .and_then(|id| self.bank.rules.value(id, "DeploySound"));
                    if let Some(name) = sound.filter(|name| !name.is_empty()).map(str::to_owned) {
                        self.effect(tick, &name);
                    }
                }
                Event::Crushed {
                    id,
                    vehicle_crusher,
                    x,
                    y,
                    ..
                } => {
                    let Some(victim) = self.entities.get(&id) else {
                        continue;
                    };
                    let name = if let Some(by_kind) = vehicle_crusher {
                        session
                            .kinds
                            .get(usize::from(by_kind))
                            .and_then(|kind| self.bank.rules.value(kind, "CrushSound"))
                    } else {
                        victim.crush_sound(&self.bank.rules)
                    };
                    let Some(name) = name.map(str::to_owned) else {
                        continue;
                    };
                    crushed.push(id);
                    if victim.in_sight {
                        self.spatial_effect(tick, &name, impact_pan(id, x, y));
                    }
                }
                Event::AirTakeoff { id, kind, x, y } | Event::AirLanding { id, kind, x, y } => {
                    let sight = session.sight();
                    if sight.point(x, y)
                        || self
                            .entities
                            .get(&id)
                            .is_some_and(|e| e.owner == OWNER_PLAYER)
                    {
                        let key = if matches!(event, Event::AirTakeoff { .. }) {
                            "AuxSound1"
                        } else {
                            "AuxSound2"
                        };
                        let sound = session
                            .kinds
                            .get(usize::from(kind))
                            .and_then(|name| self.bank.rules.value(name, key))
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                        if let Some(name) = sound {
                            self.spatial_effect(tick, &name, impact_pan(id, x, y));
                        }
                    }
                }
                Event::AirCrashing {
                    id,
                    kind,
                    owner,
                    x,
                    y,
                } => {
                    let sight = session.sight();
                    if owner == OWNER_PLAYER {
                        let voice = session
                            .kinds
                            .get(usize::from(kind))
                            .and_then(|name| self.bank.rules.value(name, "VoiceCrashing"))
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                        if let Some(name) = voice {
                            self.event(tick, &name, Bus::Response, 15);
                        }
                    }
                    if owner == OWNER_PLAYER || sight.point(x, y) {
                        let sound = session
                            .kinds
                            .get(usize::from(kind))
                            .and_then(|name| self.bank.rules.value(name, "CrashingSound"))
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                        if let Some(name) = sound {
                            self.spatial_effect(tick, &name, impact_pan(id, x, y));
                        }
                    }
                }
                Event::AirCrashed { id, kind, x, y } => {
                    if session.sight().point(x, y)
                        || self
                            .entities
                            .get(&id)
                            .is_some_and(|e| e.owner == OWNER_PLAYER)
                    {
                        let sound = session
                            .kinds
                            .get(usize::from(kind))
                            .and_then(|name| self.bank.rules.value(name, "ImpactLandSound"))
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                        if let Some(name) = sound {
                            self.spatial_effect(tick, &name, impact_pan(id, x, y));
                        }
                    }
                }
                Event::Died { id } => {
                    let sound = self
                        .entities
                        .get(&id)
                        .filter(|e| e.in_sight && !crushed.contains(&id))
                        .and_then(|e| {
                            e.sinking_sound(&self.bank.rules, session.sim.terrain())
                                .or_else(|| e.death_sound(&self.bank.rules))
                        })
                        .map(str::to_string);
                    if let Some(name) = sound {
                        self.effect(tick, &name);
                    }
                    if session.sim.explodes_on_death() && !impact_shooters.contains(&id) {
                        if let Some((kind_index, pos)) = self
                            .entities
                            .get(&id)
                            .filter(|e| e.in_sight)
                            .map(|e| (e.kind_index, e.motion.as_ref().map(|m| m.position)))
                        {
                            if let Some(report) =
                                session.particle_sources.death_weapon_report(kind_index)
                            {
                                let balance = match pos {
                                    Some((x, y)) => impact_pan(id, x, y),
                                    None => pan(id, None),
                                };
                                self.spatial_effect(tick, report, balance);
                            }
                        }
                    }
                    if self
                        .entities
                        .get(&id)
                        .is_some_and(|e| e.owner == OWNER_PLAYER && !e.is_building)
                    {
                        self.event(tick, "EVA_UnitLost", Bus::Eva, 60);
                    }
                }
                _ => {}
            }
        }
        self.update_ranks(&session.sim);
        self.update_ticking(session, tick, &pan);
        self.update_credits(tick, session.displayed_credits());
        let radar_enabled = session.radar.enabled();
        if radar_enabled != self.radar_enabled {
            self.audio_visual_effect(tick, if radar_enabled { "RadarOn" } else { "RadarOff" });
            self.radar_enabled = radar_enabled;
        }
        let satellite_online = session.sim.satellite_online(OWNER_PLAYER);
        if satellite_online != self.satellite_online {
            self.audio_visual_effect(
                tick,
                if satellite_online {
                    "SpySatActivationSound"
                } else {
                    "SpySatDeactivationSound"
                },
            );
            self.satellite_online = satellite_online;
        }
        let low_power = session.sim.low_power();
        if low_power && !self.low_power {
            self.event(tick, "EVA_LowPower", Bus::Eva, 60);
        }
        self.low_power = low_power;
        if self.last_force_shield_tick.replace(tick) != Some(tick) {
            for &(power, _) in session.sim.power_warnings() {
                use yr_sim::Power;
                let key = match power {
                    Power::Curtain => "EVA_IronCurtainDetected",
                    Power::Sphere => "EVA_ChronosphereDetected",
                    Power::Missile => "EVA_NuclearSiloDetected",
                    Power::Dominator => "EVA_PsychicDominatorDetected",
                    Power::Mutator => "EVA_GeneticMutatorDetected",
                    _ => continue,
                };
                self.event(tick, key, Bus::Eva, 0);
            }
            for shot in session.sim.power_shots() {
                if shot.power == yr_sim::Power::Curtain {
                    let (x, y) = shot.cell;
                    if let Some(name) = session
                        .particle_sources
                        .curtain
                        .as_ref()
                        .and_then(|fx| fx.report.as_deref())
                        .filter(|_| session.sight().cell(x.into(), y.into()))
                    {
                        let centre = |n: u16| yr_sim::Fix::from_raw(i32::from(n) * 256 + 128);
                        self.spatial_effect(tick, name, impact_pan(0, centre(x), centre(y)));
                    }
                }
                if shot.power == yr_sim::Power::Reveal && shot.owner == OWNER_PLAYER {
                    self.audio_visual_effect(tick, "PsychicRevealActivateSound");
                }
            }
            let mut shots = session.sim.force_shield_shots().iter();
            if let Some(shot) = shots.find(|shot| shot.owner == OWNER_PLAYER) {
                let (x, y) = shot.cell;
                let seen = session.sight().cell(x.into(), y.into());
                if let Some(name) = self.force_shield.start_sound.clone().filter(|_| seen) {
                    let centre = |n: u16| yr_sim::Fix::from_raw(i32::from(n) * 256 + 128);
                    self.spatial_effect(tick, &name, impact_pan(0, centre(x), centre(y)));
                }
                self.event(tick, "EVA_ForceShieldActivated", Bus::Eva, 0);
            }
        }
        let force_shield_ready = session.sim.force_shield_ready(OWNER_PLAYER);
        if force_shield_ready && !self.force_shield_ready {
            self.event(tick, "EVA_ForceShieldReady", Bus::Eva, 0);
        }
        self.force_shield_ready = force_shield_ready;
        let production_shortfall = events.contains(&Event::ProductionShortfall);
        if production_shortfall && !self.production_shortfall {
            self.event(tick, "EVA_InsufficientFunds", Bus::Eva, 60);
        }
        self.production_shortfall = production_shortfall;
        if session.outcome != self.outcome {
            let event = match session.outcome {
                Outcome::Won => "EVA_YouAreVictorious",
                Outcome::Lost => "EVA_YouHaveLost",
                Outcome::Ongoing => "",
            };
            self.event(tick, event, Bus::Eva, 60);
            self.outcome = session.outcome;
        }
        self.entities
            .retain(|id, _| session.sim.target_pos(*id).is_some());
        if let Err(e) = self.record_tick(tick, session.match_config.speed) {
            self.error.get_or_insert(e.to_string());
        }
    }

    fn record_tick(&mut self, tick: u64, speed: GameSpeed) -> std::io::Result<()> {
        let mut remaining = CAPTURE_RATE / speed.ticks_per_second();
        while remaining > 0 {
            let Output::Capture(recorder) = &mut self.output else {
                break;
            };
            let (rendered, ended) = recorder.render(remaining)?;
            remaining -= rendered;
            if ended == Some(self.theme_selection) && !self.next_theme(tick) {
                break;
            }
        }
        Ok(())
    }

    pub fn set_volumes(&mut self, levels: [u8; 3]) {
        match &mut self.output {
            Output::Live(output) => output.set_volumes(levels),
            Output::Capture(recorder) => recorder.mixer.set_volumes(levels),
        }
    }

    pub fn set_muted(&self, muted: bool) {
        if let Output::Live(output) = &self.output {
            output.set_muted(muted);
        }
    }

    pub fn toggle_mute(&self) {
        if let Output::Live(output) = &self.output {
            println!(
                "OpenYR: audio {} ({} output frames, {} with signal)",
                if output.toggle_mute() { "muted" } else { "on" },
                output.frames_played(),
                output.signal_frames()
            );
        }
    }

    pub fn frames_played(&self) -> u64 {
        match &self.output {
            Output::Live(output) => output.frames_played(),
            Output::Capture(_) => 0,
        }
    }

    /// Stereo frames written to the offline WAV, excluding its header.
    pub fn captured_frames(&self) -> Option<u32> {
        match &self.output {
            Output::Capture(recorder) => Some(recorder.bytes / 4),
            Output::Live(_) => None,
        }
    }

    pub fn finish(self) -> Result<(), String> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if let Output::Capture(recorder) = self.output {
            recorder.finish().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

struct Recorder {
    mixer: Mixer,
    wav: std::io::BufWriter<std::fs::File>,
    log: std::io::BufWriter<std::fs::File>,
    bytes: u32,
}

impl Recorder {
    fn new(dir: &Path) -> std::io::Result<Self> {
        let header = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
            sample_rate: CAPTURE_RATE,
            channels: 2,
            samples: vec![],
        })
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        let mut wav = std::io::BufWriter::new(std::fs::File::create(dir.join("audio.wav"))?);
        wav.write_all(&header)?;
        let mut log = std::io::BufWriter::new(std::fs::File::create(dir.join("audio-cues.tsv"))?);
        writeln!(log, "tick\tbus\tevent\tsample")?;
        Ok(Self {
            mixer: Mixer::new(CAPTURE_RATE),
            wav,
            log,
            bytes: 0,
        })
    }

    fn cue(&mut self, tick: u64, cue: Cue) -> std::io::Result<()> {
        writeln!(
            self.log,
            "{tick}\t{:?}\t{}\t{}",
            cue.playback.bus, cue.event, cue.sample
        )?;
        self.mixer.play(cue.playback);
        Ok(())
    }

    fn render(&mut self, count: u32) -> std::io::Result<(u32, Option<u64>)> {
        self.bytes
            .checked_add(count * 4)
            .filter(|n| *n <= u32::MAX - 36)
            .ok_or_else(|| std::io::Error::other("audio proof exceeds RIFF size limit"))?;
        for rendered in 1..=count {
            for sample in self.mixer.next_frame() {
                self.wav
                    .write_all(&((sample * 32767.0) as i16).to_le_bytes())?;
            }
            if let Some(selection) = self.mixer.take_music_end() {
                self.bytes += rendered * 4;
                return Ok((rendered, Some(selection)));
            }
        }
        self.bytes += count * 4;
        Ok((count, None))
    }

    fn finish(mut self) -> std::io::Result<()> {
        self.wav.seek(SeekFrom::Start(4))?;
        self.wav.write_all(&(self.bytes + 36).to_le_bytes())?;
        self.wav.seek(SeekFrom::Start(40))?;
        self.wav.write_all(&self.bytes.to_le_bytes())?;
        self.wav.flush()?;
        self.log.flush()
    }
}

#[cfg(test)]
mod tests;

/// Retail install from the configured directory, or the local home copy.
/// An explicit path must never turn a missing install into a pass.
#[cfg(test)]
pub(crate) fn retail_directory() -> std::path::PathBuf {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = std::path::PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        return path;
    }
    std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join("Games/RA2YR/prefix/drive_c/Westwood/RA2")
}
