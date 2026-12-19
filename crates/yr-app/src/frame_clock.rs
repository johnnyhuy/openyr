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
    /// Skip missed redraws without making a late wake the new time origin.
    pub(super) fn frame_sample(&mut self, now: Instant) -> Option<Instant> {
        let late = now.checked_duration_since(self.next_frame)?;
        let period = if self.menu.visible() {
            display_period(None)
        } else {
            self.display_period
        };
        let sample = now - Duration::from_nanos((late.as_nanos() % period.as_nanos()) as u64);
        self.next_frame = sample + period;
        Some(sample)
    }

    pub(super) fn present_match_frame(&mut self, sample: Instant) {
        // A load or resume during this wake may have reset the clock.
        let sample = sample.max(self.last_tick);
        self.advance_clock(sample);
        if let Some(session) = self.session.as_mut().filter(|_| !self.menu.visible()) {
            self.view.dirty |= session.animations.present(self.accum.as_secs_f32());
        }
        self.update_camera(sample, self.camera_size());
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
