use super::*;
use yr_app::menu::{Intent, Page};
pub(super) mod chooser;
impl App {
    pub(super) fn poll_front_presentation(&mut self) {
        self.poll_map_chooser();
        if !self.menu.front && self.menu.page != Page::Score {
            return;
        }
        let phase = (self.front_epoch.elapsed().as_nanos() * 15 / 1_000_000_000) as u64;
        if phase != self.front_phase {
            self.front_phase = phase;
            self.view.dirty = true;
        }
        if self.movie.as_mut().is_some_and(|v| v.poll()) {
            self.view.dirty = true;
        }
        if let Some(error) = self.movie.as_mut().and_then(|v| v.error.take()) {
            if let Page::Message { text, .. } = &mut self.menu.page {
                text.push_str("\n\n");
                text.push_str(&error);
                self.reset_menu_clock();
            } else {
                let back = match &self.menu.page {
                    page @ (Page::Exit
                    | Page::SinglePlayer
                    | Page::Skirmish
                    | Page::ChooseMap
                    | Page::Load
                    | Page::Delete
                    | Page::Options
                    | Page::Keyboard
                    | Page::Controls) => page.clone(),
                    Page::Confirm(Intent::Load(_)) => Page::Load,
                    Page::Confirm(Intent::Delete(_)) => Page::Delete,
                    _ => Page::Main,
                };
                self.open_menu(Page::Message {
                    text: error,
                    back: Box::new(back),
                });
            }
        }
    }
    pub(super) fn enter_front_at_startup(&mut self) {
        let preferences_error = match &self.menu.page {
            Page::Message { text, .. } => Some(text.clone()),
            _ => None,
        };
        self.enter_front();
        if let Some(mut error) = preferences_error {
            if let Page::Message { text, .. } = &self.menu.page {
                error.push_str("\n\n");
                error.push_str(text);
            }
            self.menu.message(error, Page::Main);
        }
    }

    pub(super) fn enter_front(&mut self) {
        if let Some(job) = &mut self.load_job {
            job.cancel();
        }
        self.report_audio();
        self.set_match_audio(None);
        self.session = None;
        self.terrain_frame = Default::default();
        self.object_hits = Default::default();
        self.map = None;
        self.sprites = None;
        self.effects = Default::default();
        self.selected.clear();
        self.groups = Default::default();
        self.bookmarks = Default::default();
        self.type_press = None;
        self.pending.clear();
        self.menu.map_name = self.map_name.clone();
        self.menu.setup.options.shared_forces = true;
        self.menu.setup.touched = [false; 2];
        self.menu.front = true;
        self.front_epoch = Instant::now();
        self.front_phase = 0;
        self.open_menu(Page::Main);
        match self.reload_front_presentation() {
            Ok(()) => {}
            Err(e) => self.menu.message(e, Page::Main),
        }
        if let Some(w) = &self.window {
            w.set_title("OpenYR");
        }
        self.request_redraw();
        self.update_pointer_visibility();
        self.reset_menu_clock();
        println!("OpenYR: native main menu ready; match not started");
    }
    fn reload_front_presentation(&mut self) -> Result<(), String> {
        self.audio = None;
        self.front_audio_load.cancel();
        self.movie = None;
        self.front_preview = None;
        self.loading_preview = None;
        self.invalidate_map_chooser();
        self.front_art = Default::default();
        self.loading_art = Default::default();
        self.menu_art = Default::default();
        self.menu.maps = Default::default();

        let assets = yr_assets::AssetFs::open(std::path::Path::new(&self.gamedir))
            .map_err(|error| error.to_string())?;
        let movie = self.load_front_art(&assets);
        if self.window.is_some() {
            self.front_audio_load.queue(assets);
        }
        movie
    }

    pub(super) fn poll_front_audio(&mut self) {
        if let Some(prepared) = self.front_audio_load.poll().filter(|_| self.menu.front) {
            match prepared.start(self.menu.settings.volume, self.menu.muted) {
                Ok(audio) => self.audio = Some(audio),
                Err(error) => {
                    eprintln!("OpenYR: menu audio unavailable ({error}); continuing silently");
                }
            }
        }
    }

    fn load_front_art(&mut self, assets: &yr_assets::AssetFs) -> Result<(), String> {
        self.front_art = yr_app::frontend::Art::load(assets);
        self.loading_art = yr_app::loading::Art::load(assets);
        self.menu_art = yr_app::menu::Art::load(assets);
        let catalog = yr_app::menu::maps::catalog(assets).map(|entries| {
            self.menu.maps.entries = entries;
        });
        let movie = assets
            .read("RA2TS_L.BIK")
            .ok_or_else(|| "Menu movie RA2TS_L.BIK is missing".to_string())
            .and_then(yr_app::movie::Movie::new)
            .map(|movie| self.movie = Some(movie));
        match (catalog, movie) {
            (Err(catalog), Err(movie)) => Err(format!("{catalog}\n\n{movie}")),
            (catalog, movie) => catalog.and(movie),
        }
    }
    pub(super) fn start_front_preview(&mut self) {
        if self.front_preview.is_some() {
            self.open_menu(Page::Skirmish);
            return;
        }
        self.start_load(menu_flow::LoadKind::Preview);
    }
    pub(super) fn choose_front_directory(&mut self) {
        self.cancel_pointer_action();
        self.suppress_held_keys();
        self.shift = false;
        self.control = false;
        self.super_key = false;
        self.alt_key = false;
        self.pointer.inside = false;
        if let Some(w) = &self.window {
            w.set_cursor_visible(true);
        }
        match launcher::choose_and_remember_install() {
            Ok(Some(directory)) => {
                self.gamedir = directory;
                if let Err(e) = self.reload_front_presentation() {
                    self.menu.message(e, Page::Controls);
                } else {
                    self.menu
                        .message("Game data folder updated".into(), Page::Controls);
                }
            }
            Ok(None) => {}
            Err(e) => self.menu.message(e, Page::Controls),
        }
        self.reset_menu_clock();
    }
}

#[cfg(test)]
mod tests;
