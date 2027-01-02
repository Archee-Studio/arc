use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use arc_sys::fs::{Fs, FsError, MemFs, NativeFs, normalize_path};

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
    let start = std::sync::Arc::new(std::sync::Barrier::new(4));
    for worker in 1_u8..=4 {
        let start = start.clone();
        let mut clone = fs.clone();
        handles.push(std::thread::spawn(move || -> Result<(), FsError> {
            let payload = vec![worker; 256];
            start.wait();
            for _ in 0..8 {
                clone.write_atomic("shared/state.arc", &payload)?;
            }
            Ok(())
        }));
    }
    for handle in handles {
        let result = handle.join();
        assert!(matches!(result, Ok(Ok(()))), "{result:?}");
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
