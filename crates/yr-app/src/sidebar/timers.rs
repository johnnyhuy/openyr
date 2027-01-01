//! Public device clocks sit beside the sidebar regardless of the selected tab.
use super::*;

fn remaining(left: u32, held: bool, speed: GameSpeed) -> String {
    if left == 0 {
        return if held { "Hold" } else { "Ready" }.into();
    }
    let seconds = left.div_ceil(speed.ticks_per_second());
    let suffix = if held { " Hold" } else { "" };
    format!("{}:{:02}{suffix}", seconds / 60, seconds % 60)
}

pub(super) fn draw(canvas: &mut Canvas<'_>, s: &Session) {
    let right = canvas.width.saturating_sub(WIDTH) as i32 - 6;
    let mut y = canvas.height as i32 - 6;
    for timer in s.sim.public_timers() {
        let name = s
            .power_labels
            .get(&timer.power)
            .map_or("Power", String::as_str);
        let owner = if timer.owner == yr_sim::OWNER_PLAYER {
            "You".to_owned()
        } else {
            let index = s
                .match_config
                .participants()
                .position(|(owner, _)| owner == timer.owner)
                .unwrap_or(usize::from(timer.owner));
            format!("P{}", index + 1)
        };
        let warning = if s.device_alerts.contains_key(&(timer.power, timer.owner)) {
            "Detected  "
        } else {
            ""
        };
        let text = format!(
            "{warning}{owner}  {name}  {}",
            remaining(timer.left, timer.held, s.match_config.speed)
        );
        let Some(label) = canvas.face.fit_suffix(&text, right - 8) else {
            continue;
        };
        let w = canvas.face.width(&label);
        let h = canvas.face.line_height() + 4;
        y -= h;
        if y < 0 {
            break;
        }
        let color = s
            .owner_colors
            .get(usize::from(timer.owner))
            .copied()
            .unwrap_or([255; 3]);
        canvas.label_background(right - w - 8, y, w + 8, h);
        canvas.rect(
            (right - w - 8, y),
            (3, h),
            [color[0], color[1], color[2], 255],
        );
        canvas.text(
            (right - w - 2, y + 2),
            &label,
            if timer.held { GOLD } else { TEXT },
            NAME_COLS,
        );
    }
}

#[test]
fn public_powers_round_up_and_distinguish_hold_from_ready() {
    for speed in [GameSpeed::Normal, GameSpeed::Fast] {
        let minute = speed.ticks_per_second() * 60;
        assert_eq!(remaining(minute + 1, false, speed), "1:01");
        assert_eq!(remaining(minute, true, speed), "1:00 Hold");
        assert_eq!(remaining(1, false, speed), "0:01");
        assert_eq!(remaining(0, false, speed), "Ready");
        assert_eq!(remaining(0, true, speed), "Hold");
    }
}
