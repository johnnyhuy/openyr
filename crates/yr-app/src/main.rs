//! OpenYR window: a live skirmish session over a rendered retail map.
//!
//! Usage: `openyr <gamedir> <map> [scale]`
//! Left-click / box-drag selects own units. With units selected, left-click
//! moves or attacks; right-click cancels. `A` then left-click = attack-move, `S` stop,
//! `H` centers the base, Ctrl+H harvests, Ctrl+1-9 assigns teams, 1-9 recalls, two presses center,
//! Shift+number adds a team; N cycles owned units; P selects all owned units; T expands visible matching types, two T presses select them across the map; right-drag / arrows pan, wheel or +/- zoom,
//! K toggles repair, L toggles sell, M toggles audio, F5 saves, F9 loads, Esc pauses. Q/W/E/R select sidebar categories.
//! Left-click a cameo to queue it at the
//! war factory/barracks/construction yard, right-click holds, then cancels (refund). A finished
//! structure (green outline) is placed by clicking its cameo, then a map cell under a
//! green ghost; right-click or Esc backs out of placement (issue #46). Orders go through
//! `yr_sim::Command` only, the UI never mutates sim state directly (issue #15).

mod all_selection;
mod base_navigation;
#[cfg(test)]
mod beam_tests;
mod bookmarks;
mod camera;
#[cfg(test)]
mod combat_depth_tests;
mod control_groups;
#[cfg(test)]
mod death_tests;
mod frame_clock;
mod front_flow;
mod hover_feedback;
mod keyboard_input;
mod launcher;
mod menu_flow;
#[cfg(test)]
mod missile_tests;
mod next_unit;
mod object_hits;
mod order_feedback;
mod preferences_storage;
#[cfg(test)]
mod production_tests;
mod range_indicator;
#[cfg(test)]
mod scrolling_tests;
mod selection_box;
#[cfg(test)]
mod selection_box_tests;
mod sidebar_keys;
#[cfg(test)]
mod smoke_tests;
#[cfg(test)]
mod sprite_blit_tests;
mod surface_input;
mod terrain_frame;
mod type_selection;
mod unit_follow;
#[cfg(test)]
mod unit_model_retention_tests;
mod unit_status;
mod window_size;

use object_hits::{Click, ClickCheck};
use pixels::{Pixels, SurfaceTexture};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};
use yr_app::session::{Outcome, Session};
use yr_app::sidebar::{self, Category, ServiceMode, WIDTH as SIDEBAR_W};
use yr_sim::{CellKnowledge, Command, Fix, OWNER_PLAYER};

const WIN_W: u32 = 1280;
const WIN_H: u32 = 800;

const PLAYER_COL: [u8; 4] = [64, 255, 128, 255];
const ENEMY_COL: [u8; 4] = [255, 64, 64, 255];
const NEUTRAL_COL: [u8; 4] = [180, 180, 180, 255];
const SELECT_COL: [u8; 4] = [255, 255, 255, 255];
/// Placement ghost tints (RGB + blend weight out of 255).
const GHOST_OK: [u8; 4] = [64, 255, 96, 110];
const GHOST_BAD: [u8; 4] = [255, 48, 48, 130];

struct View {
    cam_x: f32,
    cam_y: f32,
    zoom: f32,
    dirty: bool,
}

impl View {
    fn center_map(&mut self, map: &yr_render::RenderedMap, viewport: (u32, u32)) {
        self.cam_x = (map.width as f32 - viewport.0 as f32 / self.zoom) / 2.0;
        self.cam_y = (map.height as f32 - viewport.1 as f32 / self.zoom) / 2.0;
        self.dirty = true;
    }

    fn center_on_cell(
        &mut self,
        map: &yr_render::RenderedMap,
        cell: (f32, f32),
        viewport: (u32, u32),
    ) {
        let (x, y) = map.cell_to_px(cell.0, cell.1);
        self.cam_x = x - viewport.0 as f32 / (2.0 * self.zoom);
        self.cam_y = y - viewport.1 as f32 / (2.0 * self.zoom);
        self.dirty = true;
    }

    fn center_on_ground(
        &mut self,
        map: &yr_render::RenderedMap,
        terrain: Option<&yr_sim::TerrainGrid>,
        cell: (f32, f32),
        viewport: (u32, u32),
    ) {
        self.center_on_cell(map, cell, viewport);
        let (_, flat_y) = map.cell_to_px(cell.0, cell.1);
        let (_, ground_y) = yr_app::interaction::ground_point(map, terrain, cell);
        self.cam_y += ground_y - flat_y;
    }
}

struct App {
    frame_size: (u32, u32),
    // The last framebuffer can outlive a usable physical coordinate space.
    surface_ready: bool,
    occluded: bool,
    gamedir: String,
    map_name: String,
    scale: u32,
    window: Option<std::sync::Arc<Window>>,
    pixels: Option<Pixels<'static>>,
    map: Option<yr_render::RenderedMap>,
    /// Installed shroud and fog diamonds. Missing files keep the hard edge.
    boundary_masks: Option<yr_render::BoundaryMasks>,
    /// Retail art for live units/buildings (decoded lazily while drawing).
    sprites: Option<std::cell::RefCell<yr_render::sprites::SpriteBank>>,
    session: Option<Session>,
    audio: Option<yr_app::audio::AudioScene>,
    effects: yr_app::effects::EffectScene,
    view: View,
    camera: camera::Input,
    selected: BTreeSet<u32>,
    limboed: yr_app::limbo::Limboed,
    groups: control_groups::ControlGroups,
    bookmarks: bookmarks::Bookmarks,
    /// Last deliberate T press: time, represented types and resulting selection.
    type_press: Option<(Instant, BTreeSet<u16>, BTreeSet<u32>)>,
    order_feedback: order_feedback::Feedback,
    bomb_click: Option<(u32, Instant)>,
    pending: Vec<Command>,
    attack_move: bool,
    shift: bool,
    control: bool,
    // Desktop chords stay active across in-app menu and match transitions.
    super_key: bool,
    alt_key: bool,
    cursor: (f64, f64),
    pointer: yr_app::cursor::Presence,
    left_down: Option<(f64, f64)>,
    left_dragged: bool,
    right_down: Option<(f64, f64)>,
    right_panning: bool,
    radar_drag: bool,
    last_cursor: (f64, f64),
    keys: std::collections::HashSet<KeyCode>,
    suppressed_keys: std::collections::HashSet<KeyCode>,
    held_keys: std::collections::HashSet<KeyCode>,
    direct_start_pending: bool,
    last_tick: Instant,
    next_frame: Instant,
    display_period: Duration,
    terrain_frame: terrain_frame::TerrainFrame,
    object_hits: std::cell::RefCell<object_hits::ObjectHits>,
    // Elapsed duration scaled by the selected rate. Each whole second is one tick.
    accum: Duration,
    // Time already simulated before an order arrived between redraws.
    order_elapsed: Duration,
    last_title: Option<frame_clock::MatchTitle>,
    /// The match result has been printed once.
    announced: bool,
    /// Sidebar slot of the finished structure being placed.
    placing: Option<usize>,
    /// The next world click fires the selected power. Never saved.
    aiming_power: Option<yr_sim::Power>,
    sidebar_view: sidebar::View,
    service_mode: ServiceMode,
    load_path: Option<PathBuf>,
    save_path: PathBuf,
    save_requested: bool,
    startup_error: Option<String>,
    menu: yr_app::menu::State,
    menu_art: yr_app::menu::Art,
    load_job: Option<menu_flow::LoadJob>,
    loading_art: yr_app::loading::Art,
    loading_preview: Option<Box<yr_app::frontend::Preview>>,
    preferences_path: Option<PathBuf>,
    quit_requested: bool,
    startup_menu: bool,
    front_art: yr_app::frontend::Art,
    front_audio_load: yr_app::audio::FrontAudioLoad,
    front_preview: Option<yr_app::frontend::Preview>,
    chooser_preview: Option<yr_app::frontend::Preview>,
    chooser_job: Option<front_flow::chooser::Job>,
    chooser_epoch: u64,
    movie: Option<yr_app::movie::Movie>,
    front_epoch: Instant,
    front_phase: u64,
}

impl App {
    fn install_session(&mut self, session: Session) {
        self.effects = self.sprites.as_ref().map_or_else(Default::default, |bank| {
            yr_app::effects::EffectScene::resume(&session, &mut bank.borrow_mut())
        });
        self.last_title = None;
        self.object_hits = Default::default();
        self.terrain_frame = Default::default();
        self.limboed = Default::default();
        self.session = Some(session);
    }

    fn load_session(&self) -> Result<Session, String> {
        match &self.load_path {
            Some(path) => yr_app::snapshot::load(&self.gamedir, &self.map_name, path),
            None => yr_app::session::load(&self.gamedir, &self.map_name, 42),
        }
    }

    fn report_audio(&self) {
        if let Some(audio) = &self.audio {
            println!(
                "OpenYR: audio callback delivered {} frames",
                audio.frames_played()
            );
        }
    }

    fn window_to_map(&self, pos: (f64, f64)) -> (f32, f32) {
        Self::map_point(self.input_projection(), pos)
    }

    fn map_point((x, y): (camera::Axis, camera::Axis), pos: (f64, f64)) -> (f32, f32) {
        (x.map_at(pos.0) as f32, y.map_at(pos.1) as f32)
    }

    fn window_to_cell(&self, pos: (f64, f64)) -> Option<(f32, f32)> {
        self.map_to_cell(self.window_to_map(pos))
    }

    fn map_to_cell(&self, point: (f32, f32)) -> Option<(f32, f32)> {
        Some(yr_app::interaction::cell_at(
            self.map.as_ref()?,
            self.session.as_ref().and_then(|s| s.sim.terrain()),
            point,
        ))
    }

    fn cell_leptons(cell: (f32, f32)) -> (Fix, Fix) {
        let c = |v: f32| Fix::from_int(v.floor() as i32) + Fix::from_raw(128);
        (c(cell.0), c(cell.1))
    }

    // Buildings and inspected civilians never join a group of mobile units.
    fn individual_selection(&self) -> bool {
        self.session.as_ref().is_some_and(|session| {
            yr_app::interaction::selected_building(&session.sim, &self.selected).is_some()
                || yr_app::interaction::inspecting_unit(session, &self.selected)
        })
    }

    fn select_target(&mut self, target: Option<u32>, additive: bool) {
        self.groups.interrupt();
        self.interrupt_type_press();
        self.order_feedback.clear();
        if !additive || (target.is_some() && self.individual_selection()) {
            self.selected.clear();
            self.groups.reset_selection_order();
        }
        if let Some(id) = target {
            if !additive || !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            if !self.individual_selection() {
                self.selection_audio();
            }
        }
        self.view.dirty = true;
    }

    fn select_box(&mut self, a: (f64, f64), b: (f64, f64), additive: bool) {
        self.groups.interrupt();
        self.interrupt_type_press();
        self.order_feedback.clear();
        if !additive || self.individual_selection() {
            self.selected.clear();
            self.groups.reset_selection_order();
        }
        let Some(bounds) = selection_box::Bounds::new(a, b, self.camera_size()) else {
            return;
        };
        let (Some(map), Some(session)) = (&self.map, &self.session) else {
            return;
        };
        self.selected.extend(bounds.ids(
            map,
            &session.sim,
            self.input_projection(),
            self.object_hits.borrow().positions(self, session),
        ));
        self.selection_audio();
        self.view.dirty = true;
    }

    fn selection_audio(&mut self) {
        if let (Some(audio), Some(session)) = (&mut self.audio, &self.session) {
            audio.select(session, self.selected.iter().copied());
        }
    }

    fn attack_move_requested(&self) -> bool {
        self.attack_move || (self.control && self.shift)
    }

    fn guard_requested(&self) -> bool {
        self.control
            && self.alt_key
            && !self.shift
            && !self.attack_move
            && self.service_mode == ServiceMode::None
    }

    fn world_action(&self, pos: (f64, f64)) -> Option<yr_app::interaction::Action> {
        let session = self.session.as_ref()?;
        let hit = self.order_point(pos)?;
        if self.guard_requested() {
            return Some(yr_app::interaction::guard_at(
                session,
                self.object_hits.borrow().positions(self, session),
                &self.selected,
                hit,
            ));
        }
        let mut action = yr_app::interaction::at_frame_with_force_fire(
            session,
            self.object_hits.borrow().positions(self, session),
            &self.selected,
            hit,
            self.attack_move_requested(),
            self.control && !self.shift && !self.attack_move,
            self.shift && !self.control,
            self.service_mode,
        );
        if session.sim.uses_field_timing() {
            self.groups.order_boarders(&mut action.commands);
        }
        Some(action)
    }

    /// A second click on a bombed object sets it off, where the rules allow.
    fn set_off_bomb(&mut self, pos: (f64, f64)) -> bool {
        const DOUBLE_CLICK: Duration = Duration::from_millis(500);
        let last = self.bomb_click.take();
        if self.shift || self.control || self.attack_move_requested() {
            return false;
        }
        let Some((session, hit)) = self.session.as_ref().zip(self.order_point(pos)) else {
            return false;
        };
        let hits = self.object_hits.borrow();
        let frame = hits.positions(self, session);
        let Some(id) = yr_app::interaction::detonatable_at(session, frame, hit) else {
            return false;
        };
        drop(hits);
        let now = Instant::now();
        if last.is_some_and(|(old, at)| old == id && now.duration_since(at) < DOUBLE_CLICK) {
            self.pending.push(Command::DetonateBomb { id });
            return true;
        }
        self.bomb_click = Some((id, now));
        false
    }

    fn left_click(&mut self, pos: (f64, f64)) {
        if self.set_off_bomb(pos) {
            return;
        }
        let Some(action) = self.world_action(pos) else {
            return;
        };
        if action.select.is_some() || (self.shift && !self.control) {
            self.select_target(action.select, self.shift);
        } else if action.cursor == yr_app::cursor::Kind::Pointer || self.selected.is_empty() {
            self.select_target(None, false);
        } else {
            self.acknowledge_order(&action, pos, Instant::now());
            if let [Command::Undeploy {
                id,
                destination: Some(_),
                ..
            }] = action.commands.as_slice()
            {
                // A second destination before the tick replaces the first one.
                self.pending.retain(|cmd| match cmd {
                    Command::Undeploy {
                        id: old,
                        destination: Some(_),
                        ..
                    } => old != id,
                    _ => true,
                });
            }
            self.pending.extend(action.commands);
            self.attack_move = false;
        }
        self.view.dirty = true;
    }

    fn left_press(&mut self, at: f64, delivered: f64) {
        self.camera.follow = None;
        // Edge arrows own the gesture, including blocked map boundaries.
        if self.edge_cursor(self.camera_size()).is_some() {
            return;
        }
        let immediate = if self.service_mode != ServiceMode::None {
            Some(Click::Service(self.cursor, self.service_mode))
        } else if let Some(power) = self.aiming_power {
            Some(Click::Power(self.cursor, power))
        } else {
            self.placing.map(|slot| Click::Place(self.cursor, slot))
        };
        self.object_hits
            .get_mut()
            .remember_press(self.cursor, at, delivered, immediate.is_some());
        if let Some(click) = immediate {
            self.finish_click(click, ClickCheck::IfReady);
        } else {
            self.left_down = Some(self.cursor);
            self.left_dragged = false;
        }
    }

    fn left_release(&mut self) {
        self.radar_drag = false;
        let dragged = std::mem::take(&mut self.left_dragged);
        if let Some(a) = self.left_down.take() {
            if selection_box::exceeds_threshold(a, self.cursor) {
                self.select_box(a, self.cursor, self.shift);
            } else if !dragged && !self.in_sidebar(self.cursor) {
                self.finish_click(Click::Release(self.cursor), ClickCheck::IfReady);
                return;
            }
        }
        self.object_hits.get_mut().cancel_press();
    }

    fn finish_click(&mut self, click: Click, check: ClickCheck) {
        if !self.resolve_press(click, check) {
            return;
        }
        match click {
            Click::Release(point) => self.left_click(point),
            Click::Service(point, mode) if self.service_mode == mode => self.service_click(point),
            Click::Place(point, slot) if self.placing == Some(slot) => self.try_place(point),
            Click::Power(point, power) if self.aiming_power == Some(power) => {
                self.power_click(point, power)
            }
            _ => {}
        }
    }

    fn check_pending_click(&mut self, check: ClickCheck) {
        if let Some(click) = self.object_hits.get_mut().pending_click() {
            self.displayed_input(|app| app.finish_click(click, check));
        }
    }

    fn right_release(&mut self) {
        if self.right_down.take().is_some() && !self.right_panning {
            self.cancel_mode_or_selection();
        }
        self.right_panning = false;
    }

    fn cancel_pointer_action(&mut self) {
        self.cancel_world_pointer_action();
        self.sidebar_view.clear_wheel();
        self.sidebar_view.clear_press();
        self.menu.wheel_remainder = 0.0;
        self.menu.maps.drag = None;
        self.menu.slider_drag = None;
        self.menu.setup.drag = None;
        if self.menu.setup.popup.take().is_some() {
            self.suppress_held_keys();
        }
        self.menu.pressed = None;
        self.menu.activation = None;
    }

    fn cancel_world_pointer_action(&mut self) {
        self.camera.follow = None;
        self.camera.edge_armed = false;
        self.left_down = None;
        self.object_hits.get_mut().cancel_press();
        self.left_dragged = false;
        self.right_down = None;
        self.right_panning = false;
        self.radar_drag = false;
    }

    fn cancel_mode_or_selection(&mut self) {
        self.groups.interrupt();
        self.interrupt_type_press();
        self.order_feedback.clear();
        if self.placing.take().is_none()
            && self.service_mode == ServiceMode::None
            && self.aiming_power.is_none()
            && !self.attack_move
        {
            self.selected.clear();
            self.groups.reset_selection_order();
        }
        self.service_mode = ServiceMode::None;
        self.aiming_power = None;
        self.attack_move = false;
        self.view.dirty = true;
    }

    /// End placement, repair, sell and Force Shield targeting. Anything that
    /// starts another action comes through here, so a mode cannot be missed.
    fn end_sidebar_modes(&mut self) {
        self.placing = None;
        self.service_mode = ServiceMode::None;
        self.aiming_power = None;
    }

    /// End those and attack-move, so the next click is an ordinary one.
    fn end_click_modes(&mut self) {
        self.end_sidebar_modes();
        self.attack_move = false;
    }

    fn focus_changed(&mut self, focused: bool) {
        self.pointer.focused = focused;
        if !focused {
            self.menu.awaiting_key = false;
            self.menu.name_selected = false;
            self.menu.setup.name_selected = false;
            self.menu.refresh_heading();
            self.groups.interrupt();
            self.interrupt_type_press();
            self.order_feedback.clear();
            self.invalidate_pointer();
            self.suppress_held_keys();
            self.held_keys.clear();
            self.shift = false;
            self.control = false;
            self.super_key = false;
            self.alt_key = false;
            self.end_click_modes();
        }
        self.view.dirty = true;
    }

    /// Feedback follows the native gesture owner, including before a redraw.
    fn world_pointer_busy(&self) -> bool {
        self.keyboard_pan() != (0.0, 0.0)
            || self.sidebar_view.pointer_pressed()
            || self.left_down.is_some()
            || self.right_down.is_some()
            || self.right_panning
            || self.radar_drag
    }

    fn cursor_kind(&self, size: (u32, u32)) -> yr_app::cursor::Kind {
        use yr_app::cursor::Kind;
        if let Some(kind) = self.edge_cursor(size) {
            return kind;
        }
        if self.cursor.0 >= f64::from(size.0.saturating_sub(SIDEBAR_W)) {
            return self.radar_order_cursor(size);
        }
        if self.world_pointer_busy() {
            return Kind::Pointer;
        }
        if let Some(power) = self.aiming_power {
            return match (power, self.power_target_cell(self.cursor, power).is_some()) {
                (yr_sim::Power::Shield, true) => Kind::ForceShield,
                (yr_sim::Power::Shield, false) => Kind::NoForceShield,
                (_, true) => Kind::Attack,
                (_, false) => Kind::Blocked,
            };
        }
        if self.placing.is_some() {
            return if self.placement_target().is_some_and(|(_, _, valid)| valid) {
                Kind::Pointer
            } else {
                Kind::Blocked
            };
        }
        self.world_action(self.cursor)
            .map_or(Kind::Pointer, |a| a.cursor)
    }

    fn radar_order_cursor(&self, size: (u32, u32)) -> yr_app::cursor::Kind {
        use yr_app::cursor::Kind;
        if self.selected.is_empty()
            || self.individual_selection()
            || self.aiming_power.is_some()
            || self.menu.visible()
            || !self.pointer.active(size, self.cursor)
            || self.left_down.is_some()
            || self.right_down.is_some()
            || self.radar_drag
            || self.sidebar_view.pointer_pressed()
        {
            return Kind::Pointer;
        }
        let Some((session, (x, y))) = self.session.as_ref().and_then(|session| {
            session
                .radar
                .target(size.0, self.cursor)
                .map(|cell| (session, Self::cell_leptons(cell)))
        }) else {
            return Kind::Pointer;
        };
        if self.radar_order_units(session, x, y).next().is_none() {
            Kind::Blocked
        } else if self.attack_move_requested() {
            Kind::AttackMove
        } else {
            Kind::Move
        }
    }

    fn radar_order_units<'a>(
        &'a self,
        session: &'a Session,
        x: Fix,
        y: Fix,
    ) -> impl Iterator<Item = u32> + 'a {
        let routes = session.sight().routes();
        session
            .sim
            .units()
            .iter()
            .filter(move |unit| {
                unit.owner == yr_sim::OWNER_PLAYER
                    && self.selected.contains(&unit.id)
                    && routes.can_move_to(unit.id, x, y)
            })
            .map(|unit| unit.id)
    }

    fn custom_cursor(
        &self,
        size: (u32, u32),
    ) -> Option<(
        &yr_app::cursor::Art,
        yr_app::cursor::Kind,
        u64,
        yr_app::match_config::GameSpeed,
    )> {
        use yr_app::{cursor::Kind, match_config::GameSpeed, menu::Page};
        let art = if self.menu.page == Page::Loading && self.menu.loading.battle {
            &self.loading_art.cursor
        } else if self.menu.front {
            &self.front_art.cursor
        } else {
            &self.session.as_ref()?.cursor_art
        };
        if !self.pointer.custom(art, size, self.cursor) {
            return None;
        }
        let (kind, tick, speed) = if self.menu.front || self.menu.visible() {
            (Kind::Pointer, 0, GameSpeed::default())
        } else {
            let session = self.session.as_ref()?;
            (
                self.cursor_kind(size),
                session.sim.tick(),
                session.match_config.speed,
            )
        };
        art.has_visible_frame(size, self.cursor, kind, tick, speed)
            .then_some((art, kind, tick, speed))
    }

    fn update_pointer_visibility(&self) {
        if let Some(window) = &self.window {
            let custom = self.pixels.as_ref().is_some_and(|pixels| {
                self.custom_cursor((pixels.texture().width(), pixels.texture().height()))
                    .is_some()
            });
            window.set_cursor_visible(!custom);
        }
    }

    fn draw_cursor(&self, frame: &mut [u8], size: (u32, u32)) {
        if let Some((art, kind, tick, speed)) = self.custom_cursor(size) {
            art.draw_at_speed(frame, size, self.cursor, kind, tick, speed);
        }
    }

    fn radar_target(&self, pos: (f64, f64)) -> Option<(f32, f32)> {
        self.session
            .as_ref()?
            .radar
            .target(self.camera_size().0, pos)
    }

    fn radar_pan(&mut self, cell: (f32, f32)) {
        let size = self.camera_size();
        self.center_world_at(cell, (size.0.saturating_sub(SIDEBAR_W), size.1));
    }

    fn center_world_at(&mut self, cell: (f32, f32), viewport: (u32, u32)) {
        self.camera.follow = None;
        let Some(map) = &self.map else {
            return;
        };
        self.view.center_on_ground(
            map,
            self.session.as_ref().and_then(|s| s.sim.terrain()),
            cell,
            viewport,
        );
        self.camera.reset_pan_position(&self.view);
    }

    fn radar_click(&mut self, cell: (f32, f32)) {
        let Some(session) = &self.session else {
            return;
        };
        let navigate = self.selected.is_empty() || self.individual_selection();
        if navigate && self.keyboard_pan() != (0.0, 0.0) {
            return;
        }
        self.order_feedback.clear();
        if navigate {
            self.radar_drag = true;
            self.radar_pan(cell);
        } else {
            let (x, y) = Self::cell_leptons(cell);
            let attack_move = self.attack_move_requested();
            let commands: Vec<_> = self
                .radar_order_units(session, x, y)
                .map(|id| {
                    if attack_move {
                        Command::AttackMove { id, x, y }
                    } else {
                        Command::Move { id, x, y }
                    }
                })
                .collect();
            self.acknowledge_radar_order(&commands, cell, attack_move, Instant::now());
            self.pending.extend(commands);
            self.attack_move = false;
        }
        self.end_sidebar_modes();
        self.view.dirty = true;
    }

    fn toggle_service(&mut self, mode: ServiceMode) {
        self.order_feedback.clear();
        self.cancel_pointer_action();
        let mut next = self.service_mode;
        next.toggle(mode);
        self.end_click_modes();
        self.service_mode = next;
        self.view.dirty = true;
    }

    /// Clicking the ready power button starts targeting. A click does
    /// nothing while it charges or while the last shot waits for its tick.
    fn power_press(&mut self, power: yr_sim::Power) {
        let ready = self
            .session
            .as_ref()
            .is_some_and(|session| session.sim.power_ready(yr_sim::OWNER_PLAYER, power));
        let fired = self.pending.iter().any(|command| match *command {
            Command::FireForceShield { .. } => power == yr_sim::Power::Shield,
            Command::FirePower { power: p, .. } => power == p,
            _ => false,
        });
        if !ready || fired {
            return;
        }
        self.order_feedback.clear();
        self.camera.follow = None;
        self.end_click_modes();
        self.aiming_power = Some(power);
        self.view.dirty = true;
    }

    /// The cell a power click at `point` would aim at. The cursor uses
    /// the same rule, so it never promises a click that is refused.
    fn power_target_cell(&self, point: (f64, f64), power: yr_sim::Power) -> Option<(u16, u16)> {
        power_site(
            self.session.as_ref()?,
            power,
            self.order_point(point)?.ground,
        )
    }

    /// A refused click keeps the selected power armed.
    fn power_click(&mut self, point: (f64, f64), power: yr_sim::Power) {
        let Some((x, y)) = self.power_target_cell(point, power) else {
            return;
        };
        // The simulation trusts this owner, so send only the player's own.
        let owner = yr_sim::OWNER_PLAYER;
        self.pending.push(if power == yr_sim::Power::Shield {
            Command::FireForceShield { owner, x, y }
        } else {
            Command::FirePower { owner, power, x, y }
        });
        self.aiming_power = None;
        self.view.dirty = true;
    }

    fn service_click(&mut self, point: (f64, f64)) {
        let Some(hit) = self.order_point(point) else {
            return;
        };
        let cell = hit.ground;
        let command = self.session.as_ref().and_then(|session| {
            self.service_mode
                .command(session, (cell.0.floor() as i32, cell.1.floor() as i32))
        });
        self.acknowledge_service_order(command.as_ref(), cell, Instant::now());
        self.pending.extend(command);
        self.view.dirty = true;
    }

    /// Footprint origin and validity for the structure being placed,
    /// with the cursor over the map.
    fn placement_target(&self) -> Option<(usize, (u16, u16), bool)> {
        self.placement_target_at(self.cursor)
    }

    fn placement_target_at(&self, point: (f64, f64)) -> Option<(usize, (u16, u16), bool)> {
        let slot = self.placing?;
        if self.in_sidebar(point) {
            return None;
        }
        let session = self.session.as_ref()?;
        let cell = self.window_to_cell(point)?;
        let origin =
            session.placement_origin(slot, (cell.0.floor() as i32, cell.1.floor() as i32))?;
        Some((slot, origin, session.can_place(slot, origin)))
    }

    /// Left-click on the map while placing: put the structure down when
    /// the ghost is green, otherwise keep placing.
    fn try_place(&mut self, point: (f64, f64)) {
        if self.placing.is_none() {
            return;
        }
        let Some(cell) = self.window_to_cell(point) else {
            return;
        };
        let command = self
            .placement_target_at(point)
            .and_then(|(slot, origin, valid)| {
                valid
                    .then(|| self.session.as_ref()?.place(slot, origin))
                    .flatten()
            });
        self.acknowledge_placement_order(command.as_ref(), cell, Instant::now());
        if command.is_some() {
            self.placing = None;
        }
        self.pending.extend(command);
        self.view.dirty = true;
    }

    /// Left-click on a cameo: start placing a finished structure, else
    /// resume held work or queue the slot.
    fn sidebar_click(&mut self, slot: usize) {
        self.service_mode = ServiceMode::None;
        self.aiming_power = None;
        let Some(session) = self.session.as_ref() else {
            self.order_feedback.clear();
            return;
        };
        if session.slot_ready(slot) {
            self.camera.follow = None;
            self.attack_move = false;
            self.placing = Some(slot);
            self.acknowledge_placement_start(Instant::now());
        } else {
            let cmd = session.production_click(slot, false, &self.pending);
            self.acknowledge_production_order(cmd.as_ref(), false, Instant::now());
            self.pending.extend(cmd);
        }
        self.view.dirty = true;
    }

    fn sidebar_right_click(&mut self, slot: usize) {
        self.service_mode = ServiceMode::None;
        self.aiming_power = None;
        if self.placing == Some(slot) {
            self.placing = None;
        }
        let cmd = self
            .session
            .as_ref()
            .and_then(|s| s.production_click(slot, true, &self.pending));
        self.acknowledge_production_order(cmd.as_ref(), true, Instant::now());
        self.pending.extend(cmd);
        self.view.dirty = true;
    }

    /// Sidebar slot under a frame-space position.
    fn sidebar_slot_at(&self, pos: (f64, f64), size: (u32, u32)) -> Option<usize> {
        sidebar::slot_at(
            size.0,
            size.1,
            self.session.as_ref()?,
            self.sidebar_view,
            pos,
        )
    }

    fn sidebar_left_press(&mut self, size: (u32, u32)) {
        if self.sidebar_scroll_click(size) {
            return;
        }
        if let Some(mode) = self
            .session
            .as_ref()
            .and_then(|s| sidebar::control_at(size.0, s, self.cursor))
        {
            self.toggle_service(mode);
            return;
        }
        if let Some(power) = self
            .session
            .as_ref()
            .and_then(|s| sidebar::power_at(size.0, size.1, s, self.sidebar_view, self.cursor))
        {
            self.power_press(power);
            return;
        }
        if let Some(category) = self
            .session
            .as_ref()
            .and_then(|session| sidebar::session_tab_at(size.0, session, self.cursor))
        {
            self.sidebar_view.press(category);
            self.end_sidebar_modes();
            self.view.dirty = true;
            return;
        }
        if let Some(slot) = self.sidebar_slot_at(self.cursor, size) {
            // Picking a production slot switches modes, as placement does.
            self.sidebar_click(slot);
            return;
        }
        if self.aiming_power.is_some() {
            // A sidebar or radar click cancels targeting. It never fires
            // the shield at whatever cell sits under the panel.
            self.aiming_power = None;
            self.view.dirty = true;
            return;
        }
        if let Some(cell) = self.radar_target(self.cursor) {
            self.radar_click(cell);
        }
    }

    fn sidebar_right_press(&mut self, size: (u32, u32)) {
        if self.aiming_power.is_some() {
            self.aiming_power = None;
            self.order_feedback.clear();
            self.view.dirty = true;
            return;
        }
        if self.service_mode != ServiceMode::None {
            self.order_feedback.clear();
            self.view.dirty = true;
        }
        self.service_mode = ServiceMode::None;
        if self.radar_target(self.cursor).is_some() {
            self.order_feedback.clear();
            self.interrupt_type_press();
            self.selected.clear();
            self.groups.reset_selection_order();
            self.attack_move = false;
            self.placing = None;
            self.view.dirty = true;
        }
        if let Some(slot) = self.sidebar_slot_at(self.cursor, size) {
            self.sidebar_right_click(slot);
        }
    }

    fn in_sidebar(&self, pos: (f64, f64)) -> bool {
        let width = self.camera_size().0;
        pos.0 >= f64::from(width.saturating_sub(SIDEBAR_W))
    }

    fn sidebar_scroll_click(&mut self, size: (u32, u32)) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        if !self
            .sidebar_view
            .press_scroll(session, size, self.cursor, Instant::now())
        {
            return false;
        }
        self.view.dirty = true;
        true
    }

    fn repeat_sidebar_scroll(&mut self, now: Instant) {
        let size = self.camera_size();
        if self.menu.visible() || !self.pointer.active(size, self.cursor) {
            self.sidebar_view.clear_press();
            return;
        }
        if let Some(session) = &self.session {
            self.view.dirty |= self
                .sidebar_view
                .repeat_scroll(session, size, self.cursor, now);
        }
    }

    fn match_wheel(&mut self, delta: MouseScrollDelta, size: (u32, u32)) {
        self.match_wheel_at(Instant::now(), delta, size);
    }

    fn match_wheel_at(&mut self, now: Instant, delta: MouseScrollDelta, size: (u32, u32)) {
        if !self.pointer.focused
            || self.sidebar_view.pointer_pressed()
            || !self.pointer.inside
            || self.menu.visible()
            || self.left_down.is_some()
            || self.right_down.is_some()
            || self.radar_drag
        {
            return;
        }
        let rows = match delta {
            MouseScrollDelta::LineDelta(_, y) => f64::from(y),
            MouseScrollDelta::PixelDelta(p) => p.y / 50.0,
        };
        if !rows.is_finite() || rows == 0.0 {
            return;
        }
        self.interrupt_type_press();
        if self.cursor.0 >= f64::from(size.0.saturating_sub(SIDEBAR_W)) {
            if let Some(session) = &self.session {
                self.sidebar_view.wheel(session, size.1, -rows);
            }
        } else {
            let factor = 1.1_f64.powf(rows);
            self.zoom_camera_at(now, (f64::from(self.view.zoom) * factor) as f32);
        }
        self.view.dirty = true;
    }

    fn tick_session(&mut self) {
        if self.menu.visible() {
            return;
        }
        self.check_pending_click(ClickCheck::BeforeInputOrTick);
        let field_width = self.camera_size().0.saturating_sub(SIDEBAR_W);
        let Some(session) = &mut self.session else {
            return;
        };
        let cmds = std::mem::take(&mut self.pending);
        let (units, buildings) = (session.sim.units(), session.sim.buildings());
        let owners = (units.iter().map(|u| (u.id, u.owner)))
            .chain(buildings.iter().map(|b| (b.id, b.owner)));
        let mine: Vec<u32> = owners
            .filter(|(id, owner)| *owner == OWNER_PLAYER && self.selected.contains(id))
            .map(|(id, _)| id)
            .collect();
        self.effects.remember(session);
        if let Some(audio) = &mut self.audio {
            audio.commands(session, &cmds);
        }
        session.step(&cmds);
        let events = session.sim.drain_events();
        let mut bank = self.sprites.as_ref().map(|b| b.borrow_mut());
        self.effects
            .update_with_bank(session, &events, bank.as_deref_mut());
        drop(bank);
        if let Some(audio) = &mut self.audio {
            let balance = |world_x: f32| {
                camera::field_pan((world_x - self.view.cam_x) * self.view.zoom, field_width)
            };
            let pan = |host, window: Option<u8>| {
                let Some(map) = &self.map else { return 0.0 };
                // Like the flash, a window starts at the foundation cell.
                // On rectangular buildings this differs from the centre.
                let window_x = window.and_then(|slot| {
                    let b = session.sim.buildings().iter().find(|b| b.id == host)?;
                    let kind = session.kinds.get(usize::from(b.kind))?;
                    let (dx, _) = self
                        .sprites
                        .as_ref()?
                        .borrow()
                        .occupant_offset(kind, slot)?;
                    let (x, _) = map.cell_to_px(f32::from(b.cell.0), f32::from(b.cell.1));
                    Some(x + f32::from(dx) / map.scale.max(1) as f32)
                });
                let Some(world_x) = window_x.or_else(|| {
                    let sim = &session.sim;
                    let (x, y) =
                        (sim.target_pos(host)).or_else(|| sim.leaper(host).map(|u| (u.x, u.y)))?;
                    Some(
                        map.cell_to_px(x.raw() as f32 / 256.0, y.raw() as f32 / 256.0)
                            .0,
                    )
                }) else {
                    return 0.0;
                };
                balance(world_x)
            };
            audio.update_spatial(session, &events, pan, |_, x, y| {
                let Some(map) = &self.map else { return 0.0 };
                balance(
                    map.cell_to_px(x.raw() as f32 / 256., y.raw() as f32 / 256.)
                        .0,
                )
            });
        }
        // Follow a conversion only while the original entity is selected.
        if self.selected.len() == 1 {
            for event in &events {
                let (id, source) = match event {
                    yr_sim::Event::Placed {
                        id,
                        vehicle_id: Some(source),
                        ..
                    } if session.building_selectable(*id)
                        && session.sim.buildings().iter().any(|b| {
                            b.id == *id
                                && b.owner == OWNER_PLAYER
                                && b.role == yr_sim::Role::ConstructionYard
                        }) =>
                    {
                        (*id, *source)
                    }
                    yr_sim::Event::Undeployed {
                        id,
                        yard_id: Some(source),
                        ..
                    } => (*id, *source),
                    _ => continue,
                };
                if self.selected.contains(&source) {
                    self.selected = [id].into();
                    self.groups.reset_selection_order();
                    break;
                }
            }
        }
        // A unit that changes sides also leaves the hands of the player.
        for event in &events {
            if let yr_sim::Event::MindControlled { victim: id, .. }
            | yr_sim::Event::MindReleased { id } = event
            {
                let (units, buildings) = (session.sim.units(), session.sim.buildings());
                let ours = (units.iter()).any(|u| u.id == *id && u.owner == OWNER_PLAYER)
                    || (buildings.iter()).any(|b| b.id == *id && b.owner == OWNER_PLAYER);
                if !ours {
                    self.selected.remove(id);
                }
            }
        }
        // So do planes on an airfield that is taken. Somebody who got into a
        // vehicle or a building is off the map, but still the player's.
        let (units, buildings) = (session.sim.units(), session.sim.buildings());
        for id in mine {
            if (units.iter()).any(|u| u.id == id && u.owner != OWNER_PLAYER)
                || (buildings.iter()).any(|b| b.id == id && b.owner != OWNER_PLAYER)
            {
                self.selected.remove(&id);
            }
        }
        self.groups.retain_owned(&session.sim);
        self.limboed.prune(session, &mut self.selected, |id| {
            session
                .sim
                .units()
                .iter()
                .any(|u| u.id == id && session.sight().unit(u))
                || session.sim.buildings().iter().any(|b| {
                    b.id == id
                        && b.hp > 0
                        && session.sight().building(b)
                        && (b.owner == OWNER_PLAYER
                            || !cmds.contains(&Command::Evacuate { building: b.id })
                            || !session.sim.occupants(b.id).is_empty())
                })
        });
        if self.placing.is_some_and(|slot| !session.slot_ready(slot)) {
            self.placing = None;
            self.order_feedback.clear();
        }
        if self
            .aiming_power
            .is_some_and(|p| !session.sim.power_ready(OWNER_PLAYER, p))
        {
            // The lab is gone or the charge is spent, so nothing is left to aim.
            self.aiming_power = None;
            self.order_feedback.clear();
        }
        if session.outcome != Outcome::Ongoing && !self.announced {
            self.announced = true;
            println!("OpenYR: match {}", self.match_title_text());
        }
        self.view.dirty = true;
    }

    fn blit(&mut self) {
        let Some(mut pixels) = self.pixels.take() else {
            return;
        };
        let (fw, fh) = (pixels.texture().width(), pixels.texture().height());
        self.draw_window_frame(pixels.frame_mut(), fw, fh, Instant::now());
        self.pixels = Some(pixels);
    }

    fn draw_window_frame(&mut self, frame: &mut [u8], fw: u32, fh: u32, now: Instant) {
        // A queued redraw can run after input caught up missed ticks but
        // before the next scheduled sample. Draw only the time already spent.
        if !self.order_elapsed.is_zero() {
            self.sample_match_motion();
            self.pan_before_queued_redraw();
            self.follow_camera((fw, fh));
        }
        let mut terrain = std::mem::take(&mut self.terrain_frame);
        self.draw_frame(frame, fw, fh, now, &mut terrain);
        self.terrain_frame = terrain;
        self.view.dirty = false;
    }

    fn prepared_boundaries(
        &self,
        map: &yr_render::RenderedMap,
        fog: bool,
    ) -> Vec<Option<PreparedBoundary>> {
        let (Some(_), Some(session), Some(coverage)) = (
            self.boundary_masks.as_ref(),
            self.session.as_ref(),
            map.terrain_coverage.as_ref(),
        ) else {
            return Vec::new();
        };
        if !session.blended_fog || session.sim.exploration_sight().is_none() {
            return Vec::new();
        }
        let mut edges: Vec<Option<PreparedBoundary>> = vec![None; coverage.cells().len() + 1];
        for (index, (&(x, y), &level)) in coverage.cells().iter().zip(coverage.levels()).enumerate()
        {
            let self_rank = knowledge_rank(
                session
                    .sim
                    .cell_knowledge(OWNER_PLAYER, x, y)
                    .unwrap_or(CellKnowledge::Unexplored),
                fog,
            );
            if self_rank == 2 {
                continue;
            }
            let at = |dx: i32, dy: i32| {
                let nx = i32::from(x) + dx;
                let ny = i32::from(y) + dy;
                let (Ok(nx), Ok(ny)) = (u16::try_from(nx), u16::try_from(ny)) else {
                    return 2;
                };
                knowledge_rank(
                    session
                        .sim
                        .cell_knowledge(OWNER_PLAYER, nx, ny)
                        .unwrap_or(CellKnowledge::Unexplored),
                    fog,
                )
            };
            let ortho = [at(0, -1), at(1, 0), at(0, 1), at(-1, 0)];
            let edge = yr_render::boundary_edge(
                self_rank,
                ortho,
                [at(-1, -1), at(1, -1), at(1, 1), at(-1, 1)],
            );
            // A clear tile can still meet the last row of a shroud mask.
            // Resolve both upper neighbours once, before sampling the viewport.
            let mut upper = [UpperMask::Own; 2];
            if self_rank == 0 && edge.is_none_or(|e| e.is_shroud_only()) {
                let slots = coverage.upper_ground_slots(index + 1);
                for side in 0..2 {
                    let slot = slots[side] as usize;
                    if slot == 0 {
                        continue;
                    }
                    let rank = [ortho[3], ortho[0]][side];
                    let neighbour = edges[slot].and_then(|p| p.edge);
                    upper[side] = match (rank, neighbour) {
                        (2, _) => UpperMask::Hidden,
                        (0, Some(e)) if e.is_shroud_only() => UpperMask::Edge(e),
                        (0, None) if edge.is_some() => UpperMask::Clear,
                        _ => UpperMask::Own,
                    };
                }
            }
            if edge.is_none() && upper == [UpperMask::Own; 2] {
                continue;
            }
            edges[index + 1] = Some(PreparedBoundary {
                edge,
                upper,
                cell: (x, y),
                level,
            });
        }
        edges
    }

    /// Draw the full window frame (map, markers, sidebar, rubber band)
    /// into an RGBA buffer; shared by the window and `--frame` dumps.
    fn compose(&self, frame: &mut [u8], fw: u32, fh: u32) {
        self.compose_at(frame, fw, fh, Instant::now());
    }

    fn compose_at(&self, frame: &mut [u8], fw: u32, fh: u32, now: Instant) {
        self.draw_frame(
            frame,
            fw,
            fh,
            now,
            &mut terrain_frame::TerrainFrame::default(),
        );
    }

    fn draw_frame(
        &self,
        frame: &mut [u8],
        fw: u32,
        fh: u32,
        now: Instant,
        terrain: &mut terrain_frame::TerrainFrame,
    ) {
        self.draw_frame_observed(
            frame,
            (fw, fh),
            now,
            terrain,
            #[cfg(test)]
            |_| {},
        );
    }

    fn draw_frame_observed(
        &self,
        frame: &mut [u8],
        (fw, fh): (u32, u32),
        now: Instant,
        terrain: &mut terrain_frame::TerrainFrame,
        #[cfg(test)] mut stage_done: impl FnMut(&'static str),
    ) {
        let loading = &self.menu.loading;
        if self.menu.page == yr_app::menu::Page::Loading && loading.battle {
            let preview = self.loading_preview.as_deref().or_else(|| {
                if loading.reuse_front_preview
                    && loading.map_name.eq_ignore_ascii_case(&self.map_name)
                {
                    self.front_preview.as_ref()
                } else {
                    None
                }
            });
            yr_app::loading::draw(
                frame,
                fw,
                fh,
                &self.loading_art,
                &self.menu,
                preview,
                self.cursor,
            );
            self.draw_cursor(frame, (fw, fh));
            return;
        }
        if self.menu.front || self.menu.page == yr_app::menu::Page::Score {
            yr_app::frontend::draw(
                frame,
                fw,
                fh,
                &self.front_art,
                yr_app::frontend::Scene {
                    state: &self.menu,
                    movie: self.movie.as_ref().and_then(|v| v.current.as_ref()),
                    preview: if self.menu.page == yr_app::menu::Page::ChooseMap {
                        self.chooser_preview
                            .as_ref()
                            .filter(|_| self.menu.maps.ready == Some(self.menu.maps.selected))
                    } else {
                        self.front_preview.as_ref()
                    },
                    phase: self.front_phase,
                    cursor: self.cursor,
                },
            );
            self.draw_cursor(frame, (fw, fh));
            return;
        }
        if self.menu.visible() {
            yr_app::menu::draw_for_session(
                frame,
                fw,
                fh,
                &self.menu_art,
                &self.menu,
                self.cursor,
                self.session.as_ref(),
            );
            self.draw_cursor(frame, (fw, fh));
            return;
        }
        let Some(map) = &self.map else {
            return;
        };
        // Copy the terrain frame through the viewport, then collect
        // entity markers (needs `map` borrowed while frame is mutably
        // borrowed, so gather screen positions first).
        struct Marker<'a> {
            object_id: u32,
            selected_unit: Option<&'a yr_sim::Unit>,
            footprint: yr_render::depth::Footprint,
            /// Window position of the ground shadow anchor.
            ax: f32,
            ay: f32,
            /// Window position of the lifted body anchor.
            body_ax: f32,
            body_ay: f32,
            /// Window position of the entity status centre (markers, bars).
            wx: f32,
            wy: f32,
            altitude: i32,
            docked_pad: Option<u32>,
            half_w: f32,
            fallback: Option<[u8; 4]>,
            /// Rules id + sim facing + owner, when art may exist.
            art: Option<(String, u8, u8)>,
            passenger: Option<&'a str>,
            empty_rack: bool,
            tilt: [i8; 2],
            shadow_tilt: [i8; 2],
            turret: Option<u8>,
            charge: Option<yr_render::sprites::ChargeReload>,
            animation: yr_render::sprites::InfantryAnimation,
            building: Option<yr_render::sprites::BuildingAnimation>,
            overlay: Option<Overlay>,
            death: Option<(u8, u64)>,
            /// How far a lost ship has gone down, in leptons.
            sunk: Option<u16>,
            map_remap: Option<[u8; 3]>,
        }
        impl<'m> Marker<'m> {
            fn unit_sprite<'a>(
                &self,
                bank: &'a mut yr_render::sprites::SpriteBank,
                id: &str,
                facing: u8,
                remap: [u8; 3],
                tick: u64,
            ) -> Option<yr_render::sprites::SpriteCanvas<'a>> {
                if let Some((sequence, age)) = self.death {
                    return bank
                        .get_infantry_death(id, sequence, facing, remap, age)
                        .map(Into::into);
                }
                // Use the same interpolated position as the ground anchor.
                let cell = (self.footprint.x as u16, self.footprint.y as u16);
                let unit = self.appearance(id);
                let pose = (facing, self.sunk.unwrap_or(0));
                bank.sinking_canvas(unit, pose, remap, self.animation, tick, Some(cell))
            }

            /// The body of a unit in the air does not hide its shadow.
            fn shadow_sprite<'a>(
                &self,
                bank: &'a mut yr_render::sprites::SpriteBank,
                id: &str,
                facing: u8,
                remap: [u8; 3],
                tick: u64,
            ) -> Option<yr_render::sprites::SpriteCanvas<'a>> {
                if self.death.is_some() || (self.body_ax, self.body_ay) == (self.ax, self.ay) {
                    return self.unit_sprite(bank, id, facing, remap, tick);
                }
                bank.shadow_canvas(self.appearance(id), facing, self.animation, tick)
            }

            fn appearance<'a>(&self, id: &'a str) -> yr_render::sprites::UnitAppearance<'a>
            where
                'm: 'a,
            {
                yr_render::sprites::UnitAppearance {
                    kind: id,
                    passenger: self.passenger,
                    empty_rack: self.empty_rack,
                    tilt: self.tilt,
                    shadow_tilt: self.shadow_tilt,
                    turret: self.turret,
                    charge: self.charge,
                }
            }
        }
        let shroud = terrain.draw(self, map, frame, (fw, fh));
        #[cfg(test)]
        stage_done("terrain");
        let k = self.view.zoom / map.scale.max(1) as f32;
        let tick = self.session.as_ref().map_or(0, |s| s.sim.tick());
        let mut shadowed = vec![false; (fw * fh) as usize];
        let mut markers: Vec<Marker> = Vec::new();
        let mut ramps = std::collections::BTreeMap::new();
        let mut building_status = Vec::new();
        let mut ranks = Vec::new();
        // Placement ghost: window centres of the footprint cells.
        let mut ghost: Vec<(f32, f32)> = Vec::new();
        let mut ghost_ok = false;
        let cell_half = 30.0 / map.scale.max(1) as f32 * self.view.zoom;
        let grid = self.session.as_ref().and_then(|s| s.sim.terrain());
        let zoom = self.view.zoom;
        let (cam_x, cam_y) = self.camera.projection(&self.view);
        let project = |cx: f32, cy: f32| {
            let (x, y) = yr_app::interaction::ground_point(map, grid, (cx, cy));
            (cam_x.project(x), cam_y.project(y))
        };
        // Round before applying each sprite's canvas offset. Keep
        // geometric centres precise until selection vertices are known.
        let sprite_anchor = |cx, cy| {
            let (x, y) = project(cx, cy);
            (sprite_pixel(x) as f32, sprite_pixel(y) as f32)
        };
        if let Some(session) = &self.session {
            let sim = &session.sim;
            if let Some(display) = sim.radiation_display() {
                let sites = sim.radiation_sites();
                if !sites.is_empty() {
                    yr_app::radiation::draw(
                        frame,
                        display,
                        &sites,
                        yr_app::radiation::View {
                            size: (fw, fh),
                            viewport_width: fw.saturating_sub(SIDEBAR_W),
                            cell_half,
                            map,
                            shroud,
                        },
                        project,
                        |cx, cy| session.sight().cell(cx, cy),
                    );
                }
            }
            let to_win = |cx, cy| {
                let (x, y) = project(cx, cy);
                (x as f32, y as f32)
            };
            // Remains sit under live objects and never enter the object hit map.
            if let Some(bank) = &self.sprites {
                let mut bank = bank.borrow_mut();
                for (kind, cell) in session.cleared_civilian_sites() {
                    let Some(sprite) = bank.map_rubble(kind, cell) else {
                        continue;
                    };
                    let (ax, ay) = sprite_anchor(f32::from(cell.0) + 0.5, f32::from(cell.1) + 0.5);
                    blit_sprite(
                        frame,
                        fw,
                        fh,
                        sprite,
                        ax,
                        ay,
                        k,
                        SpritePass::Shadow(&mut shadowed),
                    );
                    blit_sprite(frame, fw, fh, sprite, ax, ay, k, SpritePass::Body);
                }
            }
            let kind_id = |k: u16| session.kinds.get(usize::from(k)).cloned();
            if let Some((slot, (ox, oy), ok)) = self.placement_target() {
                ghost_ok = ok;
                if ok && session.is_wall_slot(slot) {
                    for (wx, wy) in session.wall_line_cells(slot, (ox, oy)) {
                        ghost.push(to_win(f32::from(wx) + 0.5, f32::from(wy) + 0.5));
                    }
                } else {
                    let (w, h) = session.buildables[slot].footprint().unwrap_or((1, 1));
                    for dy in 0..h {
                        for dx in 0..w {
                            let (cx, cy) = (f32::from(ox + dx) + 0.5, f32::from(oy + dy) + 0.5);
                            ghost.push(to_win(cx, cy));
                        }
                    }
                }
            }
            let building_animations = yr_app::animation::BuildingAnimations::for_session(session);
            let sight = session.sight();
            for b in sim.buildings() {
                let contact = sight.building(b);
                if !contact && !sight.neutral_exterior(b) {
                    continue;
                }
                let (bx, by) = b.centre();
                let (wx, wy) = to_win(bx.raw() as f32 / 256.0, by.raw() as f32 / 256.0);
                let half = ((f32::from(b.size.0) + f32::from(b.size.1)) * 15.0
                    / map.scale.max(1) as f32
                    * zoom)
                    .max(8.0);
                if contact && self.selected.contains(&b.id) {
                    let rally = b
                        .rally
                        .map(|(x, y)| to_win(f32::from(x) + 0.5, f32::from(y) + 0.5));
                    building_status.push((b, (wx, wy), rally));
                }
                if contact {
                    ranks.push((sim.building_rank(b), false, (wx, wy)));
                }
                // Static buildings still have live selection and status overlays.
                let kind = session.kinds.get(usize::from(b.kind));
                let structure = if b.owner == yr_sim::OWNER_NEUTRAL {
                    let Some(art) = kind
                        .and_then(|id| self.sprites.as_ref()?.borrow().map_structure(id, b.cell))
                    else {
                        continue;
                    };
                    Some(art)
                } else {
                    None
                };
                let (ax, ay) = sprite_anchor(f32::from(b.cell.0) + 0.5, f32::from(b.cell.1) + 0.5);
                let animation = if contact {
                    building_animations.get(b)
                } else {
                    let Some((mask, art)) = shroud.zip(structure) else {
                        continue;
                    };
                    if !terrain_frame::exposed_canvas(mask, (fw, fh), (ax, ay), art.idle_extent, k)
                    {
                        continue;
                    }
                    // Keep hidden damage, occupants and production out of the exterior.
                    yr_render::sprites::BuildingAnimation {
                        cell: Some(b.cell),
                        elapsed: tick,
                        powered: true,
                        ..Default::default()
                    }
                };
                let display_owner = animation.garrison_owner.unwrap_or(b.owner);
                markers.push(Marker {
                    object_id: if contact { b.id } else { 0 },
                    selected_unit: None,
                    footprint: yr_render::depth::Footprint {
                        x: f32::from(b.cell.0),
                        y: f32::from(b.cell.1),
                        w: f32::from(b.size.0),
                        h: f32::from(b.size.1),
                    },
                    ax,
                    ay,
                    body_ax: ax,
                    body_ay: ay,
                    wx,
                    wy,
                    altitude: 0,
                    docked_pad: None,
                    half_w: half,
                    fallback: contact
                        .then(|| selected_owner_col(self.session.as_ref(), display_owner)),
                    art: kind.cloned().map(|id| (id, 0, display_owner)),
                    passenger: None,
                    empty_rack: false,
                    tilt: [0; 2],
                    shadow_tilt: [0; 2],
                    turret: None,
                    charge: None,
                    animation: Default::default(),
                    building: Some(animation),
                    overlay: None,
                    death: None,
                    sunk: None,
                    map_remap: structure
                        .filter(|_| display_owner == yr_sim::OWNER_NEUTRAL)
                        .map(|s| s.color),
                });
            }
            let walls = (session.drawn_walls().into_iter())
                .map(|(cell, id, frame)| (cell, id, Overlay::Wall(frame)));
            let crates =
                (session.drawn_crates().into_iter()).map(|(cell, id)| (cell, id, Overlay::Crate));
            for (cell, id, overlay) in walls.chain(crates) {
                if !sight.cell(i32::from(cell.0), i32::from(cell.1)) {
                    continue;
                }
                let (cx, cy) = (f32::from(cell.0) + 0.5, f32::from(cell.1) + 0.5);
                let (wx, wy) = to_win(cx, cy);
                let (ax, ay) = sprite_anchor(cx, cy);
                markers.push(Marker {
                    object_id: 0,
                    selected_unit: None,
                    footprint: yr_render::depth::Footprint {
                        x: f32::from(cell.0),
                        y: f32::from(cell.1),
                        w: 1.0,
                        h: 1.0,
                    },
                    ax,
                    ay,
                    body_ax: ax,
                    body_ay: ay,
                    wx,
                    wy,
                    altitude: 0,
                    docked_pad: None,
                    half_w: (30.0 / map.scale.max(1) as f32 * zoom).max(8.0),
                    fallback: Some([140, 140, 140, 255]),
                    art: Some((id.to_owned(), 0, yr_sim::OWNER_NEUTRAL)),
                    passenger: None,
                    empty_rack: false,
                    tilt: [0; 2],
                    shadow_tilt: [0; 2],
                    turret: None,
                    charge: None,
                    animation: Default::default(),
                    building: None,
                    overlay: Some(overlay),
                    death: None,
                    sunk: None,
                    map_remap: None,
                });
            }
            for u in sim.units() {
                if !session.sight().unit(u) {
                    continue;
                }
                let map_house = session.map_unit_house(u);
                let map_unit = map_house.is_some()
                    && kind_id(u.kind).is_some_and(|kind| {
                        self.sprites
                            .as_ref()
                            .is_none_or(|bank| bank.borrow().supports_map_unit(&kind))
                    });
                if u.owner == yr_sim::OWNER_NEUTRAL
                    && if map_house.is_some() {
                        !map_unit
                    } else {
                        u.hp >= u.max_hp
                    }
                {
                    continue;
                }
                let (fx, fy) = session.animations.pose(u).0;
                let (facing, turret) = session.animations.drawn_headings(u);
                let falling = u.is_falling();
                let altitude = u.altitude();
                let draw_lift = session.drawn_altitude(u);
                let (ax, ay) = sprite_anchor(fx, fy);
                let (body_ax, body_ay) = if draw_lift > 0 {
                    let (x, y) = yr_app::interaction::air_point(map, grid, (fx, fy), draw_lift);
                    (
                        sprite_pixel(cam_x.project(x)) as f32,
                        sprite_pixel(cam_y.project(y)) as f32,
                    )
                } else {
                    (ax, ay)
                };
                // A vehicle on a repair dock stands inside the foundation.
                let dock = sim.docked_at(u.id).filter(|&host| {
                    let (x, y) = (u.x.to_int_floor(), u.y.to_int_floor());
                    sim.buildings().iter().any(|b| {
                        let (bx, by) = (i32::from(b.cell.0), i32::from(b.cell.1));
                        b.id == host
                            && (bx..bx + i32::from(b.size.0)).contains(&x)
                            && (by..by + i32::from(b.size.1)).contains(&y)
                    })
                });
                if let Some(host) = (u.rolling_out_of().or(dock)).or_else(|| sim.bunker_of(u.id)) {
                    // Only pair visible entities. A lost factory or bunker leaves
                    // the vehicle in ordinary world order.
                    if let Some(index) = markers
                        .iter()
                        .position(|m| m.object_id == host && m.building.is_some())
                    {
                        ramps.insert(markers.len(), index);
                    }
                }
                if !falling {
                    ranks.push((
                        sim.rank(u),
                        u.loco == yr_sim::terrain::Loco::Foot,
                        (body_ax, body_ay),
                    ));
                }
                let (tilt, shadow_tilt) = session.vehicle_tilts(u);
                markers.push(Marker {
                    object_id: if falling { 0 } else { u.id },
                    footprint: yr_render::depth::Footprint {
                        x: fx,
                        y: fy,
                        w: 0.0,
                        h: 0.0,
                    },
                    ax,
                    ay,
                    body_ax,
                    body_ay,
                    wx: body_ax,
                    wy: body_ay,
                    altitude,
                    docked_pad: u.docked_pad(),
                    half_w: (14.0 * zoom).max(5.0),
                    fallback: Some(selected_owner_col(self.session.as_ref(), u.owner)),
                    selected_unit: (!falling && self.selected.contains(&u.id)).then_some(u),
                    art: (u.owner != yr_sim::OWNER_NEUTRAL || map_unit)
                        .then(|| kind_id(u.kind).map(|k| (k, facing, u.owner)))
                        .flatten(),
                    passenger: sim
                        .passengers(u.id)
                        .first()
                        .and_then(|p| session.kinds.get(usize::from(p.kind)))
                        .map(String::as_str),
                    animation: session.animations.get(u.id),
                    empty_rack: sim.missile_rack_empty(u),
                    tilt,
                    shadow_tilt,
                    turret,
                    charge: sim
                        .unit_reload(u)
                        .map(|reload| yr_render::sprites::ChargeReload {
                            left: u.cooldown,
                            reload,
                        }),
                    building: None,
                    overlay: None,
                    death: None,
                    sunk: None,
                    map_remap: (u.owner == yr_sim::OWNER_NEUTRAL && map_unit)
                        .then(|| {
                            self.sprites
                                .as_ref()
                                .map(|bank| bank.borrow().house_color(map_house.unwrap()))
                        })
                        .flatten(),
                });
            }
            for death in &self.effects.deaths {
                if death.owner != yr_sim::OWNER_PLAYER && !session.sight().point(death.x, death.y) {
                    continue;
                }
                let (fx, fy) = (death.x.raw() as f32 / 256.0, death.y.raw() as f32 / 256.0);
                let (wx, wy) = sprite_anchor(fx, fy);
                markers.push(Marker {
                    object_id: 0,
                    footprint: yr_render::depth::Footprint {
                        x: fx,
                        y: fy,
                        w: 0.0,
                        h: 0.0,
                    },
                    ax: wx,
                    ay: wy,
                    body_ax: wx,
                    body_ay: wy,
                    wx,
                    wy,
                    altitude: 0,
                    docked_pad: None,
                    selected_unit: None,
                    half_w: 0.0,
                    fallback: None,
                    art: Some((death.kind.clone(), death.facing, death.owner)),
                    passenger: None,
                    empty_rack: false,
                    tilt: [0; 2],
                    shadow_tilt: [0; 2],
                    turret: None,
                    charge: None,
                    animation: Default::default(),
                    building: None,
                    overlay: None,
                    map_remap: None,
                    death: Some((death.sequence, tick.saturating_sub(death.born))),
                    sunk: None,
                });
            }
            for (wreck, sunk) in yr_app::sinking::wrecks(session) {
                let Some(kind) = kind_id(wreck.kind) else {
                    continue;
                };
                let (fx, fy) = (wreck.x.raw() as f32 / 256.0, wreck.y.raw() as f32 / 256.0);
                let (ax, ay) = sprite_anchor(fx, fy);
                markers.push(Marker {
                    object_id: 0,
                    footprint: yr_render::depth::Footprint {
                        x: fx,
                        y: fy,
                        w: 0.0,
                        h: 0.0,
                    },
                    ax,
                    ay,
                    body_ax: ax,
                    body_ay: ay,
                    wx: ax,
                    wy: ay,
                    altitude: 0,
                    docked_pad: None,
                    selected_unit: None,
                    half_w: 0.0,
                    fallback: None,
                    art: Some((kind, wreck.facing, wreck.owner)),
                    passenger: None,
                    empty_rack: false,
                    tilt: [0; 2],
                    shadow_tilt: [0; 2],
                    turret: wreck.turret,
                    charge: None,
                    animation: Default::default(),
                    building: None,
                    overlay: None,
                    map_remap: None,
                    death: None,
                    sunk: Some(sunk),
                });
            }
        }
        // Ground-position combat art shares entity depth instead of painting
        // through every foreground body. Equal-position shots follow entities;
        // trails precede projectile bodies, which precede other transients.
        #[derive(Clone, Copy)]
        enum WorldArt<'a> {
            Entity(usize),
            Projectile(&'a yr_app::animation::ProjectileFrame),
            Effect(&'a yr_app::effects::Effect),
            /// An animation that lasts as long as its cause.
            Mark(&'a yr_app::effects::Effect),
            Beam(&'a yr_app::effects::Beam),
            Trail(&'a yr_app::effects::Trail, (f32, f32)),
            Smoke(&'a yr_app::effects::DamageSmoke),
        }
        let waves = (self.session.as_ref())
            .map(|session| yr_app::effects::sonic_beams(&session.sim))
            .unwrap_or_default();
        let mut world: Vec<_> = markers
            .iter()
            .enumerate()
            .map(|(index, m)| (m.footprint, WorldArt::Entity(index)))
            .collect();
        let point = |x: Fix, y: Fix| yr_render::depth::Footprint {
            x: x.raw() as f32 / 256.0,
            y: y.raw() as f32 / 256.0,
            w: 0.0,
            h: 0.0,
        };
        let in_sight = |x, y| {
            self.session
                .as_ref()
                .is_none_or(|session| session.sight().point(x, y))
        };
        let (shots, trails) = self
            .session
            .as_ref()
            .map(Session::flight_layer)
            .unwrap_or_default();
        world.extend(
            trails
                .iter()
                .chain(shots.iter().filter_map(|shot| shot.tip.as_ref()))
                .filter(|trail| {
                    in_sight(trail.from.0, trail.from.1) && in_sight(trail.to.0, trail.to.1)
                })
                .map(|trail| {
                    let end = trail.display_end(self.session.as_ref());
                    // Preserve whole-lepton depth ties for existing segments.
                    // Only the live endpoint may lie between leptons.
                    let middle = |from: Fix, to: Fix, displayed: f32| {
                        if displayed == to.raw() as f32 / 256. {
                            ((i64::from(from.raw()) + i64::from(to.raw())) / 2) as f32 / 256.
                        } else {
                            (from.raw() as f32 / 256. + displayed) * 0.5
                        }
                    };
                    (
                        yr_render::depth::Footprint {
                            x: middle(trail.from.0, trail.to.0, end.0),
                            y: middle(trail.from.1, trail.to.1, end.1),
                            w: 0.,
                            h: 0.,
                        },
                        WorldArt::Trail(trail, end),
                    )
                }),
        );
        world.extend(shots.iter().map(|shot| {
            (
                point(shot.position.0, shot.position.1),
                WorldArt::Projectile(shot),
            )
        }));
        world.extend(
            self.effects
                .active
                .iter()
                .filter(|effect| tick >= effect.born && in_sight(effect.x, effect.y))
                .map(|effect| {
                    (
                        effect.foundation.map_or_else(
                            || {
                                let (x, y) = effect.display_position(self.session.as_ref());
                                yr_render::depth::Footprint { x, y, w: 0., h: 0. }
                            },
                            |foundation| yr_render::depth::Footprint {
                                x: f32::from(foundation.cell.0),
                                y: f32::from(foundation.cell.1),
                                w: f32::from(foundation.size.0),
                                h: f32::from(foundation.size.1),
                            },
                        ),
                        WorldArt::Effect(effect),
                    )
                }),
        );
        world.extend(
            self.effects
                .beams
                .iter()
                .filter(|beam| tick >= beam.born && beam.style.alive(tick - beam.born))
                .chain(&waves)
                .map(|beam| (beam.footprint(), WorldArt::Beam(beam))),
        );
        let (mind_lines, mind_marks) = (self.session.as_ref())
            .map(|session| {
                (
                    yr_app::mind::lines(session, &self.selected),
                    yr_app::mind::marks(session),
                )
            })
            .unwrap_or_default();
        world.extend(mind_marks.iter().map(|mark| {
            let footprint = mark.foundation.map_or_else(
                || point(mark.x, mark.y),
                |f| yr_render::depth::Footprint {
                    x: f32::from(f.cell.0),
                    y: f32::from(f.cell.1),
                    w: f32::from(f.size.0),
                    h: f32::from(f.size.1),
                },
            );
            (footprint, WorldArt::Mark(mark))
        }));
        world.extend(
            mind_lines
                .iter()
                .map(|line| (line.footprint(), WorldArt::Beam(line))),
        );
        world.extend(
            self.session
                .iter()
                .flat_map(|s| &s.particles.smoke)
                .filter(|p| in_sight(p.x, p.y))
                .map(|p| (point(p.x, p.y), WorldArt::Smoke(p))),
        );
        let mut order = yr_render::depth::painter_order(
            &world
                .iter()
                .map(|(footprint, _)| *footprint)
                .collect::<Vec<_>>(),
        );
        // The entity prefix of world has the same indices as markers.
        // Keep each departing vehicle next to its factory in painter order.
        for (&vehicle, &factory) in &ramps {
            let pos = order.iter().position(|&i| i == vehicle).unwrap();
            order.remove(pos);
            let pos = order.iter().position(|&i| i == factory).unwrap();
            order.insert(pos + 1, vehicle);
        }
        // Keep docked aircraft painted over their pad building, in their existing depth order.
        let mut docked_by_pad: std::collections::BTreeMap<usize, Vec<usize>> =
            std::collections::BTreeMap::new();
        for &index in &order {
            if let WorldArt::Entity(mi) = world[index].1 {
                if let Some(pad_id) = markers[mi].docked_pad {
                    if let Some(pad_idx) = markers
                        .iter()
                        .position(|m| m.object_id == pad_id && m.building.is_some())
                    {
                        docked_by_pad.entry(pad_idx).or_default().push(index);
                    }
                }
            }
        }
        for (pad_idx, planes) in docked_by_pad {
            order.retain(|i| !planes.contains(i));
            if let Some(pos) = order.iter().position(|&i| i == pad_idx) {
                for (offset, plane) in planes.into_iter().enumerate() {
                    order.insert(pos + 1 + offset, plane);
                }
            }
        }
        // Paint airborne aircraft and sky-level combat art after ground objects,
        // ordered by altitude then diagonal depth.
        let lepton = yr_render::lift(1);
        let airborne_rank = |art: WorldArt<'_>| -> i32 {
            match art {
                WorldArt::Entity(mi) => markers[mi].altitude,
                WorldArt::Effect(e) if e.window.is_none() && e.offset.1 <= -30.0 => {
                    (-e.offset.1 / lepton) as i32 + 1
                }
                WorldArt::Projectile(sh) if sh.offset.1 <= -30.0 => {
                    (-sh.offset.1 / lepton) as i32 + 1
                }
                WorldArt::Trail(t, _) if t.offsets[0].1 <= -30.0 || t.offsets[1].1 <= -30.0 => {
                    (-t.offsets[0].1.min(t.offsets[1].1) / lepton) as i32 + 1
                }
                WorldArt::Beam(b) if b.from_offset.1 <= -30.0 || b.to_offset.1 <= -30.0 => {
                    (-b.from_offset.1.min(b.to_offset.1) / lepton) as i32 + 1
                }
                _ => 0,
            }
        };
        let mut airborne: Vec<usize> = order
            .iter()
            .copied()
            .filter(|&i| airborne_rank(world[i].1) > 0)
            .collect();
        if !airborne.is_empty() {
            order.retain(|i| !airborne.contains(i));
            airborne.sort_by_key(|&i| airborne_rank(world[i].1));
            order.extend(airborne);
        }
        let mut bank = self.sprites.as_ref().map(|b| b.borrow_mut());
        let marker_remap = |bank: &yr_render::sprites::SpriteBank, m: &Marker, owner| {
            if let Some(color) = m.map_remap {
                return color;
            }
            owner_remap(bank, owner, self.session.as_ref())
        };
        // Bibs belong to the ground, below every unit and building body.
        for m in &markers {
            if let (Some((id, _, owner)), Some(animation), Some(bank)) =
                (&m.art, m.building, bank.as_mut())
            {
                let remap = marker_remap(bank, m, *owner);
                if let Some(bib) = bank.get_building(id, remap, animation).and_then(|b| b.bib) {
                    blit_sprite(frame, fw, fh, bib, m.ax, m.ay, k, SpritePass::Body);
                }
            }
        }
        // Union the shadow masks on the ground before drawing bodies.
        // Overlapping base/overlay shadows darken a pixel only once.
        for m in &markers {
            // Generic death sheets contain effect pixels, not unit shadows.
            if m.death.is_some_and(|(sequence, _)| sequence > 2) {
                continue;
            }
            if let (Some((id, facing, owner)), Some(bank)) = (&m.art, bank.as_mut()) {
                let remap = marker_remap(bank, m, *owner);
                if let Some(overlay) = m.overlay {
                    let cell = (m.footprint.x as u16, m.footprint.y as u16);
                    if let Some(sprite) = overlay.sprite(bank, id, cell) {
                        blit_sprite(
                            frame,
                            fw,
                            fh,
                            sprite,
                            m.ax,
                            m.ay,
                            k,
                            SpritePass::Shadow(&mut shadowed),
                        );
                    }
                } else if let Some(animation) = m.building {
                    if let Some(building) = bank.get_building(id, remap, animation) {
                        for layer in building.bib.into_iter().chain(
                            building
                                .layers
                                .into_iter()
                                .enumerate()
                                .filter_map(|(i, l)| {
                                    (building.turret_index != Some(i)).then_some(l)
                                }),
                        ) {
                            blit_sprite(
                                frame,
                                fw,
                                fh,
                                layer,
                                m.ax,
                                m.ay,
                                k,
                                SpritePass::Shadow(&mut shadowed),
                            );
                        }
                    }
                } else if let Some(sprite) = m.shadow_sprite(bank, id, *facing, remap, tick) {
                    blit_sprite(
                        frame,
                        fw,
                        fh,
                        sprite,
                        m.ax,
                        m.ay,
                        k,
                        SpritePass::Shadow(&mut shadowed),
                    );
                }
            }
        }
        let mut hits = self.object_hits.borrow_mut();
        let ids = hits.begin((fw, fh), (cam_x, cam_y));
        for &index in &order {
            let (footprint, art) = world[index];
            let WorldArt::Entity(index) = art else {
                if let WorldArt::Beam(beam) = art {
                    let house_color =
                        beam_house_color(beam.owner, bank.as_deref(), self.session.as_ref());
                    yr_app::beams::draw(
                        frame,
                        beam,
                        tick,
                        yr_app::beams::View {
                            size: (fw, fh),
                            viewport_width: fw.saturating_sub(SIDEBAR_W),
                            map,
                            zoom,
                            house_color,
                        },
                        project,
                        |cx, cy| self.session.as_ref().is_none_or(|s| s.sight().cell(cx, cy)),
                    );
                    continue;
                }
                if let WorldArt::Trail(trail, end) = art {
                    yr_app::trails::draw(
                        frame,
                        trail,
                        end,
                        tick,
                        yr_app::trails::View {
                            size: (fw, fh),
                            viewport_width: fw.saturating_sub(SIDEBAR_W),
                            map,
                            zoom,
                        },
                        project,
                    );
                    continue;
                }
                if let Some(bank) = bank.as_mut() {
                    let (sprite, position, rise, (dx, dy)) = match art {
                        WorldArt::Projectile(shot) => {
                            let Some((sprite, tip)) = bank.get_projectile_posed_at(
                                shot.source,
                                shot.motion,
                                shot.pitch,
                                tick,
                            ) else {
                                continue;
                            };
                            let offset = (
                                shot.offset.0 - tip[0] * shot.nose_fraction,
                                shot.offset.1 - tip[1] * shot.nose_fraction,
                            );
                            (Some(sprite), (footprint.x, footprint.y), 0.0, offset)
                        }
                        WorldArt::Effect(effect) => (
                            if effect.window.is_some() {
                                bank.get_window_effect(
                                    &effect.name,
                                    tick.saturating_sub(effect.born),
                                )
                            } else {
                                bank.get_effect(&effect.name, tick.saturating_sub(effect.born))
                            },
                            match (effect.window, effect.foundation) {
                                (Some(_), Some(base)) => {
                                    (f32::from(base.cell.0), f32::from(base.cell.1))
                                }
                                (_, None) => (footprint.x, footprint.y),
                                _ => (effect.x.raw() as f32 / 256.0, effect.y.raw() as f32 / 256.0),
                            },
                            0.0,
                            effect
                                .window
                                .map_or(effect.offset, |(x, y)| (f32::from(x), f32::from(y))),
                        ),
                        WorldArt::Mark(mark) => (
                            bank.get_lasting_effect(&mark.name, tick.saturating_sub(mark.born)),
                            (mark.x.raw() as f32 / 256.0, mark.y.raw() as f32 / 256.0),
                            0.0,
                            mark.offset,
                        ),
                        WorldArt::Smoke(p) => (
                            bank.get_damage_smoke(&p.particle, tick.saturating_sub(p.born)),
                            (p.x.raw() as f32 / 256.0, p.y.raw() as f32 / 256.0),
                            // Native presentation policy, pending original offsets/drift.
                            (8.0 + tick.saturating_sub(p.born).min(240) as f32) * k,
                            (0., 0.),
                        ),
                        WorldArt::Entity(_) | WorldArt::Trail(..) | WorldArt::Beam(_) => {
                            unreachable!()
                        }
                    };
                    if let Some(sprite) = sprite {
                        let window = match art {
                            WorldArt::Effect(e) => e.window,
                            _ => None,
                        };
                        let (ax, ay) = if matches!(art, WorldArt::Effect(e)
                            if e.impact_target.is_some() && e.foundation.is_none())
                        {
                            sprite_anchor(position.0, position.1)
                        } else {
                            let (x, y) = project(position.0, position.1);
                            (x as f32, y as f32)
                        };
                        blit_sprite(
                            frame,
                            fw,
                            fh,
                            sprite,
                            ax + dx * k,
                            ay - rise + dy * k,
                            k,
                            SpritePass::Effect(
                                map.lighting.as_deref().filter(|_| window.is_none()),
                            ),
                        );
                    }
                }
                continue;
            };
            let m = &markers[index];
            let curtain = |id| {
                self.session
                    .as_ref()
                    .filter(|s| s.sim.curtain_ticks(id) > 0)
                    .map(|s| s.curtain_color.unwrap_or_default())
            };
            let drawn = match (&m.art, bank.as_mut()) {
                (Some((id, facing, owner)), Some(bank)) => {
                    let remap = marker_remap(bank, m, *owner);
                    if let Some(overlay) = m.overlay {
                        let cell = (m.footprint.x as u16, m.footprint.y as u16);
                        if let Some(sprite) = overlay.sprite(bank, id, cell) {
                            blit_sprite(
                                frame,
                                fw,
                                fh,
                                sprite,
                                m.ax,
                                m.ay,
                                k,
                                SpritePass::Object(ids, 0, None),
                            );
                            true
                        } else {
                            false
                        }
                    } else if let Some(animation) = m.building {
                        let open = ramps.values().any(|&host| host == index);
                        if let Some(building) =
                            bank.get_building_with_ramp(id, remap, animation, open)
                        {
                            for (i, layer) in building.layers.into_iter().enumerate() {
                                let canvas = if building.turret_index == Some(i) {
                                    yr_render::sprites::SpriteCanvas::Projected(layer)
                                } else {
                                    yr_render::sprites::SpriteCanvas::Sheet(layer)
                                };
                                blit_sprite(
                                    frame,
                                    fw,
                                    fh,
                                    canvas,
                                    m.ax,
                                    m.ay,
                                    k,
                                    SpritePass::Object(ids, m.object_id, curtain(m.object_id)),
                                );
                            }
                            true
                        } else {
                            false
                        }
                    } else {
                        let sprite = m.unit_sprite(bank, id, *facing, remap, tick);
                        if let Some(s) = sprite {
                            let down = (self.session.as_ref())
                                .is_some_and(|s| s.sim.submerged(m.object_id));
                            let offline = (self.session.as_ref())
                                .is_some_and(|s| s.sim.is_deactivated(m.object_id));
                            let pass = if m.death.is_some_and(|(sequence, _)| sequence > 2) {
                                SpritePass::Effect(map.lighting.as_deref())
                            } else if down {
                                SpritePass::Faint(ids, m.object_id)
                            } else {
                                // Live units claim their pixels. Death poses clear them.
                                let tint =
                                    curtain(m.object_id).or_else(|| offline.then_some([0; 3]));
                                SpritePass::Object(ids, m.object_id, tint)
                            };
                            blit_sprite(frame, fw, fh, s, m.body_ax, m.body_ay, k, pass);
                            true
                        } else {
                            false
                        }
                    }
                }
                _ => false,
            };
            if let Some(mut col) = m.fallback.filter(|_| !drawn) {
                if let Some(light) = map.lighting.as_deref() {
                    light.apply(&mut col);
                }
                draw_diamond(frame, (fw, fh), (m.wx, m.wy), m.half_w, col, Some(ids));
            }
            // Paint the arch or the arm over the hull. Reclaim exactly
            // the same pixels for picking, including transparent gaps.
            if let Some(&factory) = ramps.get(&index) {
                let host = &markers[factory];
                if let (Some((id, _, owner)), Some(animation), Some(bank)) =
                    (&host.art, host.building, bank.as_mut())
                {
                    let remap = marker_remap(bank, host, *owner);
                    if let Some(building) = bank.get_building_with_ramp(id, remap, animation, true)
                    {
                        if let Some(start) = building.roof_start {
                            for (i, &layer) in building.layers[start..].iter().enumerate() {
                                let canvas = if building.turret_index == Some(start + i) {
                                    yr_render::sprites::SpriteCanvas::Projected(layer)
                                } else {
                                    yr_render::sprites::SpriteCanvas::Sheet(layer)
                                };
                                blit_sprite(
                                    frame,
                                    fw,
                                    fh,
                                    canvas,
                                    host.ax,
                                    host.ay,
                                    k,
                                    SpritePass::Object(
                                        ids,
                                        host.object_id,
                                        curtain(host.object_id),
                                    ),
                                );
                            }
                        }
                    }
                }
            }
        }
        #[cfg(test)]
        stage_done("objects");
        terrain.apply_shroud(frame, ids);
        drop(hits);
        drop(bank);
        #[cfg(test)]
        stage_done("shroud");
        for m in &markers {
            if let Some(u) = m.selected_unit {
                self.draw_mobile_status(frame, (fw, fh), u, (m.wx, m.wy));
            }
        }
        if let Some(session) = &self.session {
            for (rank, infantry, centre) in ranks {
                session.draw_rank(frame, (fw, fh), rank, infantry, centre, k);
            }
            for (b, pos, rally) in building_status {
                if let Some(range) = session.building_range_indicator(b) {
                    range_indicator::draw(frame, (fw, fh), pos, k, range, tick);
                }
                if let Some(end) = rally {
                    order_feedback::draw_rally_line(frame, (fw, fh), pos, end, tick);
                }
                session.draw_building_status(frame, (fw, fh), b, pos, k, true);
            }
            if let Some(art) = &session.bomb_art {
                for icon in yr_app::bombs::icons(session) {
                    let Some(contact) = session.sight().contact(icon.carrier) else {
                        continue;
                    };
                    let point = contact.displayed_position(&session.animations);
                    let altitude = match contact {
                        yr_app::visibility::Contact::Unit(u) => session.drawn_altitude(u),
                        yr_app::visibility::Contact::Building(_) => 0,
                    };
                    let at =
                        yr_app::interaction::air_point(map, session.sim.terrain(), point, altitude);
                    let (x, y) = self.camera.screen_point(&self.view, at);
                    art.draw(frame, (fw, fh), icon.frame, (x, y - 15.0 * k), k);
                }
            }
        }
        self.draw_psychic_orders(frame, (fw, fh), tick);
        let tint = if ghost_ok { GHOST_OK } else { GHOST_BAD };
        for &(gx, gy) in &ghost {
            blend_diamond(frame, fw, fh, gx, gy, cell_half - 1.0, tint);
            draw_diamond_outline(
                frame,
                fw,
                fh,
                gx,
                gy,
                cell_half,
                [tint[0], tint[1], tint[2], 255],
            );
        }
        self.draw_order_marker(frame, (fw, fh), now);
        self.draw_attack_targets(frame, (fw, fh));
        self.draw_hover_target(frame, (fw, fh));
        if let Some(session) = &self.session {
            sidebar::draw(frame, fw, fh, session, self.sidebar_view, self.placing);
            sidebar::draw_controls(frame, fw, fh, session, self.service_mode);
            if let Some(power) = self.aiming_power {
                sidebar::draw_power_target(power, frame, fw, fh, session, self.sidebar_view);
            }
            if fw > SIDEBAR_W && fh > 0 {
                let corners = [
                    map.px_to_cell(self.view.cam_x, self.view.cam_y),
                    map.px_to_cell(
                        self.view.cam_x + (fw - SIDEBAR_W) as f32 / self.view.zoom,
                        self.view.cam_y + fh as f32 / self.view.zoom,
                    ),
                ];
                session.radar.draw_viewport(frame, fw, fh, corners);
            }
            if self.menu.settings.tooltips {
                sidebar::draw_tooltip(frame, fw, fh, session, self.sidebar_view, self.cursor);
            }
            if let Some(message) = self
                .order_feedback
                .message(now)
                .or_else(|| self.groups.message(now))
            {
                yr_app::interaction::draw_feedback(frame, fw, fh, session, message);
            }
        }
        // Box-select rubber band.
        if let (Some(a), false) = (self.left_down, self.right_panning) {
            if selection_box::exceeds_threshold(a, self.cursor) {
                if let Some(bounds) = selection_box::Bounds::new(a, self.cursor, (fw, fh)) {
                    bounds.draw(frame, fw, fh, SELECT_COL);
                }
            }
        }
        self.draw_cursor(frame, (fw, fh));
        #[cfg(test)]
        stage_done("overlays");
    }

    fn draw_psychic_orders(&self, frame: &mut [u8], size: (u32, u32), tick: u64) {
        let (Some(map), Some(session)) = (&self.map, &self.session) else {
            return;
        };
        let sight = session.sight();
        for (unit, target) in session.sim.psychic_orders(yr_sim::OWNER_PLAYER) {
            let from = if sight.unit(unit) {
                session.animations.pose(unit).0
            } else {
                (unit.x.raw() as f32 / 256.0, unit.y.raw() as f32 / 256.0)
            };
            let to = (target.0.raw() as f32 / 256.0, target.1.raw() as f32 / 256.0);
            let from = self.camera.screen_point(
                &self.view,
                yr_app::interaction::air_point(
                    map,
                    session.sim.terrain(),
                    from,
                    session.drawn_altitude(unit),
                ),
            );
            let to = self.camera.screen_point(
                &self.view,
                yr_app::interaction::ground_point(map, session.sim.terrain(), to),
            );
            let rgb = session
                .owner_colors
                .get(usize::from(unit.owner))
                .copied()
                .unwrap_or(session.owner_colors[usize::from(yr_sim::OWNER_NEUTRAL)]);
            order_feedback::draw_dashed_line(
                frame,
                size,
                from,
                to,
                tick,
                [rgb[0], rgb[1], rgb[2], 255],
            );
        }
    }
}

/// What lies on a cell beside the ground.
#[derive(Clone, Copy)]
enum Overlay {
    Wall(usize),
    Crate,
}

impl Overlay {
    fn sprite<'a>(
        self,
        bank: &'a mut yr_render::sprites::SpriteBank,
        id: &str,
        cell: (u16, u16),
    ) -> Option<&'a yr_render::sprites::Sprite> {
        match self {
            Overlay::Wall(frame) => bank.wall_sprite(id, frame, cell),
            Overlay::Crate => bank.crate_sprite(id, cell),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UpperMask {
    Own,
    Clear,
    Hidden,
    Edge(yr_render::BoundaryEdge),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PreparedBoundary {
    edge: Option<yr_render::BoundaryEdge>,
    upper: [UpperMask; 2],
    cell: (u16, u16),
    level: u8,
}

/// The cell the player may aim the power at from this ground point.
fn power_site(session: &Session, power: yr_sim::Power, ground: (f32, f32)) -> Option<(u16, u16)> {
    let cell = (
        u16::try_from(ground.0.floor() as i32).ok()?,
        u16::try_from(ground.1.floor() as i32).ok()?,
    );
    session
        .sim
        .power_target(yr_sim::OWNER_PLAYER, power, cell)
        .then_some(cell)
}

fn knowledge_rank(knowledge: CellKnowledge, fog: bool) -> u8 {
    match knowledge {
        CellKnowledge::Unexplored => 2,
        CellKnowledge::Explored if fog => 1,
        CellKnowledge::Visible | CellKnowledge::Explored => 0,
    }
}

fn selected_owner_col(session: Option<&Session>, owner: u8) -> [u8; 4] {
    session
        .and_then(|s| s.owner_colors.get(usize::from(owner)))
        .map_or_else(|| owner_col(owner), |c| [c[0], c[1], c[2], 255])
}

fn owner_col(owner: u8) -> [u8; 4] {
    match owner {
        yr_sim::OWNER_PLAYER => PLAYER_COL,
        yr_sim::OWNER_ENEMY => ENEMY_COL,
        _ => NEUTRAL_COL,
    }
}

/// Selected house colors for live participants, with neutral artwork fallback.
fn owner_remap(
    bank: &yr_render::sprites::SpriteBank,
    owner: u8,
    session: Option<&Session>,
) -> [u8; 3] {
    match owner {
        yr_sim::OWNER_PLAYER => {
            session.map_or_else(|| bank.house_color("Americans"), |s| s.owner_colors[0])
        }
        yr_sim::OWNER_ENEMY => {
            session.map_or_else(|| bank.house_color("Russians"), |s| s.owner_colors[1])
        }
        yr_app::match_config::SECOND_COMPUTER => session.map_or_else(
            || bank.house_color(""),
            |s| s.owner_colors[usize::from(owner)],
        ),
        _ => bank.house_color(""),
    }
}

fn beam_house_color(
    owner: u8,
    bank: Option<&yr_render::sprites::SpriteBank>,
    session: Option<&Session>,
) -> [u8; 3] {
    if let Some(bank) = bank {
        return owner_remap(bank, owner, session);
    }
    session
        .and_then(|s| s.owner_colors.get(usize::from(owner)).copied())
        .unwrap_or([170; 3])
}

enum SpritePass<'a> {
    /// A boat under water that its viewer can see. It claims its pixels
    /// like any object and lets the water show through.
    Faint(&'a mut [u32], u32),
    Body,
    Object(&'a mut [u32], u32, Option<[u8; 3]>),
    Effect(Option<&'a yr_render::MapLighting>),
    Shadow(&'a mut [bool]),
}

/// Half pixels go right or down, even just outside the viewport. Rounding
/// away from zero would turn a pan from -0.5 to 0.5 into a two-pixel jump.
fn sprite_pixel(position: f64) -> f64 {
    (position + 0.5).floor()
}

/// Visible offsets within a scaled sprite, retaining its sampling origin.
fn clipped_sprite_axis(origin: i32, extent: i32, limit: u32) -> std::ops::Range<i64> {
    let origin = i64::from(origin);
    0.max(-origin)..i64::from(extent).min(i64::from(limit) - origin)
}

/// Sample a fixed canvas from its rounded top left corner.
fn sheet_axis(
    anchor: f32,
    offset: i32,
    size: u32,
    scale: f32,
    limit: u32,
) -> impl Iterator<Item = (u32, u32)> + Clone {
    let origin = sprite_pixel(f64::from(anchor) - f64::from(offset as f32 * scale)) as i32;
    let extent = (size as f32 * scale).ceil() as i32;
    clipped_sprite_axis(origin, extent, limit).filter_map(move |d| {
        let src = ((d as f32 + 0.5) / scale) as u32;
        (src < size).then_some(((i64::from(origin) + d) as u32, src))
    })
}

/// Projected bounds change as a model turns. Round each pixel boundary
/// relative to the same ground point, with ties towards increasing coordinates.
fn projected_axis(
    anchor: f32,
    offset: i32,
    size: u32,
    scale: f32,
    limit: u32,
) -> impl Iterator<Item = (u32, u32)> + Clone {
    let pivot = sprite_pixel(f64::from(anchor));
    let offset = f64::from(offset);
    let scale = f64::from(scale);
    let edge = |i: u32| {
        let screen = pivot + sprite_pixel((f64::from(i) - offset) * scale);
        (screen as u32).min(limit)
    };
    (edge(0)..edge(size)).filter_map(move |dst| {
        // Invert the half-open spans between consecutive rounded edges.
        let distance = (f64::from(dst) - pivot + 0.5) / scale;
        let src = offset + distance.ceil() - 1.;
        (src >= 0. && src < f64::from(size)).then_some((dst, src as u32))
    })
}

/// Nearest-neighbour blit with `k` window pixels per sprite pixel.
/// Shadows halve the ground once, using the shared coverage mask.
#[allow(clippy::too_many_arguments)]
fn blit_sprite<'a>(
    frame: &mut [u8],
    fw: u32,
    fh: u32,
    canvas: impl Into<yr_render::sprites::SpriteCanvas<'a>>,
    ax: f32,
    ay: f32,
    k: f32,
    pass: SpritePass<'_>,
) {
    use yr_render::sprites::SpriteCanvas;
    if k <= 0.0 || !k.is_finite() || !ax.is_finite() || !ay.is_finite() {
        return;
    }
    match canvas.into() {
        SpriteCanvas::Projected(s) if k.fract() != 0. => blit_samples(
            frame,
            fw,
            s,
            projected_axis(ax, s.ax, s.w, k, fw),
            projected_axis(ay, s.ay, s.h, k, fh),
            pass,
        ),
        SpriteCanvas::Sheet(s) | SpriteCanvas::Projected(s) => blit_samples(
            frame,
            fw,
            s,
            sheet_axis(ax, s.ax, s.w, k, fw),
            sheet_axis(ay, s.ay, s.h, k, fh),
            pass,
        ),
    }
}

fn blit_samples(
    frame: &mut [u8],
    fw: u32,
    s: &yr_render::sprites::Sprite,
    xs: impl Iterator<Item = (u32, u32)>,
    ys: impl Iterator<Item = (u32, u32)>,
    mut pass: SpritePass<'_>,
) {
    let mut rows = ys.peekable();
    if rows.peek().is_none() {
        return;
    }
    // Scaling and clipping produce the same source columns on every row.
    let mut columns = Vec::with_capacity(xs.size_hint().1.unwrap_or(0).min(fw as usize));
    columns.extend(xs);
    if columns.is_empty() {
        return;
    }
    let source = s.rgba.as_chunks::<4>().0;
    let pixels = frame.as_chunks_mut::<4>().0;
    for (py, sy) in rows {
        for &(px, sx) in &columns {
            let mut src = source[(sy * s.w + sx) as usize];
            let dst = (py * fw + px) as usize;
            let mut alpha = src[3];
            if let SpritePass::Faint(ids, id) = &mut pass {
                if alpha != 0 && alpha != yr_render::sprites::SHADOW_ALPHA {
                    ids[dst] = *id;
                    alpha = (alpha / 2).max(yr_render::sprites::SHADOW_ALPHA + 1);
                    src[3] = alpha;
                }
            }
            if let SpritePass::Object(ids, id, tint) = &mut pass {
                if alpha != 0 && alpha != yr_render::sprites::SHADOW_ALPHA {
                    ids[dst] = *id;
                    if let Some(color) = *tint {
                        // The installed curtain selects no additive colour.
                        // Darken the body first so even that setting remains visible.
                        for i in 0..3 {
                            src[i] = (src[i] / 2).saturating_add(color[i]);
                        }
                    }
                }
            }
            match (alpha, &mut pass) {
                (yr_render::sprites::SHADOW_ALPHA, SpritePass::Shadow(mask)) => {
                    if !mask[dst] {
                        for c in &mut pixels[dst][..3] {
                            *c /= 2;
                        }
                        mask[dst] = true;
                    }
                }
                (255, SpritePass::Body | SpritePass::Object(..) | SpritePass::Faint(..)) => {
                    pixels[dst] = src;
                }
                (alpha, SpritePass::Body | SpritePass::Object(..) | SpritePass::Faint(..))
                    if alpha > 0 && alpha != yr_render::sprites::SHADOW_ALPHA =>
                {
                    let alpha = u32::from(alpha);
                    let da = u32::from(pixels[dst][3]);
                    let weight = alpha * 255 + da * (255 - alpha);
                    for c in 0..3 {
                        pixels[dst][c] = ((u32::from(src[c]) * alpha * 255
                            + u32::from(pixels[dst][c]) * da * (255 - alpha)
                            + weight / 2)
                            / weight) as u8;
                    }
                    pixels[dst][3] = ((weight + 127) / 255) as u8;
                }
                (alpha, SpritePass::Effect(light)) if alpha > 0 => {
                    let mut color = src;
                    if let Some(light) = light {
                        light.apply(&mut color);
                    }
                    for c in 0..3 {
                        pixels[dst][c] = ((u32::from(color[c]) * u32::from(alpha)
                            + u32::from(pixels[dst][c]) * u32::from(255 - alpha))
                            / 255) as u8;
                    }
                }
                _ => {}
            }
        }
    }
}

fn hp_frac(hp: i64, max: i64) -> f32 {
    if max <= 0 {
        0.0
    } else {
        (hp as f32 / max as f32).clamp(0.0, 1.0)
    }
}

fn set_px(frame: &mut [u8], fw: u32, fh: u32, x: i32, y: i32, col: [u8; 4]) {
    if x >= 0 && y >= 0 && (x as u32) < fw && (y as u32) < fh {
        let at = ((y as u32 * fw + x as u32) * 4) as usize;
        frame[at..at + 4].copy_from_slice(&col);
    }
}

fn draw_diamond(
    frame: &mut [u8],
    (fw, fh): (u32, u32),
    (cx, cy): (f32, f32),
    half_w: f32,
    col: [u8; 4],
    mut hits: Option<&mut [u32]>,
) {
    let half_h = (half_w * 0.5).max(1.0);
    for dy in -(half_h as i32)..=(half_h as i32) {
        // Width shrinks linearly to the diamond points.
        let w = (half_w - (dy as f32).abs() * half_w / half_h).max(0.0);
        for dx in -(w as i32)..=(w as i32) {
            let (x, y) = (cx as i32 + dx, cy as i32 + dy);
            set_px(frame, fw, fh, x, y, col);
            if let Some(ids) = hits.as_deref_mut() {
                if (x as u32) < fw && (y as u32) < fh {
                    ids[y as usize * fw as usize + x as usize] = 0;
                }
            }
        }
    }
}

/// Fill a cell diamond, blending `col` (alpha = weight) over the frame.
fn blend_diamond(frame: &mut [u8], fw: u32, fh: u32, cx: f32, cy: f32, half_w: f32, col: [u8; 4]) {
    let half_h = (half_w * 0.5).max(1.0);
    let a = u32::from(col[3]);
    for dy in -(half_h as i32)..=(half_h as i32) {
        let w = (half_w - (dy as f32).abs() * half_w / half_h).max(0.0);
        for dx in -(w as i32)..=(w as i32) {
            let (x, y) = (cx as i32 + dx, cy as i32 + dy);
            if x < 0 || y < 0 || x as u32 >= fw || y as u32 >= fh {
                continue;
            }
            let at = ((y as u32 * fw + x as u32) * 4) as usize;
            for c in 0..3 {
                let v = u32::from(frame[at + c]) * (255 - a) + u32::from(col[c]) * a;
                frame[at + c] = (v / 255) as u8;
            }
        }
    }
}

fn draw_diamond_outline(
    frame: &mut [u8],
    fw: u32,
    fh: u32,
    cx: f32,
    cy: f32,
    half_w: f32,
    col: [u8; 4],
) {
    let half_h = half_w * 0.5;
    for dy in -half_h as i32..=half_h as i32 {
        let w = (half_w - (dy as f32).abs() * half_w / half_h.max(1.0)).max(0.0);
        set_px(frame, fw, fh, cx as i32 - w as i32, cy as i32 + dy, col);
        set_px(frame, fw, fh, cx as i32 + w as i32, cy as i32 + dy, col);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(format!("OpenYR: {}", self.map_name))
            .with_inner_size(LogicalSize::new(WIN_W, WIN_H))
            .with_min_inner_size(LogicalSize::new(640, 480));
        let window = match el.create_window(attrs) {
            Ok(window) => std::sync::Arc::new(window),
            Err(e) => {
                self.startup_error = Some(format!("cannot create window: {e}"));
                el.exit();
                return;
            }
        };
        let size = window.inner_size();
        #[cfg(target_os = "macos")]
        object_hits::metal::install(&window);
        let surface = SurfaceTexture::new(size.width.max(1), size.height.max(1), window.clone());
        let frame =
            window_size::frame_for_surface((size.width, size.height), window.scale_factor());
        self.surface_ready = frame.is_some();
        let frame = frame.unwrap_or((1, 1));
        let pixels = match Pixels::new(frame.0, frame.1, surface) {
            Ok(pixels) => pixels,
            Err(e) => {
                self.startup_error = Some(format!("cannot create display surface: {e}"));
                el.exit();
                return;
            }
        };
        self.frame_size = frame;
        if let Ok(fs) = yr_assets::AssetFs::open(std::path::Path::new(&self.gamedir)) {
            self.menu_art = yr_app::menu::Art::load(&fs);
            self.loading_art = yr_app::loading::Art::load(&fs);
        }
        self.display_period = frame_clock::window_period(&window);
        self.pointer.focused = window.has_focus();
        if self.startup_menu {
            self.window = Some(window);
            self.pixels = Some(pixels);
            self.enter_front_at_startup();
            return;
        }
        match yr_render::render_map_background(&self.gamedir, &self.map_name, self.scale) {
            Ok(map) => {
                println!("OpenYR: rendered {}", map.summary);
                self.view
                    .center_map(&map, (frame.0.saturating_sub(SIDEBAR_W), frame.1));
                self.map = Some(map);
                self.boundary_masks = yr_render::load_boundary_masks(&self.gamedir);
                self.sprites = load_sprites(&self.gamedir, &self.map_name);
            }
            Err(e) => {
                self.startup_error = Some(format!("cannot render {}: {e}", self.map_name));
                el.exit();
                return;
            }
        }
        let initial = self
            .session
            .take()
            .map(Ok)
            .unwrap_or_else(|| self.load_session());
        match initial {
            Ok(s) => {
                println!(
                    "OpenYR: session live, {} units, {} buildings, ${}",
                    s.sim.units().len(),
                    s.sim.buildings().len(),
                    s.sim.credits()
                );
                match yr_app::audio::AudioScene::live(&self.gamedir, &self.map_name, &s) {
                    Ok(audio) => self.set_match_audio(Some(audio)),
                    Err(e) => eprintln!("OpenYR: audio unavailable ({e}); continuing silently"),
                }
                self.install_session(s);
            }
            Err(e) => {
                self.startup_error = Some(format!("session unavailable ({e})"));
                el.exit();
                return;
            }
        }
        self.center_match_view();
        println!("OpenYR: left-click select/order, box select, T=select visible matching types, P=select all owned units, N=next owned unit, F=follow selected unit, Ctrl+1-9=assign team, 1-9=recall (twice=center), Shift+number=add team, right-click cancel, A=attack-move, S=stop, H=center base, Ctrl+H=harvest, K=repair, L=sell, M=mute, F5=save, F9=load, Esc=pause, right-drag/arrows pan, wheel zoom; sidebar: Q/W/E/R select categories, left-click build or place a ready structure, right-click hold/cancel");
        self.window = Some(window);
        self.pixels = Some(pixels);
        self.request_redraw();
        self.update_pointer_visibility();
        self.view.dirty = true;
        self.direct_start_pending = true;
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            return;
        }
        if let Some(sample) = self.frame_sample(Instant::now()) {
            self.repeat_sidebar_scroll(Instant::now());
            self.view.dirty |= self.order_feedback.expire(Instant::now());
            self.poll_front_presentation();
            self.poll_menu_load();
            self.poll_front_audio();
            self.poll_match_music();
            self.present_match_frame(sample);
            if self.view.dirty {
                self.request_redraw();
            }
        }
        el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(self.next_frame));
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if self.direct_start_pending {
            self.start_clock_for_event(&event, Instant::now());
        }
        self.check_click_before_event(&event);
        if matches!(
            event,
            WindowEvent::Moved(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Focused(true)
        ) {
            if let Some(window) = &self.window {
                self.display_period = frame_clock::window_period(window);
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.outcome == Outcome::Ongoing)
                {
                    self.open_menu(yr_app::menu::Page::Abort);
                    return;
                }
                if let Some(window) = &self.window {
                    window.set_cursor_visible(true);
                }
                self.report_audio();
                el.exit();
            }
            WindowEvent::Resized(size) => {
                let scale = self
                    .window
                    .as_ref()
                    .map_or(1.0, |window| window.scale_factor());
                if let Err(error) = self.resize_window((size.width, size.height), scale) {
                    eprintln!("OpenYR: display resize failed ({error})");
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    if let Err(error) = self.resize_window((size.width, size.height), scale_factor)
                    {
                        eprintln!("OpenYR: display scale change failed ({error})");
                    }
                } else {
                    self.invalidate_pointer();
                }
            }
            WindowEvent::Focused(focused) => self.focus_changed(focused),
            WindowEvent::CursorEntered { .. } | WindowEvent::CursorLeft { .. } => {
                self.invalidate_pointer()
            }
            WindowEvent::ModifiersChanged(m) => self.modifiers_changed(m.state()),
            WindowEvent::MouseInput { state, button, .. } => {
                self.window_button_at(Instant::now(), state, button)
            }
            WindowEvent::CursorMoved { position, .. } => self.pan_input_at(Instant::now(), |app| {
                app.pointer_moved((position.x, position.y))
            }),
            WindowEvent::MouseWheel { delta, .. } => self.pointer_wheel(delta),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => self.window_key_at(
                Instant::now(),
                event.physical_key,
                event.state,
                event.text.as_deref(),
                event.repeat,
                is_synthetic,
            ),
            WindowEvent::Occluded(occluded) => self.set_occluded(occluded),
            // A request can already be queued when the window is covered.
            WindowEvent::RedrawRequested if self.can_redraw() => {
                if self.view.dirty {
                    self.blit();
                    // Read a newly reported time before the renderer can
                    // acquire the same drawable for a different frame.
                    self.check_pending_click(ClickCheck::IfReady);
                }
                if let Some(p) = &self.pixels {
                    let session = self.session.as_ref().filter(|_| !self.menu.visible());
                    self.object_hits.get_mut().render(p, session);
                }
                self.check_pending_click(ClickCheck::IfReady);
                // Keep native title work out of the path to frame submission.
                if let Some(title) = self.next_match_title(Instant::now()) {
                    if let Some(window) = &self.window {
                        window.set_title(&title);
                    }
                }
            }
            _ => {}
        }
        self.update_pointer_visibility();
        if self.quit_requested {
            if let Some(window) = &self.window {
                window.set_cursor_visible(true);
            }
            self.report_audio();
            el.exit();
        }
    }
}

fn load_sprites(
    gamedir: &str,
    map_name: &str,
) -> Option<std::cell::RefCell<yr_render::sprites::SpriteBank>> {
    sprites_or_markers(yr_render::sprites::SpriteBank::open(gamedir, map_name))
}

fn sprites_or_markers(
    bank: Result<yr_render::sprites::SpriteBank, String>,
) -> Option<std::cell::RefCell<yr_render::sprites::SpriteBank>> {
    match bank {
        Ok(b) => Some(std::cell::RefCell::new(b)),
        Err(e) => {
            eprintln!("OpenYR: no object art ({e}); drawing markers");
            None
        }
    }
}

fn new_app(gamedir: String, map_name: String, scale: u32) -> App {
    App {
        frame_size: (WIN_W, WIN_H),
        surface_ready: true,
        occluded: false,
        gamedir,
        map_name,
        scale,
        window: None,
        pixels: None,
        map: None,
        boundary_masks: None,
        sprites: None,
        session: None,
        audio: None,
        effects: Default::default(),
        view: View {
            cam_x: 0.0,
            cam_y: 0.0,
            zoom: 1.0,
            dirty: true,
        },
        camera: Default::default(),
        selected: BTreeSet::new(),
        limboed: Default::default(),
        groups: Default::default(),
        bookmarks: Default::default(),
        type_press: None,
        order_feedback: Default::default(),
        bomb_click: None,
        pending: Vec::new(),
        attack_move: false,
        shift: false,
        control: false,
        super_key: false,
        alt_key: false,
        cursor: (0.0, 0.0),
        pointer: yr_app::cursor::Presence {
            inside: false,
            focused: true,
        },
        left_down: None,
        left_dragged: false,
        right_down: None,
        right_panning: false,
        radar_drag: false,
        last_cursor: (0.0, 0.0),
        keys: std::collections::HashSet::new(),
        suppressed_keys: std::collections::HashSet::new(),
        held_keys: std::collections::HashSet::new(),
        direct_start_pending: false,
        last_tick: Instant::now(),
        next_frame: Instant::now(),
        display_period: frame_clock::display_period(None),
        terrain_frame: Default::default(),
        object_hits: Default::default(),
        accum: Duration::ZERO,
        order_elapsed: Duration::ZERO,
        last_title: None,
        announced: false,
        placing: None,
        aiming_power: None,
        sidebar_view: Default::default(),
        service_mode: ServiceMode::None,
        load_path: None,
        save_path: yr_app::snapshot::quicksave_path(),
        save_requested: false,
        startup_error: None,
        menu: Default::default(),
        menu_art: Default::default(),
        load_job: None,
        loading_art: Default::default(),
        loading_preview: None,
        preferences_path: None,
        quit_requested: false,
        startup_menu: false,
        front_art: Default::default(),
        front_audio_load: Default::default(),
        front_preview: None,
        chooser_preview: None,
        chooser_job: None,
        chooser_epoch: 0,
        movie: None,
        front_epoch: Instant::now(),
        front_phase: 0,
    }
}

/// Structures the headless demo builds and places, in order.
const DEMO_STRUCTURES: [&str; 2] = ["GAPOWR", "GAREFN"];
/// Ticks the demo ghost spends on a blocked spot, then on a valid one,
/// before the structure goes down; the camera stays on it a while after.
const DEMO_GHOST_TICKS: u64 = 40;
const DEMO_FOCUS_TICKS: u64 = 200;

fn demo_spot(session: &Session, slot: usize, near: (u16, u16)) -> Option<(u16, u16)> {
    for r in 0..16i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let x = u16::try_from(i32::from(near.0) + dx).ok()?;
                let y = u16::try_from(i32::from(near.1) + dy).ok()?;
                if session.can_place(slot, (x, y)) {
                    return Some((x, y));
                }
            }
        }
    }
    None
}

/// Script decisions use absolute sim ticks and current state so a saved
/// demo resumes with the same future commands as an uninterrupted demo.
const FRAME_TIMING_FILE: &str = "frame-timing.json";

#[derive(serde::Serialize)]
struct FrameTiming {
    tick: u64,
    audio_start_frame: u32,
    audio_end_frame: u32,
}

fn headless_frames(
    mut app: App,
    dir: Option<&str>,
    ticks: &[u64],
    end: Option<u64>,
    passive: bool,
) -> Result<(), String> {
    let session = app
        .session
        .take()
        .map(Ok)
        .unwrap_or_else(|| app.load_session())?;
    let start = session.sim.tick();
    let end = end.unwrap_or(start);
    if end < start || ticks.iter().any(|t| *t < start || *t > end) {
        return Err(format!("requested tick precedes loaded tick {start}"));
    }
    let ticks_per_second = session.match_config.speed.ticks_per_second();
    if let Some(dir) = dir {
        app.map = Some(yr_render::render_map_background(
            &app.gamedir,
            &app.map_name,
            app.scale,
        )?);
        app.boundary_masks = yr_render::load_boundary_masks(&app.gamedir);
        app.sprites = load_sprites(&app.gamedir, &app.map_name);
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let timing = PathBuf::from(dir).join(FRAME_TIMING_FILE);
        match std::fs::remove_file(&timing) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", timing.display())),
        }
        app.audio = Some(yr_app::audio::AudioScene::capture(
            &app.gamedir,
            &app.map_name,
            &session,
            dir,
        )?);
    }
    app.install_session(session);
    app.pointer.inside = true;
    app.pointer.focused = true;
    let (fw, fh) = (WIN_W, WIN_H);
    let mut frame = vec![0u8; (fw * fh * 4) as usize];
    let mut frame_timing = Vec::new();
    let captured_frames = |app: &App| {
        app.audio
            .as_ref()
            .and_then(yr_app::audio::AudioScene::captured_frames)
            .unwrap_or(0)
    };
    // Map cell the camera holds on until a tick (placement close-ups).
    let mut focus: Option<((u16, u16), u64)> = None;
    for t in start..=end {
        let session = app.session.as_ref().ok_or("no session")?;
        let advancing = t > start;
        if advancing && t == 2 && !passive {
            for slot in [0, 0, 0, 4, 4, 4, 1, 5] {
                if let Some(cmd) = session.produce(slot) {
                    app.pending.push(cmd);
                }
            }
        }
        if advancing && !passive {
            let structure = match t {
                2 => Some(DEMO_STRUCTURES[0]),
                1200 => Some(DEMO_STRUCTURES[1]),
                _ => None,
            };
            if let Some((id, cmd)) = structure.and_then(|id| {
                let slot = session.buildables.iter().position(|b| b.id == id)?;
                Some((id, session.produce(slot)?))
            }) {
                println!("tick {t}: queued {id}");
                app.pending.push(cmd);
            }
        }
        app.placing = None;
        if !passive {
            if let Some(slot) = session.ready_structure() {
                let yard = session
                    .sim
                    .buildings()
                    .iter()
                    .find(|b| {
                        b.owner == yr_sim::OWNER_PLAYER && b.role == yr_sim::Role::ConstructionYard
                    })
                    .map(|b| b.cell);
                if let Some((bad, good)) =
                    yard.and_then(|y| Some((y, demo_spot(session, slot, y)?)))
                {
                    // Absolute phases need no saved presentation clock.
                    let phase = t % (3 * DEMO_GHOST_TICKS);
                    let target = if phase < DEMO_GHOST_TICKS { bad } else { good };
                    let (w, h) = session.buildables[slot].footprint().unwrap_or((1, 1));
                    let cursor = (target.0 + (w - 1) / 2, target.1 + (h - 1) / 2);
                    focus = Some((cursor, t + DEMO_FOCUS_TICKS));
                    app.placing = Some(slot);
                    if advancing && phase == 2 * DEMO_GHOST_TICKS {
                        if let Some(cmd) = session.place(slot, good) {
                            println!(
                                "tick {t}: placed {} at {good:?}",
                                session.buildables[slot].id
                            );
                            app.pending.push(cmd);
                        }
                        app.placing = None;
                    }
                }
            }
        }
        let army: Vec<u32> = session
            .sim
            .units()
            .iter()
            .filter(|u| u.owner == yr_sim::OWNER_PLAYER && session.sim.unit_weapon(u).is_some())
            .map(|u| u.id)
            .collect();
        if advancing && t % 450 == 0 && !passive {
            let enemy: Vec<_> = session
                .sim
                .buildings()
                .iter()
                .filter(|b| {
                    b.owner == yr_sim::OWNER_ENEMY
                        || b.owner == yr_app::match_config::SECOND_COMPUTER
                })
                .map(|b| b.centre())
                .collect();
            if let Some(&(x, y)) = enemy.first() {
                for &id in &army {
                    if !session.sim.is_repair_carrier(id) {
                        app.pending.push(Command::AttackMove { id, x, y });
                    }
                }
            }
        }
        app.selected = army.iter().copied().collect();
        // A resumed recording restores the highlight without a new selection.
        if t == start && app.load_path.is_none() {
            app.selection_audio();
        }
        let audio_start_frame = captured_frames(&app);
        if advancing {
            app.tick_session();
        }
        if ticks.contains(&t) {
            let dir = dir.ok_or("frame ticks require --frames")?;
            let session = app.session.as_ref().ok_or("no session")?;
            let map = app.map.as_ref().ok_or("no map")?;
            let sim = &session.sim;
            let held = focus.filter(|(_, until)| t <= *until).map(|(c, _)| c);
            if let Some(centre) = base_navigation::frame_focus(sim, held) {
                let (vw, vh) = ((fw - SIDEBAR_W) as f32 / 2.0, fh as f32 / 2.0);
                app.view
                    .center_on_ground(map, sim.terrain(), centre, (fw - SIDEBAR_W, fh));
                // The ghost follows the cursor: park it mid-view.
                app.cursor = (f64::from(vw), f64::from(vh));
            }
            // Exercise every shared tab at the same sim tick. The default
            // Structures view keeps the existing proof filename.
            let out = format!("{dir}/frame-{t:05}.png");
            for category in Category::ALL {
                app.sidebar_view.select(category);
                app.compose(&mut frame, fw, fh);
                let path = if category == Category::default() {
                    out.clone()
                } else {
                    format!("{dir}/frame-{t:05}-{}.png", category.file_name())
                };
                std::fs::write(&path, yr_render::png::encode_rgba(fw, fh, &frame))
                    .map_err(|e| e.to_string())?;
                println!("{path}: {} tab", category.label());
            }
            frame_timing.push(FrameTiming {
                tick: t,
                audio_start_frame,
                audio_end_frame: captured_frames(&app),
            });
            let count = |o: u8| sim.units().iter().filter(|u| u.owner == o).count();
            println!(
                "AI: ${}, queue {}, groups {}, scout {}, hash {:016x}",
                sim.credits_of(yr_sim::OWNER_ENEMY),
                sim.production_of(yr_sim::OWNER_ENEMY).len(),
                sim.ai().map_or(0, |ai| ai.groups_sent()),
                sim.ai().is_some_and(|ai| ai.scout_sent()),
                sim.state_hash()
            );
            let ghost = match app.placement_target() {
                Some((_, origin, true)) => format!(", green ghost at {origin:?}"),
                Some((_, origin, false)) => format!(", red ghost at {origin:?}"),
                None => String::new(),
            };
            println!(
                "{out}: tick {t} ${} player {} units / {} buildings / enemy {} units, {} enemy buildings, power {:?}, queue {}{ghost}, {:?}",
                sim.credits(),
                count(yr_sim::OWNER_PLAYER),
                sim.buildings().iter().filter(|b| b.owner == yr_sim::OWNER_PLAYER).count(),
                count(yr_sim::OWNER_ENEMY),
                sim.buildings().iter().filter(|b| b.owner == yr_sim::OWNER_ENEMY).count(),
                sim.power(),
                sim.production().len(),
                session.outcome,
            );
            if let [_, second] = sim.ai_players() {
                let owner = second.owner();
                let buildings = sim.buildings().iter().filter(|b| b.owner == owner).count();
                println!(
                    "Second computer at tick {t}: ${}, {} units, {buildings} buildings, queue {}",
                    sim.credits_of(owner),
                    count(owner),
                    sim.production_of(owner).len(),
                );
            }
        }
    }
    let audio_frame_count = captured_frames(&app);
    let mut sounds = None;
    if let Some(audio) = app.audio.take() {
        if app.save_requested {
            sounds = Some(audio.sound_history().clone());
        }
        audio.finish()?;
    }
    if let Some(dir) = dir {
        let timing = serde_json::json!({
            "ticks_per_second": ticks_per_second,
            "audio_sample_rate": yr_app::audio::CAPTURE_RATE,
            "start_tick": start,
            "end_tick": end,
            "audio_frame_count": audio_frame_count,
            "frames": frame_timing,
        });
        let path = PathBuf::from(dir).join(FRAME_TIMING_FILE);
        let bytes = serde_json::to_vec_pretty(&timing).map_err(|e| e.to_string())?;
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        println!(
            "{dir}/audio.wav: stereo 44100 Hz, {} ticks; cues in {dir}/audio-cues.tsv",
            end - start
        );
    }
    let session = app.session.as_ref().ok_or("no session")?;
    println!(
        "OpenYR: headless tick {}, hash {:016x}, {:?}",
        session.sim.tick(),
        session.sim.state_hash(),
        session.outcome
    );
    if app.save_requested {
        yr_app::snapshot::save_with_audio(
            session,
            &app.save_path,
            yr_app::snapshot::Publish::Replace,
            sounds.as_ref(),
        )?;
    }
    Ok(())
}

#[derive(Default)]
struct Options {
    gamedir: String,
    map: String,
    scale: u32,
    frames: Option<String>,
    ticks: Vec<u64>,
    end: Option<u64>,
    passive: bool,
    free_for_all: bool,
    save: Option<PathBuf>,
    load: Option<PathBuf>,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let [g, m, rest @ ..] = args else {
        return Err("a game directory and map are required".into());
    };
    let mut out = Options {
        gamedir: g.clone(),
        map: m.clone(),
        scale: 1,
        ..Default::default()
    };
    let mut i = 0;
    while i < rest.len() {
        let flag = &rest[i];
        i += 1;
        if flag == "--passive" {
            out.passive = true;
            continue;
        }
        if flag == "--free-for-all" {
            out.free_for_all = true;
            continue;
        }
        if !flag.starts_with('-') {
            let n = flag.parse().map_err(|_| format!("invalid number {flag}"))?;
            if out.frames.is_some() {
                out.ticks.push(n);
            } else {
                out.scale = u32::try_from(n).map_err(|_| "scale out of range")?;
            }
            continue;
        }
        let value = rest
            .get(i)
            .filter(|v| !v.starts_with("--"))
            .ok_or_else(|| format!("{flag} needs a value"))?;
        i += 1;
        match flag.as_str() {
            "--frames" => out.frames = Some(value.clone()),
            "--ticks" => out.end = Some(value.parse().map_err(|_| "invalid --ticks value")?),
            "--save" => out.save = Some(value.into()),
            "--load" => out.load = Some(value.into()),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    if out.frames.is_some() && out.ticks.is_empty() {
        return Err("--frames needs at least one absolute tick".into());
    }
    if out.free_for_all && out.load.is_some() {
        return Err("--free-for-all starts a new match and cannot be used with --load".into());
    }
    if !matches!(out.scale, 1 | 2 | 4) {
        return Err("scale must be 1, 2 or 4".into());
    }
    if out
        .end
        .is_some_and(|end| out.ticks.iter().any(|t| *t > end))
    {
        return Err("--ticks must include every requested frame tick".into());
    }
    Ok(out)
}

fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}\n\nWithout arguments, OpenYR finds your retail install and opens the main menu.\nSet OPENYR_GAMEDIR to override the remembered or standard install.", launcher::USAGE);
        return Ok(());
    }
    let startup_menu = args.is_empty();
    let Some(args) = launcher::arguments(args)? else {
        return Ok(());
    };
    let opts = parse_args(&args)?;
    let mut app = new_app(opts.gamedir, opts.map, opts.scale);
    app.load_path = opts.load;
    app.save_requested = opts.save.is_some();
    app.save_path = opts
        .save
        .or_else(|| app.load_path.clone())
        .unwrap_or_else(yr_app::snapshot::quicksave_path);
    if opts.free_for_all {
        app.session = Some(yr_app::session::load_with_config(
            &app.gamedir,
            &app.map_name,
            42,
            Default::default(),
            yr_app::match_config::MatchConfig::free_for_all(),
        )?);
    }
    let end = opts.end.or_else(|| opts.ticks.iter().copied().max());
    // --save alone writes the starting state headlessly. --load alone opens a window.
    if end.is_some() || app.save_requested || opts.frames.is_some() {
        return headless_frames(app, opts.frames.as_deref(), &opts.ticks, end, opts.passive);
    }
    if app.load_path.is_some() {
        app.session = Some(app.load_session()?);
    }
    app.startup_menu = startup_menu;
    app.read_preferences();
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    match app.startup_error.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if let Err(e) = run(&args) {
        eprintln!("openyr: {e}\nusage: {}", launcher::USAGE);
        if args.is_empty() {
            launcher::show_error(&e);
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;

    #[test]
    fn default_view_keeps_native_art_pixels() {
        let opts = parse_args(&["retail".into(), "EB1.MMX".into()]).unwrap();
        assert_eq!(
            opts.scale, 1,
            "the default must not discard three of every four source pixels"
        );
    }

    #[test]
    fn render_scale_validation_matches_the_renderer() {
        for scale in [0, 1, 2, 3, 4, 5, 6, 7, 8, u32::MAX] {
            let result = parse_args(&["game".into(), "EB1.MMX".into(), scale.to_string()]);
            assert_eq!(result.is_ok(), matches!(scale, 1 | 2 | 4));
        }
    }

    #[test]
    fn effect_translucency_blends_color_without_painting_a_shadow() {
        let sprite = yr_render::sprites::Sprite {
            w: 2,
            h: 1,
            ax: 0,
            ay: 0,
            rgba: vec![240, 120, 0, 128, 255, 255, 255, 0],
        };
        let mut frame = vec![100, 80, 60, 255, 100, 80, 60, 255];
        blit_sprite(
            &mut frame,
            2,
            1,
            &sprite,
            0.0,
            0.0,
            1.0,
            SpritePass::Effect(None),
        );
        assert_eq!(frame, [170, 100, 29, 255, 100, 80, 60, 255]);
    }

    #[test]
    fn retail_sparse_boundary_cursor_proof() {
        let dir = crate::menu_flow::retail_directory();
        if !dir.is_dir() {
            return;
        }
        let dir = dir.to_str().unwrap();
        let mut app = new_app(dir.into(), "EB1.MMX".into(), 1);
        app.map = Some(yr_render::render_map_background(dir, "EB1.MMX", 1).unwrap());
        app.sprites = load_sprites(dir, "EB1.MMX");
        let mut session = app.load_session().unwrap();
        session.sim.set_ai(None);
        let grid = session.sim.terrain().unwrap();
        let map = app.map.as_ref().unwrap();
        let (land, hole) = (1..grid.height())
            .find_map(|ly| {
                (1..grid.width()).find_map(|lx| {
                    let land = grid.cell_at_local(lx, ly);
                    let hole = (land.0 - 1, land.1);
                    let center = (f32::from(hole.0) + 0.5, f32::from(hole.1) + 0.5);
                    let pixel = map.cell_to_px(center.0, center.1);
                    (grid.passable(yr_sim::terrain::Loco::Track, land.0, land.1)
                        && grid.cell(land.0, land.1).unwrap().height == 0
                        && grid.cell(hole.0, hole.1).is_none()
                        && yr_app::interaction::cell_at(map, Some(grid), pixel) == center)
                        .then_some((land, hole))
                })
            })
            .expect("flat retail map edge with an unobscured missing cell");
        let tank = session
            .sim
            .units()
            .iter()
            .find(|u| u.owner == yr_sim::OWNER_PLAYER)
            .unwrap()
            .clone();
        let id = session.sim.next_id_peek();
        session.sim.step(&[
            Command::Spawn {
                kind: tank.kind,
                x: Fix::from_int(i32::from(land.0)) + Fix::from_raw(128),
                y: Fix::from_int(i32::from(land.1)) + Fix::from_raw(128),
                loco: tank.loco,
                speed: tank.speed,
                hp: tank.max_hp,
                armor: tank.armor,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: yr_sim::OWNER_PLAYER,
            },
        ]);
        app.session = Some(session);
        app.selected.insert(id);
        app.view.center_on_cell(
            map,
            (f32::from(land.0) + 0.5, f32::from(land.1) + 0.5),
            (WIN_W - SIDEBAR_W, WIN_H),
        );
        let point = map.cell_to_px(f32::from(hole.0) + 0.5, f32::from(hole.1) + 0.5);
        app.cursor = (
            f64::from(point.0 - app.view.cam_x),
            f64::from(point.1 - app.view.cam_y),
        );
        app.pointer.inside = true;
        assert_eq!(
            app.cursor_kind((WIN_W, WIN_H)),
            yr_app::cursor::Kind::Blocked
        );
        let hash = app.session.as_ref().unwrap().sim.state_hash();
        app.left_click(app.cursor);
        assert!(
            app.pending.is_empty(),
            "blocked cursor and click share validation"
        );
        let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
        app.compose(&mut frame, WIN_W, WIN_H);
        assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
        if let Some(out) = std::env::var_os("OPENYR_TERRAIN_DUMP") {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                PathBuf::from(&out).join("blocked-boundary-t00002.png"),
                yr_render::png::encode_rgba(WIN_W, WIN_H, &frame),
            )
            .unwrap();
            std::fs::write(PathBuf::from(out).join("boundary.json"), serde_json::to_vec_pretty(&serde_json::json!({
                "tick": app.session.as_ref().unwrap().sim.tick(), "land": land, "hole": hole,
                "cursor": "Blocked", "pending_commands": app.pending.len(), "state_hash": format!("{hash:016x}"),
            })).unwrap()).unwrap();
        }
        println!("EB1 boundary tick 2: selected unit at {land:?}, blocked cursor over {hole:?}, click queues no orders, composition preserves hash {hash:016x}");
    }

    #[test]
    fn retail_native_detail_and_event_effect_proof() {
        let dir = crate::menu_flow::retail_directory();
        if !dir.is_dir() {
            return;
        }
        let dir = dir.to_str().unwrap();
        let prepare = |scale| {
            let mut app = new_app(dir.into(), "EB1.MMX".into(), scale);
            app.map = Some(yr_render::render_map_background(dir, "EB1.MMX", scale).unwrap());
            app.sprites = load_sprites(dir, "EB1.MMX");
            let mut session = app.load_session().unwrap();
            session.sim.set_ai(None);
            app.session = Some(session);
            app
        };
        let draw = |app: &App, name: &str, full: bool| {
            let hash = app.session.as_ref().unwrap().sim.state_hash();
            let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
            app.compose(&mut frame, WIN_W, WIN_H);
            if let Some(out) = std::env::var_os("OPENYR_VISUAL_DUMP") {
                let out = PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                if full {
                    std::fs::write(
                        out.join(format!("{name}.png")),
                        yr_render::png::encode_rgba(WIN_W, WIN_H, &frame),
                    )
                    .unwrap();
                }
                let mut crop = Vec::with_capacity(400 * 280 * 4);
                for y in 260..540 {
                    let at = ((y * WIN_W + 356) * 4) as usize;
                    crop.extend_from_slice(&frame[at..at + 400 * 4]);
                }
                std::fs::write(
                    out.join(format!("{name}-detail.png")),
                    yr_render::png::encode_rgba(400, 280, &crop),
                )
                .unwrap();
                let metadata = serde_json::json!({
                    "tick": app.session.as_ref().unwrap().sim.tick(),
                    "state_hash": format!("{hash:016x}"),
                    "country": yr_app::session::PLAYER_COUNTRY,
                    "projectiles": app.session.as_ref().unwrap().sim.projectiles(),
                    "player_units": app.session.as_ref().unwrap().sim.units().iter()
                        .filter(|u| u.owner == yr_sim::OWNER_PLAYER)
                        .map(|u| serde_json::json!({
                            "id": u.id, "kind": app.session.as_ref().unwrap().kinds[usize::from(u.kind)],
                            "role": u.role, "hp": u.max_hp,
                            "x_raw": u.x.raw(), "y_raw": u.y.raw(),
                        })).collect::<Vec<_>>(),
                    "effects": app.effects.active.iter().map(|effect| serde_json::json!({
                        "name": effect.name, "born": effect.born,
                        "x_raw": effect.x.raw(), "y_raw": effect.y.raw(),
                    })).collect::<Vec<_>>(),
                });
                std::fs::write(
                    out.join(format!("{name}.json")),
                    serde_json::to_vec_pretty(&metadata).unwrap(),
                )
                .unwrap();
            }
            assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
            frame
        };
        let capture = |app: &App, name: &str, full: bool| {
            let save = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            let frame = draw(app, name, full);
            assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == save);
            frame
        };
        let opts = parse_args(&[dir.into(), "EB1.MMX".into()]).unwrap();
        let mut app = prepare(opts.scale);
        let tank = app
            .session
            .as_ref()
            .unwrap()
            .sim
            .units()
            .iter()
            .find(|u| {
                u.owner == yr_sim::OWNER_PLAYER
                    && app.session.as_ref().unwrap().kinds[usize::from(u.kind)] == "MTNK"
                    && u.weapon.is_some()
                    && app
                        .sprites
                        .as_ref()
                        .unwrap()
                        .borrow()
                        .muzzle_effect(
                            &app.session.as_ref().unwrap().kinds[usize::from(u.kind)],
                            u.facing,
                        )
                        .as_deref()
                        == Some("GUNFIRE")
            })
            .unwrap()
            .clone();
        let focus = (tank.x.raw() as f32 / 256.0, tank.y.raw() as f32 / 256.0);
        app.view
            .center_on_cell(app.map.as_ref().unwrap(), focus, (WIN_W - SIDEBAR_W, WIN_H));
        let native = capture(&app, "native-default-t00001", true);
        let mut before = prepare(2);
        before.view.center_on_cell(
            before.map.as_ref().unwrap(),
            focus,
            (WIN_W - SIDEBAR_W, WIN_H),
        );
        capture(&before, "old-default-t00001", true);
        before.view.zoom = 2.0;
        before.view.center_on_cell(
            before.map.as_ref().unwrap(),
            focus,
            (WIN_W - SIDEBAR_W, WIN_H),
        );
        let lossy = capture(&before, "old-matched-magnification-t00001", true);
        assert!(
            native.iter().zip(&lossy).filter(|(a, b)| a != b).count() > 10_000,
            "half-resolution terrain cannot recover its source detail by zooming back in"
        );
        drop(before);
        let session = app.session.as_ref().unwrap();
        let grid = session.sim.terrain().unwrap();
        let fs = yr_assets::AssetFs::open(std::path::Path::new(dir)).unwrap();
        let retail_map =
            yr_formats::MapFile::parse(&String::from_utf8_lossy(fs.read("EB1.MMX").unwrap()))
                .unwrap();
        let present: BTreeSet<_> = retail_map.tiles.iter().map(|t| (t.x, t.y)).collect();
        let (cx, cy) = (6..grid.height().saturating_sub(6))
            .find_map(|ly| {
                (6..grid.width().saturating_sub(6))
                    .map(|lx| grid.cell_at_local(lx, ly))
                    .find(|&(x, y)| {
                        (-5..=5).all(|dy| {
                            (-5..=5).all(|dx| {
                                let (Some(px), Some(py)) = (
                                    u16::try_from(i32::from(x) + dx).ok(),
                                    u16::try_from(i32::from(y) + dy).ok(),
                                ) else {
                                    return false;
                                };
                                present.contains(&(px, py))
                                    && grid.passable(yr_sim::terrain::Loco::Track, px, py)
                                    && grid.cell(px, py).unwrap().height
                                        == grid.cell(x, y).unwrap().height
                            })
                        }) && session.sim.units().iter().all(|u| {
                            u.x.to_int_floor().abs_diff(i32::from(x)) > 6
                                || u.y.to_int_floor().abs_diff(i32::from(y)) > 6
                        })
                    })
            })
            .expect("open, level retail combat patch");
        let (x, y) = (
            yr_sim::Fix::from_int(i32::from(cx)) + yr_sim::Fix::from_raw(128),
            yr_sim::Fix::from_int(i32::from(cy)) + yr_sim::Fix::from_raw(128),
        );
        app.pending.push(Command::Spawn {
            kind: tank.kind,
            x,
            y,
            loco: tank.loco,
            speed: yr_sim::Fix::ZERO,
            hp: tank.max_hp,
            armor: tank.armor,
            weapon: tank.weapon,
        });
        app.tick_session();
        let shooter = app.session.as_ref().unwrap().sim.units().last().unwrap().id;
        app.pending.push(Command::AssignOwner {
            id: shooter,
            owner: yr_sim::OWNER_PLAYER,
        });
        // It points at the target, so it fires on the tick of the order.
        app.pending.push(Command::SetMapUnitFacing {
            id: shooter,
            facing: 64,
        });
        app.view.zoom = 4.0;
        app.center_world_at(
            (f32::from(cx) + 1.5, f32::from(cy) + 0.5),
            (WIN_W - SIDEBAR_W, WIN_H),
        );
        app.pending.push(Command::Spawn {
            kind: tank.kind,
            x: x + yr_sim::Fix::from_int(2),
            y,
            loco: yr_sim::terrain::Loco::Track,
            speed: yr_sim::Fix::ZERO,
            hp: 2000,
            armor: tank.armor,
            weapon: None,
        });
        app.tick_session();
        let target = app.session.as_ref().unwrap().sim.units().last().unwrap().id;
        assert_eq!(
            app.session
                .as_ref()
                .unwrap()
                .sim
                .units()
                .iter()
                .find(|u| u.id == shooter)
                .unwrap()
                .owner,
            yr_sim::OWNER_PLAYER
        );
        app.pending.extend([
            Command::AssignOwner {
                id: target,
                owner: yr_sim::OWNER_ENEMY,
            },
            Command::Attack {
                id: shooter,
                target,
            },
        ]);
        app.tick_session();
        assert_eq!(
            app.session
                .as_ref()
                .unwrap()
                .sim
                .units()
                .iter()
                .find(|u| u.id == target)
                .unwrap()
                .owner,
            yr_sim::OWNER_ENEMY
        );
        assert!(
            app.effects.active.iter().any(|e| e.name == "GUNFIRE"),
            "actual shot emits the muzzle art"
        );
        let launch_tick = app.session.as_ref().unwrap().sim.tick();
        for phase in 0..3 {
            let session = app.session.as_ref().unwrap();
            assert!(!app.effects.active.iter().any(|e| e.name == "S_CLSN22"));
            assert_eq!(session.sim.projectiles().len(), 1);
            assert_eq!(
                session.sim.projectiles()[0].x.raw(),
                x.raw() + 160 * (phase + 1)
            );
            let tick = session.sim.tick();
            let with = capture(&app, &format!("flight-{phase:02}-t{tick:05}"), true);
            if phase == 1 {
                let session = app.session.as_mut().unwrap();
                let original = session.sim.clone();
                let hash = original.state_hash();
                // Hide only visual provenance in a controlled comparison.
                // Gameplay fields and the authoritative state hash stay equal.
                let mut hidden = serde_json::to_value(&original).unwrap();
                for projectile in hidden["projectiles"].as_array_mut().unwrap() {
                    projectile["origin"] = serde_json::Value::Null;
                }
                session.sim = serde_json::from_value(hidden).unwrap();
                assert_eq!(session.sim.state_hash(), hash);
                // No match saves a shell that walls stop without its source.
                let without = draw(&app, "projectile-without-source-same-tick", true);
                app.session.as_mut().unwrap().sim = original;
                assert_ne!(
                    with, without,
                    "the retained cannon source draws visible pixels"
                );
                capture(&app, "projectile-with-source-same-tick", true);
                let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
                if let Some(out) = std::env::var_os("OPENYR_VISUAL_DUMP") {
                    std::fs::write(PathBuf::from(out).join("flight-t00005.oyrsave"), &saved)
                        .unwrap();
                }
                yr_app::snapshot::restore(app.session.as_mut().unwrap(), &saved).unwrap();
                app.sprites = load_sprites(dir, "EB1.MMX");
                assert_eq!(
                    capture(&app, "projectile-restored-same-tick", true),
                    with,
                    "in-flight save/load and a fresh sprite bank reconstruct the same pixels"
                );
            }
            app.tick_session();
        }
        assert!(app.session.as_ref().unwrap().sim.projectiles().is_empty());
        assert!(
            app.effects.active.iter().any(|e| e.name == "S_CLSN22"
                && e.x == x + yr_sim::Fix::from_int(2)
                && e.y == y
                && e.born == app.session.as_ref().unwrap().sim.tick()),
            "actual shell arrival emits AP impact art"
        );
        println!("cannon proof: launch {launch_tick}, arrival {}, shooter {shooter}, target {target}, raw velocity {}, weapon source {:?}, delivered damage {}, S_CLSN22", app.session.as_ref().unwrap().sim.tick(), tank.weapon.unwrap().projectile_speed.raw(), tank.weapon.unwrap().source, tank.weapon.unwrap().damage);
        if let Some(out) = std::env::var_os("OPENYR_VISUAL_DUMP") {
            let weapon = tank.weapon.unwrap();
            let metadata = serde_json::json!({
                "actor_kind": app.session.as_ref().unwrap().kinds[usize::from(tank.kind)],
                "country": yr_app::session::PLAYER_COUNTRY,
                "shooter_id": shooter, "target_id": target,
                "weapon": weapon,
                "weapon_source_hex": weapon.source.map(|source| format!("{source:016x}")),
                "launch_tick": launch_tick, "zoom": app.view.zoom,
                "impact": "S_CLSN22", "arrival_tick": app.session.as_ref().unwrap().sim.tick(),
            });
            std::fs::write(
                PathBuf::from(out).join("impact-scene.json"),
                serde_json::to_vec_pretty(&metadata).unwrap(),
            )
            .unwrap();
        }
        for phase in 0..36 {
            let tick = app.session.as_ref().unwrap().sim.tick();
            capture(&app, &format!("fire-{phase:02}-t{tick:05}"), phase == 1);
            if phase == 4 {
                let active = std::mem::take(&mut app.effects.active);
                app.effects.active = active
                    .iter()
                    .filter(|e| e.name != "S_CLSN22")
                    .cloned()
                    .collect();
                let without = capture(&app, "impact-without-same-tick", true);
                app.effects.active = active;
                let with = capture(&app, "impact-with-same-tick", true);
                assert_ne!(
                    with, without,
                    "impact changes composed pixels without changing simulation state"
                );
            }
            app.tick_session();
        }
        assert!(app.effects.active.iter().all(|e| e.name != "S_CLSN22"));
        app.pending.push(Command::Destroy { id: target });
        app.tick_session();
        assert!(app.effects.active.iter().any(|e| e.name == "TWLT070"));
        for phase in 0..36 {
            let tick = app.session.as_ref().unwrap().sim.tick();
            if phase % 2 == 0 {
                capture(&app, &format!("death-{phase:02}-t{tick:05}"), phase == 6);
            }
            app.tick_session();
        }
        assert!(app.effects.active.iter().all(|e| e.name != "TWLT070"));
    }

    #[test]
    fn elevated_camera_targets_land_at_the_drawn_world_viewport_center() {
        let mut grid = yr_sim::TerrainGrid::new(0, 0, 64, 64);
        grid.cell_mut(21, 31).unwrap().height = 4;
        for scale in [1, 2, 4] {
            let map = yr_render::RenderedMap {
                width: 4000 / scale,
                height: 4000 / scale,
                rgba: Vec::new(),
                terrain_coverage: None,
                lighting: None,
                summary: String::new(),
                origin_x: -90,
                origin_y: -200,
                scale,
            };
            for zoom in [0.25, 1.0, 1.25, 4.0] {
                for viewport in [(1112, 800), (632, 600), (1592, 1000)] {
                    let mut view = View {
                        cam_x: 0.0,
                        cam_y: 0.0,
                        zoom,
                        dirty: false,
                    };
                    view.center_on_ground(&map, Some(&grid), (21.5, 31.5), viewport);
                    let (px, py) = map.cell_to_px(21.5, 31.5);
                    let drawn = (
                        (px - view.cam_x) * zoom,
                        (py - 60.0 / scale as f32 - view.cam_y) * zoom,
                    );
                    assert!((drawn.0 - viewport.0 as f32 / 2.0).abs() < 0.01);
                    assert!(
                        (drawn.1 - viewport.1 as f32 / 2.0).abs() < 0.01,
                        "scale {scale}, zoom {zoom}, viewport {viewport:?}: drawn {drawn:?}"
                    );
                    assert!(view.dirty);
                }
            }
        }
    }

    #[test]
    fn retail_elevated_camera_uses_the_drawn_anchor_for_centering_and_selection() {
        let dir = crate::menu_flow::retail_directory();
        if !dir.is_dir() {
            return;
        }
        let dir = dir.to_str().unwrap();
        let mut app = new_app(dir.into(), "EB1.MMX".into(), 1);
        app.session = Some(app.load_session().unwrap());
        app.sprites = load_sprites(dir, "EB1.MMX");
        assert!(app.sprites.is_some());
        let session = app.session.as_mut().unwrap();
        session.sim.set_ai(None);
        let template = session
            .sim
            .units()
            .iter()
            .find(|u| {
                u.owner == yr_sim::OWNER_PLAYER && session.kinds[usize::from(u.kind)] == "MTNK"
            })
            .unwrap()
            .clone();
        let cell = (62.5, 27.5);
        assert_eq!(
            session.sim.terrain().unwrap().cell(62, 27).unwrap().height,
            4
        );
        let id = session.sim.next_id_peek();
        session.step(&[
            Command::Spawn {
                kind: template.kind,
                x: Fix::from_raw(16000),
                y: Fix::from_raw(7040),
                loco: template.loco,
                speed: Fix::ZERO,
                hp: template.max_hp,
                armor: template.armor,
                weapon: template.weapon,
            },
            Command::AssignOwner {
                id,
                owner: yr_sim::OWNER_PLAYER,
            },
        ]);
        let hash = session.sim.state_hash();
        let save = yr_app::snapshot::encode(session).unwrap();
        let capture = |app: &App, size: (u32, u32), name: &str, point: (f32, f32)| {
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                save
            );
            if let Some(out) = std::env::var_os("OPENYR_CAMERA_PROOF") {
                let out = PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(
                    out.join(format!("{name}.png")),
                    yr_render::png::encode_rgba(size.0, size.1, &frame),
                )
                .unwrap();
                std::fs::write(out.join(format!("{name}.json")),serde_json::to_vec_pretty(&serde_json::json!({
                    "tick": app.session.as_ref().unwrap().sim.tick(), "hash": format!("{hash:016x}"), "size": size,
                    "target": cell, "height":4, "actor_id":id, "scale":app.map.as_ref().unwrap().scale,
                    "zoom":app.view.zoom, "camera":[app.view.cam_x,app.view.cam_y],"drawn_ground":point,
                })).unwrap()).unwrap();
            }
        };
        let mut matrix = Vec::new();
        for scale in [1, 2, 4] {
            app.scale = scale;
            app.map = Some(yr_render::render_map_background(dir, "EB1.MMX", scale).unwrap());
            for zoom in [0.25, 1.0, 1.25, 4.0] {
                app.view.zoom = zoom;
                for size in [(1280, 800), (800, 600), (1760, 1000)] {
                    let viewport = (size.0 - SIDEBAR_W, size.1);
                    let map = app.map.as_ref().unwrap();
                    // Expected ground pixels are independent of the new helper.
                    let flat = map.cell_to_px(cell.0, cell.1);
                    let expected_ground = (flat.0, flat.1 - 60.0 / scale as f32);
                    app.view.center_on_cell(map, cell, viewport);
                    let before = (
                        (expected_ground.0 - app.view.cam_x) * zoom,
                        (expected_ground.1 - app.view.cam_y) * zoom,
                    );
                    app.selected = [id].into();
                    let export = size == (1280, 800) && (zoom == 1.0 || zoom == 4.0)
                        || scale == 1 && zoom == 4.0;
                    let name = format!("s{scale}-z{zoom}-{}x{}", size.0, size.1);
                    if export {
                        capture(&app, size, &format!("{name}-flat"), before);
                    }
                    app.center_world_at(cell, viewport);
                    let after = (
                        (expected_ground.0 - app.view.cam_x) * zoom,
                        (expected_ground.1 - app.view.cam_y) * zoom,
                    );
                    assert!(
                        (after.0 - viewport.0 as f32 / 2.0).abs() < 0.01
                            && (after.1 - viewport.1 as f32 / 2.0).abs() < 0.01
                    );
                    let hit = app
                        .window_to_cell((f64::from(after.0), f64::from(after.1)))
                        .unwrap();
                    assert!((hit.0 - cell.0).abs() < 0.001 && (hit.1 - cell.1).abs() < 0.001);
                    app.selected.clear();
                    app.left_click((f64::from(after.0), f64::from(after.1)));
                    assert_eq!(app.selected, [id].into());
                    app.selected.clear();
                    app.select_box(
                        (f64::from(after.0) - 2.0, f64::from(after.1) - 2.0),
                        (f64::from(after.0) + 2.0, f64::from(after.1) + 2.0),
                        false,
                    );
                    assert_eq!(app.selected, [id].into());
                    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
                    assert_eq!(
                        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                        save
                    );
                    if export {
                        capture(&app, size, &format!("{name}-ground"), after);
                    }
                    matrix.push(serde_json::json!({"scale":scale,"zoom":zoom,"size":size,"before":before,"after":after}));
                }
            }
        }
        if let Some(out) = std::env::var_os("OPENYR_CAMERA_PROOF") {
            std::fs::write(
                PathBuf::from(out).join("camera-matrix.json"),
                serde_json::to_vec_pretty(&matrix).unwrap(),
            )
            .unwrap();
        }
        println!("EB1 height-4 camera: {} scale/zoom/viewport cases; centered ground, click/box selection, hash {hash:016x} and save bytes preserved",matrix.len());
    }

    #[test]
    fn ground_camera_without_an_authored_height_keeps_flat_centering() {
        let map = yr_render::RenderedMap {
            width: 100,
            height: 100,
            rgba: Vec::new(),
            terrain_coverage: None,
            lighting: None,
            summary: String::new(),
            origin_x: -20,
            origin_y: -40,
            scale: 2,
        };
        let grid = yr_sim::TerrainGrid::from_tiles(0, 0, 2, 2, [(0, 0, 0, 13, 0)].into_iter());
        for (terrain, cell) in [
            (None, (0.5, 0.5)),
            (Some(&grid), (0.5, 0.5)),
            (Some(&grid), (1.5, 1.5)),
            (Some(&grid), (-0.5, 0.5)),
            (Some(&grid), (65536.5, 0.5)),
        ] {
            let mut flat = View {
                cam_x: 0.0,
                cam_y: 0.0,
                zoom: 1.25,
                dirty: false,
            };
            flat.center_on_cell(&map, cell, (632, 600));
            let mut ground = View {
                cam_x: 0.0,
                cam_y: 0.0,
                zoom: 1.25,
                dirty: false,
            };
            ground.center_on_ground(&map, terrain, cell, (632, 600));
            assert_eq!((ground.cam_x, ground.cam_y), (flat.cam_x, flat.cam_y));
        }
    }

    #[test]
    fn radar_navigation_centers_the_world_camera_at_every_zoom() {
        let map = yr_render::RenderedMap {
            width: 10,
            height: 10,
            rgba: Vec::new(),
            terrain_coverage: None,
            lighting: None,
            summary: String::new(),
            origin_x: -90,
            origin_y: -200,
            scale: 2,
        };
        for zoom in [0.25, 1.0, 4.0] {
            let mut view = View {
                cam_x: 0.0,
                cam_y: 0.0,
                zoom,
                dirty: false,
            };
            view.center_on_cell(&map, (21.5, 31.5), (1112, 800));
            let cell = map.px_to_cell(view.cam_x + 556.0 / zoom, view.cam_y + 400.0 / zoom);
            assert!((cell.0 - 21.5).abs() < 0.001 && (cell.1 - 31.5).abs() < 0.001);
            assert!(view.dirty);
        }
    }

    #[test]
    fn radar_orders_use_commands_and_preserve_selection() {
        let mut app = hover_feedback::radar_order_scene();
        let selection = app.selected.clone();
        app.placing = Some(3);
        app.radar_click((12.5, 20.5));
        assert_eq!(app.selected, selection);
        assert!(app.placing.is_none());
        let (x, y) = App::cell_leptons((12.5, 20.5));
        assert_eq!(
            app.pending,
            selection
                .iter()
                .map(|&id| Command::Move { id, x, y })
                .collect::<Vec<_>>()
        );
        app.pending.clear();
        app.attack_move = true;
        app.radar_click((18.5, 7.5));
        let (x, y) = App::cell_leptons((18.5, 7.5));
        assert_eq!(
            app.pending,
            selection
                .iter()
                .map(|&id| Command::AttackMove { id, x, y })
                .collect::<Vec<_>>()
        );
        assert!(!app.attack_move);
        app.pending.clear();
        app.selected.clear();
        app.radar_click((18.5, 7.5));
        assert!(app.radar_drag);
        assert!(
            app.pending.is_empty(),
            "unselected radar navigation sends no sim commands"
        );
    }

    #[test]
    fn save_load_options_mix_with_absolute_frame_ticks() {
        let parse = |args: &str| {
            parse_args(
                &args
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        };
        let opts = parse("game EB1.MMX --load match.oyrsave --frames proof 900 1500 --save later.oyrsave --ticks 3000 --passive").unwrap();
        assert_eq!(opts.ticks, [900, 1500]);
        assert_eq!(opts.end, Some(3000));
        assert!(opts.passive);
        assert_eq!(opts.load, Some(PathBuf::from("match.oyrsave")));
        assert!(parse("game EB1.MMX --save").is_err());
        assert!(parse("game EB1.MMX --frames proof 900 bad").is_err());
        assert!(parse("game EB1.MMX --frames proof 900 --ticks 500").is_err());
        assert!(
            parse("game XMP26S6.MAP --free-for-all --ticks 900")
                .unwrap()
                .free_for_all
        );
        assert!(parse("game XMP26S6.MAP --free-for-all --load match.oyrsave").is_err());
    }

    #[test]
    fn retail_headless_load_keeps_the_army_highlight_without_a_selection_voice() {
        let dir = crate::menu_flow::retail_directory();
        if !dir.is_dir() {
            return;
        }
        let scratch = crate::menu_flow::Scratch::new();
        let mut first = new_app(dir.to_str().unwrap().into(), "EB1.MMX".into(), 1);
        let session = first.load_session().unwrap();
        let tick = session.sim.tick();
        first.session = Some(session);
        let path = scratch.0.join("first.oyrsave");
        first.save_requested = true;
        first.save_path = path.clone();
        let record = |app, name| {
            let folder = scratch.0.join(name);
            headless_frames(app, folder.to_str(), &[tick], Some(tick), true).unwrap();
            (
                std::fs::read(folder.join(format!("frame-{tick:05}.png"))).unwrap(),
                std::fs::read_to_string(folder.join("audio-cues.tsv")).unwrap(),
            )
        };
        let (picture, cues) = record(first, "first");
        assert_eq!(cues.matches("\tSelection\t").count(), 1, "{cues}");
        assert!(!cues.contains("\tResponse\t"), "{cues}");
        let mut next = new_app(dir.to_str().unwrap().into(), "EB1.MMX".into(), 1);
        next.load_path = Some(path);
        let (resumed, cues) = record(next, "resumed");
        assert!(picture == resumed);
        assert!(!cues.contains("\tSelection\t"), "{cues}");
        assert!(!cues.contains("\tResponse\t"), "{cues}");
    }

    #[test]
    fn headless_rejects_ticks_before_a_save_without_touching_outputs() {
        use std::fmt::Write as _;
        use std::fs;
        use yr_app::match_config::{Country, Side};

        let scratch = crate::menu_flow::Scratch::new();
        let game = scratch.0.join("game");
        fs::create_dir(&game).unwrap();
        let map = "FIXTURE.MAP";
        fs::write(game.join(map), "[Map]\nTheater=TEMPERATE\nSize=0,0,2,2\nLocalSize=0,0,2,2\n[IsoMapPack5]\n1=EwAPACABAAEAAAAAAAAAAAAAAAARAAA=\n").unwrap();
        let buildings = Side::Allied.buildings();
        let [vehicle, harvester, tank, infantry] = Side::Allied.force();
        let mut rules = format!("[MultiplayerDialogSettings]\nUnitCount=0\n[VehicleTypes]\n0={vehicle}\n1={harvester}\n2={tank}\n[InfantryTypes]\n0={infantry}\n[BuildingTypes]\n");
        for (index, id) in buildings.iter().enumerate() {
            writeln!(rules, "{index}={id}").unwrap();
        }
        for id in buildings
            .into_iter()
            .chain([vehicle, harvester, tank, infantry])
        {
            writeln!(
                rules,
                "[{id}]\nImage=FIXTURE\nOwner={}",
                Country::America.id()
            )
            .unwrap();
            if id == harvester {
                writeln!(rules, "Harvester=yes").unwrap();
            }
        }
        fs::write(game.join("RULESMD.INI"), rules).unwrap();
        fs::write(game.join("ARTMD.INI"), b"[General]\n").unwrap();
        let mut sprite = [0; 32];
        sprite[..8].copy_from_slice(&[0, 0, 1, 0, 1, 0, 1, 0]);
        fs::write(game.join("FIXTURE.SHP"), sprite).unwrap();
        fs::write(
            game.join("TEMPERATMD.INI"),
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n",
        )
        .unwrap();
        let mut palette = [0; 768];
        palette[3..6].copy_from_slice(&[10, 42, 20]);
        fs::write(game.join("ISOTEM.PAL"), palette).unwrap();
        let mut tile = Vec::new();
        for value in [1u32, 1, 60, 30, 20] {
            tile.extend(value.to_le_bytes());
        }
        tile.extend([0; 52]);
        tile[61] = 13;
        tile.extend([1; 900]);
        fs::write(game.join("CLEAR01.TEM"), tile).unwrap();

        let save = scratch.0.join("match.oyrsave");
        let game = game.to_str().unwrap();
        let save = save.to_str().unwrap();
        let export = |flags: &[&str]| {
            let args = [game, map].into_iter().chain(flags.iter().copied());
            run(&args.map(str::to_owned).collect::<Vec<_>>())
        };
        export(&["--save", save]).unwrap();
        let saved = fs::read(save).unwrap();
        let existing = scratch.0.join("existing");
        let absent = scratch.0.join("absent");
        fs::create_dir(&existing).unwrap();
        let outputs = [
            "audio.wav",
            "audio-cues.tsv",
            "frame-00001.png",
            FRAME_TIMING_FILE,
        ];
        for name in outputs {
            fs::write(existing.join(name), name).unwrap();
        }
        for dir in [&existing, &absent] {
            let error =
                export(&["--load", save, "--frames", dir.to_str().unwrap(), "0", "1"]).unwrap_err();
            assert_eq!(error, "requested tick precedes loaded tick 1");
        }
        for name in outputs {
            assert_eq!(
                fs::read(existing.join(name)).unwrap(),
                name.as_bytes(),
                "{name}"
            );
        }
        assert_eq!(fs::read_dir(&existing).unwrap().count(), outputs.len());
        assert!(!absent.exists());
        println!(
            "Tick 0 rejected before touching the destination, existing audio, cue log or frame."
        );

        export(&["--load", save, "--frames", absent.to_str().unwrap(), "1"]).unwrap();
        assert!(fs::read(absent.join("frame-00001.png"))
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(fs::read(absent.join("audio.wav"))
            .unwrap()
            .starts_with(b"RIFF"));
        assert_eq!(
            fs::read(absent.join("audio-cues.tsv")).unwrap(),
            b"tick\tbus\tevent\tsample\n"
        );
        let timing: serde_json::Value =
            serde_json::from_slice(&fs::read(absent.join(FRAME_TIMING_FILE)).unwrap()).unwrap();
        assert_eq!(timing["audio_frame_count"], 0);
        assert_eq!(
            timing["frames"],
            serde_json::json!([
                {"tick": 1, "audio_start_frame": 0, "audio_end_frame": 0}
            ])
        );
        assert_eq!(fs::read(save).unwrap(), saved);
        println!("Tick 1 accepted with a PNG, WAV and cue log, and the source save stayed byte-identical.");
    }

    #[test]
    fn shadow_union_darkens_ground_once_and_leaves_body_to_its_pass() {
        let sprite = yr_render::sprites::Sprite {
            w: 2,
            h: 1,
            ax: 0,
            ay: 0,
            rgba: vec![0, 0, 0, 128, 240, 180, 20, 255],
        };
        let mut frame = vec![100, 80, 60, 255, 100, 80, 60, 255];
        let mut mask = vec![false; 2];
        for _ in 0..3 {
            blit_sprite(
                &mut frame,
                2,
                1,
                &sprite,
                0.0,
                0.0,
                1.0,
                SpritePass::Shadow(&mut mask),
            );
        }
        assert_eq!(frame, [50, 40, 30, 255, 100, 80, 60, 255]);
        blit_sprite(&mut frame, 2, 1, &sprite, 0.0, 0.0, 1.0, SpritePass::Body);
        assert_eq!(frame, [50, 40, 30, 255, 240, 180, 20, 255]);
    }

    #[test]
    fn voxel_body_coverage_blends_without_becoming_a_ground_shadow() {
        let sprite = yr_render::sprites::Sprite {
            w: 3,
            h: 1,
            ax: 0,
            ay: 0,
            rgba: vec![220, 60, 20, 127, 0, 0, 0, 128, 220, 60, 20, 255],
        };
        let mut frame = [100, 100, 100, 255].repeat(3);
        let mut mask = vec![false; 3];
        blit_sprite(
            &mut frame,
            3,
            1,
            &sprite,
            0.,
            0.,
            1.,
            SpritePass::Shadow(&mut mask),
        );
        assert_eq!(mask, [false, true, false]);
        blit_sprite(&mut frame, 3, 1, &sprite, 0., 0., 1., SpritePass::Body);
        assert_eq!(frame, [160, 80, 60, 255, 50, 50, 50, 255, 220, 60, 20, 255]);
        let mut clear = vec![0; 12];
        blit_sprite(&mut clear, 3, 1, &sprite, 0., 0., 1., SpritePass::Body);
        assert_eq!(&clear[..4], &[220, 60, 20, 127]);
    }

    #[test]
    fn extreme_attachment_offsets_clip_without_coordinate_overflow() {
        let sprite = yr_render::sprites::Sprite {
            w: 2,
            h: 2,
            ax: i32::MIN,
            ay: i32::MIN,
            rgba: vec![255; 16],
        };
        let mut frame = vec![0; 16];
        blit_sprite(&mut frame, 2, 2, &sprite, 0.0, 0.0, 1.0, SpritePass::Body);
        assert_eq!(frame, [0; 16]);
    }
}

#[cfg(test)]
mod service_input_tests {
    use super::*;

    #[test]
    fn service_modes_cancel_placement_and_stale_pointer_orders() {
        let mut app = new_app(String::new(), String::new(), 2);
        app.placing = Some(3);
        app.attack_move = true;
        app.left_down = Some((12.0, 34.0));
        app.right_down = Some((56.0, 78.0));
        app.radar_drag = true;
        app.toggle_service(ServiceMode::Repair);
        assert_eq!(app.service_mode, ServiceMode::Repair);
        assert!(
            app.placing.is_none()
                && !app.attack_move
                && app.left_down.is_none()
                && app.right_down.is_none()
                && !app.radar_drag
        );
        app.toggle_service(ServiceMode::Sell);
        assert_eq!(app.service_mode, ServiceMode::Sell);
        app.toggle_service(ServiceMode::Sell);
        assert_eq!(app.service_mode, ServiceMode::None);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(window) = &self.window {
            window.set_cursor_visible(true);
        }
    }
}

#[cfg(test)]
mod input_tests;
