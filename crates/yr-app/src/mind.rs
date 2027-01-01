//! What a player sees of mind control: a line from the controller to each
//! mind it holds, and an animation over everybody who is held.
use crate::{
    effects::{Beam, Effect, Foundation, Gun},
    session::Session,
};
use std::collections::BTreeSet;
use yr_render::BeamStyle;
use yr_sim::Fix;

/// Everybody sees a new link for `MindControlAttackLineFrames=`. After that
/// the line shows while one of its two ends is selected.
pub fn lines(session: &Session, selected: &BTreeSet<u32>) -> Vec<Beam> {
    let tick = session.sim.tick();
    let frames = session.particle_sources.mind_line_frames;
    (session.sim.mind_links())
        .filter(|l| {
            tick.saturating_sub(l.since) < frames
                || selected.contains(&l.controller)
                || selected.contains(&l.victim)
        })
        .filter_map(|l| {
            let (from, owner, kind, facing, from_foundation) = end(session, l.controller)?;
            let (to, .., to_foundation) = end(session, l.victim)?;
            let gun = Gun {
                mode: None,
                secondary: false,
                elite: false,
            };
            let tilt = session.vehicle_tilt(l.controller);
            let muzzles = &session.particle_sources.muzzles;
            Some(Beam {
                shooter: l.controller,
                owner,
                from,
                window_cell: None,
                from_offset: (muzzles.point(kind, facing, gun, false, tilt))
                    .map_or((0., 0.), |(_, offset)| offset),
                to,
                to_offset: (0., 0.),
                from_foundation,
                to_foundation,
                born: l.since,
                style: BeamStyle::MindLink,
            })
        })
        .collect()
}

type End = ((Fix, Fix), u8, u16, u8, Option<Foundation>);

fn end(session: &Session, id: u32) -> Option<End> {
    let (units, buildings) = (session.sim.units(), session.sim.buildings());
    Some(if let Ok(i) = units.binary_search_by_key(&id, |u| u.id) {
        let u = &units[i];
        let (x, y) = session.animations.pose(u).0;
        let fix = |v: f32| Fix::from_raw((v * 256.) as i32);
        let facing = session.animations.drawn_headings(u).0;
        ((fix(x), fix(y)), u.owner, u.kind, facing, None)
    } else {
        let b = &buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?];
        let (cell, size) = (b.cell, b.size);
        let foundation = Foundation { cell, size };
        (b.centre(), b.owner, b.kind, 0, Some(foundation))
    })
}

/// `ControlledAnimationType=` over every held unit and building in sight.
pub fn marks(session: &Session) -> Vec<Effect> {
    let Some(name) = &session.particle_sources.controlled_animation else {
        return Vec::new();
    };
    (session.sim.mind_links())
        .filter(|l| session.sight().contact(l.victim).is_some())
        .filter_map(|l| {
            let ((x, y), .., foundation) = end(session, l.victim)?;
            Some(Effect {
                shooter: None,
                impact_target: None,
                offset: (0., 0.),
                window: None,
                name: name.to_owned(),
                x,
                y,
                born: l.since,
                foundation,
            })
        })
        .collect()
}
