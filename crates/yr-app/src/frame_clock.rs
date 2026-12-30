//! Schedule the window separately from the fixed simulation tick.
use super::*;

// Keep fractional rates such as 59.94 Hz. Some monitors return no rate.
pub(super) fn display_period(millihertz: Option<u32>) -> Duration {
    let rate = millihertz
        .filter(|&r| r >= 48_000)
        .unwrap_or(60_000)
        .min(240_000);
    Duration::from_nanos(1_000_000_000_000u64.div_ceil(u64::from(rate)))
}

pub(super) fn window_period(window: &Window) -> Duration {
    display_period(
        window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz()),
    )
}

impl App {
    /// Direct launch can spend hundreds of milliseconds in window setup
    /// after returning from resumed. Count from the first frame or input.
    fn start_direct_clock(&mut self, now: Instant) {
        if self.direct_start_pending {
            self.direct_start_pending = false;
            self.last_tick = now;
            self.next_frame = now;
        }
    }

    pub(super) fn start_clock_for_event(&mut self, event: &WindowEvent, now: Instant) {
        match event {
            WindowEvent::RedrawRequested if self.can_redraw() => self.start_direct_clock(now),
            WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::CursorMoved { .. }
            | WindowEvent::KeyboardInput { .. }
            | WindowEvent::CloseRequested => self.start_direct_clock(now),
            _ => {}
        }
    }

    /// Latest scheduled sample and its period, without consuming a redraw.
    pub(super) fn due_frame(&self, now: Instant) -> Option<(Instant, Duration)> {
        let late = now.checked_duration_since(self.next_frame)?;
        let period = if self.menu.visible() {
            display_period(None)
        } else {
            self.display_period
        };
        let sample = now - Duration::from_nanos((late.as_nanos() % period.as_nanos()) as u64);
        Some((sample, period))
    }

    /// Skip missed redraws without making a late wake the new time origin.
    pub(super) fn frame_sample(&mut self, now: Instant) -> Option<Instant> {
        // A scheduled wake can arrive before any redraw, including when covered.
        self.start_direct_clock(now);
        let (sample, period) = self.due_frame(now)?;
        self.next_frame = sample + period;
        Some(sample)
    }

    pub(super) fn present_match_frame(&mut self, sample: Instant) {
        // A load or resume during this wake may have reset the clock.
        let sample = sample.max(self.last_tick);
        if !self.advance_clock(sample) {
            self.check_pending_click(ClickCheck::IfReady);
        }
        self.sample_match_motion();
        self.update_camera(sample, self.camera_size());
    }

    pub(super) fn sample_match_motion(&mut self) {
        if let Some(session) = self.session.as_mut().filter(|_| !self.menu.visible()) {
            self.view.dirty |= session.present_motion(self.accum.as_secs_f32());
        }
    }
}

/// The simulation counter changes every tick, even during a single redraw.
pub(super) struct MatchTitle {
    updated: Instant,
    tick: u64,
    selected: usize,
    mode: &'static str,
    outcome: Outcome,
}

impl App {
    fn title_mode(&self) -> &'static str {
        if self.placing.is_some() {
            " | PLACING"
        } else if self.attack_move {
            " | ATTACK-MOVE"
        } else {
            ""
        }
    }

    pub(super) fn match_title_text(&self) -> String {
        let session = self.session.as_ref().expect("match title needs a session");
        let groups = session.sim.ai().map_or(0, |ai| ai.groups_sent());
        format!(
            "OpenYR: {} | ${} | tick {} | AI groups {groups} | {} selected{} | {:?}",
            self.map_name,
            session.sim.credits(),
            session.sim.tick(),
            self.selected.len(),
            self.title_mode(),
            session.outcome,
        )
    }

    pub(super) fn next_match_title(&mut self, now: Instant) -> Option<String> {
        let session = self.session.as_ref()?;
        let title = MatchTitle {
            updated: now,
            tick: session.sim.tick(),
            selected: self.selected.len(),
            mode: self.title_mode(),
            outcome: session.outcome,
        };
        // Selection, mode and results are immediate. Batch changing counters
        // so macOS does not relayout the title bar on every simulation tick.
        if self.last_title.as_ref().is_some_and(|old| {
            old.selected == title.selected
                && old.mode == title.mode
                && old.outcome == title.outcome
                && (old.tick == title.tick
                    || now.saturating_duration_since(old.updated) < Duration::from_millis(250))
        }) {
            return None;
        }
        self.last_title = Some(title);
        Some(self.match_title_text())
    }
}

#[test]
fn redraw_deadlines_keep_phase_and_skip_missed_frames() {
    let mut app = new_app(String::new(), String::new(), 1);
    assert_eq!(display_period(None), Duration::from_nanos(16_666_667));
    assert_eq!(display_period(Some(0)), display_period(None));
    assert_eq!(
        display_period(Some(59_940)),
        Duration::from_nanos(16_683_351)
    );
    assert_eq!(
        display_period(Some(u32::MAX)),
        display_period(Some(240_000))
    );
    for hz in [60, 120, 144] {
        let start = Instant::now();
        let period = display_period(Some(hz * 1000));
        app.display_period = period;
        app.next_frame = start;
        for frame in 0..600 {
            let jitter = if frame % 2 == 0 {
                period * 3 / 4
            } else {
                period / 10
            };
            let due = start + frame * period;
            assert_eq!(app.frame_sample(due + jitter), Some(due));
            assert_eq!(app.next_frame, due + period);
            assert_eq!(app.frame_sample(due + jitter), None);
        }
        let late = start + 608 * period + Duration::from_millis(3);
        assert_eq!(app.frame_sample(late), Some(start + 608 * period));
        assert_eq!(app.next_frame, start + 609 * period);
    }
}
