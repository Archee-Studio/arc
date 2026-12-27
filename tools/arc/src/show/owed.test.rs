use std::ffi::OsStr;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use super::keep_in;

fn temp_root(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("arc_whole_{label}_{}_{nanos}", std::process::id()));
    let _made = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn keep_in_writes_under_workspace_scratch_arc_and_returns_relative_path() {
    for marker in ["design", "scratch", "Arc.toml"] {
        let root = temp_root(marker);
        if marker == "Arc.toml" {
            std::fs::write(root.join(marker), "").expect("write marker");
        } else {
            std::fs::create_dir_all(root.join(marker)).expect("mkdir marker");
        }
        let rel = keep_in("owed payload", "owed", &root, None).expect("kept");
        assert!(rel.starts_with("scratch/arc/owed-"), "{marker}: {rel}");
        assert!(rel.ends_with(".txt"), "{marker}: {rel}");
        let stored = std::fs::read_to_string(root.join(&rel)).expect("read kept");
        assert_eq!(stored, "owed payload");
        let _removed = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn keep_in_respects_env_scratch_override_and_falls_back_to_temp_dir() {
    let root = temp_root("env");
    let custom = root.join("custom_scratch");
    let shown = keep_in("env payload", "owed", &root, Some(custom.as_os_str())).expect("kept");
    assert!(
        shown
            .replace('\\', "/")
            .contains("custom_scratch/arc/owed-"),
        "{shown}"
    );
    assert_eq!(
        std::fs::read_to_string(&shown).expect("read custom"),
        "env payload"
    );
    let bare = temp_root("bare");
    let fallback = keep_in("bare payload", "owed", &bare, Some(OsStr::new(""))).expect("kept");
    let expected_prefix = std::env::temp_dir().join("arc");
    assert!(
        fallback.starts_with(&expected_prefix.display().to_string()),
        "{fallback}"
    );
    let _rm_fallback = std::fs::remove_file(&fallback);
    let _rm_root = std::fs::remove_dir_all(&root);
    let _rm_bare = std::fs::remove_dir_all(&bare);
}

#[test]
fn gaps_never_deadlock_on_two_thread_rayon_pool() -> Result<(), String> {
    use std::sync::{Arc, Barrier, mpsc};
    use std::time::Duration;

    let text = "arc 0.1.0\n\npart box_demo {\n  cad = { views = [\"front\"] }\n  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n}\n";
    let root = temp_root("gaps");
    let file = root.join("box_demo.arcl");
    std::fs::write(&file, text).map_err(|err| format!("write fixture: {err}"))?;
    let (design, bodies) = crate::folder::find::build(file.to_str().ok_or("utf8")?, None)?;
    let _rm = std::fs::remove_dir_all(&root);
    let design = Arc::new(design);
    let bodies = Arc::new(bodies);
    let pool = Arc::new(
        rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .map_err(|err| format!("build pool: {err}"))?,
    );
    let barrier = Arc::new(Barrier::new(8));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut workers = Vec::with_capacity(8);
        for _ in 0..8 {
            let pool = Arc::clone(&pool);
            let design = Arc::clone(&design);
            let bodies = Arc::clone(&bodies);
            let barrier = Arc::clone(&barrier);
            workers.push(std::thread::spawn(move || {
                barrier.wait();
                pool.install(|| {
                    let sheets = super::gaps(&design, &bodies);
                    !sheets.is_empty()
                })
            }));
        }
        let ok = workers
            .into_iter()
            .all(|worker| matches!(worker.join(), Ok(true)));
        let _sent = tx.send(ok);
    });
    match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(true) => Ok(()),
        Ok(false) => Err("gaps worker failed or returned empty sheets".to_owned()),
        Err(err) => Err(format!("gaps deadlocked or timed out: {err}")),
    }
}

#[test]
fn note_compacts_long_cad_hints_list_to_top_three() {
    let raw = "`drive.cad.veiw` was ignored; a drawing knows views, view, scale, sheet, turn, hidden, hatch, open, opens, marks, dims, notes, tables, title, parts, standard, language, style, numbers, centres, sections, details, aux, short, layer, limits, general, roughness, thread, lines, projection, frame, whole, shafts, requirements, medium, oil";
    let gap = super::note(raw);
    assert_eq!(gap.what, "`drive.cad.veiw` was ignored");
    assert!(gap.fix.contains("`views`"), "{}", gap.fix);
    assert!(gap.fix.contains("arc --skill sheet"), "{}", gap.fix);
    assert!(!gap.fix.contains("requirements"), "{}", gap.fix);
    assert!(gap.fix.matches('`').count() <= 8, "{}", gap.fix);
}
