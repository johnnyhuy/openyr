//! The last painted body at each window pixel. Ground tiles stay
//! available for transparent pixels, missing art and the normal footprint.
use super::{camera::Axis, App};
use yr_app::{
    interaction::{PointerHit, UnitPositions},
    session::Session,
};

#[derive(Default)]
pub(super) struct ObjectHits {
    size: (u32, u32),
    camera: (Axis, Axis),
    ids: Vec<u32>,
    anchors: Option<Vec<(u32, (f32, f32))>>,
}

impl ObjectHits {
    #[cfg(test)]
    pub(super) fn ids(&self) -> &[u32] {
        &self.ids
    }

    pub(super) fn begin(&mut self, size: (u32, u32), camera: (Axis, Axis)) -> &mut [u32] {
        self.size = size;
        self.camera = camera;
        self.anchors = None;
        self.ids.clear();
        self.ids.resize(size.0 as usize * size.1 as usize, 0);
        &mut self.ids
    }

    // Only catch-up before input can separate the displayed pose from the
    // current one. Keep the first set across events until begin replaces it.
    pub(super) fn remember_anchors(&mut self, session: &Session) {
        if self.ids.is_empty() || self.anchors.is_some() {
            return;
        }
        let sight = session.sight();
        self.anchors = Some(
            session
                .sim
                .units()
                .iter()
                .filter(|u| u.hp > 0 && sight.unit(u))
                .map(|u| (u.id, session.animations.pose(u).0))
                .collect(),
        );
    }

    fn matches_view(&self, app: &App) -> bool {
        self.size == app.camera_size() && self.camera == app.camera.projection(&app.view)
    }

    pub(super) fn positions<'a>(&'a self, app: &App, session: &'a Session) -> UnitPositions<'a> {
        match self.anchors.as_deref() {
            Some(anchors) if self.matches_view(app) => UnitPositions::Drawn(anchors),
            _ => UnitPositions::Animated(&session.animations),
        }
    }

    pub(super) fn at(&self, app: &App, (x, y): (f64, f64)) -> Option<u32> {
        if !self.matches_view(app)
            || !(0.0..f64::from(self.size.0)).contains(&x)
            || !(0.0..f64::from(self.size.1)).contains(&y)
        {
            return None;
        }
        let id = self.ids[y as usize * self.size.0 as usize + x as usize];
        (id != 0).then_some(id)
    }
}

impl App {
    pub(super) fn order_point(&self, pos: (f64, f64)) -> Option<PointerHit> {
        let body = self.object_hits.borrow().at(self, pos);
        if let Some(ground) = body.and_then(|id| self.foundation_point(id)) {
            return Some(ground.into());
        }
        // Keep the real ground destination for services and attack-move.
        // The order resolver rechecks the painted ID against live units and sight.
        let ground = self
            .window_to_cell(pos)
            .filter(|(x, y)| x.is_finite() && y.is_finite())?;
        Some(PointerHit { ground, unit: body })
    }

    #[cfg(test)]
    pub(super) fn building_point(&self, pos: (f64, f64)) -> Option<(f32, f32)> {
        self.foundation_point(self.object_hits.borrow().at(self, pos)?)
    }

    /// Route a roof hit through a currently visible foundation cell.
    fn foundation_point(&self, id: u32) -> Option<(f32, f32)> {
        let session = self.session.as_ref()?;
        let buildings = session.sim.buildings();
        let b = &buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?];
        let sight = session.sight();
        if b.hp <= 0 || !sight.building(b) {
            return None;
        }
        for dy in 0..b.size.1 {
            for dx in 0..b.size.0 {
                let x = i32::from(b.cell.0) + i32::from(dx);
                let y = i32::from(b.cell.1) + i32::from(dy);
                if sight.cell(x, y) {
                    return Some((x as f32 + 0.5, y as f32 + 0.5));
                }
            }
        }
        None
    }
}
