use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub(crate) struct Job {
    index: usize,
    epoch: u64,
    asset: String,
    stop: Arc<AtomicBool>,
    receiver: std::sync::mpsc::Receiver<Result<yr_app::frontend::Preview, String>>,
}

impl Job {
    fn matches_selection(&self, app: &App) -> bool {
        app.menu.front
            && app.menu.page == Page::ChooseMap
            && self.epoch == app.chooser_epoch
            && self.index == app.menu.maps.selected
            && app
                .menu
                .maps
                .entries
                .get(self.index)
                .is_some_and(|entry| entry.asset == self.asset)
    }

    fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl App {
    pub(crate) fn open_map_chooser(&mut self) {
        if self.menu.maps.entries.is_empty() {
            self.menu
                .message("No Battle maps were found".into(), Page::Skirmish);
            return;
        }
        self.prepare_map_chooser();
        self.open_menu(Page::ChooseMap);
        self.poll_map_chooser();
    }

    pub(super) fn invalidate_map_chooser(&mut self) {
        if let Some(job) = &self.chooser_job {
            job.cancel();
        }
        self.chooser_epoch = self.chooser_epoch.wrapping_add(1);
        self.chooser_preview = None;
    }

    pub(crate) fn prepare_map_chooser(&mut self) {
        self.invalidate_map_chooser();
        self.menu.maps.open(&self.map_name);
    }

    pub(crate) fn cancel_map_chooser(&mut self) {
        self.invalidate_map_chooser();
        self.menu.maps.drag = None;
        self.open_menu(if self.front_preview.is_some() {
            Page::Skirmish
        } else {
            Page::SinglePlayer
        });
    }

    pub(crate) fn use_chosen_map(&mut self) {
        if self.menu.maps.ready != Some(self.menu.maps.selected) {
            return;
        }
        let Some(entry) = self.menu.maps.entries.get(self.menu.maps.selected) else {
            return;
        };
        let Some(preview) = self.chooser_preview.take() else {
            return;
        };
        self.map_name = entry.asset.clone();
        self.menu.map_name = self.map_name.clone();
        self.menu.setup.update_profile(preview.setup);
        self.menu
            .setup
            .set_starts(&preview.starts, preview.free_for_all_starts);
        self.front_preview = Some(preview);
        self.invalidate_map_chooser();
        self.menu.maps.drag = None;
        self.open_menu(Page::Skirmish);
    }

    /// Keep the slot until the obsolete worker acknowledges cancellation.
    /// A return to the same selection still requires a fresh result.
    pub(crate) fn poll_map_chooser(&mut self) {
        if let Some(job) = &self.chooser_job {
            if !job.matches_selection(self) {
                job.cancel();
            }
            let result = match job.receiver.try_recv() {
                Ok(result) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Err("Map preview worker stopped".into())
                }
            };
            let job = self.chooser_job.take().unwrap();
            if !job.stop.load(Ordering::Relaxed) {
                match result {
                    Ok(preview) => {
                        self.chooser_preview = Some(preview);
                        self.menu.maps.ready = Some(job.index);
                    }
                    Err(error) => self.menu.maps.error = Some(error),
                }
                self.view.dirty = true;
            }
        }
        if !self.menu.front
            || self.menu.page != Page::ChooseMap
            || self.menu.maps.ready == Some(self.menu.maps.selected)
            || self.menu.maps.error.is_some()
        {
            return;
        }
        let Some(entry) = self.menu.maps.entries.get(self.menu.maps.selected) else {
            return;
        };
        self.chooser_preview = None;
        let asset = entry.asset.clone();
        let worker_asset = asset.clone();
        let directory = self.gamedir.clone();
        let scale = self.scale;
        let (sender, receiver) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        match std::thread::Builder::new()
            .name("openyr-chooser-preview".into())
            .spawn(move || {
                let result = yr_app::frontend::load_preview_with_cancel(
                    &directory,
                    &worker_asset,
                    scale,
                    &|| worker_stop.load(Ordering::Relaxed),
                );
                let _ = sender.send(result);
            }) {
            Ok(_) => {
                self.chooser_job = Some(Job {
                    index: self.menu.maps.selected,
                    epoch: self.chooser_epoch,
                    asset,
                    stop,
                    receiver,
                })
            }
            Err(error) => self.menu.maps.error = Some(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests;
