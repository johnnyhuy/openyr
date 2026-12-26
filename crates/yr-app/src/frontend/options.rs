use super::{setup::bevel, Art};
use crate::{
    menu::{options::Slider, setup::THUMB_WIDTH, State},
    sidebar::{text::Typeface, Canvas},
};

const YELLOW: [u8; 4] = [255, 255, 0, 255];
const DISABLED: [u8; 4] = [140, 140, 140, 255];
const VALUE_WELL_WIDTH: i32 = 48;
const SLIDER_HEIGHT: i32 = 22;
const SLIDER_BEVEL: i32 = 2;
// Ten fallback digits cover the largest bounded Skirmish credit value.
const MAX_VALUE_LABEL_WIDTH: i32 = 80;

// The track darkens the background by one RGB565 quantum.
pub(super) fn slider(
    c: &mut Canvas<'_>,
    art: &Art,
    (x, y, width): (i32, i32, i32),
    thumb: i32,
    value: Option<i64>,
) {
    let label = value.map(|value| value.to_string());
    let label_face = if label.as_ref().is_some_and(|label| {
        c.face.width(label) > MAX_VALUE_LABEL_WIDTH
            || c.face
                .0
                .is_some_and(|font| font.lines > (SLIDER_HEIGHT - 2) as u32)
    }) {
        Typeface(None)
    } else {
        c.face
    };
    let label_width = label.as_ref().map_or(0, |label| label_face.width(label));
    let well_width = VALUE_WELL_WIDTH.max(label_width + 2);
    let well_extent = if label.is_some() { well_width + 2 } else { 0 };
    bevel(
        c,
        x - SLIDER_BEVEL,
        y - SLIDER_BEVEL,
        width + 2 * SLIDER_BEVEL + well_extent,
        SLIDER_HEIGHT + 2 * SLIDER_BEVEL,
    );
    for py in y..y + SLIDER_HEIGHT {
        for px in x..x + width {
            let at = ((py as u32 * c.width + px as u32) * 4) as usize;
            for (channel, (mask, step)) in [(248, 8), (252, 4), (248, 8)].into_iter().enumerate() {
                c.frame[at + channel] = (c.frame[at + channel] & mask).saturating_sub(step);
            }
        }
    }
    if let Some(im) = &art.setup_thumb {
        c.image((thumb, y), im);
    } else {
        c.rect(
            (thumb, y),
            (THUMB_WIDTH, SLIDER_HEIGHT),
            [128, 128, 128, 255],
        );
        bevel(c, thumb, y, THUMB_WIDTH, SLIDER_HEIGHT);
    }
    if let Some(label) = label {
        let end = x + width;
        c.rect((end, y - 1), (1, 24), [160, 188, 192, 255]);
        c.rect((end + 1, y - 1), (1, 24), [104, 120, 128, 255]);
        c.pixel(end + 1, y + 22, [128, 156, 160, 255]);
        c.pixel(end, y + 23, [128, 156, 160, 255]);
        if well_width > VALUE_WELL_WIDTH {
            c.rect((end + 2, y), (well_width, SLIDER_HEIGHT), [16, 16, 16, 255]);
        } else if let Some(im) = &art.setup_well {
            c.image((end + 2, y), im);
        }
        let face = c.face;
        c.face = label_face;
        c.text(
            (end + 1 + (well_width - label_width) / 2, y + 2),
            &label,
            YELLOW,
            16,
        );
        c.face = face;
    }
}

fn caption(
    c: &mut Canvas<'_>,
    art: &Art,
    at: (i32, i32),
    key: &str,
    fallback: &str,
    enabled: bool,
) {
    c.text(
        at,
        art.label(key, fallback),
        if enabled { YELLOW } else { DISABLED },
        80,
    );
}

pub(super) fn draw(c: &mut Canvas<'_>, art: &Art, state: &State) {
    for (y, key, label) in [
        (29, "GUI:DisplayOptions", "Display Options"),
        (151, "GUI:GameOptions", "Game Options"),
        (273, "GUI:UIOptions", "UI Options"),
        (413, "GUI:AudioOptions", "Audio Options"),
    ] {
        caption(c, art, (30, y), key, label, true);
    }
    for (x, y, key, label) in [
        (134, 62, "GUI:VisualDetails", "Visual Details"),
        (351, 62, "GUI:SetResolution", "Set Game Resolution"),
        (138, 184, "GUI:Difficulty", "Difficulty"),
    ] {
        caption(c, art, (x, y), key, label, false);
    }
    for (x, y, value) in [(134, 86, 169), (138, 208, 84)] {
        slider(c, art, (x, y, 181), x + value, None);
        c.shade((x, y), (181, 22));
    }
    for (right, y, key, label) in [
        (315, 62, "GUI:High", "High"),
        (319, 184, "GUI:Normal", "Normal"),
    ] {
        let text = art.label(key, label);
        c.text((right - c.face.width(text), y), text, DISABLED, 24);
    }
    bevel(c, 349, 84, 185, 29);
    if let Some(im) = art.scrollbar.get(1) {
        c.image((513, 87), im);
    }
    c.text((354, 88), "Window size", DISABLED, 24);
    const CHECKBOX_SIZE: i32 = 18;
    const CHECKBOX_LABEL_X: i32 = 166;
    const CHECKBOX_RIGHT: i32 = 336;
    // Keep the last two rows clear for the compact Tooltips underline.
    let body_face = c.face;
    c.face.0 = body_face
        .0
        .filter(|font| font.lines <= (CHECKBOX_SIZE - 2) as u32);
    for (y, key, label, checked, enabled) in [
        (
            306,
            "GUI:Tooltips",
            "Tooltips",
            state.settings.tooltips,
            true,
        ),
        (330, "GUI:TargetLines", "Target Lines", false, false),
        (354, "GUI:ShowHidden", "See Hidden Objects", false, false),
    ] {
        let image = if checked {
            art.checked_box.as_ref()
        } else {
            art.setup_checkbox.as_ref()
        };
        if let Some(im) = image {
            c.image((140, y), im);
        } else {
            bevel(c, 140, y, CHECKBOX_SIZE, CHECKBOX_SIZE);
            if checked {
                c.text((144, y), "X", YELLOW, 1);
            }
        }
        if !enabled {
            c.shade((140, y), (CHECKBOX_SIZE, CHECKBOX_SIZE));
        }
        let label = super::draw::fit(
            c.face,
            art.label(key, label),
            CHECKBOX_RIGHT - CHECKBOX_LABEL_X,
        );
        c.text(
            (CHECKBOX_LABEL_X, y),
            &label,
            if enabled { YELLOW } else { DISABLED },
            80,
        );
    }
    c.face = body_face;
    const SCROLL_CAPTION_Y: i32 = 306;
    const SCROLL_CAPTION_GAP: i32 = 4;
    let (x, y, w, _) = Slider::Scroll.rect();
    let speed = match state.settings.scroll {
        0..=2 => "Slow",
        3 => "Medium",
        _ => "Fast",
    };
    let caption_rows = (y - SLIDER_BEVEL - SCROLL_CAPTION_Y) as u32;
    c.face.0 = body_face.0.filter(|font| {
        font.lines <= caption_rows && body_face.width(speed) + SCROLL_CAPTION_GAP < w
    });
    let speed_x = x + w - c.face.width(speed);
    let label = super::draw::fit(
        c.face,
        art.label("GUI:ScrollRate", "Scroll Rate"),
        speed_x - SCROLL_CAPTION_GAP - x,
    );
    c.text((x, SCROLL_CAPTION_Y), &label, YELLOW, 80);
    c.text((speed_x, SCROLL_CAPTION_Y), speed, YELLOW, 16);
    c.face = body_face;
    slider(
        c,
        art,
        (x, y, w),
        Slider::Scroll.thumb(state.settings.scroll),
        None,
    );
    const VOLUME_CAPTION_Y: i32 = 445;
    let body_face = c.face;
    for ((field, key, label), value) in [
        (Slider::Music, "GUI:MusicVolume", "Music Volume"),
        (Slider::Sound, "GUI:SoundVolume", "Sound Volume"),
        (Slider::Voice, "GUI:VoiceVolume", "Voice Volume"),
    ]
    .into_iter()
    .zip(state.settings.volume)
    {
        let (x, y, w, _) = field.rect();
        let caption_width = w + VALUE_WELL_WIDTH + 2;
        let caption_rows = (y - SLIDER_BEVEL - VOLUME_CAPTION_Y) as u32;
        c.face.0 = body_face.0.filter(|font| font.lines <= caption_rows);
        let label = super::draw::fit(c.face, art.label(key, label), caption_width);
        c.text(
            (
                x + (caption_width - c.face.width(&label)) / 2,
                VOLUME_CAPTION_Y,
            ),
            &label,
            YELLOW,
            usize::MAX,
        );
        c.face = body_face;
        slider(c, art, (x, y, w), field.thumb(value), Some(value.into()));
    }
}

pub(super) fn keyboard(c: &mut Canvas<'_>, art: &Art, state: &State) {
    let title = art.label("GUI:CustomizeKeyboard", "Customize Keyboard");
    c.text(
        (104 + (439 - c.face.width(title)) / 2, 73),
        title,
        YELLOW,
        64,
    );
    for (x, y, key, label) in [
        (95, 111, "GUI:Category", "Category"),
        (336, 111, "GUI:Commands", "Commands"),
        (95, 330, "GUI:CurrentShortcut", "Current Hotkey"),
        (96, 379, "GUI:PressShortcut", "Assign new Hotkey"),
        (95, 432, "GUI:CurAssignedTo", "Currently assigned to"),
    ] {
        caption(c, art, (x, y), key, label, true);
    }
    bevel(c, 93, 133, 212, 29);
    c.text((97, 137), "Control", YELLOW, 40);
    bevel(c, 95, 167, 208, 147);
    caption(c, art, (104, 159), "GUI:Description", "Description", true);
    c.text((105, 178), "Move and attack enemies", YELLOW, 40);
    c.text((105, 197), "along the way.", YELLOW, 40);
    bevel(c, 334, 131, 209, 183);
    c.rect((337, 134), (203, 19), [144, 0, 0, 255]);
    c.text((339, 134), "Attack Move", YELLOW, 40);
    c.text((95, 349), state.settings.attack_key.label(), YELLOW, 8);
    bevel(c, 94, 396, 191, 28);
    let proposed = if state.awaiting_key {
        "Press a key"
    } else {
        state
            .proposed_key
            .map_or("Select to edit", |key| key.label())
    };
    const PROMPT_Y: i32 = 400;
    // The compact focus underline starts at y=420.
    const PROMPT_ROWS: u32 = (420 - PROMPT_Y) as u32;
    let body_face = c.face;
    c.face.0 = body_face.0.filter(|font| font.lines <= PROMPT_ROWS);
    c.text((99, PROMPT_Y), proposed, YELLOW, 32);
    c.face = body_face;
    let assigned = if state.reserved_key {
        "Reserved"
    } else if state.proposed_key == Some(state.settings.attack_key) {
        "Attack Move"
    } else {
        " "
    };
    c.text((95, 452), assigned, YELLOW, 32);
    const ACTION_WIDTH: i32 = 126;
    const ACTION_HEIGHT: i32 = 25;
    const ACTION_TEXT_INSET: i32 = 3;
    // Leave room for the compact focus underline even when focus is elsewhere.
    const ACTION_TEXT_ROWS: u32 = (ACTION_HEIGHT - ACTION_TEXT_INSET - 2) as u32;
    c.face.0 = body_face.0.filter(|font| font.lines <= ACTION_TEXT_ROWS);
    for (y, key, label, enabled) in [
        (398, "GUI:Assign", "Assign", state.proposed_key.is_some()),
        (452, "GUI:ResetAll", "Reset All", true),
    ] {
        c.rect((336, y), (ACTION_WIDTH, ACTION_HEIGHT), [96, 12, 4, 255]);
        bevel(c, 336, y, ACTION_WIDTH, ACTION_HEIGHT);
        let text = super::draw::fit(c.face, art.label(key, label), ACTION_WIDTH - 4);
        c.text(
            (
                336 + (ACTION_WIDTH - c.face.width(&text)) / 2,
                y + ACTION_TEXT_INSET,
            ),
            &text,
            if enabled { YELLOW } else { DISABLED },
            usize::MAX,
        );
    }
    c.face = body_face;
}
