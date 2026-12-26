use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use arc::{
    FsStore, LOCK_FILE, LoadedProject, Lockfile, MANIFEST_FILE, Manifest, MemoryStore,
    OverlayStore, ProjectError, SolveMode, SourceStore,
};
use tempfile::TempDir;

fn arc_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_arc"))
}

fn write_file(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn v01_helper() -> &'static str {
    "arc 0.1.0\n\npart spacer {\n  in d = 30 mm\n  in h = 8 mm\n  body = cylinder { d = d, length = h }\n}\n"
}

fn v02_main(width_mm: u32) -> String {
    format!(
        "arc 0.2.0\n\nuse ../lib/spacer\n\npart press {{\n  in span = {width_mm} mm\n  in thick = 10 mm\n  plate = block {{ length = span, width = span, height = thick }}\n  pad = spacer {{ d = 30 mm, h = 8 mm }}\n  join pad on plate.top {{ centred = true }}\n  check span > pad.d, \"plate must exceed spacer\"\n}}\n"
    )
}

fn manifest_toml() -> &'static str {
    "[project]\nname = \"press\"\nedition = \"0.2.0\"\nentry = \"design/main.arcl\"\n\n[standard]\nprofile = \"ISO\"\n\n[[packs]]\nname = \"shop\"\nsource = \"std/shop.arql\"\n\n[[packs]]\nname = \"local\"\nsource = \"rules/local.arql\"\n"
}

fn local_rules() -> &'static str {
    "arc 0.2.0\n\nrule span_margin {\n  for p in press\n  check p.span >= 50 mm\n  say \"leave margin around spacer\"\n}\n"
}

fn spec_arql(min_span_mm: u32) -> String {
    format!(
        "arc 0.1.0\n\nrule min_span {{\n  for p in press\n  check p.span >= {min_span_mm} mm\n  say \"span meets envelope\"\n}}\n\nneed N1 {{\n  must = \"meets minimum span\"\n  given_by = \"person\"\n  verified_by = \"rule\"\n  rule = \"min_span\"\n}}\n\nneed N2 {{\n  must = \"fits inside fixture\"\n  given_by = \"assumed\"\n  verified_by = \"analysis\"\n  check = \"span <= 120 mm\"\n}}\n\nneed N3 {{\n  must = \"finish verified on shop trial\"\n  given_by = \"person\"\n  verified_by = \"test\"\n}}\n\nneed N4 {{\n  must = \"marking legible at bench distance\"\n  given_by = \"source: ISO 1101\"\n  verified_by = \"inspection\"\n}}\n"
    )
}

#[test]
fn single_file_load_without_manifest_matches_fs_and_memory() {
    let dir = TempDir::new().unwrap();
    let part = "arc 0.1.0\n\npart block_part {\n  in w = 40 mm\n  body = block { length = w, width = 30 mm, height = 10 mm }\n  check w >= 20 mm\n}\n";
    let sibling_rule =
        "arc 0.1.0\n\nrule unused {\n  for b in block_part\n  check b.w >= 99 mm\n}\n";
    write_file(dir.path(), "part.arcl", part);
    write_file(dir.path(), "sibling.arql", sibling_rule);
    let file_path = dir.path().join("part.arcl");

    let fs_proj = LoadedProject::load(&file_path, &[], &FsStore).unwrap();
    let mut mem = MemoryStore::new();
    mem.insert(&file_path, part);
    mem.insert(dir.path().join("sibling.arql"), sibling_rule);
    let mem_proj = LoadedProject::load(&file_path, &[], &mem).unwrap();

    for proj in [&fs_proj, &mem_proj] {
        assert!(proj.manifest.is_none());
        assert!(proj.lock.is_none());
        assert!(proj.standard.is_none());
        assert!(proj.rules.is_empty());
        assert_eq!(proj.files.len(), 1);
    }

    let key = file_path.to_str().unwrap();
    let (fs_light, fs_light_bodies) = fs_proj.solve(key, None, &[], SolveMode::Light).unwrap();
    let (mem_light, mem_light_bodies) = mem_proj.solve(key, None, &[], SolveMode::Light).unwrap();
    assert_eq!(fs_light.root.path, mem_light.root.path);
    assert!(fs_light_bodies.is_empty());
    assert!(mem_light_bodies.is_empty());

    let (fs_full, fs_bodies) = fs_proj.solve(key, None, &[], SolveMode::Full).unwrap();
    let (mem_full, mem_bodies) = mem_proj.solve(key, None, &[], SolveMode::Full).unwrap();
    assert_eq!(fs_full.checks.len(), mem_full.checks.len());
    assert_eq!(fs_bodies.len(), mem_bodies.len());
    assert!(!fs_bodies.is_empty());
}

#[test]
fn full_project_matches_across_fs_memory_overlay_and_cli() {
    let dir = TempDir::new().unwrap();
    let main_text = v02_main(70);
    let spec_text = spec_arql(60);
    write_file(dir.path(), MANIFEST_FILE, manifest_toml());
    write_file(dir.path(), "lib/spacer.arcl", v01_helper());
    write_file(dir.path(), "design/main.arcl", &main_text);
    write_file(dir.path(), "rules/local.arql", local_rules());
    write_file(dir.path(), "spec.arql", &spec_text);

    let manifest = Manifest::load(dir.path()).unwrap();
    let lock = Lockfile::compute(&manifest, dir.path()).unwrap();
    let lock_text = lock.render_toml();
    write_file(dir.path(), LOCK_FILE, &lock_text);

    let mut mem = MemoryStore::new();
    mem.insert(dir.path().join(MANIFEST_FILE), manifest_toml());
    mem.insert(dir.path().join(LOCK_FILE), &lock_text);
    mem.insert(dir.path().join("lib/spacer.arcl"), v01_helper());
    mem.insert(dir.path().join("design/main.arcl"), &main_text);
    mem.insert(dir.path().join("rules/local.arql"), local_rules());
    mem.insert(dir.path().join("spec.arql"), &spec_text);

    let shelf = dir.path().join(".shelf");
    let mut overlay = OverlayStore::new(dir.path().to_path_buf(), shelf);

    let extra = vec![
        "std/shop.arql".to_owned(),
        dir.path().join("spec.arql").to_string_lossy().into_owned(),
    ];
    let fs_proj = LoadedProject::load(dir.path(), &extra, &FsStore).unwrap();
    let mem_proj = LoadedProject::load(dir.path(), &extra, &mem).unwrap();
    let lsp_proj = LoadedProject::load(dir.path(), &extra, &overlay).unwrap();

    for proj in [&fs_proj, &mem_proj, &lsp_proj] {
        assert_eq!(proj.standard.as_deref(), Some("ISO"));
        assert!(proj.manifest.is_some());
        assert!(proj.lock.is_some());
        assert!(proj.lock_drift().is_empty());
        assert_eq!(proj.files, vec!["design/main.arcl", "lib/spacer.arcl"]);
        assert_eq!(proj.rules.len(), 3, "rules: {:?}", proj.rules);
        assert!(proj.has_needs());
    }
    assert_eq!(
        fs_proj.rules.iter().map(|r| &r.path).collect::<Vec<_>>(),
        mem_proj.rules.iter().map(|r| &r.path).collect::<Vec<_>>()
    );
    assert_eq!(
        fs_proj.rules.iter().map(|r| &r.path).collect::<Vec<_>>(),
        lsp_proj.rules.iter().map(|r| &r.path).collect::<Vec<_>>()
    );

    overlay.insert_open("design/main.arcl", v02_main(90));
    let edited_proj = LoadedProject::load(dir.path(), &[], &overlay).unwrap();
    let (edited_design, _) = edited_proj
        .solve("design/main.arcl", None, &[], SolveMode::Light)
        .unwrap();
    let edited_span = edited_design
        .root
        .fact("span")
        .unwrap()
        .number()
        .unwrap()
        .base;
    assert!((edited_span - 90.0).abs() < 1e-9, "got {edited_span}");
    let (disk_design, _) = fs_proj
        .solve("design/main.arcl", None, &[], SolveMode::Light)
        .unwrap();
    let disk_span = disk_design
        .root
        .fact("span")
        .unwrap()
        .number()
        .unwrap()
        .base;
    assert!((disk_span - 70.0).abs() < 1e-9, "got {disk_span}");

    let verify_out = Command::new(arc_bin())
        .args(["verify", "--json", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        verify_out.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify_out.stdout),
        String::from_utf8_lossy(&verify_out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&verify_out.stdout).unwrap();
    assert_eq!(json.get("pass"), Some(&serde_json::Value::Bool(true)));
    let unchecked = json
        .get("unchecked")
        .and_then(|v| v.get("design/main.arcl"))
        .and_then(|v| v.as_array())
        .unwrap();
    let names: Vec<&str> = unchecked
        .iter()
        .filter_map(|item| item.get("name").and_then(|v| v.as_str()))
        .collect();
    assert!(
        names.contains(&"N3"),
        "expected pending test N3 in {names:?}"
    );
    assert!(
        names.contains(&"N4"),
        "expected open inspection N4 in {names:?}"
    );

    let entry = dir.path().join("design/main.arcl");
    let read_out = Command::new(arc_bin())
        .args(["read", entry.to_str().unwrap(), "span"])
        .output()
        .unwrap();
    assert!(
        read_out.status.success(),
        "{}",
        String::from_utf8_lossy(&read_out.stderr)
    );
    let read_text = String::from_utf8_lossy(&read_out.stdout);
    assert!(read_text.contains("70"), "stdout:\n{read_text}");

    let svg = dir.path().join("out.svg");
    let render_out = Command::new(arc_bin())
        .args([
            "render",
            entry.to_str().unwrap(),
            "--to",
            "svg",
            "-o",
            svg.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        render_out.status.success(),
        "{}",
        String::from_utf8_lossy(&render_out.stderr)
    );
    assert!(fs::read(&svg).unwrap().len() > 1000);
}

#[test]
fn failed_need_in_spec_fails_verify_honestly() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), MANIFEST_FILE, manifest_toml());
    write_file(dir.path(), "lib/spacer.arcl", v01_helper());
    write_file(dir.path(), "design/main.arcl", &v02_main(55));
    write_file(dir.path(), "rules/local.arql", local_rules());
    write_file(dir.path(), "spec.arql", &spec_arql(80));

    let folder_out = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(folder_out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&folder_out.stdout);
    assert!(stdout.contains("N1"), "stdout:\n{stdout}");
    assert!(stdout.contains("meets minimum span"), "stdout:\n{stdout}");

    let json_out = Command::new(arc_bin())
        .args(["verify", "--json", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(json_out.status.code(), Some(1));
    let parsed: serde_json::Value = serde_json::from_slice(&json_out.stdout).unwrap();
    assert_eq!(parsed.get("pass"), Some(&serde_json::Value::Bool(false)));
    let problems = parsed.get("problems").and_then(|v| v.as_array()).unwrap();
    assert!(
        problems
            .iter()
            .any(|p| p.get("at").and_then(|v| v.as_str()) == Some("N1")),
        "problems: {problems:?}"
    );

    let single_out = Command::new(arc_bin())
        .args([
            "verify",
            dir.path().join("design/main.arcl").to_str().unwrap(),
            dir.path().join("spec.arql").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(single_out.status.code(), Some(1));
    let single_stdout = String::from_utf8_lossy(&single_out.stdout);
    assert!(single_stdout.contains("N1"), "stdout:\n{single_stdout}");
}

#[test]
fn missing_spec_and_bundled_std_lookup_and_lock_drift() {
    let mut mem = MemoryStore::new();
    mem.insert(
        "proj/Arc.toml",
        "[project]\nname = \"p\"\nspec = \"missing.arql\"\n",
    );
    let err = LoadedProject::load(Path::new("proj"), &[], &mem).unwrap_err();
    assert!(matches!(err, ProjectError::MissingSpec { .. }), "{err}");

    let std_text = mem.read_source("std/shop.arql").unwrap();
    assert!(std_text.contains("rule"));

    let mut drift_mem = MemoryStore::new();
    drift_mem.insert("proj/Arc.toml", manifest_toml());
    drift_mem.insert("proj/lib/spacer.arcl", v01_helper());
    drift_mem.insert("proj/design/main.arcl", v02_main(70));
    drift_mem.insert("proj/rules/local.arql", local_rules());
    drift_mem.insert("proj/spec.arql", spec_arql(60));
    let manifest = Manifest::load_with(Path::new("proj"), &drift_mem).unwrap();
    let mut lock = Lockfile::compute_with(&manifest, Path::new("proj"), &drift_mem).unwrap();
    lock.standard.hash = "0".repeat(64);
    drift_mem.insert("proj/Arc.lock", lock.render_toml());

    let loaded = LoadedProject::load(Path::new("proj"), &[], &drift_mem).unwrap();
    assert_eq!(loaded.lock_drift().len(), 1);
    assert!(!loaded.lock_problems().is_empty());
}
