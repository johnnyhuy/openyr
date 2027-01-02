use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use yr_app::match_config::CURRENT_ROSTER;
use yr_app::menu::{LoadStage, LoadStatus};
use yr_app::session::{MatchRules, SetupMode};

pub(crate) enum LoadKind {
    Preview,
    Match(Option<PathBuf>),
}

pub(super) struct LoadRequest {
    kind: LoadKind,
    directory: String,
    map: String,
    scale: u32,
    seed: u64,
    setup: SetupMode,
    prepare_audio: bool,
    options: yr_app::session::StartOptions,
    config: yr_app::match_config::MatchConfig,
    back: Page,
    status: LoadStatus,
}

impl LoadJob {
    pub(crate) fn channel(
        back: Page,
    ) -> (
        Self,
        mpsc::Sender<Result<Prepared, String>>,
        mpsc::Sender<LoadProgress>,
    ) {
        let (sender, receiver) = mpsc::channel();
        let (progress_sender, progress) = mpsc::channel();
        (
            Self {
                receiver,
                cancelled: false,
                back,
                progress,
                stop: Arc::new(AtomicBool::new(false)),
                next: None,
            },
            sender,
            progress_sender,
        )
    }

    pub(crate) fn cancel(&mut self) {
        self.cancelled = true;
        self.stop.store(true, Ordering::Relaxed);
        self.next = None;
    }
}

impl App {
    pub(crate) fn start_load(&mut self, kind: LoadKind) {
        // A cancelled worker keeps its slot until it stops. Only the latest
        // requested replacement waits behind it; workers never accumulate.
        if self.load_job.as_ref().is_some_and(|job| !job.cancelled) {
            return;
        }
        let back = match (&kind, self.menu.front, &self.menu.page) {
            (LoadKind::Preview, _, _) => Page::SinglePlayer,
            (
                LoadKind::Match(None),
                false,
                page @ (Page::Abort | Page::Result(_) | Page::Score),
            ) => page.clone(),
            (LoadKind::Match(Some(_)), false, Page::Confirm(Intent::QuickLoad(_))) => Page::Closed,
            (LoadKind::Match(Some(_)), _, Page::Confirm(Intent::Load(_))) => Page::Load,
            (LoadKind::Match(_), false, _) => Page::Pause,
            (LoadKind::Match(Some(_)), true, _) => Page::Load,
            (LoadKind::Match(None), true, _) => Page::Skirmish,
        };
        let name = match &kind {
            LoadKind::Match(Some(path)) => path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            _ => self.menu.maps.display_title(&self.map_name).to_owned(),
        };
        let stage = match kind {
            LoadKind::Preview => LoadStage::Preview,
            LoadKind::Match(_) => LoadStage::Session,
        };
        let options = if self.menu.front {
            yr_app::session::StartOptions {
                shared_forces: true,
                credits: Some(self.menu.setup.value(yr_app::menu::setup::Field::Credits)),
                units: Some(self.menu.setup.value(yr_app::menu::setup::Field::Units) as u16),
            }
        } else {
            self.session
                .as_ref()
                .map_or(self.menu.setup.options, |s| s.start_options)
        };
        let battle = matches!(kind, LoadKind::Match(_));
        let map_name = if matches!(kind, LoadKind::Match(Some(_))) {
            String::new()
        } else {
            self.map_name.clone()
        };
        let reuse_front_preview = matches!(kind, LoadKind::Match(None))
            && self.menu.front
            && self.menu.page == Page::Skirmish
            && self.front_preview.is_some();
        let setup = match self.session.as_ref() {
            Some(session) if matches!(kind, LoadKind::Match(None)) && !self.menu.front => {
                session.restart_mode()
            }
            _ => MatchRules::Current.into(),
        };
        // The Skirmish choice starts a new match. A saved game brings
        // its own shield choice, so it never takes the checkbox value.
        let setup = if self.menu.front && matches!(kind, LoadKind::Match(None)) {
            setup.with_superweapons(self.menu.setup.config.superweapons)
        } else {
            setup
        };
        // Choose once, before a request can wait behind a cancelled worker.
        let seed = if self.menu.front
            && self.menu.setup.config.mobile_start
            && matches!(kind, LoadKind::Match(None))
        {
            use std::hash::{BuildHasher, RandomState};
            RandomState::new().hash_one(())
        } else {
            self.session.as_ref().map_or(42, Session::seed)
        };
        let config = if self.menu.front {
            let mut config = self.menu.setup.config.clone();
            // The page can still hold the settings of a match loaded earlier.
            // Only a restart or a save keeps an older unit list.
            if matches!(kind, LoadKind::Match(None)) {
                config.roster = CURRENT_ROSTER;
            }
            config
        } else {
            self.session
                .as_ref()
                .map_or_else(Default::default, |session| session.match_config.clone())
        };
        let request = LoadRequest {
            kind,
            directory: self.gamedir.clone(),
            map: self.map_name.clone(),
            scale: self.scale,
            seed,
            setup,
            prepare_audio: self.window.is_some(),
            options,
            config: config.clone(),
            back: back.clone(),
            status: LoadStatus {
                name,
                stage,
                map_name,
                battle,
                reuse_front_preview,
                config,
            },
        };
        self.loading_preview = None;
        self.menu.loading = request.status.clone();
        if let Some(job) = &mut self.load_job {
            job.back = back;
            job.next = Some(request);
            self.menu.loading.stage = LoadStage::Waiting;
            self.open_menu(Page::Loading);
        } else {
            self.spawn_load(request);
        }
        self.reset_menu_clock();
    }

    pub(super) fn spawn_load(&mut self, request: LoadRequest) {
        let back = request.back.clone();
        let (job, sender, progress) = LoadJob::channel(back.clone());
        let stop = job.stop.clone();
        self.menu.loading = request.status.clone();
        let spawned = std::thread::Builder::new()
            .name("openyr-menu-load".into())
            .spawn(move || {
                let result = request.prepare(&progress, &|| stop.load(Ordering::Relaxed));
                let _ = sender.send(result);
            });
        match spawned {
            Ok(_) => {
                self.load_job = Some(job);
                if self.menu.page == Page::Loading {
                    // A queued retry already owns the loading screen and its input.
                    self.reset_menu_clock();
                } else {
                    self.open_menu(Page::Loading);
                }
            }
            Err(error) => self.menu.message(error.to_string(), back),
        }
    }
}

fn error_is_cancelled(error: &str) -> bool {
    error == "map parsing cancelled"
        || error == "Preview loading cancelled"
        || error == "INI parsing cancelled"
        || error == yr_formats::ini::MERGE_CANCELLED
        || error == yr_rules::LOAD_CANCELLED
        || error == yr_assets::LOOSE_SCAN_CANCELLED
        || error == yr_assets::ADDON_LOAD_CANCELLED
        || error == yr_assets::BASE_MOUNT_CANCELLED
        || error == yr_assets::THEATER_MOUNT_CANCELLED
        || error.ends_with(yr_formats::tileset::EXPANSION_CANCELLED)
        || error.ends_with("map pack decoding cancelled")
}

impl LoadRequest {
    fn prepare(
        self,
        progress: &mpsc::Sender<LoadProgress>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Prepared, String> {
        let report = |stage, map_name: &str, config: &yr_app::match_config::MatchConfig| {
            if cancelled() {
                return Err("Loading cancelled".to_string());
            }
            let _ = progress.send(LoadProgress::Status(LoadStatus {
                name: self.status.name.clone(),
                stage,
                map_name: map_name.to_owned(),
                battle: self.status.battle,
                reuse_front_preview: self.status.reuse_front_preview,
                config: config.clone(),
            }));
            Ok(())
        };
        match self.kind {
            LoadKind::Preview => {
                report(LoadStage::Preview, &self.map, &self.config)?;
                yr_app::frontend::load_preview_with_cancel(
                    &self.directory,
                    &self.map,
                    self.scale,
                    cancelled,
                )
                .map(Prepared::Preview)
            }
            LoadKind::Match(path) => {
                report(LoadStage::Session, &self.status.map_name, &self.config)?;
                let (loaded, map_name) = match &path {
                    Some(path) => yr_app::snapshot::load_from_menu_with_map_and_cancel(
                        &self.directory,
                        &self.map,
                        path,
                        |map, config| report(LoadStage::Session, map, config),
                        cancelled,
                    )?,
                    None => (
                        yr_app::session::load_with_map_and_rules(
                            &self.directory,
                            &self.map,
                            self.seed,
                            self.options,
                            self.config.clone(),
                            self.setup,
                            cancelled,
                        )?,
                        self.map,
                    ),
                };
                let yr_app::session::LoadedSession {
                    session,
                    mut assets,
                    map: source_map,
                } = loaded;
                report(LoadStage::Terrain, &map_name, &session.match_config)?;
                if !self.status.reuse_front_preview {
                    match yr_app::frontend::preview_from_parsed_map_with_cancel(
                        &mut assets,
                        &source_map,
                        &map_name,
                        self.scale,
                        cancelled,
                    ) {
                        Ok(preview) => {
                            let _ = progress.send(LoadProgress::Preview(Box::new(preview)));
                        }
                        Err(error) if error_is_cancelled(&error) => return Err(error),
                        Err(_) => {}
                    }
                    report(LoadStage::Terrain, &map_name, &session.match_config)?;
                }
                let map = yr_render::render_parsed_map_with_cancel(
                    &mut assets,
                    &source_map,
                    &map_name,
                    self.scale,
                    yr_render::MapLayers::MatchBackground,
                    cancelled,
                )?;
                report(LoadStage::Artwork, &map_name, &session.match_config)?;
                let boundary_masks = yr_render::prepare_boundary_masks(&assets, cancelled)?;
                let bank = yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(
                    assets,
                    &source_map,
                    cancelled,
                );
                if cancelled() {
                    return Err("Loading cancelled".into());
                }
                let audio = if self.prepare_audio {
                    report(LoadStage::Audio, &map_name, &session.match_config)?;
                    match yr_app::audio::PreparedMatchAudio::prepare(
                        &self.directory,
                        &source_map.ini,
                        session.match_config.players[0].country.side(),
                        cancelled,
                    ) {
                        Err(error)
                            if error == "Loading cancelled" || error_is_cancelled(&error) =>
                        {
                            return Err(error);
                        }
                        result => result.map(|audio| Some(Box::new(audio))),
                    }
                } else {
                    Ok(None)
                };
                if cancelled() {
                    return Err("Loading cancelled".into());
                }
                let sprites = sprites_or_markers(bank).map(Box::new);
                Ok(Prepared::Match {
                    session: Box::new(session),
                    map,
                    map_name,
                    save_path: path,
                    boundary_masks,
                    sprites,
                    audio,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_a_queued_retry_drops_it_and_ignores_stale_progress() {
        let mut app = new_app("missing-install".into(), "EB1.MMX".into(), 1);
        app.menu.front = true;
        let (job, sender, progress) = LoadJob::channel(Page::SinglePlayer);
        app.load_job = Some(job);
        app.open_menu(Page::Loading);
        app.apply_menu_effect(Effect::CancelLoad);
        assert_eq!(app.menu.page, Page::SinglePlayer);
        assert!(app.load_job.as_ref().unwrap().stop.load(Ordering::Relaxed));

        app.start_load(LoadKind::Preview);
        assert_eq!(app.menu.page, Page::Loading);
        assert_eq!(app.menu.loading.stage, LoadStage::Waiting);
        assert!(app.load_job.as_ref().unwrap().next.is_some());
        progress
            .send(LoadProgress::Status(LoadStatus {
                name: "stale map".into(),
                stage: LoadStage::Artwork,
                ..Default::default()
            }))
            .unwrap();
        app.poll_menu_load();
        assert_eq!(app.menu.loading.name, "EB1.MMX");
        assert_eq!(app.menu.loading.stage, LoadStage::Waiting);

        app.apply_menu_effect(Effect::CancelLoad);
        assert!(app.load_job.as_ref().unwrap().next.is_none());
        sender.send(Err("cancelled worker failure".into())).unwrap();
        app.poll_menu_load();
        assert!(app.load_job.is_none() && app.session.is_none());
        assert_eq!(app.menu.page, Page::SinglePlayer);
    }

    #[test]
    fn battle_retries_show_waiting_until_the_cancelled_worker_finishes() {
        for (width, height) in [(640, 480), (800, 600), (1280, 800)] {
            for front in [true, false] {
                let mut app = new_app("missing-install".into(), "EB1.MMX".into(), 1);
                app.resize_window((width, height), 1.0).unwrap();
                app.menu.front = front;
                let back = if front { Page::Skirmish } else { Page::Load };
                let (job, sender, _) = LoadJob::channel(back.clone());
                app.load_job = Some(job);
                app.open_menu(Page::Loading);
                app.apply_menu_effect(Effect::CancelLoad);
                assert_eq!(app.menu.page, back);
                if !front {
                    app.open_menu(Page::Confirm(Intent::Load("Checkpoint.oyrsave".into())));
                }
                let key = |app: &mut App, code| {
                    for state in [ElementState::Pressed, ElementState::Released] {
                        app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
                    }
                };
                key(&mut app, KeyCode::Enter);
                assert_eq!(app.menu.page, Page::Loading);
                assert!(app.menu.loading.battle);
                assert_eq!(app.menu.loading.stage, LoadStage::Waiting);
                let mut waiting = vec![0; (width * height * 4) as usize];
                app.compose(&mut waiting, width, height);

                sender.send(Err("cancelled worker".into())).unwrap();
                app.poll_menu_load();
                assert_eq!(app.menu.page, Page::Loading);
                assert_eq!(app.menu.loading.stage, LoadStage::Session);
                let mut preparing = vec![0; waiting.len()];
                app.compose(&mut preparing, width, height);
                let distinct = waiting != preparing;
                let mode = if front { "fresh" } else { "saved" };
                println!("{mode} retry at {width}x{height}: waiting and preparation look different: {distinct}");
                assert!(distinct, "battle screen must show the queued wait");

                if (width, height) == (800, 600) {
                    if let Some(out) = std::env::var_os("OPENYR_BATTLE_RETRY_PROOF") {
                        let out = PathBuf::from(out);
                        std::fs::create_dir_all(&out).unwrap();
                        for (stage, frame) in [("waiting", waiting), ("preparing", preparing)] {
                            std::fs::write(
                                out.join(format!("{mode}-{stage}.png")),
                                yr_render::png::encode_rgba(width, height, &frame),
                            )
                            .unwrap();
                        }
                    }
                }

                key(&mut app, KeyCode::Escape);
                assert_eq!(app.menu.page, back);
                let deadline = Instant::now() + Duration::from_secs(5);
                while app.load_job.is_some() {
                    app.poll_menu_load();
                    assert!(Instant::now() < deadline, "cancelled retry did not finish");
                    std::thread::yield_now();
                }
                assert_eq!(app.menu.page, back);
                assert!(app.session.is_none());
            }
        }
    }

    #[test]
    fn queued_battle_retry_preserves_cancel_input() {
        let size = (800, 600);
        let key = |app: &mut App, code| {
            for state in [ElementState::Pressed, ElementState::Released] {
                app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
            }
        };
        for front in [true, false] {
            for keyboard in [false, true] {
                let mut app = new_app("missing-install".into(), "EB1.MMX".into(), 1);
                app.resize_window(size, 1.0).unwrap();
                app.menu.front = front;
                let back = if front { Page::Skirmish } else { Page::Load };
                let (job, sender, _) = LoadJob::channel(back.clone());
                app.load_job = Some(job);
                app.open_menu(Page::Loading);
                app.apply_menu_effect(Effect::CancelLoad);
                assert_eq!(app.menu.page, back);
                if !front {
                    app.open_menu(Page::Confirm(Intent::Load("Checkpoint.oyrsave".into())));
                }
                key(&mut app, KeyCode::Enter);
                assert_eq!(app.menu.page, Page::Loading);
                assert_eq!(app.menu.loading.stage, LoadStage::Waiting);

                let capture = |app: &App, stage| {
                    if front {
                        if let Some(out) = std::env::var_os("OPENYR_RETRY_CANCEL_PROOF") {
                            let out = PathBuf::from(out);
                            std::fs::create_dir_all(&out).unwrap();
                            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
                            app.compose(&mut frame, size.0, size.1);
                            let input = if keyboard { "keyboard" } else { "mouse" };
                            std::fs::write(
                                out.join(format!("retry-{input}-{stage}.png")),
                                yr_render::png::encode_rgba(size.0, size.1, &frame),
                            )
                            .unwrap();
                        }
                    }
                };
                if keyboard {
                    key(&mut app, KeyCode::Tab);
                } else {
                    app.pointer_moved((24.0, 579.0));
                    app.pointer_button(ElementState::Pressed, MouseButton::Left);
                }
                let pressed = (!keyboard).then_some(yr_app::menu::Button::Back);
                assert_eq!(app.menu.pressed, pressed);
                assert_eq!(app.menu.keyboard_focus, keyboard);
                capture(&app, "waiting");

                app.view.dirty = false;
                sender.send(Err("cancelled worker".into())).unwrap();
                app.poll_menu_load();
                capture(&app, "preparing");
                assert_eq!(app.menu.page, Page::Loading);
                assert_eq!(app.menu.loading.stage, LoadStage::Session);
                assert!(app.view.dirty);
                assert_eq!(app.menu.pressed, pressed);
                assert_eq!(app.menu.keyboard_focus, keyboard);

                if keyboard {
                    key(&mut app, KeyCode::NumpadEnter);
                } else {
                    app.pointer_button(ElementState::Released, MouseButton::Left);
                }
                assert_eq!(app.menu.page, back);
                assert!(app.load_job.as_ref().unwrap().cancelled);
                let deadline = Instant::now() + Duration::from_secs(5);
                while app.load_job.is_some() {
                    app.poll_menu_load();
                    assert!(Instant::now() < deadline, "cancelled retry did not finish");
                    std::thread::yield_now();
                }
                assert_eq!(app.menu.page, back);
                assert!(app.session.is_none() && app.pending.is_empty());
            }
        }
    }

    #[test]
    fn new_mobile_skirmishes_choose_their_seed_when_queued() {
        let mut app = new_app("missing-install".into(), "EB1.MMX".into(), 1);
        app.menu.front = true;
        let (job, _sender, _) = LoadJob::channel(Page::SinglePlayer);
        app.load_job = Some(job);
        app.open_menu(Page::Loading);
        app.apply_menu_effect(Effect::CancelLoad);
        let mut queue = |kind, mobile| {
            app.menu.setup.config.mobile_start = mobile;
            app.start_load(kind);
            app.load_job.as_ref().unwrap().next.as_ref().unwrap().seed
        };
        assert_eq!(queue(LoadKind::Preview, true), 42);
        assert_eq!(queue(LoadKind::Match(None), false), 42);
        let first = queue(LoadKind::Match(None), true);
        assert_ne!(first, queue(LoadKind::Match(None), true));
    }

    #[test]
    fn a_new_skirmish_has_the_current_list_after_an_older_match() {
        let dir = crate::menu_flow::retail_directory();
        if !dir.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let dir = dir.to_str().unwrap();
        let mut app = new_app(dir.into(), "EB1.MMX".into(), 1);
        for prior in [0, 1] {
            let older = yr_app::match_config::MatchConfig {
                roster: prior,
                ..Default::default()
            };
            let session =
                yr_app::session::load_with_config(dir, "EB1.MMX", 42, Default::default(), older)
                    .unwrap();
            // Committing a loaded match copies its settings to the setup page.
            app.menu.setup.config = session.match_config.clone();
            app.session = Some(session);
            let (job, _sender, _) = LoadJob::channel(Page::SinglePlayer);
            app.load_job = Some(job);
            // A request waits in the queue while a cancelled one finishes.
            app.menu.front = true;
            app.open_menu(Page::Loading);
            app.apply_menu_effect(Effect::CancelLoad);
            let mut queue = |front, kind| {
                app.menu.front = front;
                app.start_load(kind);
                let request = app.load_job.as_ref().unwrap().next.as_ref().unwrap();
                assert_eq!(request.config, request.status.config);
                request.config.roster
            };
            assert_eq!(queue(true, LoadKind::Match(None)), CURRENT_ROSTER);
            assert_eq!(queue(false, LoadKind::Match(None)), prior, "restart");
        }
    }

    #[test]
    fn retry_keeps_its_map_options_and_recovery_route_until_worker_finishes() {
        let mut app = new_app("missing-install".into(), "EB1.MMX".into(), 1);
        app.menu.front = true;
        let (job, sender, _) = LoadJob::channel(Page::SinglePlayer);
        app.load_job = Some(job);
        app.open_menu(Page::Loading);
        app.apply_menu_effect(Effect::CancelLoad);
        app.menu
            .setup
            .set(yr_app::menu::setup::Field::Credits, 7000);
        app.start_load(LoadKind::Match(None));
        let job = app.load_job.as_ref().unwrap();
        let request = job.next.as_ref().unwrap();
        assert_eq!(request.map, "EB1.MMX");
        assert_eq!(request.options.credits, Some(7000));
        assert_eq!(job.back, Page::Skirmish);
        // A later value must not change the queued request's captured setup.
        app.map_name = "another.map".into();
        app.menu
            .setup
            .set(yr_app::menu::setup::Field::Credits, 9000);
        sender.send(Err("old load failed".into())).unwrap();
        app.poll_menu_load();
        assert_eq!(app.menu.loading.name, "EB1.MMX");
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.load_job.is_some() {
            app.poll_menu_load();
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(matches!(
            app.menu.page,
            Page::Message { ref back, .. } if **back == Page::Skirmish
        ));
        assert!(app.session.is_none());
    }

    /// What the front menu would load, taken before a worker starts on it.
    fn front_request(gamedir: &str, kind: LoadKind, superweapons: bool) -> LoadRequest {
        let mut app = new_app(gamedir.into(), "EB1.MMX".into(), 1);
        app.menu.front = true;
        app.menu.setup.config.superweapons = superweapons;
        let (job, _sender, _progress) = LoadJob::channel(Page::Load);
        app.load_job = Some(job);
        app.open_menu(Page::Loading);
        app.apply_menu_effect(Effect::CancelLoad);
        app.start_load(kind);
        app.load_job
            .as_mut()
            .unwrap()
            .next
            .take()
            .expect("queued load")
    }

    fn prepared(request: LoadRequest) -> yr_app::session::Session {
        let (progress, _receiver) = std::sync::mpsc::channel();
        match request.prepare(&progress, &|| false).unwrap() {
            Prepared::Match { session, .. } => *session,
            _ => panic!("the load did not prepare a match"),
        }
    }

    #[test]
    fn a_new_match_takes_the_superweapons_choice() {
        let dir = crate::menu_flow::retail_directory();
        for on in [true, false] {
            let request = front_request(dir.to_str().unwrap(), LoadKind::Match(None), on);
            assert_eq!(request.setup.superweapons_enabled(), on);
            if !dir.is_dir() {
                eprintln!("skip: retail install not present");
                continue;
            }
            let session = prepared(request);
            assert_eq!(session.sim.force_shield_enabled(), on);
            assert_eq!(session.match_config.superweapons, on);
            assert_eq!(session.force_shield_cameo.is_some(), on);
            assert_eq!(
                session.force_shield_flash,
                yr_app::sidebar::ShieldFlash::new(Some(120))
            );
            assert_eq!(session.restart_mode().superweapons_enabled(), on);
        }
        println!("A new match has the Force Shield only with Superweapons on.");
    }

    #[test]
    fn front_saved_loads_keep_their_own_force_shield_choice() {
        let dir = crate::menu_flow::retail_directory();
        if !dir.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let gamedir = dir.to_str().unwrap().to_string();
        let scratch = crate::menu_flow::Scratch::new();
        let with = yr_app::session::load(&gamedir, "EB1.MMX", 42).unwrap();
        assert!(with.sim.force_shield_enabled());
        let with_path = scratch.0.join("with.oyrsave");
        yr_app::snapshot::save(&with, &with_path).unwrap();
        let without = yr_app::session::load_with_map_and_rules(
            &gamedir,
            "EB1.MMX",
            42,
            Default::default(),
            Default::default(),
            yr_app::session::SetupMode::from(yr_app::session::MatchRules::Current)
                .with_superweapons(false),
            &|| false,
        )
        .unwrap();
        assert!(!without.session.sim.force_shield_enabled());
        let without_path = scratch.0.join("without.oyrsave");
        yr_app::snapshot::save(&without.session, &without_path).unwrap();

        let load = |path: &std::path::Path, box_on: bool| {
            let request = front_request(&gamedir, LoadKind::Match(Some(path.into())), box_on);
            assert!(
                request.setup.superweapons_enabled(),
                "a saved load must not take the Skirmish checkbox choice"
            );
            prepared(request)
        };
        let loaded = load(&with_path, false);
        assert!(loaded.sim.force_shield_enabled());
        assert!(
            loaded.force_shield_cameo.is_some(),
            "a saved shield match keeps its real cameo with the box off"
        );
        let mut loaded = load(&without_path, true);
        assert!(!loaded.sim.force_shield_enabled());
        let kind = loaded.kinds.iter().position(|k| k == "GATECH").unwrap() as u16;
        loaded.sim.step(&[yr_sim::Command::PlaceBuilding {
            kind,
            x: 5,
            y: 5,
            w: 1,
            h: 1,
            hp: 400,
            armor: 0,
            power: 0,
            owner: yr_sim::OWNER_PLAYER,
            role: yr_sim::Role::Combat,
        }]);
        assert!(
            !yr_app::sidebar::force_shield_visible(&loaded),
            "a save without the shield shows no button with the box on"
        );
        println!("Front saved loads keep their own Force Shield cameo and choice.");
    }

    #[test]
    fn saved_map_preview_replaces_the_old_thumbnail_only_for_the_active_load() {
        fn preview(color: [u8; 4]) -> Box<yr_app::frontend::Preview> {
            Box::new(yr_app::frontend::Preview {
                width: 1,
                height: 1,
                rgba: color.to_vec(),
                authored: true,
                setup: Default::default(),
                starts: [None; 8],
                free_for_all_starts: [false; 8],
                map_rect: (0, 0, 1, 1),
                local_rect: (0, 0, 1, 1),
                generated_start_pixels: [None; 8],
            })
        }
        for map_name in ["EB1.MMX", "XMP29U2.MAP"] {
            let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
            app.menu.front = true;
            app.front_preview = Some(*preview([255, 0, 0, 255]));
            let (job, sender, progress) = LoadJob::channel(Page::Load);
            app.load_job = Some(job);
            app.menu.loading = LoadStatus {
                name: "Saved match".into(),
                battle: true,
                ..Default::default()
            };
            app.open_menu(Page::Loading);
            let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
            let at = (((100 + 450) * WIN_W + 240 + 608) * 4) as usize;
            app.compose(&mut frame, WIN_W, WIN_H);
            assert_eq!(
                &frame[at..at + 4],
                &[0, 0, 0, 255],
                "no stale EB1 preview before saved map is known"
            );

            progress
                .send(LoadProgress::Status(LoadStatus {
                    name: "Saved match".into(),
                    map_name: map_name.into(),
                    battle: true,
                    stage: LoadStage::Terrain,
                    ..Default::default()
                }))
                .unwrap();
            app.poll_menu_load();
            assert_eq!(app.menu.loading.map_name, map_name);
            app.compose(&mut frame, WIN_W, WIN_H);
            assert_eq!(
                &frame[at..at + 4],
                &[0, 0, 0, 255],
                "no stale EB1 preview while the worker prepares {map_name}"
            );

            progress
                .send(LoadProgress::Preview(preview([0, 0, 255, 255])))
                .unwrap();
            app.poll_menu_load();
            app.compose(&mut frame, WIN_W, WIN_H);
            assert_eq!(&frame[at..at + 4], &[0, 0, 248, 255]);
            assert_eq!(
                app.map_name, "EB1.MMX",
                "loading has not committed a replacement"
            );
            app.apply_menu_effect(Effect::CancelLoad);
            progress
                .send(LoadProgress::Preview(preview([0, 255, 0, 255])))
                .unwrap();
            sender.send(Err("cancelled".into())).unwrap();
            app.poll_menu_load();
            assert!(app.loading_preview.is_none());
            assert_eq!(app.menu.page, Page::Load);
            assert_eq!(app.map_name, "EB1.MMX");
        }
    }
}

#[cfg(test)]
mod free_for_all_tests;
#[cfg(test)]
mod render_cancel_tests;
