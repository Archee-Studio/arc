#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const GEARBOX_RUNS: usize = 20;
const BATCH_SIZE: usize = 4;
const WATCHDOG: Duration = Duration::from_secs(60);

fn arc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_arc")
}

fn temp_dir(name: &str) -> Result<PathBuf, String> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("arc_deadlock")
        .join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|err| format!("clean {}: {err}", dir.display()))?;
    }
    fs::create_dir_all(&dir).map_err(|err| format!("mkdir {}: {err}", dir.display()))?;
    Ok(dir)
}

fn run_verify_with_watchdog(path: &str, extra: &[&str]) -> Result<(bool, String), String> {
    let mut child = Command::new(arc_bin())
        .arg("verify")
        .args(extra)
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("spawn arc verify {path}: {err}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|err| format!("collect output: {err}"))?;
                let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                let combined = if stderr.is_empty() {
                    stdout
                } else {
                    format!("{stdout}\n{stderr}")
                };
                return Ok((output.status.success(), combined));
            }
            Ok(None) => {
                if start.elapsed() >= WATCHDOG {
                    let _killed = child.kill();
                    let _waited = child.wait();
                    return Err(format!("arc verify {path} hung past {WATCHDOG:?} watchdog"));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(err) => return Err(format!("wait arc verify {path}: {err}")),
        }
    }
}

#[test]
fn gearbox_verify_never_deadlocks_across_twenty_parallel_runs() -> Result<(), String> {
    let gearbox = format!("{}/tests/parts/gearbox.arcl", env!("CARGO_MANIFEST_DIR"));
    let mut completed = 0usize;
    let started = Instant::now();
    while completed < GEARBOX_RUNS {
        let wave = (GEARBOX_RUNS - completed).min(BATCH_SIZE);
        let mut handles = Vec::with_capacity(wave);
        for run in 0..wave {
            let path = gearbox.clone();
            let id = completed + run + 1;
            handles.push(thread::spawn(move || {
                run_verify_with_watchdog(&path, &[])
                    .map_err(|err| format!("run {id}: {err}"))
                    .and_then(|(ok, out)| {
                        if ok {
                            Ok(())
                        } else {
                            Err(format!("run {id} failed:\n{out}"))
                        }
                    })
            }));
        }
        for handle in handles {
            handle
                .join()
                .map_err(|err| format!("worker thread panicked: {err:?}"))??;
        }
        completed += wave;
    }
    if completed != GEARBOX_RUNS {
        return Err(format!(
            "expected {GEARBOX_RUNS} runs, completed {completed}"
        ));
    }
    if started.elapsed() >= WATCHDOG * 10 {
        return Err(format!(
            "twenty runs took too long: {:?}",
            started.elapsed()
        ));
    }
    Ok(())
}

#[test]
fn headroom_surfaces_tightest_passing_check() -> Result<(), String> {
    let dir = temp_dir("headroom")?;
    let file = dir.join("margins.arcl");
    fs::write(
        &file,
        r#"arc 0.1.0

part sample {
  in wide = 150 mm
  in mid = 120 mm
  in tight = 102 mm
  body = block { length = 40 mm, width = 30 mm, height = 20 mm }
  check wide >= 100 mm
  check mid >= 100 mm
  check tight >= 100 mm
}
"#,
    )
    .map_err(|err| format!("write {}: {err}", file.display()))?;
    let path = file.to_str().ok_or_else(|| "non-utf8 path".to_owned())?;
    for extra in [&[][..], &["--fast"][..]] {
        let (ok, out) = run_verify_with_watchdog(path, extra)?;
        if !ok {
            return Err(format!("expected pass for {extra:?}:\n{out}"));
        }
        let line = out
            .lines()
            .find(|line| line.starts_with("headroom:"))
            .ok_or_else(|| format!("missing headroom line for {extra:?}:\n{out}"))?;
        let tight_pos = line
            .find("tight (102 mm) >= 100 mm (+2%)")
            .ok_or_else(|| format!("missing tight check in: {line}"))?;
        let mid_pos = line
            .find("mid (120 mm) >= 100 mm (+20%)")
            .ok_or_else(|| format!("missing mid check in: {line}"))?;
        let wide_pos = line
            .find("wide (150 mm) >= 100 mm (+50%)")
            .ok_or_else(|| format!("missing wide check in: {line}"))?;
        if !(tight_pos < mid_pos && mid_pos < wide_pos) {
            return Err(format!("wrong order: {line}"));
        }
    }
    Ok(())
}

#[test]
fn dead_check_note_flags_constant_or_skipped_checks() -> Result<(), String> {
    let dir = temp_dir("dead_check")?;
    let constant = dir.join("constant.arcl");
    fs::write(
        &constant,
        r#"arc 0.1.0

part const_demo {
  body = block { length = 20 mm, width = 20 mm, height = 10 mm }
  check 5 >= 5
}
"#,
    )
    .map_err(|err| format!("write {}: {err}", constant.display()))?;
    let const_path = constant
        .to_str()
        .ok_or_else(|| "non-utf8 path".to_owned())?;
    let (ok, out) = run_verify_with_watchdog(const_path, &[])?;
    if !ok {
        return Err(format!("constant check should remain passing:\n{out}"));
    }
    if !(out.contains("note:") && out.contains("dead check `5 >= 5`")) {
        return Err(format!(
            "expected dead check note for constant comparison:\n{out}"
        ));
    }
    let (ok_json, json_out) = run_verify_with_watchdog(const_path, &["--json"])?;
    if !ok_json {
        return Err(format!("constant check json should pass:\n{json_out}"));
    }
    let parsed: serde_json::Value =
        serde_json::from_str(&json_out).map_err(|err| format!("parse json: {err}\n{json_out}"))?;
    if parsed.get("pass") != Some(&serde_json::Value::Bool(true)) {
        return Err(format!("expected pass=true in JSON:\n{json_out}"));
    }
    let notes_has_dead = parsed
        .get("notes")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|notes| {
            notes.iter().any(|n| {
                n.get("message")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|m| m.contains("dead check"))
            })
        });
    if !notes_has_dead {
        return Err(format!("expected dead check note in JSON:\n{json_out}"));
    }

    let skipped = dir.join("skipped.arcl");
    fs::write(
        &skipped,
        r#"arc 0.1.0

part main {
  body = block { length = 20 mm, width = 20 mm, height = 10 mm }
}

part unused {
  in gap = 10 mm
  body = block { length = 10 mm, width = 10 mm, height = 10 mm }
  check gap > 1 mm
}
"#,
    )
    .map_err(|err| format!("write {}: {err}", skipped.display()))?;
    let skipped_path = skipped.to_str().ok_or_else(|| "non-utf8 path".to_owned())?;
    let (ok_skip, out_skip) = run_verify_with_watchdog(skipped_path, &["--part", "main"])?;
    if !ok_skip {
        return Err(format!(
            "skipped check design should remain passing:\n{out_skip}"
        ));
    }
    if !(out_skip.contains("note:") && out_skip.contains("0 were evaluated")) {
        return Err(format!("expected skipped check note:\n{out_skip}"));
    }
    Ok(())
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|err| format!("read_dir {}: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("dir entry {}: {err}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn get_or_init_spans(source: &str) -> Vec<(usize, &str)> {
    let needle = ".get_or_init(";
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = source.get(from..).and_then(|rest| rest.find(needle)) {
        let call_start = from + rel;
        let arg_start = call_start + needle.len();
        let bytes = source.as_bytes();
        let mut depth = 1_usize;
        let mut i = arg_start;
        let mut in_str = false;
        let mut esc = false;
        while i < bytes.len() && depth > 0 {
            let b = bytes[i];
            if in_str {
                if esc {
                    esc = false;
                } else if b == b'\\' {
                    esc = true;
                } else if b == b'"' {
                    in_str = false;
                }
            } else {
                match b {
                    b'"' => in_str = true,
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
            }
            i += 1;
        }
        let end = if depth == 0 {
            i.saturating_sub(1)
        } else {
            bytes.len()
        };
        let line = source[..call_start].bytes().filter(|&b| b == b'\n').count() + 1;
        if let Some(body) = source.get(arg_start..end) {
            out.push((line, body));
        }
        from = arg_start;
    }
    out
}

fn forbidden_tokens(rel: &str, body: &str) -> Vec<&'static str> {
    let mut hits = Vec::new();
    for token in ["pool::", "rayon", "par_iter", "compose("] {
        if rel == "pool.rs" && token == "rayon" {
            let allowed = body.contains("ThreadPoolBuilder::new()")
                && body.contains("build_global()")
                && !body.contains("rayon::join")
                && !body.contains("rayon::scope");
            if allowed {
                continue;
            }
        }
        if body.contains(token) {
            hits.push(token);
        }
    }
    hits
}

#[test]
fn no_get_or_init_calls_pool_or_compose() -> Result<(), String> {
    for sample in [
        "CELL.get_or_init(|| crate::pool::join(|| 1, || 2))",
        "CELL.get_or_init(|| rayon::join(|| 1, || 2))",
        "CELL.get_or_init(|| xs.par_iter().count())",
        "CELL.get_or_init(|| compose(design, bodies, &f))",
    ] {
        let spans = get_or_init_spans(sample);
        let (_, body) = spans
            .first()
            .copied()
            .ok_or_else(|| format!("scanner missed sample: {sample}"))?;
        if forbidden_tokens("sample.rs", body).is_empty() {
            return Err(format!("scanner failed to flag sample: {sample}"));
        }
    }
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_root, &mut files)?;
    files.sort();
    let mut violations = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&src_root)
            .map_err(|err| format!("strip_prefix {}: {err}", path.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let text =
            fs::read_to_string(&path).map_err(|err| format!("read {}: {err}", path.display()))?;
        for (line, body) in get_or_init_spans(&text) {
            let bad = forbidden_tokens(&rel, body);
            if !bad.is_empty() {
                violations.push(format!("{rel}:{line} calls {}", bad.join(", ")));
            }
        }
    }
    if !violations.is_empty() {
        return Err(format!(
            "forbidden OnceLock::get_or_init calls found:\n{}",
            violations.join("\n")
        ));
    }
    Ok(())
}

fn run_arc_with_watchdog(
    args: &[&str],
    threads: &str,
    watchdog: Duration,
) -> Result<String, String> {
    let mut child = Command::new(arc_bin())
        .env("RAYON_NUM_THREADS", threads)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("spawn arc {:?}: {err}", args))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|err| format!("collect output: {err}"))?;
                let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                if output.status.success() {
                    return Ok(stdout);
                }
                return Err(format!("arc {:?} failed:\n{stdout}\n{stderr}", args));
            }
            Ok(None) => {
                if start.elapsed() >= watchdog {
                    let _killed = child.kill();
                    let _waited = child.wait();
                    return Err(format!("arc {:?} hung past {watchdog:?}", args));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(err) => return Err(format!("wait arc {:?}: {err}", args)),
        }
    }
}

#[test]
fn concurrent_whole_rank_search_never_deadlock_on_two_threads() -> Result<(), String> {
    use std::sync::{Arc, Barrier, mpsc};

    let pool = Arc::new(
        rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .map_err(|err| format!("build pool: {err}"))?,
    );
    let barrier = Arc::new(Barrier::new(8));
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut workers = Vec::with_capacity(8);
        for _ in 0..8 {
            let pool = Arc::clone(&pool);
            let barrier = Arc::clone(&barrier);
            workers.push(thread::spawn(move || {
                barrier.wait();
                pool.install(|| !arc::entries().is_empty())
            }));
        }
        let ok = workers
            .into_iter()
            .all(|worker| matches!(worker.join(), Ok(true)));
        let _sent = tx.send(ok);
    });
    match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(true) => {}
        Ok(false) => return Err("arc::entries worker failed or returned empty".to_owned()),
        Err(err) => return Err(format!("arc::entries deadlocked on 2-thread pool: {err}")),
    }

    let gearbox = format!("{}/tests/parts/gearbox.arcl", env!("CARGO_MANIFEST_DIR"));
    let start_gate = Arc::new(Barrier::new(6));
    let jobs: Vec<Vec<String>> = vec![
        vec!["search".into(), "key = { d".into()],
        vec!["search".into(), "gear tooth".into()],
        vec!["verify".into(), gearbox.clone()],
        vec!["search".into(), "shaft bearing".into()],
        vec!["verify".into(), gearbox],
        vec!["search".into(), "cad = { views".into()],
    ];
    let mut handles = Vec::with_capacity(jobs.len());
    for job in jobs {
        let gate = Arc::clone(&start_gate);
        handles.push(thread::spawn(move || {
            let refs: Vec<&str> = job.iter().map(String::as_str).collect();
            gate.wait();
            run_arc_with_watchdog(&refs, "2", Duration::from_secs(30))
        }));
    }
    for handle in handles {
        let out = handle
            .join()
            .map_err(|err| format!("worker thread panicked: {err:?}"))??;
        if out.is_empty() {
            return Err("expected non-empty output from concurrent arc call".to_owned());
        }
    }
    Ok(())
}
