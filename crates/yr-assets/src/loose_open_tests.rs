use super::{tests::mix, AssetFs};
use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct Install(PathBuf);
impl Install {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "openyr-loose-open-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.0.join(name), bytes).unwrap();
    }
    fn second_case(&self, name: &str, bytes: &[u8]) -> bool {
        use std::io::Write;
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.0.join(name))
        {
            Ok(mut file) => {
                file.write_all(bytes).unwrap();
                true
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
            Err(e) => panic!("create case variant: {e}"),
        }
    }
}
impl Drop for Install {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn loose_open_rejects_ambiguous_case_names_in_either_creation_order_without_writes() {
    for names in [
        ["RULESMD.INI", "rulesmd.ini"],
        ["rulesmd.ini", "RULESMD.INI"],
    ] {
        let dir = Install::new();
        dir.write(names[0], b"[General]\nvalue=first\n");
        if !dir.second_case(names[1], b"[General]\nvalue=second\n") {
            println!(
                "Case-insensitive filesystem cannot create both names; collision fixture skipped."
            );
            return;
        }
        for _ in 0..3 {
            let error = match AssetFs::open(&dir.0) {
                Ok(_) => panic!("ambiguous loose files must not silently select one"),
                Err(error) => error,
            };
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(error.to_string().contains("RULESMD.INI"));
            assert_eq!(
                fs::read(dir.0.join(names[0])).unwrap(),
                b"[General]\nvalue=first\n"
            );
            assert_eq!(
                fs::read(dir.0.join(names[1])).unwrap(),
                b"[General]\nvalue=second\n"
            );
        }
    }
    println!("Both physical creation orders reject ambiguous rule names on repeated opens and preserve every original file byte.");
}

#[test]
fn loose_open_retains_unique_lookup_empty_file_and_directory_policies() {
    let dir = Install::new();
    dir.write("rUlEsMd.InI", b"[General]\nvalue=unique\n");
    dir.write("ignored.txt", b"");
    dir.second_case("RULESMD.INI", b"");
    fs::create_dir(dir.0.join("not-a-file.shp")).unwrap();
    {
        let assets = AssetFs::open(&dir.0).unwrap();
        assert_eq!(
            assets.read("RULESMD.INI"),
            Some(&b"[General]\nvalue=unique\n"[..])
        );
        assert_eq!(assets.read_loose("rulesmd.ini"), assets.read("RULESMD.INI"));
        assert!(assets.read("ignored.txt").is_none());
        assert!(assets.read("not-a-file.shp").is_none());
    }
    assert_eq!(
        fs::read(dir.0.join("rUlEsMd.InI")).unwrap(),
        b"[General]\nvalue=unique\n"
    );
    let ordered = AssetFs::from_files(vec![
        ("a.txt".into(), b"first".to_vec()),
        ("A.TXT".into(), b"second".to_vec()),
    ]);
    assert_eq!(ordered.read("a.txt"), Some(&b"second"[..]));
    println!("Unique mixed-case files retain exact loose/read bytes; empty files and directories stay ignored.");
}

#[cfg(unix)]
#[test]
fn loose_mapping_checks_the_opened_entry_and_preserves_fallback() {
    use super::map_nonempty_file;
    use std::os::unix::fs::symlink;

    let install = Install::new();
    install.write("source.shp", b"loose source");
    install.write("empty.shp", b"");
    install.write(
        "RA2MD.MIX",
        &mix(&[
            ("root-link.shp", b"root fallback"),
            ("pack-link.shp", b"pack fallback"),
        ]),
    );
    let pack = install.0.join("addons/fixture/assets");
    fs::create_dir_all(&pack).unwrap();
    fs::create_dir(install.0.join("directory.shp")).unwrap();
    fs::write(pack.join("pack-regular.shp"), b"regular pack asset").unwrap();
    symlink("source.shp", install.0.join("root-link.shp")).unwrap();
    symlink("pack-regular.shp", pack.join("pack-link.shp")).unwrap();

    for name in ["root-link.shp", "directory.shp", "empty.shp", "absent.shp"] {
        assert!(
            map_nonempty_file(&install.0.join(name)).unwrap().is_none(),
            "{name}"
        );
    }
    assert!(map_nonempty_file(&pack.join("pack-link.shp"))
        .unwrap()
        .is_none());
    let direct = map_nonempty_file(&install.0.join("source.shp"))
        .unwrap()
        .unwrap();
    assert_eq!(&direct[..], b"loose source");

    let assets = AssetFs::open(&install.0).unwrap();
    for (name, content) in [
        ("root-link.shp", b"root fallback".as_slice()),
        ("pack-link.shp", b"pack fallback".as_slice()),
        ("pack-regular.shp", b"regular pack asset".as_slice()),
    ] {
        assert_eq!(assets.read(name), Some(content));
    }
    assert_eq!(assets.locate("root-link.shp").unwrap().source, "RA2MD.MIX");
    assert_eq!(assets.locate("pack-link.shp").unwrap().source, "RA2MD.MIX");
    println!("Opened loose assets skip links, directories, empty files and vanished entries. Loose and add-on archive fallback retains the expected bytes.");
}

#[test]
fn addon_assets_resolve_by_pack_order_and_restore_the_base_on_removal() {
    let dir = Install::new();
    let first = dir.0.join("addons/01-first/assets");
    let last = dir.0.join("addons/02-last/assets");
    fs::create_dir_all(&last).unwrap();
    fs::create_dir_all(&first).unwrap();
    dir.write("loose.shp", b"base loose");
    dir.write(
        "RA2MD.MIX",
        &mix(&[("palette.pal", b"base archive"), ("other.shp", b"other")]),
    );
    fs::write(first.join("palette.PAL"), b"first pack").unwrap();
    fs::write(last.join("PALETTE.pal"), b"last pack").unwrap();
    fs::write(last.join("loose.shp"), b"pack shadowed by base loose").unwrap();
    fs::write(last.join("model.vxl"), b"original model bytes").unwrap();
    fs::write(last.join("model.hva"), b"original animation bytes").unwrap();
    fs::write(last.join("rules.ini"), b"[Fixture]\nValue=1\n").unwrap();
    fs::write(last.join("empty.shp"), b"").unwrap();
    fs::create_dir(last.join("nested.shp")).unwrap();

    {
        let assets = AssetFs::open(&dir.0).unwrap();
        assert_eq!(assets.read("Palette.Pal"), Some(&b"last pack"[..]));
        assert_eq!(assets.read_loose("PALETTE.PAL"), assets.read("Palette.Pal"));
        let location = assets.locate("palette.pal").unwrap();
        assert_eq!(location.source, "addons/02-last/assets");
        assert_eq!(location.size, b"last pack".len());
        assert_eq!(assets.read("loose.shp"), Some(&b"base loose"[..]));
        assert_eq!(assets.read("other.shp"), Some(&b"other"[..]));
        assert_eq!(assets.read("model.vxl"), Some(&b"original model bytes"[..]));
        assert_eq!(
            assets.read("model.hva"),
            Some(&b"original animation bytes"[..])
        );
        for name in ["rules.ini", "empty.shp", "nested.shp"] {
            assert!(assets.read(name).is_none(), "{name}");
        }
    }

    fs::remove_dir_all(&last).unwrap();
    {
        let assets = AssetFs::open(&dir.0).unwrap();
        assert_eq!(assets.read("palette.pal"), Some(&b"first pack"[..]));
        assert!(assets.read("model.vxl").is_none());
    }
    fs::remove_dir_all(&first).unwrap();
    let assets = AssetFs::open(&dir.0).unwrap();
    assert_eq!(assets.read("palette.pal"), Some(&b"base archive"[..]));
    assert_eq!(assets.locate("palette.pal").unwrap().source, "RA2MD.MIX");
    assert!(assets.read_loose("palette.pal").is_none());
    println!("Synthetic palette resolved from 02-last, then 01-first, then the base archive as packs were removed.");
}

#[test]
fn cancelled_addon_scans_keep_pack_and_patch_order_on_retry() {
    for (stage, padded_directory, stop_at) in [
        ("pack list", Some("addons"), 1),
        ("pack files", Some("addons/01-first"), 2),
        ("asset files", Some("addons/01-first/assets"), 2),
        ("INI patch", None, 2),
    ] {
        let dir = Install::new();
        dir.write("RULESMD.INI", b"[Fixture]\nValue=base\n");
        for (pack, value) in [("02-last", "last"), ("01-first", "first")] {
            let pack_path = format!("addons/{pack}");
            fs::create_dir_all(dir.0.join(&pack_path).join("assets")).unwrap();
            dir.write(&format!("{pack_path}/assets/PROBE.SHP"), value.as_bytes());
            let mut patch = format!("[Fixture]\nValue={value}\n");
            if pack == "01-first" && padded_directory.is_none() {
                patch.push_str(&"; authored padding\n".repeat(128));
            }
            dir.write(&format!("{pack_path}/rulesmd.ini"), patch.as_bytes());
        }
        if let Some(directory) = padded_directory {
            for entry in 0..64 {
                dir.write(&format!("{directory}/unused{entry:02}.txt"), b"unused");
            }
        }

        let calls = std::cell::Cell::new(0);
        let stop = || {
            calls.set(calls.get() + 1);
            calls.get() >= stop_at
        };
        let Err(error) = AssetFs::open_with_cancel(&dir.0, &stop) else {
            panic!("{stage} published a cancelled open");
        };
        assert_eq!(error.to_string(), super::ADDON_LOAD_CANCELLED, "{stage}");
        assert_eq!(calls.get(), stop_at);

        let assets = AssetFs::open(&dir.0).unwrap();
        assert_eq!(assets.read("PROBE.SHP"), Some(b"last".as_slice()));
        assert_eq!(
            assets.locate("PROBE.SHP").unwrap().source,
            "addons/02-last/assets"
        );
        let rules = assets.read_ini("RULESMD.INI").unwrap();
        assert_eq!(rules.section("Fixture").unwrap().get("Value"), Some("last"));
        println!("Cancelled the add-on {stage}. Retry kept asset and patch precedence.");
    }
}

#[test]
fn addon_scan_checks_cancellation_before_filtering_sorted_entries() {
    let dir = Install::new();
    fs::create_dir(dir.0.join("addons")).unwrap();
    dir.write("addons/readme.txt", b"authored notes");
    let Err(error) = AssetFs::open_with_cancel(&dir.0, &|| true) else {
        panic!("the sorted scan skipped cancellation for a non-pack entry");
    };
    assert_eq!(error.to_string(), super::ADDON_LOAD_CANCELLED);
}

#[test]
fn addon_assets_reject_case_collisions_within_a_pack() {
    let dir = Install::new();
    fs::create_dir_all(dir.0.join("addons/fixture/assets")).unwrap();
    dir.write("addons/fixture/assets/fixture.shp", b"lowercase");
    if !dir.second_case("addons/fixture/assets/FIXTURE.SHP", b"uppercase") {
        println!("Case-insensitive filesystem cannot create both asset names.");
        return;
    }
    let Err(error) = AssetFs::open(&dir.0) else {
        panic!("case collisions within a pack must be rejected");
    };
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("FIXTURE.SHP"));
    assert!(error.to_string().contains("addons/fixture/assets"));
}

#[test]
fn addon_ini_merges_patches_in_pack_order_and_preserves_base_reads() {
    let dir = Install::new();
    let base = b"[Fixture]\nStrength=100\nCost=750\n";
    dir.write("RULESMD.INI", base);
    dir.write(
        "RA2MD.MIX",
        &mix(&[("ARTMD.INI", b"[Fixture]\nVoxel=no\n")]),
    );
    let first = dir.0.join("addons/01-first");
    let last = dir.0.join("addons/02-last");
    fs::create_dir_all(&last).unwrap();
    fs::create_dir_all(&first).unwrap();
    dir.write("addons/01-first/rulesmd.ini", b"[Fixture]\nSTRENGTH=200\n");
    dir.write("addons/01-first/artmd.ini", b"[Fixture]\nVoxel=yes\n");
    dir.write("addons/02-last/RuLeSmD.iNi", b"[fixture]\nstrength=300\n");
    fs::create_dir(last.join("artmd.ini")).unwrap();

    for (strength, voxel, remove) in [
        ("300", "yes", Some(last)),
        ("200", "yes", Some(first)),
        ("100", "no", None),
    ] {
        let assets = AssetFs::open(&dir.0).unwrap();
        let rules = assets.read_ini("rulesmd.ini").unwrap();
        let art = assets.read_ini("artmd.ini").unwrap();
        assert_eq!(rules.value("Fixture", "Strength"), Some(strength));
        assert_eq!(rules.value("Fixture", "Cost"), Some("750"));
        assert_eq!(art.value("Fixture", "Voxel"), Some(voxel));
        assert_eq!(assets.read("RULESMD.INI"), Some(base.as_slice()));
        assert_eq!(assets.locate("ARTMD.INI").unwrap().source, "RA2MD.MIX");
        if let Some(pack) = remove {
            fs::remove_dir_all(pack).unwrap();
        }
    }
}

#[test]
fn addon_ini_merges_cancel_during_collection_and_base_layering() {
    use std::fmt::Write as _;

    let dir = Install::new();
    fs::create_dir_all(dir.0.join("addons/authored")).unwrap();
    dir.write("RULESMD.INI", b"[Fixture]\nValue=base\n");
    let mut patch = "[Fixture]\nValue=first\n".to_owned();
    for index in 0..128 {
        writeln!(&mut patch, "Key{index}={index}").unwrap();
    }
    patch.push_str("value=last\n");
    dir.write("addons/authored/rulesmd.ini", patch.as_bytes());

    let calls = std::cell::Cell::new(0);
    let stop_at = |limit| {
        calls.set(calls.get() + 1);
        calls.get() >= limit
    };
    // Skip the pack entry and both INI parse checkpoints.
    let Err(error) = AssetFs::open_with_cancel(&dir.0, &|| stop_at(4)) else {
        panic!("cancelled patch collection returned a filesystem");
    };
    assert_eq!(error.to_string(), super::ADDON_LOAD_CANCELLED);

    let fs = AssetFs::open(&dir.0).unwrap();
    calls.set(0);
    assert_eq!(
        fs.read_ini_with_cancel("RULESMD.INI", &|| stop_at(2))
            .unwrap_err(),
        yr_formats::ini::MERGE_CANCELLED
    );
    assert_eq!(
        fs.read_ini("RULESMD.INI")
            .unwrap()
            .value("Fixture", "Value"),
        Some("last")
    );
    assert_eq!(
        fs.read("RULESMD.INI"),
        Some(b"[Fixture]\nValue=base\n".as_slice())
    );
    println!(
        "Both add-on merge paths cancelled. Retry kept the last patch value and the base bytes."
    );
}

#[test]
fn addon_ini_rejects_case_collisions_within_a_pack() {
    let dir = Install::new();
    fs::create_dir_all(dir.0.join("addons/fixture")).unwrap();
    dir.write("addons/fixture/rulesmd.ini", b"[Fixture]\nStrength=100\n");
    if !dir.second_case("addons/fixture/RULESMD.INI", b"[Fixture]\nStrength=200\n") {
        println!("Case-insensitive filesystem cannot create both INI names.");
        return;
    }
    let Err(error) = AssetFs::open(&dir.0) else {
        panic!("case collisions within a pack must be rejected");
    };
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("RULESMD.INI"));
    assert!(error.to_string().contains("addons/fixture"));
}
