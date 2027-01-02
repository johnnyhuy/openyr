//! The screen after a match. Sources and choices: formats/front-menu.md.

use super::art;
use crate::{
    match_config::{Country, Side, SECOND_COMPUTER},
    menu::State,
    session::{Outcome, Session},
    sidebar::{art::Image, Canvas},
};
use yr_assets::AssetFs;
use yr_formats::{Palette, PcxImage, ShpFile};
use yr_sim::{Tally, OWNER_ENEMY, OWNER_PLAYER};

/// Where the installed bars line up with the picture they were cut from.
const LEFT: i32 = 96;
const TOP: i32 = 116;
const BAR: (i32, i32) = (440, 36);
/// The result and the column names take the first two bars.
const CAPTIONS: usize = 2;
const FLAG: (i32, i32) = (8, 6);
const NAME: (i32, i32) = (64, 130);
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

struct Column {
    /// From the left end of a bar.
    left: i32,
    width: i32,
    label: (&'static str, &'static str),
    tip: (&'static str, &'static str),
}

const COLUMNS: [Column; 5] = [
    Column {
        left: NAME.0,
        width: NAME.1,
        label: ("GUI:Player", "Player"),
        tip: ("STT:MPScoreLabelPlayer", "The players of this match."),
    },
    Column {
        left: 198,
        width: 56,
        label: ("GUI:Kills", "Kills"),
        tip: ("STT:MPScoreLabelKills", "Units and buildings destroyed."),
    },
    Column {
        left: 256,
        width: 56,
        label: ("GUI:Losses", "Losses"),
        tip: ("STT:MPScoreLabelLosses", "Units and buildings lost."),
    },
    Column {
        left: 314,
        width: 56,
        label: ("GUI:Built", "Built"),
        tip: ("STT:MPScoreLabelBuilt", "Units and buildings built."),
    },
    Column {
        left: 372,
        width: 64,
        label: ("GUI:Score", "Score"),
        tip: ("STT:MPScoreLabelScore", "The score."),
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub country: Country,
    pub color: [u8; 3],
    pub defeated: bool,
    pub tally: Tally,
}

/// What the screen shows. It does not change once the match is over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    pub won: bool,
    pub seconds: u64,
    pub rows: Vec<Row>,
    /// The row whose details the status line shows.
    pub selected: usize,
}

impl Screen {
    /// Nothing for a match from before counts were kept.
    pub fn of(session: &Session) -> Option<Self> {
        let config = &session.match_config;
        let players = [OWNER_PLAYER, OWNER_ENEMY].into_iter().zip(&config.players);
        let third = (config.second_computer.iter()).map(|p| (SECOND_COMPUTER, p));
        let mut rows = Vec::new();
        for (owner, player) in players.chain(third) {
            rows.push((
                owner,
                Row {
                    name: player.name.clone(),
                    country: player.country,
                    color: session.owner_colors[usize::from(owner)],
                    defeated: !session.is_alive(owner),
                    tally: session.sim.tally(owner)?,
                },
            ));
        }
        rows.sort_by_key(|(_, row)| (row.defeated, std::cmp::Reverse(row.tally.points)));
        let speed = u64::from(config.speed.ticks_per_second());
        Some(Self {
            won: session.outcome == Outcome::Won,
            seconds: session.sim.tick() / speed,
            selected: (rows.iter().position(|(owner, _)| *owner == OWNER_PLAYER)).unwrap_or(0),
            rows: rows.into_iter().map(|(_, row)| row).collect(),
        })
    }

    pub fn select(&mut self, delta: i32) {
        let last = self.rows.len().saturating_sub(1);
        self.selected = self
            .selected
            .saturating_add_signed(delta as isize)
            .min(last);
    }

    /// The player's row at a point of the 800x600 shell.
    pub fn row_at(&self, point: (i32, i32)) -> Option<usize> {
        let row = bar_at(point)?.checked_sub(CAPTIONS)?;
        (row < self.rows.len()).then_some(row)
    }
}

fn bar_at((x, y): (i32, i32)) -> Option<usize> {
    let bar = usize::try_from((y - TOP).div_euclid(BAR.1)).ok()?;
    (LEFT..LEFT + BAR.0).contains(&x).then_some(bar)
}

#[derive(Default)]
pub struct Art {
    pub(super) background: Option<Image>,
    bars: Vec<Image>,
    flags: Vec<(Country, Image)>,
}

impl Art {
    pub fn load(fs: &AssetFs, side: Side) -> Self {
        let letter = match side {
            Side::Allied => 'A',
            Side::Soviet => 'S',
            Side::Yuri => 'Y',
        };
        let pcx = |name: &str| PcxImage::parse(fs.read(name)?).ok();
        let bar = |i| {
            let image = pcx(&format!("MP{letter}SCRNLBAR{i:02}.PCX"))?;
            let (width, height) = (image.width, image.height);
            ((width as i32, height as i32) == BAR).then(|| Image {
                width,
                height,
                pixels: image.to_rgba(),
            })
        };
        Self {
            background: picture(fs, letter),
            bars: (1..=10).map_while(bar).collect(),
            flags: (Country::ALL.into_iter())
                .filter_map(|c| Some((c, crate::loading::decode_flag(pcx(c.flag())?)?)))
                .collect(),
        }
    }
}

fn picture(fs: &AssetFs, letter: char) -> Option<Image> {
    let palette = Palette::parse(fs.read(&format!("MP{letter}SCRN.PAL"))?)?;
    let shape = ShpFile::parse(fs.read(&format!("MP{letter}SCRNL.SHP"))?).ok()?;
    if (shape.width, shape.height, shape.frames.len()) != (632, 568, 1) {
        return None;
    }
    let pixels = shape.decode_frame_canvas(0).ok()?;
    Some(Image {
        width: 632,
        height: 568,
        pixels: pixels.into_iter().flat_map(|i| palette.rgba(i)).collect(),
    })
}

/// `Time: %02d:%02d:%02d` in the installed language.
fn time(art: &art::Art, seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let (format, parts) = if hours > 0 {
        (
            art.label("TXT_TIME_FORMAT_HOURS", "Time: %02d:%02d:%02d"),
            vec![hours, minutes, seconds],
        )
    } else {
        (
            art.label("TXT_TIME_FORMAT_NO_HOURS", "Time: %02d:%02d"),
            vec![minutes, seconds],
        )
    };
    parts.into_iter().fold(format.to_owned(), |text, n| {
        text.replacen("%02d", &format!("{n:02}"), 1)
    })
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Centre,
    Right,
}

/// One line in the middle of a bar, with an edge that reads on bright art.
fn write(
    c: &mut Canvas<'_>,
    bar: usize,
    (left, width): (i32, i32),
    align: Align,
    text: &str,
    color: [u8; 4],
) {
    let face = c.face;
    c.face = face.for_label(text, width);
    let text = super::draw::fit(c.face, text, width);
    let spare = width - c.face.width(&text);
    let x = LEFT
        + left
        + match align {
            Align::Left => 0,
            Align::Centre => spare / 2,
            Align::Right => spare,
        };
    let y = TOP + bar as i32 * BAR.1 + (BAR.1 - c.face.line_height()) / 2;
    for (dx, dy, color) in [(1, 1, BLACK), (0, 0, color)] {
        c.text((x + dx, y + dy), &text, color, usize::MAX);
    }
    c.face = face;
}

pub(super) fn draw(c: &mut Canvas<'_>, art: &art::Art, state: &State) {
    let screen = &state.score;
    for bar in 0..CAPTIONS + screen.rows.len() {
        let at = (LEFT, TOP + bar as i32 * BAR.1);
        match art.score.bars.get(bar) {
            Some(image) => c.image(at, image),
            None => c.shade(at, (BAR.0, BAR.1 - 2)),
        }
    }
    let result = if screen.won {
        art.label("TXT_VICTORIOUS", "Victory")
    } else {
        art.label("TXT_SCENARIO_LOST", "Defeat")
    };
    write(c, 0, (FLAG.0, 250), Align::Left, result, YELLOW);
    let time = time(art, screen.seconds);
    write(c, 0, (262, BAR.0 - 270), Align::Right, &time, YELLOW);
    let align = |column| match column {
        0 => Align::Left,
        _ => Align::Centre,
    };
    for (i, column) in COLUMNS.iter().enumerate() {
        let (key, fallback) = column.label;
        let place = (column.left, column.width);
        write(c, 1, place, align(i), art.label(key, fallback), YELLOW);
    }
    for (i, row) in screen.rows.iter().enumerate() {
        let bar = CAPTIONS + i;
        let top = TOP + bar as i32 * BAR.1;
        if let Some((_, flag)) = (art.score.flags.iter()).find(|(c, _)| *c == row.country) {
            c.image((LEFT + FLAG.0, top + FLAG.1), flag);
        }
        let [r, g, b] = row.color;
        let t = row.tally;
        let numbers = [t.killed.total(), t.lost.total(), t.built.total()].map(|n| n.to_string());
        let cells = ([row.name.clone()].into_iter())
            .chain(numbers)
            .chain([t.points.to_string()]);
        for (i, (text, column)) in cells.zip(&COLUMNS).enumerate() {
            let place = (column.left, column.width);
            write(c, bar, place, align(i), &text, [r, g, b, 255]);
        }
        if i == screen.selected {
            c.rect((LEFT + 1, top + BAR.1 - 4), (BAR.0 - 2, 2), [r, g, b, 255]);
        }
    }
}

/// What the line at the bottom says with the pointer at `point`.
pub(super) fn status(art: &art::Art, screen: &Screen, point: Option<(i32, i32)>) -> String {
    if let Some((bar @ 0..CAPTIONS, x)) = point.and_then(|p| Some((bar_at(p)?, p.0 - LEFT))) {
        let (key, fallback) = if bar == 0 {
            ("STT:MPScoreLabelTime", "How long the match lasted.")
        } else {
            (COLUMNS.iter().rev())
                .find(|column| x >= column.left)
                .map_or(COLUMNS[0].tip, |column| column.tip)
        };
        return art.label(key, fallback).to_owned();
    }
    let row = (point.and_then(|p| screen.row_at(p))).unwrap_or(screen.selected);
    let Some(Row { tally: t, .. }) = screen.rows.get(row) else {
        return String::new();
    };
    format!(
        "Units and buildings: {} + {} built, {} + {} lost, {} + {} destroyed. Earned {}, spent {}.",
        t.built.units,
        t.built.buildings,
        t.lost.units,
        t.lost.buildings,
        t.killed.units,
        t.killed.buildings,
        t.earned,
        t.spent
    )
}

#[cfg(test)]
mod tests;
