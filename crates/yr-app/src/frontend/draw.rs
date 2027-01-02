use super::{message, Art};
use crate::{
    menu::{Button, Layout, LoadStage, Page, State, FRONT_FOLDER_PICKER_AVAILABLE},
    movie::Frame,
    sidebar::{art::Image, text::Typeface, Canvas},
};
pub struct Scene<'a> {
    pub state: &'a State,
    pub movie: Option<&'a Frame>,
    pub preview: Option<&'a super::Preview>,
    pub phase: u64,
    pub cursor: (f64, f64),
}
const LABEL_PADDING: i32 = 12;
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const WHITE: [u8; 4] = [220, 232, 240, 255];
pub fn draw(frame: &mut [u8], width: u32, height: u32, art: &Art, scene: Scene<'_>) {
    if (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        != Some(frame.len())
    {
        return;
    }
    let s = scene.state;
    let l = Layout::for_state(s, width, height);
    if l.scale <= 0.0 {
        return;
    }
    // A one-row underline can fall between sampled rows when scaled down.
    let focus_extra_row = i32::from(l.scale < 1.0);
    let focus_height = 1 + focus_extra_row;
    let mut pixels = vec![0; 800 * 600 * 4];
    let mut c = Canvas {
        frame: &mut pixels,
        width: 800,
        height: 600,
        face: Typeface(art.font.as_ref()),
    };
    c.rect((0, 0), (800, 600), [12, 12, 16, 255]);
    if s.page == Page::ChooseMap {
        if let Some(im) = art.chooser_background.as_ref().or(art.background.as_ref()) {
            c.image((0, 0), im);
        }
    } else if s.page == Page::Skirmish {
        if let Some(im) = art.setup_background.as_ref().or(art.background.as_ref()) {
            c.image((0, 0), im);
        }
    } else if matches!(s.page, Page::Main | Page::SinglePlayer | Page::Exit) {
        if let Some(v) = scene.movie {
            // The observed movie is 632x570, including its own frame border.
            picture(&mut c, (0, 0, 632, 570), v.width, v.height, &v.rgba);
        } else if let Some(im) = &art.background {
            c.image((0, 0), im);
        }
    } else if s.page == Page::Score {
        if let Some(im) = art.score.background.as_ref().or(art.background.as_ref()) {
            c.image((0, 0), im);
        }
    } else if let Some(im) = &art.background {
        c.image((0, 0), im);
    }
    if let Some(im) = &art.status {
        c.image((0, 568), im);
    }
    let map_top =
        s.page == Page::ChooseMap || (s.page == Page::Skirmish && scene.preview.is_some());
    if let Some(im) = art.top.get(usize::from(map_top)) {
        c.image((632, 0), im);
    }
    if map_top {
        if let Some(map) = scene.preview {
            map_preview(
                &mut c,
                map,
                &art.start_markers,
                s.page == Page::ChooseMap,
                l.scale,
            );
        } else {
            c.rect((643, 37), (146, 114), [0, 0, 0, 255]);
        }
    } else if let Some(im) = art
        .warning
        .get(scene.phase as usize % art.warning.len().max(1))
    {
        c.image((670, 48), im);
    }
    for y in (199..577).step_by(42) {
        if let Some(im) = &art.button_back {
            c.image((632, y), im);
        }
    }
    if let Some(im) = &art.bottom {
        c.image((632, 577), im);
    }
    let title = match s.page {
        Page::Main => art.label("GUI:MainMenu", "Main menu"),
        Page::SinglePlayer => art.label("GUI:SinglePlayer", "Solo play"),
        Page::Skirmish => art.label("GUI:SkirmishGame", "Skirmish Game"),
        Page::ChooseMap => art.label("GUI:ChooseMap", "Choose Map"),
        Page::Load => art.label("GUI:LoadGame", "Saved matches"),
        Page::Delete => art.label("GUI:DeleteGame", "Delete saved match"),
        Page::Options => art.label("GUI:OptionsMenu", "Options"),
        Page::Keyboard => art.label("GUI:KeyboardOptions", "Keyboard Options"),
        Page::Controls => "OpenYR controls",
        Page::Score => art.label("GUI:SkirmishScore", "Skirmish Score"),
        _ => "OpenYR",
    };
    let (title_x, title_width) = if s.page == Page::ChooseMap {
        (634, 164)
    } else {
        (635, 163)
    };
    let saved_list = matches!(s.page, Page::Load | Page::Delete);
    let body_face = c.face;
    if saved_list {
        c.face = body_face.for_label(title, title_width - LABEL_PADDING);
    }
    heading(
        &mut c,
        title_x,
        if map_top { 3 } else { 9 },
        title_width,
        title,
        s.heading_refreshed || matches!(s.page, Page::Options | Page::Keyboard),
    );
    c.face = body_face;
    if s.page == Page::Skirmish {
        super::setup::draw(&mut c, art, s, scene.preview, focus_extra_row);
    }
    if s.page == Page::ChooseMap {
        chooser(&mut c, art, s, scene.preview);
    }
    if saved_list {
        crate::menu::draw_saved_list(&mut c, s, 556, 526, [80, 24, 16, 255]);
    }
    match &s.page {
        Page::Options => super::options::draw(&mut c, art, s),
        Page::Keyboard => super::options::keyboard(&mut c, art, s),
        Page::Score => super::score::draw(&mut c, art, s),
        Page::Controls => {
            c.text(
                (32, 80),
                &format!("Audio: {}", if s.muted { "off" } else { "on" }),
                WHITE,
                48,
            );
            c.text((32, 112), &format!("World zoom: {}%", s.zoom), WHITE, 48);
            let hint = if FRONT_FOLDER_PICKER_AVAILABLE {
                "Choose the game data folder through macOS."
            } else {
                "Set OPENYR_GAMEDIR before launch to use another folder."
            };
            let face = c.face;
            if face.width(hint) > 568 {
                c.face = Typeface(None);
            }
            c.text((32, 160), hint, WHITE, 64);
            c.face = face;
        }
        Page::Confirm(intent) => {
            let text = match intent {
                crate::menu::Intent::Delete(_) => "Delete this saved match permanently?",
                crate::menu::Intent::Save(_) => "Replace this saved match?",
                crate::menu::Intent::Load(_) | crate::menu::Intent::QuickLoad(_) => {
                    "Load this saved match?"
                }
            };
            centered(&mut c, 0, 80, 632, text, YELLOW);
            crate::menu::confirmation::draw(&mut c, l, intent, s.message_scroll);
        }

        Page::Exit => centered(&mut c, 0, 380, 632, "Exit OpenYR?", YELLOW),
        Page::Loading => {
            centered(&mut c, 0, 80, 632, "Loading", YELLOW);
            if let Some(name) = crate::loading::name_label(c.face, &s.loading.name, 568) {
                c.text(
                    (316 - c.face.width(&name) / 2, 124),
                    &name,
                    WHITE,
                    usize::MAX,
                );
            }
            let body_face = c.face;
            let stage = s.loading.stage.label();
            c.face = body_face.for_label(stage, 620);
            centered(&mut c, 0, 168, 632, stage, YELLOW);
            // Indeterminate activity, not a fabricated percentage of work.
            let x = 64 + (scene.phase % 46) as i32 * 10;
            c.rect((32, 212), (568, 4), [40, 40, 48, 255]);
            c.rect((x, 212), (72, 4), YELLOW);
            let hint = "Escape or Enter cancels loading.";
            c.face = body_face.for_label(hint, 620);
            centered(&mut c, 0, 248, 632, hint, WHITE);
            c.face = body_face;
        }
        Page::Message { text, .. } => {
            let (first, rows, _) = message::viewport(c.face, text, s.message_scroll);
            for (i, line) in message::lines(c.face, text)
                .skip(first)
                .take(rows)
                .enumerate()
            {
                c.text(
                    (
                        message::LEFT,
                        message::TOP + i as i32 * message::line_step(c.face),
                    ),
                    line,
                    WHITE,
                    usize::MAX,
                );
            }
        }
        _ => {}
    }
    let hovered = l.hit(s, scene.cursor);
    let button_focus = s.keyboard_focus
        && match s.page {
            Page::Skirmish => s.setup.focus.is_none(),
            Page::ChooseMap => !s.maps.list_focus,
            _ => true,
        };
    let mut moving: [Option<&Image>; 9] = std::array::from_fn(|row| {
        s.transition
            .as_ref()
            .and_then(|transition| transition.frame(row, scene.phase))
            .and_then(|i| art.buttons.get(i))
    });
    let buttons = s.buttons();
    for (index, (button, enabled)) in buttons.iter().copied().enumerate() {
        let (x, y, w, h) = l.button(index, button);
        if matches!(
            button,
            Button::Slider(_)
                | Button::Tooltips
                | Button::NewKey
                | Button::AssignKey
                | Button::ResetKeys
        ) {
            if button_focus && s.focus == index && enabled {
                c.rect((x, y + h - focus_height), (w, focus_height), YELLOW);
            }
            continue;
        }
        let is_hovered = hovered == Some(button);
        if x == 644 && (199..=535).contains(&y) {
            let animation = &mut moving[((y - 199) / 42) as usize];
            let show_button = is_hovered || (button_focus && s.focus == index);
            if animation.is_some() && !show_button {
                continue;
            }
            // The button's transparent pixels should expose the shell backing.
            *animation = None;
        }
        let phase = s.button_phase(button, scene.phase, is_hovered);
        if let Some(im) = art
            .buttons
            .get(phase)
            .or_else(|| art.buttons.get(4))
            .or_else(|| art.buttons.get(2))
        {
            c.image((x, y), im);
        } else {
            c.rect((x, y), (w, h), [90, 16, 8, 255]);
        }
        if !enabled {
            c.shade((x, y), (w, h));
        }
        let label = match button {
            Button::SinglePlayer => art.label("GUI:SinglePlayer", "Solo play"),
            Button::Internet => art.label("GUI:Internet", "Online"),
            Button::Network => art.label("GUI:Network", "LAN"),
            Button::Movies => art.label("GUI:MoviesAndCredits", "Movies / credits"),
            Button::Campaign => art.label("GUI:NewCampaign", "Campaign"),
            Button::Skirmish => art.label("GUI:Skirmish", "Match setup"),
            Button::MainMenu => art.label("GUI:MainMenu", "Main menu"),
            Button::Start => art.label("GUI:StartGame", "Start match"),
            Button::ChooseMap => art.label("GUI:ChooseMap", "Choose Map"),
            Button::UseMap => art.label("GUI:UseMap", "Use Map"),
            Button::GenerateMap => art.label("GUI:RandomMap", "Random Map"),
            Button::Folder => "Game data folder",
            Button::Keyboard => art.label("GUI:Keyboard", "Keyboard"),
            Button::Controls if s.page == Page::Options => "OpenYR controls",
            Button::Back if s.page == Page::Options => art.label("GUI:MainMenu", "Main Menu"),
            Button::Controls => art.label("GUI:Options", "Controls"),
            Button::Load => art.label("GUI:LoadGame", "Restore"),
            Button::Delete => art.label("GUI:DeleteGame", "Delete saved match"),
            Button::Quit => art.label("GUI:ExitGame", "Exit"),
            Button::Restart => art.label("GUI:Restart", "Restart"),
            Button::Continue => art.label("GUI:Continue", "Continue"),
            Button::Back if matches!(s.page, Page::ChooseMap | Page::Loading) => {
                art.label("GUI:Cancel", "Cancel")
            }
            Button::Back => art.label("GUI:Back", "Return"),
            Button::Mute => {
                if s.muted {
                    "Enable audio"
                } else {
                    "Mute audio"
                }
            }
            Button::ZoomIn => "Zoom in",
            Button::ZoomOut => "Zoom out",
            Button::EdgeScroll => {
                if s.edge_scroll {
                    "Edge scroll off"
                } else {
                    "Edge scroll on"
                }
            }
            Button::Accept => art.label("GUI:Yes", "Confirm"),
            Button::Decline => art.label("GUI:No", "Keep current"),
            _ => "",
        };
        const FOCUS_BOTTOM_INSET: i32 = 6;
        let text_y = |face: Typeface<'_>| y + (h - face.line_height() + 1) / 2;
        let body_face = c.face;
        // Compact layouts move the top of the underline one row up.
        let caption_end = y + h - FOCUS_BOTTOM_INSET - 1;
        let caption_width = w - LABEL_PADDING;
        c.face.0 = body_face.0.filter(|font| {
            let height_fits = text_y(body_face) + font.lines as i32 <= caption_end;
            let fallback_fits = Typeface(None).width(label) <= caption_width && label.is_ascii();
            height_fits && (body_face.width(label) <= caption_width || !fallback_fits)
        });
        let caption_y = text_y(c.face);
        centered(
            &mut c,
            x - 2,
            caption_y,
            w,
            label,
            if enabled {
                YELLOW
            } else {
                [128, 128, 128, 255]
            },
        );
        c.face = body_face;
        if button_focus && s.focus == index && enabled {
            c.rect(
                (x + 12, y + h - FOCUS_BOTTOM_INSET - focus_extra_row),
                (w - 24, focus_height),
                YELLOW,
            );
        }
    }
    for (row, image) in moving.into_iter().enumerate() {
        if let Some(image) = image {
            c.image((644, 199 + row as i32 * 42), image);
        }
    }
    const VERSION_Y: u32 = 581;
    const STATUS_Y: u32 = 578;
    const STATUS_WIDTH: i32 = 610;
    if !matches!(s.page, Page::Options | Page::Keyboard) {
        const VERSION: &str = "OpenYR 0.1";
        const VERSION_WIDTH: i32 = 156;
        let body_face = c.face;
        c.face = body_face
            .with_max_bitmap_rows((c.height - VERSION_Y) as i32)
            .for_label(VERSION, VERSION_WIDTH - LABEL_PADDING);
        centered(
            &mut c,
            638,
            VERSION_Y as i32,
            VERSION_WIDTH,
            VERSION,
            YELLOW,
        );
        c.face = body_face;
    }
    let message_status;
    let setup_status;
    let status = match &s.page {
        Page::Options => {
            let control = hovered.or_else(|| {
                let &(button, enabled) = buttons.get(s.focus)?;
                (button_focus && enabled).then_some(button)
            });
            match control {
                Some(Button::Keyboard) => "Customize your keyboard game commands.",
                Some(Button::Controls) if FRONT_FOLDER_PICKER_AVAILABLE => {
                    "Mute audio, change world zoom, toggle edge scrolling or choose game data."
                }
                Some(Button::Controls) => "Mute audio, change world zoom or toggle edge scrolling.",
                Some(Button::Slider(_)) => {
                    "Drag to adjust. Use the Left and Right keys for single steps."
                }
                Some(Button::Back) => "Return to the Main Menu.",
                _ => "",
            }
        }
        Page::Keyboard if s.awaiting_key => "Press a letter for Attack Move. Escape cancels.",
        Page::Keyboard if s.reserved_key => {
            "Choose A, G, I, O, U or Y. Other shortcuts are reserved."
        }
        Page::Keyboard => "",
        Page::Main if hovered.is_some() => "Select a mode. Gray actions are unavailable.",
        Page::SinglePlayer if hovered.is_some() => "Saved matches or supported skirmish setup.",
        Page::Main | Page::SinglePlayer => "",
        Page::Skirmish => {
            setup_status = s.setup.config.validate().err().unwrap_or_else(|| {
                if s.setup.config.second_computer.is_some() {
                    "Three-player free-for-all. Tab selects. Enter opens choices."
                } else {
                    "Two-player skirmish. Tab selects. Enter opens choices."
                }
                .into()
            });
            setup_status.as_str()
        }
        Page::Load | Page::Delete => "PgUp/PgDn page; Home/End jump; Esc returns.",
        Page::ChooseMap
            if !s.maps.list_focus && buttons.get(s.focus) == Some(&(Button::Back, true)) =>
        {
            "Enter or Escape cancels and keeps the current map."
        }
        Page::ChooseMap if s.maps.error.is_some() && s.maps.list_focus => {
            "Enter retries the preview. Escape keeps the current map."
        }
        Page::ChooseMap
            if s.maps.list_focus
                && s.maps.selected < s.maps.entries.len()
                && !buttons.contains(&(Button::UseMap, true)) =>
        {
            "Enter uses the map once ready. Escape keeps the current map."
        }
        Page::ChooseMap => "Select a Battle map. Enter uses it; Escape keeps the current map.",
        Page::Loading => "Escape cancels and returns.",
        Page::Score => {
            let focused = buttons.get(s.focus).filter(|_| button_focus).map(|b| b.0);
            let point = l.local(scene.cursor);
            message_status = match hovered.or(focused) {
                Some(Button::Continue) => {
                    let label = art.label("STT:MPScoreButtonContinue", "Return to the main menu.");
                    label.to_owned()
                }
                Some(Button::Restart) => "Play the same match again.".to_owned(),
                Some(Button::Quit) => "Leave OpenYR.".to_owned(),
                _ => super::score::status(art, &s.score, point),
            };
            &message_status
        }
        Page::Confirm(intent) => {
            message_status = crate::menu::confirmation::status(c.face, l, intent, s.message_scroll);
            &message_status
        }
        Page::Message { text, .. } => {
            let (first, rows, count) = message::viewport(c.face, text, s.message_scroll);
            if count > rows {
                message_status = format!(
                    "Lines {}-{} of {count}. Up/Down or wheel scroll; Escape returns.",
                    first + 1,
                    (first + rows).min(count)
                );
                &message_status
            } else {
                "Escape returns. Tab selects controls."
            }
        }
        _ => "Escape returns. Tab selects controls.",
    };
    c.face = c.face.with_max_bitmap_rows((c.height - STATUS_Y) as i32);
    if saved_list || matches!(s.page, Page::Loading | Page::Score) {
        c.face = c.face.for_label(status, STATUS_WIDTH);
    }
    c.text(
        (8, STATUS_Y as i32),
        &fit(c.face, status, STATUS_WIDTH),
        YELLOW,
        100,
    );
    for y in 0..height {
        for x in 0..width {
            let at = ((y * width + x) * 4) as usize;
            if let Some((sx, sy)) = l.local((f64::from(x), f64::from(y))) {
                let src = ((sy as u32 * 800 + sx as u32) * 4) as usize;
                // Observed retail shell output truncates channels to RGB565.
                frame[at..at + 4].copy_from_slice(&[
                    pixels[src] & 0xf8,
                    pixels[src + 1] & 0xfc,
                    pixels[src + 2] & 0xf8,
                    pixels[src + 3],
                ]);
            } else {
                frame[at..at + 4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
    }
}
fn chooser(c: &mut Canvas<'_>, art: &Art, state: &State, preview: Option<&super::Preview>) {
    use crate::menu::maps::{ROW_HEIGHT, VISIBLE};

    const LIST_HEADING_Y: i32 = 98;
    const LIST_TOP: i32 = 126;

    control_label(
        c,
        120,
        33,
        388,
        art.label("GUI:SelectEngagement", "Select Engagement"),
        YELLOW,
    );
    let body_face = c.face;
    c.face.0 = body_face
        .0
        .filter(|font| font.lines <= (LIST_TOP - LIST_HEADING_Y) as u32);
    control_label(
        c,
        116,
        LIST_HEADING_Y,
        197,
        art.label("GUI:GameType", "Game Type"),
        YELLOW,
    );
    control_label(
        c,
        338,
        LIST_HEADING_Y,
        197,
        art.label("GUI:GameMap", "Game Map"),
        YELLOW,
    );
    c.face = body_face;
    let edge = [160, 188, 192, 255];
    let shadow = [104, 120, 128, 255];
    for (x, w) in [(115, 199), (337, 199)] {
        c.rect((x, LIST_TOP), (w - 1, 1), edge);
        c.rect((x, LIST_TOP), (1, 346), edge);
        c.rect((x + 1, 127), (w - 1, 1), shadow);
        c.rect((x + 1, 127), (1, 346), shadow);
        c.rect((x, 471), (w - 1, 1), edge);
        c.rect((x + w - 2, LIST_TOP), (1, 346), edge);
        c.rect((x + 1, 472), (w - 1, 1), shadow);
        c.rect((x + w - 1, 127), (1, 346), shadow);
    }
    // Observed list backing subtracts one saturated RGB565 quantum.
    for (left, width) in [(117, 195), (339, 175)] {
        for y in 128..471 {
            for x in left..left + width {
                let at = ((y * c.width + x) * 4) as usize;
                for (channel, (mask, step)) in
                    [(248, 8), (252, 4), (248, 8)].into_iter().enumerate()
                {
                    c.frame[at + channel] = (c.frame[at + channel] & mask).saturating_sub(step);
                }
            }
        }
    }
    c.rect((514, 127), (1, 345), edge);
    let retain_free_for_all = state.setup.config.second_computer.is_some()
        && preview.is_none_or(|preview| {
            crate::match_config::has_three_distinct_starts(std::array::from_fn(|index| {
                preview.starts[index].filter(|_| preview.free_for_all_starts[index])
            }))
        });
    let active_mode = usize::from(retain_free_for_all);
    c.rect(
        (117, 128 + active_mode as i32 * ROW_HEIGHT),
        (195, ROW_HEIGHT),
        [255, 0, 0, 255],
    );
    c.face.0 = body_face.0.filter(|font| font.lines <= ROW_HEIGHT as u32);
    for (row, (key, label)) in [
        ("GUI:Battle", "Battle"),
        ("GUI:FreeForAll", "Free For All"),
        ("GUI:TeamGame", "Team Alliance"),
    ]
    .iter()
    .enumerate()
    {
        c.text(
            (119, 128 + row as i32 * ROW_HEIGHT),
            &fit(c.face, art.label(key, label), 191),
            if row == active_mode {
                YELLOW
            } else {
                [128, 128, 128, 255]
            },
            40,
        );
    }
    let row_face = c.face;
    for (index, entry) in state
        .maps
        .entries
        .iter()
        .enumerate()
        .skip(state.maps.top)
        .take(VISIBLE)
    {
        let y = 128 + (index - state.maps.top) as i32 * ROW_HEIGHT;
        if index == state.maps.selected {
            c.rect((339, y), (175, ROW_HEIGHT), [255, 0, 0, 255]);
        }
        if let Some((face, title)) = fit_map_title(row_face, &entry.title, 171) {
            c.face = face;
            c.text((341, y), &title, YELLOW, usize::MAX);
        }
    }
    c.face = body_face;
    // The stock track uses the page backdrop inside this border.
    c.rect((515, 127), (1, 345), shadow);
    c.rect((534, 127), (1, 345), edge);
    c.rect((515, 127), (19, 1), shadow);
    c.rect((515, 471), (20, 1), edge);
    let corner = [128, 156, 160, 255];
    for x in [115, 337] {
        for point in [(x + 198, LIST_TOP), (x + 197, 127), (x + 1, 471), (x, 472)] {
            c.pixel(point.0, point.1, corner);
        }
    }
    for point in [(515, LIST_TOP), (514, 127), (515, 471)] {
        c.pixel(point.0, point.1, corner);
    }
    let (y, height) = state.maps.thumb();
    if let [up, down, body, top, bottom] = art.scrollbar.as_slice() {
        c.image((516, 128), up);
        c.image((516, 449), down);
        for row in 0..height {
            for x in 0..18 {
                let at = (((row as u32 % body.height) * 18 + x) * 4) as usize;
                c.pixel(
                    516 + x as i32,
                    y + row,
                    body.pixels[at..at + 4].try_into().unwrap(),
                );
            }
        }
        c.image((516, y), top);
        c.image((516, y + height - 2), bottom);
    } else {
        c.rect((516, 150), (18, 299), [24, 28, 32, 255]);
        for (button_y, up) in [(128, true), (449, false)] {
            c.rect((516, button_y), (18, 22), shadow);
            for row in 0..5 {
                let glyph_y = if up { 8 + row } else { 12 - row };
                c.rect((524 - row, button_y + glyph_y), (2 * row + 2, 1), WHITE);
            }
        }
        c.rect((516, y), (18, height), edge);
        c.rect((517, y + 1), (16, height - 2), shadow);
    }
    const PREVIEW_INFO_TOP: i32 = 492;
    const PREVIEW_INFO_WIDTH: i32 = 419;
    if let Some(error) = &state.maps.error {
        const BOTTOM: i32 = 568;
        let body_face = c.face;
        let fallback = Typeface(None);
        let rows = |face| ((BOTTOM - PREVIEW_INFO_TOP) / message::line_step(face)) as usize;
        let fits = |face| {
            crate::menu::message::lines(face, error, PREVIEW_INFO_WIDTH)
                .nth(rows(face))
                .is_none()
        };
        if body_face.0.is_some() && !fits(body_face) && fits(fallback) {
            c.face = fallback;
        }
        let step = message::line_step(c.face);
        for (row, line) in crate::menu::message::lines(c.face, error, PREVIEW_INFO_WIDTH)
            .take(rows(c.face))
            .enumerate()
        {
            c.text(
                (116, PREVIEW_INFO_TOP + row as i32 * step),
                line,
                YELLOW,
                usize::MAX,
            );
        }
        c.face = body_face;
    } else if state.maps.ready != Some(state.maps.selected) {
        let label = LoadStage::Preview.label();
        let body_face = c.face;
        c.face = body_face.for_label(label, PREVIEW_INFO_WIDTH);
        c.text((116, PREVIEW_INFO_TOP), label, YELLOW, 80);
        c.face = body_face;
    }
}

fn control_label(c: &mut Canvas<'_>, x: i32, y: i32, w: i32, text: &str, color: [u8; 4]) {
    let text = fit(c.face, text, w - LABEL_PADDING);
    c.text(
        (x + (w - c.face.width(&text) - 1) / 2, y),
        &text,
        color,
        160,
    );
}

pub(super) fn fit(face: Typeface<'_>, text: &str, width: i32) -> String {
    let mut out = String::new();
    for ch in text.chars().take(160) {
        out.push(ch);
        if face.width(&out) > width {
            out.pop();
            break;
        }
    }
    out
}

pub(super) fn fit_map_title<'a>(
    face: Typeface<'a>,
    title: &str,
    width: i32,
) -> Option<(Typeface<'a>, String)> {
    [face, Typeface(None)]
        .into_iter()
        .find_map(|face| face.fit_suffix(title, width).map(|text| (face, text)))
}

fn centered(c: &mut Canvas<'_>, x: i32, y: i32, w: i32, text: &str, color: [u8; 4]) {
    let text = fit(c.face, text, w - LABEL_PADDING);
    c.text((x + w / 2 - c.face.width(&text) / 2, y), &text, color, 160);
}
fn heading(c: &mut Canvas<'_>, x: i32, y: i32, w: i32, text: &str, refreshed: bool) {
    let text = fit(c.face, text, w - LABEL_PADDING);
    let Some((tail, _)) = text.char_indices().next_back() else {
        return;
    };
    let x = x + (w - c.face.width(&text)) / 2;
    let prefix = &text[..tail];
    c.text((x, y), prefix, YELLOW, 160);
    let advance: i32 = prefix.chars().map(|ch| c.face.advance(ch)).sum();
    // Initial and refreshed dialog captures differ only in this foreground.
    let blue = if refreshed { 0 } else { 24 };
    c.text((x + advance, y), &text[tail..], [255, 255, blue, 255], 1);
}
fn map_preview(
    c: &mut Canvas<'_>,
    map: &super::Preview,
    markers: &[Option<Image>; 8],
    chooser: bool,
    scale: f64,
) {
    // Public UI measurements and renderer samples: formats/front-preview.md.
    let (x, y, width, height) = if chooser {
        (643, 37, 146, 114)
    } else {
        (644, 37, 145, 113)
    };
    c.rect((x, y), (width, height), [0, 0, 0, 255]);
    if map.width == 0
        || map.height == 0
        || (map.width as usize)
            .checked_mul(map.height as usize)
            .and_then(|n| n.checked_mul(4))
            != Some(map.rgba.len())
    {
        return;
    }
    let (sw, sh) = (u64::from(map.width), u64::from(map.height));
    let (cw, ch) = (width as u64, height as u64);
    let (tw, th) = if sw * ch >= sh * cw {
        (cw - 1, super::visible_preview_span(sh * cw / sw, ch, scale))
    } else {
        (super::visible_preview_span(sw * ch / sh, cw, scale), ch - 1)
    };
    let mut image = Image {
        width: tw as u32,
        height: th as u32,
        pixels: Vec::with_capacity((tw * th * 4) as usize),
    };
    for dy in 0..th {
        for dx in 0..tw {
            let (sx, sy) = (dx * sw / tw, dy * sh / th);
            let at = ((sy * sw + sx) * 4) as usize;
            image.pixels.extend_from_slice(&map.rgba[at..at + 4]);
        }
    }
    let image_x = x + (width - tw as i32 + i32::from(chooser)) / 2;
    let image_y = y + (height - th as i32 + i32::from(chooser)) / 2;
    c.image((image_x, image_y), &image);
    let anchors = if map.authored {
        authored_start_anchors(map, (image_x, image_y), (tw, th), chooser)
    } else {
        map.generated_start_pixels.map(|point| {
            let (sx, sy) = point?;
            (sx < map.width && sy < map.height).then(|| {
                (
                    i64::from(image_x) + (u64::from(sx) * tw / sw) as i64,
                    i64::from(image_y) + (u64::from(sy) * th / sh) as i64,
                )
            })
        })
    };
    for (index, (anchor, marker)) in anchors.into_iter().zip(markers).enumerate() {
        let Some((anchor_x, anchor_y)) = anchor else {
            continue;
        };
        let (marker_x, marker_y) = (anchor_x - 9, anchor_y - 6);
        let fallback;
        let pixels = match marker.as_ref().filter(|image| {
            image.width == 18 && image.height == 18 && image.pixels.len() == 18 * 18 * 4
        }) {
            Some(image) => image.pixels.as_slice(),
            None => {
                fallback = fallback_start_marker(index);
                &fallback
            }
        };
        for (index, color) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let px = marker_x + (index % 18) as i64;
            let py = marker_y + (index / 18) as i64;
            if color[3] != 0
                && (i64::from(x)..i64::from(x + width)).contains(&px)
                && (i64::from(y)..i64::from(y + height)).contains(&py)
            {
                c.pixel(px as i32, py as i32, *color);
            }
        }
    }
}

fn authored_start_anchors(
    map: &super::Preview,
    (image_x, image_y): (i32, i32),
    (tw, th): (u64, u64),
    chooser: bool,
) -> [Option<(i64, i64)>; 8] {
    let map_width = i64::from(map.map_rect.2);
    let (local_x, local_y, local_width, local_height) = map.local_rect;
    let header_width = i64::from(local_width) - 1;
    let header_height = i64::from(local_height) + map_width.rem_euclid(2);
    if map_width <= 0 || header_width <= 0 || header_height <= 0 {
        return [None; 8];
    }
    map.starts.map(|start| {
        let (cell_x, cell_y) = start?;
        let (cell_x, cell_y) = (i64::from(cell_x), i64::from(cell_y));
        let relative_x = (cell_x - cell_y).div_euclid(2) + map_width / 2 - i64::from(local_x);
        // The chooser uses the projected x directly. Skirmish has the
        // separately observed one-eighth-pixel sampling bias.
        let anchor_x = i64::from(image_x)
            + (8 * relative_x * tw as i64 - if chooser { 0 } else { header_width })
                .div_euclid(8 * header_width);
        // Round the scaled absolute coordinates before subtracting. The Heck
        // capture distinguishes this from scaling their integer difference.
        let scale_y = th as f64 / header_height as f64;
        let point_y = (((cell_x + cell_y + 1) / 2) as f64 * scale_y) as f32;
        let origin_y = ((map_width / 2 + i64::from(local_y) + 1) as f64 * scale_y) as f32;
        let anchor_y = i64::from(image_y) + (point_y - origin_y).floor() as i64;
        Some((anchor_x, anchor_y))
    })
}

fn fallback_start_marker(index: usize) -> [u8; 18 * 18 * 4] {
    let mut pixels = [0; 18 * 18 * 4];
    let mut canvas = Canvas {
        frame: &mut pixels,
        width: 18,
        height: 18,
        face: Typeface(None),
    };
    canvas.rect((1, 1), (16, 16), [88, 100, 112, 255]);
    canvas.rect((2, 2), (14, 14), [16, 24, 32, 255]);
    let digit = ["1", "2", "3", "4", "5", "6", "7", "8"][index];
    canvas.text((5, 5), digit, [248, 236, 96, 255], 1);
    pixels
}

fn picture(c: &mut Canvas<'_>, rect: (i32, i32, i32, i32), w: u32, h: u32, rgba: &[u8]) {
    if w == 0
        || h == 0
        || (w as usize)
            .checked_mul(h as usize)
            .and_then(|v| v.checked_mul(4))
            != Some(rgba.len())
    {
        return;
    }
    let scale = (rect.2 as f64 / f64::from(w)).min(rect.3 as f64 / f64::from(h));
    let tw = (f64::from(w) * scale).floor() as i32;
    let th = (f64::from(h) * scale).floor() as i32;
    let x = rect.0 + (rect.2 - tw) / 2;
    let y = rect.1 + (rect.3 - th) / 2;
    let mut image = Image {
        width: tw as u32,
        height: th as u32,
        pixels: Vec::with_capacity((tw * th * 4) as usize),
    };
    for dy in 0..th {
        for dx in 0..tw {
            let sx = (f64::from(dx) / scale).floor() as u32;
            let sy = (f64::from(dy) / scale).floor() as u32;
            let at = ((sy * w + sx) * 4) as usize;
            image.pixels.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    c.image((x, y), &image);
}
