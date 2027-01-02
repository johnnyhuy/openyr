//! Match save envelope and app-side disk I/O. Presentation is rebuilt on load.

use crate::animation::BUILDING_START_RECORD;
use crate::audio::SoundHistory;
use crate::match_config::MatchConfig;
use crate::session::{LoadedSession, Outcome, Session, StartOptions};
use crate::sidebar::credits::Counter;
use std::io::Read;
use std::path::{Path, PathBuf};
use yr_assets::AssetFs;

mod storage;
pub use storage::Publish;

const MAGIC: &[u8; 8] = b"OYRMATCH";
const HEADER: usize = 37;
const MAP_LIMIT: usize = 255;
const OPTIONS_BYTES: usize = 11;
const CONFIG_LIMIT: usize = 4096;
const LIMIT: usize =
    yr_sim::save::MAX_SAVE_BYTES + HEADER + 2 + MAP_LIMIT + OPTIONS_BYTES + 2 + CONFIG_LIMIT;
const INVALID_SAVE: &str = "invalid or truncated OpenYR match save (limit 64 MiB)";

pub(crate) fn valid_map_reference(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAP_LIMIT
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-' | b'.'))
}

pub(crate) fn fingerprint(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

pub fn encode(session: &Session) -> Result<Vec<u8>, String> {
    encode_with_history(session, &session.sound_history)
}

fn encode_with_history(session: &Session, audio: &SoundHistory) -> Result<Vec<u8>, String> {
    let sounds = audio.encode()?;
    let mut out = MAGIC.to_vec();
    let map = session.source_map.as_deref();
    if map.is_some_and(|name| !valid_map_reference(name)) {
        return Err("invalid saved map reference".into());
    }
    session.start_options.validate()?;
    session.match_config.validate()?;
    let options = session.start_options;
    let configured = options.shared_forces;
    let explicit_config = session.match_config != MatchConfig::implicit();
    let profile = if explicit_config {
        if !configured {
            return Err("Legacy starting forces cannot use participant overrides".into());
        }
        if session.match_config.second_computer.is_some() {
            5u32
        } else {
            4u32
        }
    } else if configured {
        3u32
    } else if map.is_some() {
        2u32
    } else {
        1u32
    };
    let mut history = Vec::new();
    session
        .animations
        .write_history(&session.sim, session.initial_id_limit, &mut history);
    let mut construction = Vec::new();
    let mut yards = Vec::new();
    session
        .construction
        .write_history(&session.sim, &mut construction, &mut yards);
    // Preserve older envelopes whenever tick and balance suffice to
    // reconstruct the readout, including the ordinary opening count.
    let inferred = Counter::initial(&session.sim, session.match_config.mobile_start);
    let effects = session.effect_history.encode(&session.sim)?;
    let mut power = Vec::new();
    session
        .powered_loops
        .write_history(&session.sim, &mut power);
    let particles = session.particles.encode(session.sight())?;
    let cues_version = session.effect_history.required_version(session.sim.tick());
    let mut fired_wind_ups = Vec::new();
    session
        .wind_ups
        .write_fired(&session.sim, &mut fired_wind_ups);
    let version = if !fired_wind_ups.is_empty() {
        15
    } else if cues_version >= 13 || !particles.is_empty() {
        cues_version.max(13)
    } else if !yards.is_empty() {
        12
    } else if !sounds.is_empty() {
        11
    } else if !power.is_empty() {
        10
    } else if !effects.is_empty() {
        9
    } else if session.displayed_credits() != inferred.value(session.sim.credits()) {
        8
    } else if !construction.is_empty() {
        7
    } else if !history.is_empty() {
        6
    } else {
        profile
    };
    out.extend(version.to_le_bytes());
    out.extend(session.seed.to_le_bytes());
    out.extend(session.setup_hash.to_le_bytes());
    out.extend(session.sim.state_hash().to_le_bytes());
    out.push(match session.outcome {
        Outcome::Ongoing => 0,
        Outcome::Won => 1,
        Outcome::Lost => 2,
    });
    if version >= 6 {
        out.push(profile as u8);
        let length = u32::try_from(history.len()).map_err(|_| INVALID_SAVE)?;
        out.extend(length.to_le_bytes());
        out.append(&mut history);
        if version >= 7 {
            let length = u32::try_from(construction.len()).map_err(|_| INVALID_SAVE)?;
            out.extend(length.to_le_bytes());
            out.append(&mut construction);
        }
        if version >= 8 {
            out.extend(session.displayed_credits().to_le_bytes());
        }
        if version >= 9 {
            let len = u16::try_from(effects.len()).map_err(|_| INVALID_SAVE)?;
            out.extend(len.to_le_bytes());
            out.extend(effects);
        }
        if version >= 10 {
            let len = u32::try_from(power.len()).map_err(|_| INVALID_SAVE)?;
            out.extend(len.to_le_bytes());
            out.append(&mut power);
        }
        if version >= 11 {
            let len = u16::try_from(sounds.len()).map_err(|_| INVALID_SAVE)?;
            out.extend(len.to_le_bytes());
            out.extend(sounds);
        }
        if version >= 12 {
            let len = u32::try_from(yards.len()).map_err(|_| INVALID_SAVE)?;
            out.extend(len.to_le_bytes());
            out.extend(yards);
        }
        if version >= 13 {
            let len = u16::try_from(particles.len()).map_err(|_| INVALID_SAVE)?;
            out.extend(len.to_le_bytes());
            out.extend(particles);
        }
        if version >= 15 {
            let len = u32::try_from(fired_wind_ups.len()).map_err(|_| INVALID_SAVE)?;
            out.extend(len.to_le_bytes());
            out.append(&mut fired_wind_ups);
        }
    }
    if configured || map.is_some() {
        let name = map.unwrap_or("");
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(name.bytes());
    }
    if configured {
        out.push(u8::from(options.credits.is_some()) | (u8::from(options.units.is_some()) << 1));
        out.extend(options.credits.unwrap_or(0).to_le_bytes());
        out.extend(options.units.unwrap_or(0).to_le_bytes());
    }
    if explicit_config {
        let config = serde_json::to_vec(&session.match_config).map_err(|e| e.to_string())?;
        if config.len() > CONFIG_LIMIT {
            return Err("Match configuration exceeds 4 KiB".into());
        }
        out.extend((config.len() as u16).to_le_bytes());
        out.extend(config);
    }
    out.extend(session.sim.save_bytes().map_err(|e| e.to_string())?);
    if out.len() > LIMIT {
        return Err(INVALID_SAVE.into());
    }
    Ok(out)
}

struct Header<'a> {
    format: u32,
    seed: u64,
    setup_hash: u64,
    state_hash: u64,
    outcome: Outcome,
    map: Option<&'a str>,
    options: StartOptions,
    config: MatchConfig,
    history: &'a [u8],
    construction: &'a [u8],
    effects: &'a [u8],
    power: &'a [u8],
    yards: &'a [u8],
    particles: &'a [u8],
    fired_wind_ups: &'a [u8],
    sounds: SoundHistory,
    displayed_credits: Option<i64>,
    payload_at: usize,
}

fn header(bytes: &[u8]) -> Result<Header<'_>, String> {
    if bytes.len() > LIMIT || bytes.len() < HEADER || &bytes[..8] != MAGIC {
        return Err(INVALID_SAVE.into());
    }
    let format = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let mut construction = &[][..];
    let mut displayed_credits = None;
    let mut effects = &[][..];
    let mut power = &[][..];
    let mut sounds = SoundHistory::default();
    let mut yards = &[][..];
    let mut particles = &[][..];
    let mut fired_wind_ups = &[][..];
    let (version, history, fields) = match format {
        1..=5 => (format, &[][..], HEADER),
        version @ 6..=15 => {
            let prefix = bytes.get(HEADER..HEADER + 5).ok_or(INVALID_SAVE)?;
            let profile = u32::from(prefix[0]);
            let len = u32::from_le_bytes(prefix[1..5].try_into().unwrap()) as usize;
            let end = (HEADER + 5).checked_add(len).ok_or(INVALID_SAVE)?;
            if !(1..=5).contains(&profile)
                || (len == 0 && version == 6)
                || !len.is_multiple_of(crate::animation::history::RECORD)
            {
                return Err(INVALID_SAVE.into());
            }
            let history = bytes.get(HEADER + 5..end).ok_or(INVALID_SAVE)?;
            let mut fields = end;
            if version >= 7 {
                let start = end.checked_add(4).ok_or(INVALID_SAVE)?;
                let size = bytes.get(end..start).ok_or(INVALID_SAVE)?;
                let length = u32::from_le_bytes(size.try_into().unwrap()) as usize;
                if (length == 0 && version == 7) || !length.is_multiple_of(BUILDING_START_RECORD) {
                    return Err(INVALID_SAVE.into());
                }
                fields = start.checked_add(length).ok_or(INVALID_SAVE)?;
                construction = bytes.get(start..fields).ok_or(INVALID_SAVE)?;
            }
            if version >= 8 {
                let end = fields.checked_add(8).ok_or(INVALID_SAVE)?;
                let raw = bytes.get(fields..end).ok_or(INVALID_SAVE)?;
                let shown = i64::from_le_bytes(raw.try_into().unwrap());
                if shown < 0 {
                    return Err(INVALID_SAVE.into());
                }
                displayed_credits = Some(shown);
                fields = end;
            }
            if version >= 9 {
                let start = fields.checked_add(2).ok_or(INVALID_SAVE)?;
                let size = bytes.get(fields..start).ok_or(INVALID_SAVE)?;
                let length = usize::from(u16::from_le_bytes(size.try_into().unwrap()));
                if length == 0 && version == 9 {
                    return Err(INVALID_SAVE.into());
                }
                fields = start.checked_add(length).ok_or(INVALID_SAVE)?;
                effects = bytes.get(start..fields).ok_or(INVALID_SAVE)?;
            }
            if version >= 10 {
                let start = fields.checked_add(4).ok_or(INVALID_SAVE)?;
                let size = bytes.get(fields..start).ok_or(INVALID_SAVE)?;
                let length = u32::from_le_bytes(size.try_into().unwrap()) as usize;
                if (length == 0 && version == 10)
                    || !length.is_multiple_of(crate::animation::power::RECORD)
                {
                    return Err(INVALID_SAVE.into());
                }
                fields = start.checked_add(length).ok_or(INVALID_SAVE)?;
                power = bytes.get(start..fields).ok_or(INVALID_SAVE)?;
            }
            if version >= 11 {
                let start = fields.checked_add(2).ok_or(INVALID_SAVE)?;
                let size = bytes.get(fields..start).ok_or(INVALID_SAVE)?;
                let length = usize::from(u16::from_le_bytes(size.try_into().unwrap()));
                fields = start.checked_add(length).ok_or(INVALID_SAVE)?;
                if length != 0 || version == 11 {
                    sounds = SoundHistory::decode(bytes.get(start..fields).ok_or(INVALID_SAVE)?)
                        .ok_or(INVALID_SAVE)?;
                }
            }
            if version >= 12 {
                let start = fields.checked_add(4).ok_or(INVALID_SAVE)?;
                let size = bytes.get(fields..start).ok_or(INVALID_SAVE)?;
                let length = u32::from_le_bytes(size.try_into().unwrap()) as usize;
                if (length == 0 && version == 12) || !length.is_multiple_of(BUILDING_START_RECORD) {
                    return Err(INVALID_SAVE.into());
                }
                fields = start.checked_add(length).ok_or(INVALID_SAVE)?;
                yards = bytes.get(start..fields).ok_or(INVALID_SAVE)?;
            }
            if version >= 13 {
                let start = fields.checked_add(2).ok_or(INVALID_SAVE)?;
                let size = bytes.get(fields..start).ok_or(INVALID_SAVE)?;
                let length = usize::from(u16::from_le_bytes(size.try_into().unwrap()));
                fields = start.checked_add(length).ok_or(INVALID_SAVE)?;
                particles = bytes.get(start..fields).ok_or(INVALID_SAVE)?;
            }
            if version >= 15 {
                let start = fields.checked_add(4).ok_or(INVALID_SAVE)?;
                let size = bytes.get(fields..start).ok_or(INVALID_SAVE)?;
                let length = u32::from_le_bytes(size.try_into().unwrap()) as usize;
                if length == 0 || !length.is_multiple_of(BUILDING_START_RECORD) {
                    return Err(INVALID_SAVE.into());
                }
                fields = start.checked_add(length).ok_or(INVALID_SAVE)?;
                fired_wind_ups = bytes.get(start..fields).ok_or(INVALID_SAVE)?;
            }
            (profile, history, fields)
        }
        _ => {
            return Err(format!(
                "unsupported match save version {format}; expected 1 through 15"
            ))
        }
    };
    let (map, mut payload_at) = if version >= 2 {
        let length = bytes
            .get(fields..fields + 2)
            .ok_or("truncated saved map length")?;
        let length = usize::from(u16::from_le_bytes(length.try_into().unwrap()));
        if (length == 0 && version == 2) || length > MAP_LIMIT {
            return Err("invalid saved map length".into());
        }
        let end = fields + 2 + length;
        let name = std::str::from_utf8(
            bytes
                .get(fields + 2..end)
                .ok_or("truncated saved map reference")?,
        )
        .map_err(|_| "invalid saved map encoding")?;
        if !name.is_empty() && !valid_map_reference(name) {
            return Err("invalid saved map reference".into());
        }
        ((!name.is_empty()).then_some(name), end)
    } else {
        (None, fields)
    };
    let mut options = StartOptions {
        shared_forces: version >= 3,
        ..StartOptions::default()
    };
    if version >= 3 {
        let data = bytes
            .get(payload_at..payload_at + OPTIONS_BYTES)
            .ok_or("truncated saved start options")?;
        let flags = data[0];
        let credits = i64::from_le_bytes(data[1..9].try_into().unwrap());
        let units = u16::from_le_bytes(data[9..11].try_into().unwrap());
        if flags > 3 || (flags & 1 == 0 && credits != 0) || (flags & 2 == 0 && units != 0) {
            return Err("invalid saved start option flags or values".into());
        }
        options.credits = (flags & 1 != 0).then_some(credits);
        options.units = (flags & 2 != 0).then_some(units);
        options.validate()?;
        payload_at += OPTIONS_BYTES;
    }
    let config = if version >= 4 {
        let raw = bytes
            .get(payload_at..payload_at + 2)
            .ok_or("truncated match configuration length")?;
        let length = usize::from(u16::from_le_bytes(raw.try_into().unwrap()));
        if length == 0 || length > CONFIG_LIMIT {
            return Err("Invalid match configuration length".into());
        }
        payload_at += 2;
        let end = payload_at
            .checked_add(length)
            .ok_or("match configuration length overflow")?;
        let config: MatchConfig = serde_json::from_slice(
            bytes
                .get(payload_at..end)
                .ok_or("truncated match configuration")?,
        )
        .map_err(|e| format!("Invalid match configuration: {e}"))?;
        config.validate()?;
        if config.second_computer.is_some() != (version == 5) {
            return Err("Match format version does not match the participant count".into());
        }
        payload_at = end;
        config
    } else {
        MatchConfig::implicit()
    };
    if bytes.len() - payload_at > yr_sim::save::MAX_SAVE_BYTES {
        return Err("OpenYR simulation payload exceeds 64 MiB".into());
    }
    let value = |at| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    Ok(Header {
        format,
        seed: value(12),
        setup_hash: value(20),
        state_hash: value(28),
        outcome: match bytes[36] {
            0 => Outcome::Ongoing,
            1 => Outcome::Won,
            2 => Outcome::Lost,
            _ => return Err("invalid match outcome in save".into()),
        },
        map,
        options,
        config,
        history,
        construction,
        effects,
        power,
        yards,
        particles,
        fired_wind_ups,
        sounds,
        displayed_credits,
        payload_at,
    })
}

/// Restore into a freshly rebuilt session for the same map, rules and seed.
/// A failed load leaves the existing session untouched.
pub fn restore(session: &mut Session, bytes: &[u8]) -> Result<(), String> {
    restore_with_cancel(session, bytes, None)
}

fn restore_with_cancel(
    session: &mut Session,
    bytes: &[u8],
    cancelled: Option<&dyn Fn() -> bool>,
) -> Result<(), String> {
    let h = header(bytes)?;
    if h.seed != session.seed || h.setup_hash != session.setup_hash {
        return Err("save does not match this map, rules or engine setup; use matching game data and a compatible OpenYR version".into());
    }
    let payload = &bytes[h.payload_at..];
    let mut sim = match cancelled {
        Some(cancelled) => yr_sim::Sim::from_save_bytes_with_cancel(payload, cancelled),
        None => yr_sim::Sim::from_save_bytes(payload),
    }
    .map_err(|error| error.to_string())?;
    if cancelled.is_some_and(|cancelled| cancelled()) {
        return Err("Loading cancelled".into());
    }
    if sim.uses_legacy_kernels() != session.sim.uses_legacy_kernels() {
        return Err("save simulation rules do not match this engine setup".into());
    }
    if !sim.garrison_types().is_empty()
        && (!sim.restore_garrison_types(&session.garrison_rules)
            || sim.condition_red() != session.garrison_red)
    {
        return Err("save garrison rules do not match this setup".into());
    }
    if let Some(saved) = sim.vehicle_turn_rates() {
        // A caller can replace the live sim with an empty one before restore.
        // The session still owns the ordered kind tags.
        if saved.len() != session.kinds.len()
            || session
                .sim
                .vehicle_turn_rates()
                .is_some_and(|rates| rates != saved)
        {
            return Err("save vehicle turn rates do not match this setup".into());
        }
    }
    if !sim.power_kinds_fit(session.kinds.len()) {
        return Err("save power providers do not match this setup".into());
    }
    if !sim.vision_kinds_fit(session.kinds.len()) {
        return Err("save vision buildings do not match this setup".into());
    }
    if !sim.air_kinds_fit(session.kinds.len()) {
        return Err("save aircraft rules do not match this setup".into());
    }
    if !sim.crate_kinds_fit(session.kinds.len()) || sim.drops_crates() && !h.config.crates {
        return Err("save drop crates do not match this setup".into());
    }
    if !sim.wall_kinds_fit(session.kinds.len()) {
        return Err("save walls do not match this setup".into());
    }
    if !sim.order_kinds_fit(session.kinds.len()) {
        return Err("save guard areas do not match this setup".into());
    }
    if !sim.fits_defence_turns(&session.sim) {
        return Err("save structure turn rates do not match this setup".into());
    }
    if !sim.fits_vehicle_aim(&session.sim) {
        return Err("save weapons without aim do not match this setup".into());
    }
    if sim.state_hash() != h.state_hash {
        return Err("save state hash mismatch; file is damaged".into());
    }
    sim.restore_yard_queues(|kind| {
        session
            .buildables
            .get(usize::from(kind))
            .is_some_and(|b| b.factory == yr_sim::Factory::Defence)
    })
    .map_err(|err| err.to_string())?;
    if !sim.garrison_types().is_empty()
        && !sim.restore_garrison_fire(session.garrison_fire.as_ref())
    {
        return Err("save garrison fire rules do not match this setup".into());
    }
    for u in sim.units() {
        if let Some(saved) = u.firing_stance() {
            let known = session.stances.get(&u.kind).copied();
            if known.or_else(|| sim.area_stance(u.kind)) != Some(*saved) {
                return Err("save infantry stance does not match this setup".into());
            }
        }
    }
    for yard in sim.buildings().iter().filter(|b| b.packing.is_some()) {
        if !h.config.mcv_repacks
            || !sim.uses_yard_turns()
            || !session.valid_packing_order(yard, sim.tick())
        {
            return Err("save yard packing order does not match this setup".into());
        }
    }
    if !sim.restore_transports(session.transport_rules.as_ref()) {
        return Err("save transport rules do not match this setup".into());
    }
    if !sim.restore_engineers(session.engineer_rules.as_ref()) {
        return Err("save engineer rules do not match this setup".into());
    }
    let free_for_all = h.config.second_computer.is_some();
    let compatible_opponents = |sim: &yr_sim::Sim| match sim.ai_players() {
        [first, second] => {
            free_for_all
                && first.owner() == yr_sim::OWNER_ENEMY
                && second.owner() == crate::match_config::SECOND_COMPUTER
        }
        _ => !free_for_all,
    };
    if !compatible_opponents(&session.sim) || !compatible_opponents(&sim) {
        return Err("save does not match the computer opponents in this setup".into());
    }
    if sim.exploration_sight().is_none() {
        if let Some(sight) = session.sim.exploration_sight() {
            sim.enable_exploration(sight.to_vec());
        }
    }
    let credit_counter = match h.displayed_credits {
        Some(shown) => Counter::from_value(shown, sim.credits()),
        None => Counter::initial(&sim, h.config.mobile_start),
    };
    let animations = crate::animation::UnitAnimations::from_history(
        crate::visibility::Sight::new(&sim, session.explored_terrain_fog)
            .with_hover(session.hover_visuals.height),
        session.initial_id_limit,
        h.history,
        cancelled,
    )?;
    let sight = crate::visibility::Sight::new(&sim, session.explored_terrain_fog)
        .with_hover(session.hover_visuals.height)
        .with_sinking(&session.sink_kinds);
    let effects = crate::effects::history::History::decode(
        h.effects,
        sight,
        &session.particle_sources,
        session.kinds.len(),
    )?;
    let cues_version = effects.required_version(sim.tick());
    if cues_version > h.format
        || (h.format == 14 && cues_version != 14)
        || (h.format == 13 && h.particles.is_empty() && cues_version != 13)
    {
        return Err(INVALID_SAVE.into());
    }
    let particles = crate::effects::Particles::decode(
        h.particles,
        &session.particle_sources,
        sight,
        session.kinds.len(),
    )?;
    let powered_loops = session.powered_loops.restored(&sim, h.power, cancelled)?;
    let fired_wind_ups = session
        .wind_ups
        .read_fired(&sim, h.fired_wind_ups, cancelled)?;
    session.construction.restore(
        &sim,
        session.initial_id_limit,
        h.construction,
        h.yards,
        cancelled,
    )?;
    session.sim = sim;
    session.device_alerts.clear();
    session.repairs = Default::default();
    session.credit_counter = credit_counter;
    session.animations = animations;
    session.sound_history = h.sounds;
    session.effect_history = effects;
    session.particles = particles;
    // Older saves have no launch records. A visible firing cue can still
    // identify the start if the first segment has not faded.
    session.particles.remember_launches(
        &session.effect_history,
        &session.particle_sources,
        session.sim.terrain(),
        0,
    );
    session.powered_loops = powered_loops;
    session.wind_ups.sync_from_sim(&session.sim, fired_wind_ups);
    session.sync_bunker_walls();
    session.radar.reset(&session.sim, &session.kinds);
    session.outcome = h.outcome;
    session.start_options = h.options;
    session.apply_match_config(h.config)?;
    if session.source_map.is_none() {
        session.source_map = h.map.map(str::to_owned);
    }
    Ok(())
}

fn read(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
    const CHUNK_BYTES: usize = 64 * 1024;
    let check_cancel = || {
        if cancelled() {
            Err("Loading cancelled".to_string())
        } else {
            Ok(())
        }
    };
    check_cancel()?;
    // Keep the read limit in case the file grows after the opened-file check.
    let mut file = storage::open(path)?.take(LIMIT as u64 + 1);
    let mut bytes = Vec::new();
    loop {
        check_cancel()?;
        let read = file
            .by_ref()
            .take(CHUNK_BYTES as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if read < CHUNK_BYTES {
            break;
        }
    }
    check_cancel()?;
    header(&bytes)?;
    Ok(bytes)
}

pub fn load(gamedir: &str, map_name: &str, path: &Path) -> Result<Session, String> {
    let bytes = read(path, &|| false)?;
    load_bytes(
        || AssetFs::open(Path::new(gamedir)).map_err(|error| error.to_string()),
        map_name,
        path,
        &bytes,
        None,
    )
    .map(|loaded| loaded.session)
}

/// Menu loads follow a saved install-relative map; legacy saves use the
/// currently selected map. Explicit CLI loads retain the supplied map check.
pub fn load_from_menu(
    gamedir: &str,
    fallback_map: &str,
    path: &Path,
) -> Result<(Session, String), String> {
    load_from_menu_with_metadata(gamedir, fallback_map, path, |_, _| Ok(()))
}

/// Report validated save identity before reconstructing its simulation/art.
pub fn load_from_menu_with_metadata(
    gamedir: &str,
    fallback_map: &str,
    path: &Path,
    metadata: impl FnOnce(&str, &MatchConfig) -> Result<(), String>,
) -> Result<(Session, String), String> {
    load_from_menu_with_cancel(gamedir, fallback_map, path, metadata, &|| false)
}

/// Load a saved match with cancellation during file reads, terrain setup and snapshot decoding.
pub fn load_from_menu_with_cancel(
    gamedir: &str,
    fallback_map: &str,
    path: &Path,
    metadata: impl FnOnce(&str, &MatchConfig) -> Result<(), String>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Session, String), String> {
    load_from_menu_with_map_and_cancel(gamedir, fallback_map, path, metadata, cancelled)
        .map(|(loaded, map_name)| (loaded.session, map_name))
}

/// Restore a menu save and retain the resolved map inputs for rendering.
pub fn load_from_menu_with_map_and_cancel(
    gamedir: &str,
    fallback_map: &str,
    path: &Path,
    metadata: impl FnOnce(&str, &MatchConfig) -> Result<(), String>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(LoadedSession, String), String> {
    let bytes = read(path, cancelled)?;
    let h = header(&bytes)?;
    let map_name = h.map.unwrap_or(fallback_map).to_owned();
    let open_assets = || {
        AssetFs::open_with_cancel(Path::new(gamedir), cancelled).map_err(|error| error.to_string())
    };
    let assets = if h.map.is_some() {
        let fs = open_assets()?;
        if fs.read(&map_name).is_none() {
            return Err(format!(
                "saved map {map_name} is missing from the selected game data"
            ));
        }
        Some(fs)
    } else {
        None
    };
    metadata(&map_name, &h.config)?;
    let loaded = load_bytes(
        || assets.map_or_else(open_assets, Ok),
        &map_name,
        path,
        &bytes,
        Some(cancelled),
    )?;
    Ok((loaded, map_name))
}

fn load_bytes(
    open_assets: impl FnOnce() -> Result<AssetFs, String>,
    map_name: &str,
    path: &Path,
    bytes: &[u8],
    cancelled: Option<&dyn Fn() -> bool>,
) -> Result<LoadedSession, String> {
    let h = header(bytes)?;
    let mut loaded = crate::session::load_with_setup(
        open_assets,
        map_name,
        h.seed,
        h.options,
        h.config,
        crate::session::SetupMode::saved(
            h.setup_hash,
            yr_sim::save::names_walls(&bytes[h.payload_at..]),
        ),
        cancelled.unwrap_or(&|| false),
    )?;
    let session = &mut loaded.session;
    restore_with_cancel(session, bytes, cancelled)?;
    println!(
        "OpenYR: loaded {} at tick {}, hash {:016x}, {:?}",
        path.display(),
        session.sim.tick(),
        session.sim.state_hash(),
        session.outcome
    );
    Ok(loaded)
}

/// Replace a save only after all bytes reach a sibling temporary file.
pub fn save(session: &Session, path: &Path) -> Result<(), String> {
    save_with_audio(session, path, Publish::Replace, None)
}

/// Publish a complete new save only when the destination name is unoccupied.
pub fn save_new(session: &Session, path: &Path) -> Result<(), String> {
    save_with_audio(session, path, Publish::Create, None)
}

/// Saving without an audio device keeps any choices from the loaded match.
pub fn save_with_audio(
    session: &Session,
    path: &Path,
    publish: Publish,
    sounds: Option<&SoundHistory>,
) -> Result<(), String> {
    let bytes = encode_with_history(session, sounds.unwrap_or(&session.sound_history))?;
    storage::write(path, &bytes, publish)?;
    println!(
        "OpenYR: saved {} at tick {}, hash {:016x}, {:?}",
        path.display(),
        session.sim.tick(),
        session.sim.state_hash(),
        session.outcome
    );
    Ok(())
}

pub fn quicksave_path() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join("Library/Application Support/OpenYR/quicksave.oyrsave")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named_header(name: &[u8], declared: u16) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(2u32.to_le_bytes());
        bytes.resize(HEADER, 0);
        bytes.extend(declared.to_le_bytes());
        bytes.extend(name);
        bytes
    }

    #[test]
    fn powers_reject_providers_outside_the_saved_roster() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=Post\n[Post]\nSuperWeapon=Test\n\
                 [Test]\nType=LightningStorm\nRechargeTime=1\nDisableableFromShell=yes",
            ),
            &Default::default(),
        );
        let fresh = || crate::session::save_tests::fresh("GI", 200, None);
        for enabled in [true, false] {
            let mut s = fresh();
            let mut kinds = s.kinds.clone();
            kinds.push("Post".into());
            s.sim.configure_powers(&kinds, &rules, enabled);
            let bytes = encode(&s).unwrap();
            assert_eq!(
                restore(&mut fresh(), &bytes).unwrap_err(),
                "save power providers do not match this setup"
            );
        }
    }

    #[test]
    fn vision_rejects_sources_outside_the_saved_roster() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse("[BuildingTypes]\n0=Eye\n[Eye]\nSpySat=yes\nSight=4"),
            &Default::default(),
        );
        let fresh = || crate::session::save_tests::fresh("GI", 200, None);
        let mut s = fresh();
        let mut kinds = s.kinds.clone();
        kinds.push("Eye".into());
        s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 8, 8));
        s.sim.enable_exploration(vec![4; kinds.len()]);
        s.sim.configure_vision(&kinds, &rules);
        let bytes = encode(&s).unwrap();
        assert_eq!(
            restore(&mut fresh(), &bytes).unwrap_err(),
            "save vision buildings do not match this setup"
        );
    }

    #[test]
    fn guard_areas_of_kinds_outside_the_saved_roster_are_refused() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse("[VehicleTypes]\n0=Post\n[Post]\nGuardRange=4"),
            &Default::default(),
        );
        let fresh = || crate::session::save_tests::fresh("GI", 200, None);
        let mut s = fresh();
        let mut kinds = s.kinds.clone();
        kinds.push("Post".into());
        s.sim.configure_unit_orders(&kinds, &rules);
        let bytes = encode(&s).unwrap();
        assert_eq!(
            restore(&mut fresh(), &bytes).unwrap_err(),
            "save guard areas do not match this setup"
        );
    }

    #[test]
    fn wall_rejects_kinds_outside_the_saved_roster() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=WALLA\n[WALLA]\nWall=yes\nStrength=300\nArmor=concrete",
            ),
            &yr_formats::IniFile::parse("[WALLA]\nToOverlay=WALLA\nDamageLevels=3"),
        );
        let fresh = || crate::session::save_tests::fresh("GI", 200, None);
        let mut s = fresh();
        let mut kinds = s.kinds.clone();
        kinds.push("WALLA".into());
        s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 8, 8));
        s.sim.configure_walls(&kinds, &rules);
        let bytes = encode(&s).unwrap();
        assert_eq!(
            restore(&mut fresh(), &bytes).unwrap_err(),
            "save walls do not match this setup"
        );
    }

    #[test]
    fn legacy_match_envelope_validates_the_old_state_hash() {
        let fresh = || crate::session::save_tests::fresh("GI", 200, None);
        let mut legacy = fresh();
        legacy.sim = yr_sim::Sim::new_with_legacy_kernels(42);
        legacy.sim.next_random();
        let bytes = encode(&legacy).unwrap();

        let mut restored = fresh();
        restored.sim = yr_sim::Sim::new_with_legacy_kernels(42);
        restore(&mut restored, &bytes).unwrap();
        assert_eq!(encode(&restored).unwrap(), bytes);

        let mut wrong_setup = bytes.clone();
        wrong_setup[20] ^= 1;
        assert!(restore(&mut restored, &wrong_setup)
            .unwrap_err()
            .contains("save does not match this map, rules or engine setup"));

        let mut changed = bytes.clone();
        changed[28] ^= 1;
        assert_eq!(
            restore(&mut restored, &changed).unwrap_err(),
            "save state hash mismatch; file is damaged"
        );
        assert_eq!(encode(&restored).unwrap(), bytes);

        assert_eq!(
            restore(&mut fresh(), &bytes).unwrap_err(),
            "save simulation rules do not match this engine setup"
        );
        println!(
            "The old state checksum passes. Changed setup keys, damaged checksums and mixed RNG formats are rejected."
        );
    }

    #[test]
    fn saved_map_header_bounds_lengths_and_rejects_paths() {
        for (name, declared) in [
            (&b""[..], 0),
            (&b""[..], u16::MAX),
            (&b""[..], 256),
            (&b"A"[..], 2),
            (&b"\xff"[..], 1),
            (&b"../A.MAP"[..], 8),
            (&b"C:\\A.MAP"[..], 8),
            (&b"A/B.MAP"[..], 7),
            (&b".hidden"[..], 7),
            (&b"A\0.MAP"[..], 6),
        ] {
            assert!(header(&named_header(name, declared)).is_err(), "{name:?}");
        }
        for length in HEADER..HEADER + 2 {
            assert!(header(&named_header(b"A.MAP", 5)[..length]).is_err());
        }
        for name in ["EB1.MMX", "XMP29U2.MAP", "My map-2.yrm"] {
            let bytes = named_header(name.as_bytes(), name.len() as u16);
            let h = header(&bytes).unwrap();
            assert_eq!(h.map, Some(name));
            assert_eq!(h.payload_at, bytes.len());
        }
    }
}

#[cfg(test)]
mod options_tests {
    use super::*;
    fn configured(flags: u8, credits: i64, units: u16) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.resize(HEADER, 0);
        bytes.extend(0u16.to_le_bytes());
        bytes.push(flags);
        bytes.extend(credits.to_le_bytes());
        bytes.extend(units.to_le_bytes());
        bytes
    }
    #[test]
    fn configured_header_rejects_hostile_and_truncated_options() {
        for bytes in [
            configured(4, 0, 0),
            configured(1, -1, 0),
            configured(1, 1_000_000_001, 0),
            configured(1, 5000, 1),
            configured(2, 1, 5),
            configured(2, 0, 4097),
        ] {
            assert!(header(&bytes).is_err());
        }
        let bytes = configured(3, 5000, 0);
        for end in HEADER..bytes.len() {
            assert!(header(&bytes[..end]).is_err(), "{end}");
        }
        let h = header(&bytes).unwrap();
        assert_eq!(
            h.options,
            StartOptions {
                credits: Some(5000),
                units: Some(0),
                ..StartOptions::default()
            }
        );
        assert_eq!(h.map, None);
        assert_eq!(h.payload_at, HEADER + 2 + OPTIONS_BYTES);
    }
}

#[cfg(test)]
mod participant_tests {
    use super::*;
    fn envelope(config: &[u8], declared: u16) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(4u32.to_le_bytes());
        bytes.resize(HEADER + 2 + OPTIONS_BYTES, 0);
        bytes.extend(declared.to_le_bytes());
        bytes.extend(config);
        bytes
    }
    #[test]
    fn participant_metadata_is_bounded_and_validated_before_reconstruction() {
        let config = serde_json::to_vec(&MatchConfig::default()).unwrap();
        let bytes = envelope(&config, config.len() as u16);
        let h = header(&bytes).unwrap();
        assert_eq!(h.config, MatchConfig::default());
        assert_eq!(h.payload_at, bytes.len());
        for end in HEADER..bytes.len() {
            assert!(header(&bytes[..end]).is_err(), "{end}");
        }
        for declared in [0, 4097, u16::MAX] {
            assert!(header(&envelope(&config, declared)).is_err());
        }
        for json in [b"{}".as_slice(), b"[]", b"null", b"{bad", b"\xff"] {
            assert!(header(&envelope(json, json.len() as u16)).is_err());
        }
        let mut invalid = MatchConfig::default();
        invalid.players[1].color = invalid.players[0].color;
        let json = serde_json::to_vec(&invalid).unwrap();
        assert!(header(&envelope(&json, json.len() as u16)).is_err());
        let mut yuri = MatchConfig::default();
        yuri.players[0].country = crate::match_config::Country::Yuri;
        yuri.players[0].color = 1;
        yuri.players[1].color = 2;
        let yuri_json = serde_json::to_vec(&yuri).unwrap();
        let yuri_bytes = envelope(&yuri_json, yuri_json.len() as u16);
        let saved = header(&yuri_bytes).unwrap();
        assert_eq!(saved.config, yuri);
        let unknown = String::from_utf8(config)
            .unwrap()
            .replace("America", "Atlantis");
        assert!(header(&envelope(unknown.as_bytes(), unknown.len() as u16)).is_err());
    }
}
