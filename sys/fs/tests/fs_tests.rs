use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use arc_sys_fs::{
    Fs, FsError, FsTrace, MemFs, NativeFs, OverlayFs, TRACE_DOMAIN, TraceEntry, TrackedFs,
    digest_trace, normalize_path,
};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn create(label: &str) -> Result<Self, FsError> {
        let pid = std::process::id();
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("arc-sys-fs-{label}-{pid}-{seq}"));
        let _removed = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).map_err(|err| FsError::io("create_temp", label, err))?;
        Ok(Self { path })
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn normalize_rejects_escape_and_null() {
    assert_eq!(normalize_path(""), Ok(String::new()));
    assert_eq!(normalize_path("./turbopump//seal.arc"), Ok("turbopump/seal.arc".to_owned()));
    assert_eq!(normalize_path("turbopump/sub/../seal.arc"), Ok("turbopump/seal.arc".to_owned()));
    assert!(matches!(normalize_path("../cryo_injector.arc"), Err(FsError::Escape { .. })));
    assert!(matches!(normalize_path("turbopump/../../etc/passwd"), Err(FsError::Escape { .. })));
    assert!(matches!(normalize_path("/abs/flight_pcb.arc"), Err(FsError::Escape { .. })));
    assert!(matches!(normalize_path("C:/flight_pcb.arc"), Err(FsError::Escape { .. })));
    assert!(matches!(normalize_path("./C:/flight_pcb.arc"), Err(FsError::Escape { .. })));
    assert!(matches!(normalize_path("a/../C:/flight_pcb.arc"), Err(FsError::Escape { .. })));
    assert!(matches!(normalize_path("turbopump\0seal.arc"), Err(FsError::InvalidPath { .. })));
}

#[test]
fn mem_fs_crud_and_sorted_listing() {
    let mut fs = MemFs::new();
    assert_eq!(fs.exists("turbopump/impeller.arc"), Ok(false));
    assert_eq!(fs.is_dir(""), Ok(true));
    assert_eq!(fs.list(""), Ok(Vec::<String>::new()));

    assert_eq!(fs.write_atomic("turbopump/seal.arc", b"inconel-718"), Ok(()));
    assert_eq!(fs.write_atomic("turbopump/impeller.arc", b"blade-12"), Ok(()));
    assert_eq!(fs.write_atomic("cryo_injector/pintle.arc", b"lox-main"), Ok(()));
    assert_eq!(fs.write_atomic("flight_pcb/driver.arc", b"28v-rail"), Ok(()));

    assert_eq!(fs.file_count(), 4);
    assert_eq!(fs.is_dir("turbopump"), Ok(true));
    assert_eq!(fs.is_dir("turbopump/seal.arc"), Ok(false));
    assert_eq!(fs.exists("turbopump/seal.arc"), Ok(true));
    assert_eq!(fs.read("turbopump/seal.arc"), Ok(b"inconel-718".to_vec()));

    assert_eq!(
        fs.list(""),
        Ok(vec![
            "cryo_injector".to_owned(),
            "flight_pcb".to_owned(),
            "turbopump".to_owned(),
        ])
    );
    assert_eq!(
        fs.list("turbopump"),
        Ok(vec!["impeller.arc".to_owned(), "seal.arc".to_owned()])
    );

    assert_eq!(fs.write_atomic("turbopump/seal.arc", b"inconel-718-rev2"), Ok(()));
    assert_eq!(fs.read("turbopump/seal.arc"), Ok(b"inconel-718-rev2".to_vec()));

    assert!(matches!(
        fs.write_atomic("turbopump/seal.arc/child.arc", b"x"),
        Err(FsError::NotDirectory { .. })
    ));
    assert!(matches!(
        fs.write_atomic("turbopump", b"x"),
        Err(FsError::IsDirectory { .. })
    ));
    assert!(matches!(
        fs.remove("turbopump"),
        Err(FsError::IsDirectory { .. })
    ));

    assert_eq!(fs.remove("turbopump/seal.arc"), Ok(()));
    assert_eq!(fs.exists("turbopump/seal.arc"), Ok(false));
    assert_eq!(fs.list("turbopump"), Ok(vec!["impeller.arc".to_owned()]));
    assert!(matches!(
        fs.read("turbopump/seal.arc"),
        Err(FsError::NotFound { .. })
    ));
}

#[test]
fn native_fs_scoped_and_atomic() {
    let root = match TempRoot::create("native") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let mut fs = match NativeFs::new(&root.path) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };

    assert!(matches!(
        fs.read("../outside.arc"),
        Err(FsError::Escape { .. })
    ));
    assert!(matches!(
        fs.write_atomic("turbopump/../../outside.arc", b"escape"),
        Err(FsError::Escape { .. })
    ));

    assert_eq!(fs.write_atomic("turbopump/seal.arc", b"v1"), Ok(()));
    assert_eq!(fs.write_atomic("turbopump/casing.arc", b"ti64"), Ok(()));
    assert_eq!(fs.write_atomic("cryo_injector/pintle.arc", b"ss316"), Ok(()));
    assert_eq!(fs.write_atomic("turbopump/seal.arc", b"v2"), Ok(()));

    assert_eq!(fs.exists("turbopump/seal.arc"), Ok(true));
    assert_eq!(fs.is_dir("turbopump"), Ok(true));
    assert_eq!(fs.is_dir("turbopump/seal.arc"), Ok(false));
    assert_eq!(fs.read("turbopump/seal.arc"), Ok(b"v2".to_vec()));
    assert_eq!(
        fs.list("turbopump"),
        Ok(vec!["casing.arc".to_owned(), "seal.arc".to_owned()])
    );
    assert_eq!(
        fs.list(""),
        Ok(vec!["cryo_injector".to_owned(), "turbopump".to_owned()])
    );

    assert_eq!(fs.remove("turbopump/casing.arc"), Ok(()));
    assert_eq!(fs.list("turbopump"), Ok(vec!["seal.arc".to_owned()]));
    assert!(matches!(
        fs.remove("turbopump/casing.arc"),
        Err(FsError::NotFound { .. })
    ));
}

#[cfg(unix)]
#[test]
fn native_fs_rejects_symlink_escape() {
    let root = match TempRoot::create("sym-root") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let outside = match TempRoot::create("sym-outside") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let secret = outside.path.join("secret.arc");
    assert!(fs::write(&secret, b"classified").is_ok());
    let link = root.path.join("escape_link.arc");
    assert!(std::os::unix::fs::symlink(&secret, &link).is_ok());

    let fs = match NativeFs::new(&root.path) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert!(matches!(
        fs.read("escape_link.arc"),
        Err(FsError::Escape { .. })
    ));
}

#[cfg(unix)]
#[test]
fn native_fs_rejects_dangling_symlink_escape() {
    let root = match TempRoot::create("dangling-root") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let outside = match TempRoot::create("dangling-outside") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let target = outside.path.join("missing");
    let link = root.path.join("dangling_link");
    assert!(std::os::unix::fs::symlink(&target, &link).is_ok());

    let mut fs = match NativeFs::new(&root.path) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert!(matches!(
        fs.write_atomic("dangling_link/sub/payload.arc", b"escape"),
        Err(FsError::Escape { .. })
    ));
    assert!(!target.exists());
}

#[test]
fn overlay_fs_upper_file_shadows_lower_directory() {
    let mut lower = MemFs::new();
    assert_eq!(lower.write_atomic("pkg/mod.arc", b"base"), Ok(()));
    let upper = MemFs::new();
    let mut overlay = OverlayFs::new(lower, upper);

    assert_eq!(overlay.is_dir("pkg"), Ok(true));
    assert_eq!(overlay.write_atomic("pkg", b"now-a-file"), Ok(()));
    assert_eq!(overlay.is_dir("pkg"), Ok(false));
    assert_eq!(overlay.read("pkg"), Ok(b"now-a-file".to_vec()));
    assert_eq!(overlay.exists("pkg/mod.arc"), Ok(false));
    assert_eq!(overlay.is_dir("pkg/mod.arc"), Ok(false));
    assert!(matches!(
        overlay.read("pkg/mod.arc"),
        Err(FsError::NotFound { .. })
    ));
    assert!(matches!(
        overlay.list("pkg/mod.arc"),
        Err(FsError::NotFound { .. })
    ));
    assert!(matches!(
        overlay.remove("pkg/mod.arc"),
        Err(FsError::NotFound { .. })
    ));
}

#[cfg(unix)]
#[test]
fn native_fs_rejects_relative_and_chained_symlink_escape() {
    let root = match TempRoot::create("rel-sym-root") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let outside = match TempRoot::create("rel-sym-outside") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let Some(outside_name) = outside.path.file_name() else {
        return;
    };
    let secret = outside.path.join("secret.arc");
    assert!(fs::write(&secret, b"outside").is_ok());

    let rel_target = PathBuf::from("..").join(outside_name).join("secret.arc");
    let hop_b = root.path.join("hop_b.arc");
    let hop_a = root.path.join("hop_a.arc");
    assert!(std::os::unix::fs::symlink(&rel_target, &hop_b).is_ok());
    assert!(std::os::unix::fs::symlink(&hop_b, &hop_a).is_ok());

    let fs = match NativeFs::new(&root.path) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert!(matches!(
        fs.read("hop_a.arc"),
        Err(FsError::Escape { .. })
    ));
    assert!(matches!(
        fs.read("hop_b.arc"),
        Err(FsError::Escape { .. })
    ));
}

#[test]
fn native_fs_write_atomic_concurrent_same_target() {
    let root = match TempRoot::create("concurrent") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let fs = match NativeFs::new(&root.path) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let mut handles = Vec::new();
    for worker in 1_u8..=4 {
        let mut clone = fs.clone();
        handles.push(std::thread::spawn(move || -> Result<(), FsError> {
            let payload = vec![worker; 256];
            for _ in 0..8 {
                clone.write_atomic("shared/state.arc", &payload)?;
            }
            Ok(())
        }));
    }
    for handle in handles {
        assert!(matches!(handle.join(), Ok(Ok(()))));
    }
    let data = match fs.read("shared/state.arc") {
        Ok(bytes) => bytes,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(data.len(), 256);
    if let Some(&tag) = data.first() {
        assert!((1..=4).contains(&tag));
        assert!(data.iter().all(|&b| b == tag));
    }
    assert_eq!(fs.list("shared"), Ok(vec!["state.arc".to_owned()]));
}

#[test]
fn overlay_fs_native_upper_file_shadows_lower_deep_dir() {
    let upper_root = match TempRoot::create("overlay-upper") {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let upper = match NativeFs::new(&upper_root.path) {
        Ok(v) => v,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let mut lower = MemFs::new();
    assert_eq!(lower.write_atomic("pkg/a/b.arc", b"base"), Ok(()));
    let mut overlay = OverlayFs::new(lower, upper);

    assert_eq!(overlay.write_atomic("pkg", b"file"), Ok(()));
    assert_eq!(overlay.exists("pkg/a/b.arc"), Ok(false));
    assert_eq!(overlay.is_dir("pkg/a/b.arc"), Ok(false));
    assert!(matches!(
        overlay.read("pkg/a/b.arc"),
        Err(FsError::NotFound { .. })
    ));
    assert!(matches!(
        overlay.list("pkg/a/b.arc"),
        Err(FsError::NotFound { .. })
    ));
    assert!(matches!(
        overlay.remove("pkg/a/b.arc"),
        Err(FsError::NotFound { .. })
    ));
}

#[test]
fn overlay_fs_recreating_dir_after_file_remove_stays_opaque() {
    let mut lower = MemFs::new();
    assert_eq!(lower.write_atomic("pkg/old.arc", b"old"), Ok(()));
    let upper = MemFs::new();
    let mut overlay = OverlayFs::new(lower, upper);

    assert_eq!(overlay.write_atomic("pkg", b"shadow-file"), Ok(()));
    assert_eq!(overlay.remove("pkg"), Ok(()));
    assert_eq!(overlay.exists("pkg"), Ok(false));
    assert_eq!(overlay.exists("pkg/old.arc"), Ok(false));

    assert_eq!(overlay.write_atomic("pkg/new.arc", b"new"), Ok(()));
    assert_eq!(overlay.is_dir("pkg"), Ok(true));
    assert_eq!(overlay.read("pkg/new.arc"), Ok(b"new".to_vec()));
    assert_eq!(overlay.exists("pkg/old.arc"), Ok(false));
    assert_eq!(overlay.list("pkg"), Ok(vec!["new.arc".to_owned()]));
}

#[test]
fn overlay_fs_layers_and_whiteouts() {
    let mut lower = MemFs::new();
    assert_eq!(lower.write_atomic("turbopump/rotor.arc", b"base-rotor"), Ok(()));
    assert_eq!(lower.write_atomic("turbopump/seal.arc", b"base-seal"), Ok(()));
    assert_eq!(lower.write_atomic("cryo_injector/pintle.arc", b"base-pintle"), Ok(()));

    let upper = MemFs::new();
    let mut overlay = OverlayFs::new(lower, upper);

    assert_eq!(overlay.read("turbopump/rotor.arc"), Ok(b"base-rotor".to_vec()));
    assert_eq!(overlay.write_atomic("turbopump/rotor.arc", b"upper-rotor"), Ok(()));
    assert_eq!(overlay.write_atomic("flight_pcb/power.arc", b"upper-power"), Ok(()));
    assert_eq!(overlay.read("turbopump/rotor.arc"), Ok(b"upper-rotor".to_vec()));

    assert_eq!(
        overlay.list(""),
        Ok(vec![
            "cryo_injector".to_owned(),
            "flight_pcb".to_owned(),
            "turbopump".to_owned(),
        ])
    );

    assert_eq!(overlay.remove("turbopump/seal.arc"), Ok(()));
    assert_eq!(overlay.exists("turbopump/seal.arc"), Ok(false));
    assert!(matches!(
        overlay.read("turbopump/seal.arc"),
        Err(FsError::NotFound { .. })
    ));
    assert_eq!(overlay.list("turbopump"), Ok(vec!["rotor.arc".to_owned()]));

    assert_eq!(overlay.write_atomic("turbopump/seal.arc", b"recreated-seal"), Ok(()));
    assert_eq!(overlay.exists("turbopump/seal.arc"), Ok(true));
    assert_eq!(overlay.read("turbopump/seal.arc"), Ok(b"recreated-seal".to_vec()));

    assert_eq!(overlay.lower().read("turbopump/rotor.arc"), Ok(b"base-rotor".to_vec()));
    assert_eq!(overlay.lower().read("turbopump/seal.arc"), Ok(b"base-seal".to_vec()));
}

#[test]
fn tracked_fs_records_absence_and_hashes_deterministically() {
    let mut base = MemFs::new();
    assert_eq!(base.write_atomic("turbopump/impeller.arc", b"blade-rev1"), Ok(()));
    assert_eq!(base.write_atomic("flight_pcb/board.arc", b"6layer"), Ok(()));

    let tracked = TrackedFs::new(base.clone());
    assert_eq!(tracked.exists("cryo_injector/missing.arc"), Ok(false));
    assert!(matches!(
        tracked.read("cryo_injector/missing.arc"),
        Err(FsError::NotFound { .. })
    ));
    assert_eq!(tracked.read("turbopump/impeller.arc"), Ok(b"blade-rev1".to_vec()));
    assert!(matches!(
        tracked.list("cryo_injector"),
        Err(FsError::NotFound { .. })
    ));
    assert_eq!(
        tracked.list(""),
        Ok(vec!["flight_pcb".to_owned(), "turbopump".to_owned()])
    );

    assert_eq!(tracked.trace_count(), Ok(5));
    assert_eq!(FsTrace::trace_count(&tracked), Ok(5));
    assert_eq!(FsTrace::trace_digest(&tracked), tracked.digest());

    let trace = match tracked.trace() {
        Ok(t) => t,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(trace.len(), 5);
    assert!(matches!(
        trace.first(),
        Some(TraceEntry::Exists { path, present: false }) if path == "cryo_injector/missing.arc"
    ));
    assert!(matches!(
        trace.get(1),
        Some(TraceEntry::Read { path, content_digest: None }) if path == "cryo_injector/missing.arc"
    ));
    assert!(matches!(
        trace.get(3),
        Some(TraceEntry::List { dir, entries: None }) if dir == "cryo_injector"
    ));

    let digest_a = tracked.digest();
    let digest_direct = Ok(digest_trace(&trace));
    assert_eq!(digest_a, digest_direct);
    assert_eq!(TRACE_DOMAIN, "arc.sys.fs.trace.0.1.0");

    let mut modified = base;
    assert_eq!(modified.write_atomic("turbopump/impeller.arc", b"blade-rev2"), Ok(()));
    let tracked_b = TrackedFs::new(modified);
    assert_eq!(tracked_b.exists("cryo_injector/missing.arc"), Ok(false));
    assert!(tracked_b.read("cryo_injector/missing.arc").is_err());
    assert_eq!(tracked_b.read("turbopump/impeller.arc"), Ok(b"blade-rev2".to_vec()));
    assert!(tracked_b.list("cryo_injector").is_err());
    assert!(tracked_b.list("").is_ok());

    assert_ne!(digest_a, tracked_b.digest());

    let framed_one = vec![
        TraceEntry::Exists {
            path: "ab".to_owned(),
            present: true,
        },
        TraceEntry::Exists {
            path: "c".to_owned(),
            present: true,
        },
    ];
    let framed_two = vec![
        TraceEntry::Exists {
            path: "a".to_owned(),
            present: true,
        },
        TraceEntry::Exists {
            path: "bc".to_owned(),
            present: true,
        },
    ];
    assert_ne!(digest_trace(&framed_one), digest_trace(&framed_two));
}
