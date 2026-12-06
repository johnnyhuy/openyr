use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Fixture(pub PathBuf);

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let index = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("mix-dump-{}-{nonce}-{index}", std::process::id()));
        fs::create_dir(&dir).unwrap();

        // Enough rows to exceed a pipe buffer when the consumer stops early.
        let count = 2048u16;
        let mut mix = count.to_le_bytes().to_vec();
        mix.extend(u32::from(count).to_le_bytes());
        for id in 1..=u32::from(count) {
            mix.extend(id.to_le_bytes());
            mix.extend((id - 1).to_le_bytes());
            mix.extend(1u32.to_le_bytes());
        }
        mix.extend(vec![b'x'; usize::from(count)]);
        fs::write(dir.join("test.mix"), mix).unwrap();
        fs::write(
            dir.join("rulesmd.ini"),
            "[VehicleTypes]\n0=TEST\n[TEST]\nName=Test Tank\nStrength=100\n",
        )
        .unwrap();
        fs::write(dir.join("artmd.ini"), "[TEST]\nVoxel=yes\n").unwrap();
        Self(dir)
    }

    pub fn command(&self, verb: &str) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_mix-dump"));
        cmd.arg(verb);
        cmd.arg(if matches!(verb, "rules" | "vfs") {
            self.0.clone()
        } else {
            self.0.join("test.mix")
        });
        cmd
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

pub fn assert_success(output: &Output) {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

pub fn archive(payloads: &[&[u8]]) -> Vec<u8> {
    let mut mix = u16::try_from(payloads.len())
        .unwrap()
        .to_le_bytes()
        .to_vec();
    let body_len: usize = payloads.iter().map(|p| p.len()).sum();
    mix.extend(u32::try_from(body_len).unwrap().to_le_bytes());
    let mut offset = 0u32;
    for (i, payload) in payloads.iter().enumerate() {
        mix.extend(u32::try_from(i + 1).unwrap().to_le_bytes());
        mix.extend(offset.to_le_bytes());
        let len = u32::try_from(payload.len()).unwrap();
        mix.extend(len.to_le_bytes());
        offset += len;
    }
    for payload in payloads {
        mix.extend_from_slice(payload);
    }
    mix
}
