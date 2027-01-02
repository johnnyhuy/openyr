use super::{Art, Preview};
use crate::{
    match_config::Country,
    menu::{
        setup::{Field, Setup, COLOR_ORDER, POPUP_ROW_HEIGHT},
        State,
    },
    sidebar::Canvas,
};
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const GRAY: [u8; 4] = [128, 128, 128, 255];

fn country_label(art: &Art, country: Country) -> &str {
    art.label(&format!("Name:{}", country.id()), country.name())
}

fn setting_caption(
    c: &mut Canvas<'_>,
    (x, y): (i32, i32),
    right: i32,
    label: &str,
    color: [u8; 4],
) {
    c.text(
        (x, y),
        &super::draw::fit(c.face, label, right - x),
        color,
        usize::MAX,
    );
}

fn dropdown_arrow(c: &mut Canvas<'_>, (x, y): (i32, i32), right: i32) {
    let face = c.face;
    c.face = face.for_label("v", right - x);
    c.text((x, y), "v", GRAY, 1);
    c.face = face;
}

pub(super) fn draw(
    c: &mut Canvas<'_>,
    art: &Art,
    state: &State,
    preview: Option<&Preview>,
    focus_extra_row: i32,
) {
    let focus_height = 1 + focus_extra_row;
    let free_for_all = state.setup.config.second_computer.is_some();
    let free_for_all_label = art.label("GUI:FreeForAll", "Free For All");
    const HEADING_Y: i32 = 34;
    const PARTICIPANT_Y: i32 = 59;
    let form_face = c.face;
    c.face.0 = form_face
        .0
        .filter(|font| font.lines <= (PARTICIPANT_Y - HEADING_Y) as u32);
    for (x, right, key, label) in [
        (59, 287, "GUI:Players", "Players"),
        (287, 425, "GUI:Side", "Side"),
        (425, 488, "GUI:Color", "Color"),
        (488, 545, "GUI:StartPosition", "Start"),
        (545, 632, "GUI:Team", "Team"),
    ] {
        let label = super::draw::fit(c.face, art.label(key, label), right - x - 4);
        c.text((x, HEADING_Y), &label, YELLOW, 40);
    }
    let rows = preview.map_or(2, |p| {
        p.starts.iter().filter(|s| s.is_some()).count().clamp(2, 8)
    });
    // Arrows start on row 4 and the compact color focus cue starts on row 21.
    c.face.0 = form_face.0.filter(|font| font.lines <= 17);
    for row in 0..rows {
        let y = PARTICIPANT_Y + row as i32 * 26;
        let player = state.setup.participant(row);
        let name = player.map_or("Closed", |p| p.name.as_str());
        let country_name = player.map_or("---", |p| country_label(art, p.country));
        let start = player.and_then(|p| p.start).map_or_else(
            || {
                if player.is_some() {
                    "Auto".into()
                } else {
                    "---".into()
                }
            },
            |p| (p + 1).to_string(),
        );
        let team = player
            .filter(|p| p.team != 0)
            .map_or_else(|| "---".to_string(), |p| p.team.to_string());
        for (x, w, label, field) in [
            (59, 151, name, Field::Name(row)),
            (287, 118, country_name, Field::Country(row)),
            (486, 39, start.as_str(), Field::Start(row)),
            (546, 39, team.as_str(), Field::Team(row)),
        ] {
            bevel(c, x, y, w, 25);
            let focused = state.setup.focus == Some(field);
            let name_field = matches!(field, Field::Name(_));
            let selected = focused && name_field && state.setup.name_selected;
            c.rect(
                (x + 2, y + 2),
                (w - 4, 21),
                if selected {
                    [32, 56, 88, 255]
                } else {
                    [16, 16, 16, 255]
                },
            );
            let compact_label =
                matches!(field, Field::Start(_) | Field::Team(_)) && c.face.width(label) > w - 20;
            let (label_x, width) = if compact_label {
                (x + 2, w - 7)
            } else {
                (x + 4, w - if name_field { 10 } else { 20 })
            };
            let field_face = c.face;
            if matches!(field, Field::Country(_)) {
                c.face = field_face.for_label(label, width);
            }
            let editing = focused && name_field && !selected;
            let fitted = if editing {
                c.face
                    .fit_suffix(label, width)
                    .unwrap_or_else(|| super::draw::fit(c.face, label, width))
            } else {
                super::draw::fit(c.face, label, width)
            };
            c.text(
                (label_x, y + 3),
                &fitted,
                if focused { YELLOW } else { GRAY },
                if editing { 34 } else { 32 },
            );
            c.face = field_face;
            let team_disabled = matches!(field, Field::Team(_)) && free_for_all;
            if player.is_some() && !name_field && !team_disabled {
                if compact_label {
                    c.rect((x + w - 5, y + 9), (3, 1), GRAY);
                    c.pixel(x + w - 4, y + 10, GRAY);
                } else {
                    dropdown_arrow(c, (x + w - 10, y + 4), x + w - 2);
                }
            }
            if state.keyboard_focus && focused {
                c.rect(
                    (x + 3, y + 23 - focus_extra_row),
                    (w - 6, focus_height),
                    YELLOW,
                );
            }
        }
        bevel(c, 423, y, 45, 25);
        let rgb = player.map_or([16; 3], |p| art.colors[usize::from(p.color)]);
        c.rect((425, y + 2), (41, 21), [16, 16, 16, 255]);
        if player.is_some() {
            c.rect((425, y + 2), (22, 21), [rgb[0], rgb[1], rgb[2], 255]);
            dropdown_arrow(c, (453, y + 4), 466);
        }
        if state.setup.focus == Some(Field::Color(row)) {
            c.rect((425, y + 22 - focus_extra_row), (41, focus_height), YELLOW);
        }
    }
    // Checked marks start one pixel below the top of the 18-pixel checkbox.
    c.face.0 = form_face.0.filter(|font| font.lines <= 17);
    let settings_face = c.face;
    for (x, y, right, key, label, field) in [
        (
            71,
            286,
            271,
            "GUI:ShortGame",
            "Short Game",
            Some(Field::ShortGame),
        ),
        (
            71,
            314,
            271,
            "GUI:MCVRepacks",
            "MCV Repacks",
            Some(Field::McvRepacks),
        ),
        (
            71,
            341,
            271,
            "GUI:CratesAppear",
            "Crates Appear",
            Some(Field::Crates),
        ),
        (
            71,
            371,
            271,
            "GUI:Superweapons",
            "Superweapons",
            Some(Field::Superweapons),
        ),
        (
            302,
            369,
            626,
            "GUI:BuildOffAlly",
            "Build Off Ally ConYards",
            None,
        ),
    ] {
        let enabled = field.is_some();
        if let Some(image) = &art.setup_checkbox {
            c.image((x, y), image);
            if !enabled {
                c.shade((x, y), (18, 18));
            }
        } else if enabled {
            c.rect((x, y), (18, 18), [16, 16, 16, 255]);
            bevel(c, x, y, 18, 18);
        }
        if enabled && state.keyboard_focus && state.setup.focus == field {
            c.rect((x, y + 19 - focus_extra_row), (18, focus_height), YELLOW);
        }
        if field.is_some_and(|f| state.setup.value(f) != 0) {
            c.text((x + 4, y + 1), "X", YELLOW, 1);
        }
        setting_caption(
            c,
            (x + 25, y),
            right,
            art.label(key, label),
            if enabled { YELLOW } else { GRAY },
        );
    }
    setting_caption(
        c,
        (302, 286),
        400,
        art.label("GUI:GameSpeed", "Game Speed"),
        GRAY,
    );
    bevel(c, 402, 282, 133, 26);
    c.rect((404, 284), (129, 22), [16, 16, 16, 255]);
    const SPEED_LABEL_X: i32 = 408;
    const SPEED_ARROW_X: i32 = 520;
    const SPEED_INNER_RIGHT: i32 = 533;
    let speed = state.setup.config.speed.label();
    c.face = settings_face.for_label(speed, SPEED_ARROW_X - SPEED_LABEL_X);
    c.text((SPEED_LABEL_X, 286), speed, YELLOW, 16);
    c.face = settings_face;
    dropdown_arrow(c, (SPEED_ARROW_X, 286), SPEED_INNER_RIGHT);
    if state.keyboard_focus && state.setup.focus == Some(Field::Speed) {
        // Two rows keep the cue visible when the menu is scaled down.
        c.rect((404, 304), (129, 2), YELLOW);
    }
    for field in [Field::Credits, Field::Units] {
        let y = Setup::y(field);
        let (key, label) = match field {
            Field::Credits => ("GUI:Credits", "Credits"),
            Field::Units => ("GUI:UnitCount", "Unit Count"),
            _ => continue,
        };
        setting_caption(
            c,
            (302, if field == Field::Units { 341 } else { 314 }),
            400,
            art.label(key, label),
            YELLOW,
        );
        c.face = form_face;
        super::options::slider(
            c,
            art,
            (404, y, 79),
            state.setup.thumb_x(field),
            Some(state.setup.value(field)),
        );
        c.face = settings_face;
        if state.keyboard_focus && state.setup.focus == Some(field) {
            c.rect((404, y + 21 - focus_extra_row), (79, focus_height), YELLOW);
        }
    }
    if state.setup.can_free_for_all() {
        let (x, y, w, _) = Field::FreeForAll.rect();
        if let Some(image) = &art.setup_checkbox {
            c.image((x, y), image);
        } else {
            c.rect((x, y), (18, 18), [16, 16, 16, 255]);
            bevel(c, x, y, 18, 18);
        }
        if free_for_all {
            c.text((x + 4, y + 1), "X", YELLOW, 1);
        }
        setting_caption(c, (x + 25, y), x + w, free_for_all_label, YELLOW);
        if state.keyboard_focus && state.setup.focus == Some(Field::FreeForAll) {
            c.rect(
                (x + 25, y + 17 - focus_extra_row),
                (80, focus_height),
                YELLOW,
            );
        }
    }
    const MODE_Y: i32 = 167;
    const TITLE_Y: i32 = 189;
    const CAPTION_HEIGHT: u32 = (TITLE_Y - MODE_Y) as u32;
    c.face.0 = form_face.0.filter(|font| font.lines <= CAPTION_HEIGHT);
    let mode = if free_for_all {
        free_for_all_label
    } else {
        art.label("GUI:Battle", "Battle")
    };
    let mode = super::draw::fit(c.face, mode, 136);
    c.text(
        (650 + (136 - c.face.width(&mode)) / 2, MODE_Y),
        &mode,
        YELLOW,
        28,
    );
    let title = state.maps.display_title(&state.map_name);
    if let Some((face, title)) = super::draw::fit_map_title(c.face, title, 136) {
        c.face = face;
        c.text(
            (650 + (136 - c.face.width(&title)) / 2, TITLE_Y),
            &title,
            YELLOW,
            usize::MAX,
        );
    }
    c.face = form_face;
    if let (Some(popup), Some((x, y, w, h))) = (state.setup.popup, state.setup.popup_rect()) {
        const LABEL_TOP: i32 = 3;
        let popup_face = form_face.with_max_bitmap_rows(POPUP_ROW_HEIGHT - LABEL_TOP - 1);
        c.rect((x, y), (w, h), [16, 16, 16, 255]);
        for (index, label) in state.setup.choices(popup.field).iter().enumerate() {
            let label = if matches!(popup.field, Field::Country(_)) {
                country_label(art, Country::ALL[index])
            } else {
                label
            };
            let enabled = state.setup.available(popup.field, index);
            let at = y + index as i32 * POPUP_ROW_HEIGHT;
            if popup.selected == index {
                c.rect(
                    (x + 1, at + 1),
                    (w - 2, POPUP_ROW_HEIGHT - 2),
                    [64, 24, 16, 255],
                );
            }
            let inset = if matches!(popup.field, Field::Color(_)) {
                let [r, g, b] = art.colors[usize::from(COLOR_ORDER[index])];
                c.rect((x + 5, at + 4), (16, 14), [r, g, b, 255]);
                if !enabled {
                    c.shade((x + 5, at + 4), (16, 14));
                }
                26
            } else {
                4
            };
            let label_width = w - inset - 4;
            c.face = popup_face.for_label(label, label_width);
            c.text(
                (x + inset, at + LABEL_TOP),
                &super::draw::fit(c.face, label, label_width),
                if enabled { YELLOW } else { GRAY },
                32,
            );
        }
        c.rect((x, y), (w, 1), [160, 188, 192, 255]);
        c.rect((x, y), (1, h), [160, 188, 192, 255]);
        c.rect((x + w - 1, y), (1, h), [104, 120, 128, 255]);
        c.rect((x, y + h - 1), (w, 1), [104, 120, 128, 255]);
        c.face = form_face;
    }
}
pub(super) fn bevel(c: &mut Canvas<'_>, x: i32, y: i32, w: i32, h: i32) {
    let edge = [160, 188, 192, 255];
    let shadow = [104, 120, 128, 255];
    let corner = [128, 156, 160, 255];
    c.rect((x, y), (w - 1, 1), edge);
    c.rect((x, y), (1, h - 1), edge);
    c.rect((x + 1, y + 1), (w - 1, 1), shadow);
    c.rect((x + 1, y + 1), (1, h - 1), shadow);
    c.rect((x, y + h - 2), (w - 1, 1), edge);
    c.rect((x + w - 2, y), (1, h - 1), edge);
    c.rect((x + 1, y + h - 1), (w - 1, 1), shadow);
    c.rect((x + w - 1, y + 1), (1, h - 1), shadow);
    for point in [
        (x + w - 1, y),
        (x + w - 2, y + 1),
        (x + 1, y + h - 2),
        (x, y + h - 1),
    ] {
        c.pixel(point.0, point.1, corner);
    }
}
