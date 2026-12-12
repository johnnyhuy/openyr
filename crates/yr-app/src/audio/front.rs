use super::{AudioScene, Cue, LiveOutput, Output, Side, SoundBank};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use yr_assets::AssetFs;

pub struct PreparedFrontAudio {
    bank: SoundBank,
    intro: Option<Cue>,
}

impl PreparedFrontAudio {
    pub(super) fn prepare(assets: AssetFs) -> Self {
        let mut bank = SoundBank::new(assets, "", Side::Allied);
        let intro = bank.menu_theme();
        Self { bank, intro }
    }

    pub fn start(self, levels: [u8; 3], muted: bool) -> Result<AudioScene, String> {
        let output = LiveOutput::open()?;
        output.set_volumes(levels);
        output.set_muted(muted);
        let mut scene = AudioScene::empty(self.bank, Output::Live(output));
        if let Some(intro) = self.intro {
            println!("OpenYR: menu theme {}", intro.sample);
            scene.emit(0, intro);
        }
        Ok(scene)
    }
}

struct Job {
    result: Receiver<PreparedFrontAudio>,
    obsolete: bool,
}

/// Prepare one front sound bank at a time once the menu has mounted its assets.
/// A folder change replaces the pending request and invalidates the active result.
#[derive(Default)]
pub struct FrontAudioLoad {
    active: Option<Job>,
    pending: Option<AssetFs>,
}

impl FrontAudioLoad {
    pub fn cancel(&mut self) {
        self.pending = None;
        if let Some(job) = &mut self.active {
            job.obsolete = true;
        }
    }

    pub fn queue(&mut self, assets: AssetFs) {
        self.cancel();
        self.pending = Some(assets);
        self.launch_pending();
    }

    pub fn poll(&mut self) -> Option<PreparedFrontAudio> {
        let job = self.active.as_ref()?;
        let result = job.result.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return None;
        }
        let obsolete = job.obsolete;
        self.active = None;
        self.launch_pending();
        if obsolete {
            return None;
        }
        match result {
            Ok(prepared) => Some(prepared),
            Err(_) => {
                eprintln!("OpenYR: menu audio preparation stopped; continuing silently");
                None
            }
        }
    }

    fn launch_pending(&mut self) {
        if self.active.is_some() {
            return;
        }
        let Some(assets) = self.pending.take() else {
            return;
        };
        let (tx, result) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("openyr-front-audio".into())
            .spawn(move || {
                let _ = tx.send(PreparedFrontAudio::prepare(assets));
            }) {
            Ok(_) => {
                self.active = Some(Job {
                    result,
                    obsolete: false,
                });
            }
            Err(error) => {
                eprintln!("OpenYR: menu audio unavailable ({error}); continuing silently");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::tests::CaptureDir;
    use std::time::{Duration, Instant};
    use yr_formats::audio::{encode_wav, Pcm};

    #[test]
    fn front_audio_worker_prepares_only_the_latest_requested_intro() {
        let root = CaptureDir::new();
        let install = |track: &str, sample| {
            let directory = root.0.join(track);
            std::fs::create_dir(&directory).unwrap();
            std::fs::write(
                directory.join("THEMEMD.INI"),
                format!("[Intro]\nNormal=no\nSound={track}\n"),
            )
            .unwrap();
            let wav = encode_wav(&Pcm {
                sample_rate: 22050,
                channels: 1,
                samples: vec![sample; 16],
            })
            .unwrap();
            std::fs::write(directory.join(format!("{track}.WAV")), wav).unwrap();
            AssetFs::open(&directory).unwrap()
        };
        let first = install("first", 100);
        let middle = install("middle", 200);
        let latest = install("latest", 300);
        let (tx, result) = mpsc::sync_channel(1);
        let mut load = FrontAudioLoad {
            active: Some(Job {
                result,
                obsolete: false,
            }),
            pending: None,
        };
        load.queue(middle);
        load.queue(latest);
        assert!(load.poll().is_none());
        assert!(load.pending.is_some());
        assert!(tx.send(PreparedFrontAudio::prepare(first)).is_ok());
        assert!(load.poll().is_none(), "the first intro is obsolete");
        let deadline = Instant::now() + Duration::from_secs(5);
        let prepared = loop {
            if let Some(prepared) = load.poll() {
                break prepared;
            }
            assert!(Instant::now() < deadline, "the replacement intro stalled");
            std::thread::sleep(Duration::from_millis(1));
        };
        let intro = prepared.intro.unwrap();
        assert_eq!(intro.sample, "latest");
        assert_eq!(intro.playback.pcm.samples, [300; 16]);
        assert!(load.active.is_none() && load.pending.is_none());
        println!("Two folder changes kept one active worker. The stale intro was dropped and the worker decoded only the latest replacement.");

        let (tx, result) = mpsc::sync_channel(1);
        load.active = Some(Job {
            result,
            obsolete: false,
        });
        load.queue(install("queued", 400));
        load.cancel();
        let completing = PreparedFrontAudio::prepare(install("finishing", 500));
        assert!(tx.send(completing).is_ok());
        assert!(load.poll().is_none());
        assert!(load.active.is_none() && load.pending.is_none());
        println!(
            "Leaving the front menu discarded both the queued request and the completing intro."
        );
    }
}
