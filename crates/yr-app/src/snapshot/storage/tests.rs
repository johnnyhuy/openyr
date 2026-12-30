use super::*;
use std::ffi::OsString;
use std::path::PathBuf;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self::claim(&std::env::temp_dir(), &NEXT)
    }

    fn claim(parent: &Path, next: &AtomicU64) -> Self {
        for _ in 0..32 {
            let serial = next.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(
                "openyr-save-storage-{}-{serial}",
                std::process::id()
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot create {}: {error}", path.display()),
            }
        }
        panic!("no free save test directory after 32 attempts");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn scratch_collision_keeps_the_other_storage_fixture_intact() {
    let parent = Scratch::new();
    let claim = || Scratch::claim(&parent.0, &AtomicU64::new(0));
    let occupied = claim();
    let marker = occupied.0.join("marker");
    std::fs::write(&marker, b"keep").unwrap();
    let other = claim();
    let path = other.0.clone();
    assert_ne!(occupied.0, path);
    drop(other);
    assert!(!path.exists());
    assert_eq!(std::fs::read(marker).unwrap(), b"keep");
}

#[test]
fn saved_match_open_checks_the_envelope_limit_on_the_handle() {
    let dir = Scratch::new();
    let path = dir.0.join("boundary.oyrsave");
    let file = File::create(&path).unwrap();
    let limit = super::super::LIMIT as u64;
    file.set_len(limit).unwrap();
    assert_eq!(
        open_checked(&path).unwrap().metadata().unwrap().len(),
        limit
    );
    file.set_len(limit + 1).unwrap();
    assert_eq!(open_checked(&path).unwrap_err(), super::super::INVALID_SAVE);
    assert_eq!(file.metadata().unwrap().len(), limit + 1);
    println!("The opened file accepts the exact envelope size and rejects one byte over before buffering.");
}

#[cfg(unix)]
#[test]
fn save_read_accepts_regular_links_and_rejects_special_files() {
    use std::io::Read;
    use std::os::unix::fs::symlink;
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::Duration;

    let dir = Scratch::new();
    let regular = dir.0.join("regular.oyrsave");
    let link = dir.0.join("linked.oyrsave");
    let fifo = dir.0.join("pipe.oyrsave");
    std::fs::write(&regular, b"saved bytes").unwrap();
    symlink(&regular, &link).unwrap();
    let mut bytes = Vec::new();
    open(&link).unwrap().read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"saved bytes");
    assert!(Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());
    assert!(open(&dir.0).unwrap_err().contains("regular file"));

    let (sender, receiver) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        // Open directly after replacing a regular symlink target to exercise
        // the handle check as if the path metadata had become stale.
        assert!(std::fs::metadata(&link).unwrap().is_file());
        std::fs::rename(fifo, regular).unwrap();
        let _ = sender.send((open(&link), open_checked(&link)));
    });
    let (path_result, handle_result) = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("save open stalled after a regular target became a FIFO");
    worker.join().unwrap();
    assert!(path_result.unwrap_err().contains("regular file"));
    assert!(handle_result.unwrap_err().contains("regular file"));
}

fn roundtrip(name: OsString) {
    let dir = Scratch::new();
    let path = dir.0.join(&name);
    let before = b"existing save bytes";
    let after = b"replacement save bytes\0\xff";
    // Establish that the actual filesystem accepts the destination basename.
    std::fs::write(&path, before).unwrap();
    let result = write(&path, after, Publish::Replace);
    assert!(result.is_ok(), "valid target {name:?}: {result:?}");
    assert_eq!(std::fs::read(&path).unwrap(), after);
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    std::fs::remove_file(&path).unwrap();
    write(&path, before, Publish::Create).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn legal_255_byte_ascii_target_can_be_saved_and_replaced() {
    roundtrip(format!("{}.oyrsave", "W".repeat(247)).into());
    println!(
        "Valid 255-byte ASCII destination: new save and atomic replacement preserve exact bytes."
    );
}

#[test]
fn legal_254_byte_unicode_target_can_be_saved_and_replaced() {
    roundtrip(format!("{}.oyrsave", "界".repeat(82)).into());
    println!(
        "Valid 254-byte Unicode destination: new save and atomic replacement preserve exact bytes."
    );
}

#[cfg(target_os = "linux")]
#[test]
fn non_utf8_target_does_not_expand_the_temporary_name() {
    use std::os::unix::ffi::OsStringExt;
    let mut name = vec![0xff; 128];
    name.extend_from_slice(b".oyrsave");
    roundtrip(OsString::from_vec(name));
    println!(
        "Valid non-UTF-8 Linux basename: no lossy temporary-name expansion or changed destination."
    );
}

#[test]
fn occupied_temporary_candidates_are_never_truncated_and_retries_are_bounded() {
    let dir = Scratch::new();
    let next = AtomicU64::new(0);
    let mut occupied = Vec::new();
    for _ in 0..TEMP_ATTEMPTS {
        let (path, mut file) = temporary(&dir.0, OsStr::new("target.oyrsave"), &next).unwrap();
        file.write_all(b"keep occupied candidate").unwrap();
        occupied.push(path);
    }
    next.store(0, Ordering::Relaxed);
    assert_eq!(
        temporary(&dir.0, OsStr::new("target.oyrsave"), &next)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(next.load(Ordering::Relaxed), TEMP_ATTEMPTS as u64);
    for path in &occupied {
        assert_eq!(std::fs::read(path).unwrap(), b"keep occupied candidate");
    }
    // Starting at a collision skips occupied names and creates a new sibling.
    next.store(TEMP_ATTEMPTS as u64 - 1, Ordering::Relaxed);
    let (created, _) = temporary(&dir.0, OsStr::new("target.oyrsave"), &next).unwrap();
    assert!(!occupied.contains(&created));
    assert!(created.file_name().unwrap().len() < 64);
    assert_eq!(
        std::fs::read_dir(&dir.0).unwrap().count(),
        TEMP_ATTEMPTS + 1
    );
    println!("Occupied candidates remain intact, collisions retry, and exhaustion returns after 32 attempts.");
}

#[cfg(unix)]
#[test]
fn occupied_symlink_candidates_are_not_followed() {
    let dir = Scratch::new();
    let protected = dir.0.join("protected.oyrsave");
    std::fs::write(&protected, b"protected save").unwrap();
    let next = AtomicU64::new(0);
    let (occupied, file) = temporary(&dir.0, OsStr::new("target.oyrsave"), &next).unwrap();
    drop(file);
    std::fs::remove_file(&occupied).unwrap();
    std::os::unix::fs::symlink(&protected, &occupied).unwrap();
    next.store(0, Ordering::Relaxed);
    let (created, _) = temporary(&dir.0, OsStr::new("target.oyrsave"), &next).unwrap();
    assert_ne!(created, occupied);
    assert!(std::fs::symlink_metadata(occupied).unwrap().is_symlink());
    assert_eq!(std::fs::read(protected).unwrap(), b"protected save");
    println!("Temporary symlink collision is skipped without modifying its target.");
}

#[test]
fn rename_failure_removes_only_the_owned_temporary_file() {
    let dir = Scratch::new();
    let target = dir.0.join("directory.oyrsave");
    std::fs::create_dir(&target).unwrap();
    let marker = target.join("keep");
    std::fs::write(&marker, b"keep destination").unwrap();
    let unrelated = dir.0.join(".unrelated.pending");
    std::fs::write(&unrelated, b"keep unrelated pending").unwrap();
    assert!(write(&target, b"new bytes", Publish::Replace)
        .unwrap_err()
        .starts_with("cannot save"));
    assert_eq!(std::fs::read(marker).unwrap(), b"keep destination");
    assert_eq!(std::fs::read(unrelated).unwrap(), b"keep unrelated pending");
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 2);
    println!("Failed replacement preserves destination/unrelated files and removes only its own temporary sibling.");
}

#[test]
fn concurrent_new_saves_publish_only_one_complete_file() {
    let dir = Scratch::new();
    let path = dir.0.join("Checkpoint.oyrsave");
    let barrier = std::sync::Barrier::new(2);
    let write_new = |bytes: &[u8]| {
        barrier.wait();
        write(&path, bytes, Publish::Create)
    };
    let first = b"first writer";
    let second = b"second writer";
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| write_new(first));
        let b = scope.spawn(|| write_new(second));
        (a.join().unwrap(), b.join().unwrap())
    });
    let (winner, error) = match (a, b) {
        (Ok(()), Err(error)) => (first.as_slice(), error),
        (Err(error), Ok(())) => (second.as_slice(), error),
        (a, b) => panic!("expected exactly one successful publication, got {a:?} and {b:?}"),
    };
    assert!(error.contains("already in use"));
    assert_eq!(std::fs::read(path).unwrap(), winner);
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    println!("One of two concurrent writers published its complete file. The other returned an error, and both temporary files were removed.");
}

#[test]
fn temporary_candidate_cannot_publish_the_destination_before_replacement() {
    let dir = Scratch::new();
    let next = AtomicU64::new(0);
    let (destination, file) = temporary(&dir.0, OsStr::new("target.oyrsave"), &next).unwrap();
    drop(file);
    std::fs::remove_file(&destination).unwrap();
    next.store(0, Ordering::Relaxed);
    let (created, _) = temporary(&dir.0, destination.file_name().unwrap(), &next).unwrap();
    assert_ne!(created, destination);
    assert!(!destination.exists());
    println!(
        "A destination matching the internal naming pattern remains absent until replacement."
    );
}
