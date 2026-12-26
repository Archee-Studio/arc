use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{LOCK_FILE, LockDrift, Lockfile, MANIFEST_FILE, Manifest, hash_dir_sha256};
use crate::library::Library;

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "arc_manifest_{label}_{}_{}",
            std::process::id(),
            id
        ));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

#[test]
fn parses_inline_version_and_subtable_dependencies() {
    let text = r#"
[project]
name = "reducer"
edition = "0.2.0"

[dependencies]
my_lib = { path = "../lib" }
fasteners = { path = "./vendor/fast", version = "0.2.0" }
std_bolts = "1.0.0"

[dependencies.bearings]
path = "../bearings"
version = "0.1.0"
"#;
    let manifest = Manifest::parse(text).unwrap();
    assert_eq!(manifest.dependencies.len(), 4);
    assert_eq!(
        manifest.dependencies["my_lib"].path.as_deref(),
        Some("../lib")
    );
    assert_eq!(manifest.dependencies["my_lib"].version, None);
    assert_eq!(
        manifest.dependencies["fasteners"].version.as_deref(),
        Some("0.2.0")
    );
    assert_eq!(manifest.dependencies["std_bolts"].path, None);
    assert_eq!(
        manifest.dependencies["std_bolts"].version.as_deref(),
        Some("1.0.0")
    );
    assert_eq!(
        manifest.dependencies["bearings"].path.as_deref(),
        Some("../bearings")
    );
}

#[test]
fn rejects_invalid_manifest_entries() {
    for bad in [
        "[dependencies]\nmy_lib = {}\n",
        "[dependencies]\nmy_lib = { unknown = \"x\" }\n",
        "[dependencies]\nbad/name = \"1.0.0\"\n",
        "[dependencies]\nmy_lib = \"\"\n",
        "[dependencies]\na = \"1.0.0\"\na = \"2.0.0\"\n",
    ] {
        assert!(Manifest::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn resolves_use_paths_and_blocks_traversal() {
    let tmp = TempDir::new("resolve");
    let proj = tmp.0.join("proj");
    let lib = tmp.0.join("lib");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("gear.arcl"), "arc 0.1.0\npart spur {}\n").unwrap();
    std::fs::write(lib.join("lib.arcl"), "arc 0.1.0\npart entry {}\n").unwrap();

    let manifest = Manifest::parse("[dependencies]\nmy_lib = { path = \"../lib\" }\n").unwrap();
    assert_eq!(
        manifest.resolve_use(&proj, "my_lib/gear"),
        Some(lib.join("gear.arcl"))
    );
    assert_eq!(
        manifest.resolve_use(&proj, "my_lib"),
        Some(lib.join("lib.arcl"))
    );
    assert_eq!(manifest.resolve_use(&proj, "my_lib/../escape"), None);
    assert_eq!(manifest.resolve_use(&proj, "unknown/gear"), None);
}

#[test]
fn lockfile_hashes_deterministically_and_detects_drift() {
    let tmp = TempDir::new("lock");
    let proj = tmp.0.join("proj");
    let lib = tmp.0.join("lib");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::create_dir_all(lib.join(".git")).unwrap();
    std::fs::write(lib.join("b.arcl"), "arc 0.1.0\npart b {}\n").unwrap();
    std::fs::write(lib.join("a.arcl"), "arc 0.1.0\npart a {}\n").unwrap();
    std::fs::write(lib.join(".git/ignored.arcl"), "ignored").unwrap();

    let manifest = Manifest::parse("[dependencies]\nmy_lib = { path = \"../lib\" }\n").unwrap();
    let lock = Lockfile::compute(&manifest, &proj).unwrap();
    let rendered = lock.render_toml();
    let reparsed = Lockfile::parse(&rendered).unwrap();
    assert_eq!(lock, reparsed);
    assert_eq!(lock.verify(&manifest, &proj).unwrap(), vec![]);
    assert_eq!(
        hash_dir_sha256(&lib).unwrap(),
        lock.dependencies["my_lib"].sha256
    );

    std::fs::write(lib.join("a.arcl"), "arc 0.1.0\npart a { in x = 1 mm }\n").unwrap();
    let drifts = lock.verify(&manifest, &proj).unwrap();
    assert_eq!(drifts.len(), 1);
    assert!(matches!(&drifts[0], LockDrift::HashMismatch { name, .. } if name == "my_lib"));
    assert!(lock.verify_strict(&manifest, &proj).is_err());

    let expanded = Manifest::parse(
        "[dependencies]\nmy_lib = { path = \"../lib\" }\nother = { path = \"../lib\" }\n",
    )
    .unwrap();
    let drifts = lock.verify(&expanded, &proj).unwrap();
    assert!(
        drifts
            .iter()
            .any(|d| matches!(d, LockDrift::MissingLock { name } if name == "other"))
    );
}

#[test]
fn library_load_with_manifest_resolves_and_enforces_lock() {
    let tmp = TempDir::new("lib_manifest");
    let proj = tmp.0.join("proj");
    let lib = tmp.0.join("lib");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    let manifest_text = "[dependencies]\nmy_lib = { path = \"../lib\" }\n";
    std::fs::write(proj.join(MANIFEST_FILE), manifest_text).unwrap();
    std::fs::write(
        lib.join("gear.arcl"),
        "arc 0.1.0\nexport part spur { in z = 20 }\npart _internal {}\n",
    )
    .unwrap();
    let main_text = "arc 0.1.0\nuse my_lib/gear\npart main { g = spur { z = 12 } }\n";
    std::fs::write(proj.join("main.arcl"), main_text).unwrap();

    let manifest = Manifest::parse(manifest_text).unwrap();
    let lock = Lockfile::compute(&manifest, &proj).unwrap();
    std::fs::write(proj.join(LOCK_FILE), lock.render_toml()).unwrap();

    let main_path = proj.join("main.arcl").to_string_lossy().into_owned();
    let loaded =
        Library::load_with_manifest(&main_path, &proj, &|p| std::fs::read_to_string(p).ok())
            .unwrap();
    assert!(loaded.find(loaded.root(), "spur").is_some());
    assert!(loaded.find(loaded.root(), "_internal").is_none());

    std::fs::write(
        lib.join("gear.arcl"),
        "arc 0.1.0\nexport part spur { in z = 99 }\n",
    )
    .unwrap();
    let err = Library::load_with_manifest(&main_path, &proj, &|p| std::fs::read_to_string(p).ok())
        .unwrap_err();
    assert!(err[0].message.contains("sha256 mismatch"), "{err:?}");
}
