use crate::match_config::{
    has_three_distinct_starts, Country, GameSpeed, MatchConfig, Participant, COLOR_LABELS,
};
use crate::session::StartOptions;
use yr_formats::IniFile;

pub(crate) const THUMB_WIDTH: i32 = 12;
pub(crate) const POPUP_ROW_HEIGHT: i32 = 22;

// The selector puts Cyan before Purple. MatchConfig stores the existing
// colour IDs so an older save still shows its original team's colour.
pub(crate) const COLOR_ORDER: [u8; COLOR_LABELS.len()] = [0, 1, 2, 3, 4, 6, 5, 7];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Credits,
    Units,
    Name(usize),
    Country(usize),
    Color(usize),
    Start(usize),
    Team(usize),
    ShortGame,
    McvRepacks,
    Crates,
    Superweapons,
    Speed,
    FreeForAll,
}

impl Field {
    pub fn rect(self) -> (i32, i32, i32, i32) {
        match self {
            Self::Credits => (404, 314, 80, 22),
            Self::Units => (404, 340, 80, 22),
            Self::Name(row) => (59, 59 + row as i32 * 26, 151, 25),
            Self::Country(row) => (287, 59 + row as i32 * 26, 118, 25),
            Self::Color(row) => (423, 59 + row as i32 * 26, 45, 25),
            Self::Start(row) => (486, 59 + row as i32 * 26, 39, 25),
            Self::Team(row) => (546, 59 + row as i32 * 26, 39, 25),
            Self::ShortGame => (71, 286, 200, 18),
            Self::McvRepacks => (71, 314, 200, 18),
            Self::Crates => (71, 341, 200, 18),
            Self::Superweapons => (71, 371, 200, 18),
            Self::Speed => (404, 284, 131, 24),
            Self::FreeForAll => (71, 397, 200, 18),
        }
    }
    pub fn slider(self) -> bool {
        matches!(self, Self::Credits | Self::Units)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Popup {
    pub field: Field,
    pub selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub min_credits: i64,
    pub max_credits: i64,
    pub credits: i64,
    pub increment: i64,
    pub min_units: u16,
    pub max_units: u16,
    pub units: u16,
    pub mobile_start: bool,
    pub crates: bool,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            min_credits: 5000,
            max_credits: 10000,
            credits: 10000,
            increment: 100,
            min_units: 0,
            max_units: 10,
            units: 10,
            mobile_start: false,
            crates: true,
        }
    }
}
impl Profile {
    pub fn from_ini(ini: &IniFile) -> Self {
        let default = Self::default();
        let get = |key, fallback| {
            ini.section("MultiplayerDialogSettings")
                .and_then(|s| s.get_i64(key))
                .unwrap_or(fallback)
        };
        let min_credits = get("MinMoney", default.min_credits).clamp(0, 1_000_000_000);
        let max_credits = get("MaxMoney", default.max_credits).clamp(min_credits, 1_000_000_000);
        let min_units = get("MinUnitCount", 0).clamp(0, 4096) as u16;
        let max_units = get("MaxUnitCount", 10).clamp(i64::from(min_units), 4096) as u16;
        Self {
            mobile_start: ini
                .value("General", "BaseUnit")
                .is_some_and(|units| !units.trim().is_empty())
                && ini
                    .section("MultiplayerDialogSettings")
                    .and_then(|s| s.get_bool("Bases"))
                    != Some(false),
            crates: ini
                .section("MultiplayerDialogSettings")
                .and_then(|s| s.get_bool("Crates"))
                .unwrap_or(default.crates),
            min_credits,
            max_credits,
            credits: get("Money", default.credits).clamp(min_credits, max_credits),
            increment: get("MoneyIncrement", default.increment).clamp(1, 1_000_000_000),
            min_units,
            max_units,
            units: get("UnitCount", 10).clamp(i64::from(min_units), i64::from(max_units)) as u16,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Setup {
    pub profile: Profile,
    /// Explicit slider choices before applying the active map's limits.
    pub options: StartOptions,
    pub focus: Option<Field>,
    pub drag: Option<Drag>,
    pub touched: [bool; 2],
    pub config: MatchConfig,
    /// The player's own choice, over what the rules have checked.
    pub crates: Option<bool>,
    pub battle_teams: Option<[u8; 2]>,
    pub inactive_computer: Option<Participant>,
    pub popup: Option<Popup>,
    pub name_selected: bool,
    pub starts: [Option<(u16, u16)>; 8],
    pub free_for_all_starts: [bool; 8],
}
#[derive(Debug, Clone, Copy)]
pub struct Drag {
    field: Field,
    x: i32,
    value: i64,
}

impl Setup {
    pub fn participant(&self, row: usize) -> Option<&Participant> {
        self.config
            .players
            .iter()
            .chain(&self.config.second_computer)
            .nth(row)
    }

    fn participant_mut(&mut self, row: usize) -> Option<&mut Participant> {
        self.config
            .players
            .iter_mut()
            .chain(&mut self.config.second_computer)
            .nth(row)
    }

    pub fn can_free_for_all(&self) -> bool {
        has_three_distinct_starts(self.passable_starts())
    }

    fn set_free_for_all(&mut self, enabled: bool) {
        if !enabled {
            if let Some(computer) = self.config.second_computer.take() {
                self.inactive_computer = Some(computer);
            }
            if let Some(teams) = self.battle_teams.take() {
                for (player, team) in self.config.players.iter_mut().zip(teams) {
                    player.team = team;
                }
            }
        } else if self.config.second_computer.is_none() {
            let mut computer = self
                .inactive_computer
                .take()
                .unwrap_or_else(|| MatchConfig::free_for_all().second_computer.unwrap());
            if self
                .config
                .players
                .iter()
                .any(|p| p.color == computer.color)
            {
                computer.color = (0..COLOR_LABELS.len() as u8)
                    .find(|&color| self.config.players.iter().all(|p| p.color != color))
                    .expect("a third color is available");
            }
            self.battle_teams = Some(self.config.players.each_ref().map(|player| player.team));
            for player in &mut self.config.players {
                player.team = 0;
            }
            self.config.second_computer = Some(computer);
            self.reset_unavailable_starts();
        }
    }

    pub fn value(&self, field: Field) -> i64 {
        match field {
            Field::Credits => self
                .options
                .credits
                .unwrap_or(self.profile.credits)
                .clamp(self.profile.min_credits, self.profile.max_credits),
            Field::Units => i64::from(
                self.options
                    .units
                    .unwrap_or(self.profile.units)
                    .clamp(self.profile.min_units, self.profile.max_units),
            ),
            Field::Name(_) => 0,
            Field::Country(row) => self
                .participant(row)
                .and_then(|p| Country::ALL.iter().position(|c| *c == p.country))
                .unwrap_or(0) as i64,
            Field::Color(row) => self
                .participant(row)
                .and_then(|p| COLOR_ORDER.iter().position(|&id| id == p.color))
                .unwrap_or(0) as i64,
            Field::Start(row) => self
                .participant(row)
                .and_then(|p| p.start)
                .map_or(0, |p| i64::from(p) + 1),
            Field::Team(row) => self.participant(row).map_or(0, |p| i64::from(p.team)),
            Field::ShortGame => i64::from(self.config.short_game),
            Field::McvRepacks => i64::from(self.config.mcv_repacks),
            Field::Crates => i64::from(self.config.crates),
            Field::Superweapons => i64::from(self.config.superweapons),
            Field::FreeForAll => i64::from(self.config.second_computer.is_some()),
            Field::Speed => GameSpeed::ALL
                .iter()
                .position(|s| *s == self.config.speed)
                .unwrap_or(1) as i64,
        }
    }
    pub fn range(&self, field: Field) -> (i64, i64, i64) {
        match field {
            Field::Credits => (
                self.profile.min_credits,
                self.profile.max_credits,
                self.profile.increment,
            ),
            Field::Units => (
                i64::from(self.profile.min_units),
                i64::from(self.profile.max_units),
                1,
            ),
            Field::Country(_) => (0, (Country::ALL.len() - 1) as i64, 1),
            Field::Color(_) => (0, 7, 1),
            Field::Start(_) => (0, 8, 1),
            Field::Team(_) => (0, 4, 1),
            Field::ShortGame
            | Field::McvRepacks
            | Field::Crates
            | Field::Superweapons
            | Field::FreeForAll => (0, 1, 1),
            Field::Speed => (0, GameSpeed::ALL.len() as i64 - 1, 1),
            Field::Name(_) => (0, 0, 1),
        }
    }
    pub fn set(&mut self, field: Field, value: i64) {
        if !field.slider() {
            if value < 0 || !self.available(field, value as usize) {
                return;
            }
            match field {
                Field::Country(row) => {
                    self.participant_mut(row).unwrap().country = Country::ALL[value as usize]
                }
                Field::Color(row) => {
                    self.participant_mut(row).unwrap().color = COLOR_ORDER[value as usize]
                }
                Field::Start(row) => {
                    self.participant_mut(row).unwrap().start =
                        (value != 0).then_some(value.saturating_sub(1) as u8)
                }
                Field::Team(row) => self.participant_mut(row).unwrap().team = value as u8,
                Field::ShortGame => self.config.short_game = value != 0,
                Field::McvRepacks => self.config.mcv_repacks = value != 0,
                Field::Crates => {
                    self.config.crates = value != 0;
                    self.crates = Some(value != 0);
                }
                Field::Superweapons => self.config.superweapons = value != 0,
                Field::FreeForAll => self.set_free_for_all(value != 0),
                Field::Speed => self.config.speed = GameSpeed::ALL[value as usize],
                _ => {}
            }
            return;
        }
        let (min, max, _) = self.range(field);
        let value = value.clamp(min, max);
        self.options.shared_forces = true;
        self.touched[usize::from(field == Field::Units)] = true;
        // Unchanged input must preserve a choice that matches this map's default.
        if value == self.value(field) {
            return;
        }
        match field {
            Field::Credits => {
                self.options.credits = (value != self.profile.credits).then_some(value)
            }
            Field::Units => {
                self.options.units =
                    (value != i64::from(self.profile.units)).then_some(value as u16)
            }
            _ => {}
        }
    }
    pub fn update_profile(&mut self, profile: Profile) {
        self.profile = profile;
        self.config.mobile_start = profile.mobile_start;
        self.config.crates = self.crates.unwrap_or(profile.crates);
        self.options.shared_forces |=
            self.options.credits.is_some() || self.options.units.is_some();
    }
    pub fn adjust(&mut self, field: Field, delta: i32) {
        if !field.slider() {
            let (min, max, _) = self.range(field);
            let (mut value, direction) = match delta {
                i32::MIN => (min, 1),
                i32::MAX => (max, -1),
                _ => (
                    self.value(field)
                        .saturating_add(i64::from(delta))
                        .clamp(min, max),
                    i64::from(delta.signum()),
                ),
            };
            for _ in min..=max {
                if self.available(field, value as usize) {
                    self.set(field, value);
                    break;
                }
                let next = value + direction;
                if next < min || next > max {
                    break;
                }
                value = next;
            }
            return;
        }
        let (_, _, step) = self.range(field);
        self.set(
            field,
            self.value(field)
                .saturating_add(i64::from(delta).saturating_mul(step)),
        );
    }
    pub fn y(field: Field) -> i32 {
        match field {
            Field::Credits => 314,
            Field::Units => 340,
            other => other.rect().1,
        }
    }
    pub fn hit(&self, (x, y): (i32, i32)) -> Option<Field> {
        self.active_fields().into_iter().find(|f| {
            let (r, c, w, h) = f.rect();
            (r..r + w).contains(&x) && (c..c + h).contains(&y)
        })
    }
    pub fn thumb_x(&self, field: Field) -> i32 {
        let (min, max, _) = self.range(field);
        404 + i32::from(self.touched[usize::from(field == Field::Units)])
            + ((self.value(field) - min) * 66)
                .checked_div(max - min)
                .unwrap_or(0) as i32
    }
    pub fn press(&mut self, field: Field, x: i32) {
        self.focus = Some(field);
        if !field.slider() {
            self.drag = None;
            match field {
                Field::Name(_) => {
                    self.name_selected = true;
                    self.popup = None;
                }
                Field::ShortGame
                | Field::McvRepacks
                | Field::Crates
                | Field::Superweapons
                | Field::FreeForAll => {
                    self.set(field, 1 - self.value(field));
                    self.popup = None;
                }
                _ => {
                    self.popup = Some(Popup {
                        field,
                        selected: self.value(field) as usize,
                    })
                }
            }
            return;
        }
        self.popup = None;
        let thumb = self.thumb_x(field);
        self.focus = Some(field);
        self.touched[usize::from(field == Field::Units)] = true;
        if !(thumb..thumb + THUMB_WIDTH).contains(&x) {
            let (min, max, step) = self.range(field);
            let travel = i64::from(x.saturating_sub(411).clamp(0, 66));
            let value = if travel == 66 {
                max
            } else {
                let scaled = travel * (max - min);
                min + ((scaled + 33 * step) / (66 * step)) * step
            };
            self.set(field, value);
        }
        self.drag = Some(Drag {
            field,
            x,
            value: self.value(field),
        });
    }
    pub fn drag_to(&mut self, x: i32) {
        if let Some(Drag {
            field,
            x: anchor,
            value,
        }) = self.drag
        {
            let (min, max, step) = self.range(field);
            let span = max - min;
            let scaled = (i64::from(x) - i64::from(anchor)) * span;
            // Check the unrounded position so the last partial step can reach either limit.
            let position = (value - min) * 66 + scaled;
            let value = if position <= 0 {
                min
            } else if position >= span * 66 {
                max
            } else {
                let delta = (scaled + scaled.signum() * 33 * step) / (66 * step) * step;
                value.saturating_add(delta)
            };
            self.set(field, value);
        }
    }

    pub fn fields() -> Vec<Field> {
        Self::participant_fields(false)
    }

    fn participant_fields(free_for_all: bool) -> Vec<Field> {
        let mut fields = vec![Field::Credits, Field::Units];
        for row in 0..if free_for_all { 3 } else { 2 } {
            fields.extend([
                Field::Name(row),
                Field::Country(row),
                Field::Color(row),
                Field::Start(row),
            ]);
            if !free_for_all {
                fields.push(Field::Team(row));
            }
        }
        fields.extend([
            Field::ShortGame,
            Field::McvRepacks,
            Field::Crates,
            Field::Superweapons,
            Field::Speed,
        ]);
        fields
    }

    pub fn active_fields(&self) -> Vec<Field> {
        let mut fields = Self::participant_fields(self.config.second_computer.is_some());
        if self.can_free_for_all() {
            fields.push(Field::FreeForAll);
        }
        fields
    }

    pub fn set_starts(&mut self, starts: &[Option<(u16, u16)>; 8], free_for_all_starts: [bool; 8]) {
        self.starts = *starts;
        self.free_for_all_starts = free_for_all_starts;
        if !self.can_free_for_all() {
            self.set_free_for_all(false);
        }
        self.reset_unavailable_starts();
    }

    fn passable_starts(&self) -> [Option<(u16, u16)>; 8] {
        std::array::from_fn(|index| self.starts[index].filter(|_| self.free_for_all_starts[index]))
    }

    fn eligible_starts(&self) -> [Option<(u16, u16)>; 8] {
        if self.config.second_computer.is_some() {
            self.passable_starts()
        } else {
            self.starts
        }
    }

    fn reset_unavailable_starts(&mut self) {
        let starts = self.eligible_starts();
        let mut reserved = [None; 3];
        for (row, player) in self
            .config
            .players
            .iter_mut()
            .chain(&mut self.config.second_computer)
            .enumerate()
        {
            let cell = player
                .start
                .and_then(|start| starts.get(usize::from(start)).copied().flatten());
            if cell.is_none() || reserved[..row].contains(&cell) {
                player.start = None;
            } else {
                reserved[row] = cell;
            }
        }
    }

    pub fn available(&self, field: Field, index: usize) -> bool {
        match field {
            Field::Country(row) => self.participant(row).is_some() && index < Country::ALL.len(),
            Field::Color(row) => {
                self.participant(row).is_some()
                    && index < COLOR_ORDER.len()
                    && (0..3)
                        .filter(|&i| i != row)
                        .filter_map(|i| self.participant(i))
                        .all(|player| player.color != COLOR_ORDER[index])
            }
            Field::Start(row) => {
                let starts = self.eligible_starts();
                self.participant(row).is_some()
                    && (index == 0
                        || starts
                            .get(index - 1)
                            .copied()
                            .flatten()
                            .is_some_and(|cell| {
                                (0..3)
                                    .filter(|&i| i != row)
                                    .filter_map(|i| {
                                        let start = self.participant(i)?.start?;
                                        starts.get(usize::from(start)).copied().flatten()
                                    })
                                    .all(|other| other != cell)
                            }))
            }
            Field::Team(row) => {
                self.config.second_computer.is_none()
                    && row < self.config.players.len()
                    && index <= 4
                    && (index == 0 || usize::from(self.config.players[1 - row].team) != index)
            }
            Field::ShortGame | Field::McvRepacks | Field::Crates | Field::Superweapons => index < 2,
            Field::FreeForAll => index < 2 && self.can_free_for_all(),
            Field::Speed => index < GameSpeed::ALL.len(),
            _ => false,
        }
    }
    pub fn choices(&self, field: Field) -> Vec<String> {
        match field {
            Field::Country(_) => Country::ALL.iter().map(|c| c.name().to_owned()).collect(),
            Field::Color(_) => COLOR_ORDER
                .iter()
                .map(|&id| COLOR_LABELS[usize::from(id)].to_owned())
                .collect(),
            Field::Start(_) => std::iter::once("Auto".to_owned())
                .chain((1..=8).map(|s| s.to_string()))
                .collect(),
            Field::Team(_) => std::iter::once("---".to_owned())
                .chain((1..=4).map(|s| s.to_string()))
                .collect(),
            Field::Speed => GameSpeed::ALL
                .iter()
                .map(|s| s.label().to_owned())
                .collect(),
            _ => Vec::new(),
        }
    }
    pub fn popup_rect(&self) -> Option<(i32, i32, i32, i32)> {
        let popup = self.popup?;
        let (x, y, _, h) = popup.field.rect();
        let w = match popup.field {
            Field::Country(_) => 150,
            Field::Color(_) => 126,
            _ => 90,
        };
        let rows = self.choices(popup.field).len() as i32;
        Some((x, y + h, w, rows * POPUP_ROW_HEIGHT))
    }
    pub fn popup_hit(&mut self, point: Option<(i32, i32)>) {
        let Some(popup) = self.popup else { return };
        if let (Some((x, y)), Some((left, top, w, h))) = (point, self.popup_rect()) {
            if (left..left + w).contains(&x) && (top..top + h).contains(&y) {
                let index = ((y - top) / POPUP_ROW_HEIGHT) as usize;
                if !self.available(popup.field, index) {
                    return;
                }
                self.set(popup.field, index as i64);
            }
        }
        self.popup = None;
    }
    pub fn popup_move(&mut self, delta: i32) {
        let Some(mut popup) = self.popup else { return };
        let count = self.choices(popup.field).len() as i32;
        if count == 0 {
            return;
        }
        for _ in 0..count {
            popup.selected = (popup.selected as i32 + delta).rem_euclid(count) as usize;
            if self.available(popup.field, popup.selected) {
                break;
            }
        }
        self.popup = Some(popup);
    }
    pub fn popup_endpoint(&mut self, last: bool) {
        let Some(popup) = self.popup else { return };
        let mut available = (0..self.choices(popup.field).len())
            .filter(|&index| self.available(popup.field, index));
        let selected = if last {
            available.next_back()
        } else {
            available.next()
        };
        if let Some(selected) = selected {
            self.popup = Some(Popup { selected, ..popup });
        }
    }
    pub fn popup_accept(&mut self) {
        if let Some(popup) = self.popup.take() {
            self.set(popup.field, popup.selected as i64);
        }
    }
    pub fn edit_name(&mut self, text: Option<&str>) {
        let Some(Field::Name(row)) = self.focus else {
            return;
        };
        let replace = self.name_selected;
        let Some(player) = self.participant_mut(row) else {
            return;
        };
        if replace {
            player.name.clear();
        }
        if let Some(text) = text {
            for ch in text.chars().filter(|c| !c.is_control()).take(32) {
                if player.name.chars().count() >= 32 || player.name.len() + ch.len_utf8() > 96 {
                    break;
                }
                player.name.push(ch);
            }
        } else {
            player.name.pop();
        }
        self.name_selected = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn participant_popup_skips_conflicts_and_keeps_authored_start_indices() {
        let mut setup = Setup::default();
        setup.set_starts(
            &[
                None,
                Some((12, 14)),
                None,
                None,
                Some((22, 24)),
                None,
                None,
                None,
            ],
            [false; 8],
        );
        setup.set(Field::Start(0), 5);
        assert_eq!(setup.config.players[0].start, Some(4));
        assert!(!setup.available(Field::Start(1), 5));
        assert!(!setup.available(Field::Start(1), 1));
        setup.set(Field::Start(1), 2);
        assert_eq!(setup.config.players[1].start, Some(1));
        setup.press(Field::Color(0), 423);
        setup.popup_move(1);
        assert_eq!(
            setup.popup.unwrap().selected,
            2,
            "opponent red is unavailable"
        );
        setup.popup_accept();
        assert_eq!(setup.config.players[0].color, 2);
        setup.press(Field::Country(1), 287);
        setup.popup_hit(Some((700, 260)));
        assert!(setup.popup.is_none());
        assert_eq!(setup.config.players[1].country, Country::America);
        setup.set_starts(&[Some((1, 1)); 8], [false; 8]);
        setup.set(Field::Team(0), 2);
        assert!(!setup.available(Field::Team(1), 2));
        setup.press(Field::Name(0), 59);
        setup.edit_name(Some("指揮官"));
        assert_eq!(setup.config.players[0].name, "指揮官");
        setup.edit_name(None);
        assert_eq!(setup.config.players[0].name, "指揮");
        setup.edit_name(Some(&"x".repeat(200)));
        assert_eq!(setup.config.players[0].name.chars().count(), 32);
        assert!(setup.config.validate().is_ok());
        setup.set_starts(&[None; 8], [false; 8]);
        assert!(setup.config.players.iter().all(|p| p.start.is_none()));
    }
    #[test]
    fn restoring_the_second_computer_rechecks_color_and_aliased_start() {
        let mut setup = Setup::default();
        setup.set_starts(
            &[
                Some((10, 10)),
                Some((11, 10)),
                Some((12, 10)),
                Some((12, 10)),
                None,
                None,
                None,
                None,
            ],
            [true, true, true, true, false, false, false, false],
        );
        setup.set(Field::FreeForAll, 1);
        setup.set(Field::Country(2), 1);
        setup.set(Field::Start(2), 3);
        let old = setup.participant(2).unwrap().clone();
        assert_eq!(old.start, Some(2));

        setup.set(Field::FreeForAll, 0);
        setup.set(Field::FreeForAll, 0);
        setup.set(Field::Color(0), 2);
        setup.set(Field::Start(0), 4);
        setup.set(Field::FreeForAll, 1);

        let restored = setup.participant(2).unwrap();
        assert_eq!(restored.name, old.name);
        assert_eq!(restored.country, old.country);
        assert_eq!(restored.color, 0);
        assert_eq!(restored.start, None);
        assert_eq!(setup.participant(0).unwrap().start, Some(3));
        assert!(setup.config.validate().is_ok());
    }

    #[test]
    fn rules_limits_dragging_and_overrides_remain_bounded() {
        let mut setup = Setup::default();
        setup.press(Field::Credits, 410);
        setup.drag_to(i32::MIN);
        assert_eq!(setup.value(Field::Credits), 5000);
        setup.drag_to(443);
        assert_eq!(setup.value(Field::Credits), 7500);
        setup.drag_to(i32::MAX);
        assert_eq!(setup.options, StartOptions::default());
        setup.adjust(Field::Units, i32::MIN);
        assert_eq!(setup.options.units, Some(0));
        setup.adjust(Field::Units, i32::MAX);
        assert_eq!(setup.options.units, None);
        setup.adjust(Field::Credits, -1);
        assert_eq!(setup.options.credits, Some(9900));
        let hostile=Profile::from_ini(&IniFile::parse("[MultiplayerDialogSettings]\nMinMoney=-1\nMaxMoney=9223372036854775807\nMoney=-7\nMoneyIncrement=0\nMinUnitCount=9000\nMaxUnitCount=-1\nUnitCount=-1\n"));
        assert_eq!(
            (
                hostile.min_credits,
                hostile.max_credits,
                hostile.credits,
                hostile.increment
            ),
            (0, 1_000_000_000, 0, 1)
        );
        assert_eq!(
            (hostile.min_units, hostile.max_units, hostile.units),
            (4096, 4096, 4096)
        );
        setup.set(Field::Units, 2);
        setup.update_profile(Profile {
            min_credits: 6000,
            max_credits: 8000,
            credits: 7000,
            min_units: 3,
            units: 5,
            ..Profile::default()
        });
        assert_eq!(setup.options.credits, Some(9900));
        assert_eq!(setup.options.units, Some(2));
        assert_eq!(setup.value(Field::Credits), 8000);
        assert_eq!(setup.value(Field::Units), 3);
        assert_eq!(setup.hit((404, 314)), Some(Field::Credits));
        assert_eq!(setup.hit((484, 314)), None);
    }
    #[test]
    fn crates_appear_defaults_on_when_the_rules_omit_it() {
        // ModEnc Crates page: Default yes for MultiplayerDialogSettings.
        let read = |text: &str| Profile::from_ini(&IniFile::parse(text));
        assert!(read("").crates);
    }
    #[test]
    fn the_crates_checkbox_starts_as_the_rules_say_and_keeps_the_players_choice() {
        let read = |text: &str| Profile::from_ini(&IniFile::parse(text));
        let offered = read("[MultiplayerDialogSettings]\nCrates=yes\n");
        let off = read("[MultiplayerDialogSettings]\nCrates=no\n");
        let mut setup = Setup::default();
        assert_eq!(setup.value(Field::Crates), 0);
        assert!(read("").crates && !off.crates);
        setup.update_profile(offered);
        assert!(setup.config.crates);
        // A map that says otherwise changes the default and not a choice.
        setup.update_profile(off);
        assert!(!setup.config.crates);
        setup.update_profile(offered);
        assert_eq!(setup.hit((80, 350)), Some(Field::Crates));
        setup.press(Field::Crates, 80);
        assert!(!setup.config.crates);
        setup.update_profile(offered);
        assert!(!setup.config.crates);
        setup.press(Field::Crates, 80);
        setup.update_profile(off);
        assert!(setup.config.crates);
        assert!(setup.active_fields().contains(&Field::Crates));
    }
    #[test]
    fn superweapons_checkbox_toggles_the_match_choice() {
        let mut setup = Setup::default();
        assert!(setup.config.superweapons);
        assert_eq!(setup.value(Field::Superweapons), 1);
        assert_eq!(setup.hit((80, 380)), Some(Field::Superweapons));
        setup.press(Field::Superweapons, 80);
        assert!(!setup.config.superweapons);
        assert_eq!(setup.value(Field::Superweapons), 0);
        setup.press(Field::Superweapons, 80);
        assert!(setup.config.superweapons);
        assert!(setup.active_fields().contains(&Field::Superweapons));
    }
}
