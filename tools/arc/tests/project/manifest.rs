use std::fs;
use std::path::PathBuf;
use std::process::Command;

use arc::{
    DEFAULT_EDITION, DEFAULT_ENTRY, DeliverableKind, FsStore, LOCK_FILE, LockDrift, LockError,
    LockedDep, Lockfile, MANIFEST_FILE, Manifest, ManifestError, StandardChoice,
};
use arc_cad::UnitSystem;
use tempfile::TempDir;

fn arc_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_arc"))
}

fn write_file(root: &std::path::Path, rel: &str, content: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn source(body: &str) -> String {
    format!("arc {DEFAULT_EDITION}\n\n{body}\n")
}

fn width_rule(name: &str, minimum: u32) -> String {
    source(&format!(
        "rule {name} {{\n  for b in block\n  check b.width >= {minimum} mm\n}}"
    ))
}

fn sample_part() -> String {
    source(include_str!("../manifest/block.arcl").trim_end())
}

#[test]
fn parses_full_manifest_and_defaults() {
    let full = include_str!("../manifest/widget.toml");
    let parsed = Manifest::parse(full).unwrap();
    assert_eq!(parsed.project.name, "widget");
    assert_eq!(parsed.project.edition, "0.2.0");
    assert_eq!(parsed.project.entry, "src/main.arcl");
    assert_eq!(parsed.project.spec.as_deref(), Some("rules/spec.arql"));
    assert_eq!(
        parsed.standard.profile,
        StandardChoice::Named("GB".to_owned())
    );
    let shop = parsed.shop.unwrap();
    assert_eq!(shop.target.as_deref(), Some("cnc-3axis"));
    assert_eq!(shop.units, Some(UnitSystem::Metric));
    assert_eq!(shop.tooling.as_deref(), Some("carbide"));
    assert_eq!(parsed.deliverables.len(), 2);
    assert_eq!(parsed.deliverables[0].kind, DeliverableKind::Sheet);
    assert_eq!(parsed.deliverables[1].kind, DeliverableKind::Step);
    assert_eq!(parsed.packs.len(), 2);

    let minimal = "[project]\nname = \"mini\"\n";
    let min = Manifest::parse(minimal).unwrap();
    assert_eq!(min.project.edition, DEFAULT_EDITION);
    assert_eq!(min.project.entry, DEFAULT_ENTRY);
    assert_eq!(min.project.spec, None);
    assert_eq!(min.standard.profile, StandardChoice::Auto);
    assert!(min.shop.is_none());
    assert!(min.deliverables.is_empty());
    assert!(min.packs.is_empty());

    let ansi =
        Manifest::parse("[project]\nname = \"a\"\n\n[standard]\nprofile = \"ansi\"\n").unwrap();
    assert_eq!(
        ansi.standard.profile,
        StandardChoice::Named("ANSI".to_owned())
    );
}

#[test]
fn rejects_malformed_and_unknown_manifest_entries() {
    let cases = [
        ("name = \"orphan\"\n", "Syntax"),
        ("[unknown]\nfoo = \"bar\"\n", "UnknownSection"),
        ("[project]\nname = \"ok\"\nfoo = \"bar\"\n", "UnknownKey"),
        ("[project]\nname = \"a\"\nname = \"b\"\n", "DuplicateKey"),
        (
            "[project]\nname = \"a\"\n\n[standard]\nprofile = \"mars\"\n",
            "UnknownStandard",
        ),
        (
            "[project]\nname = \"a\"\n\n[[deliverables]]\nname = \"d\"\nkind = \"pdf\"\n",
            "InvalidValue",
        ),
        (
            "[project]\nname = \"a\"\n\n[shop]\nunits = \"cubits\"\n",
            "InvalidValue",
        ),
        (
            "[project]\nname = \"a\"\n\n[packs]\nname = \"p\"\nsource = \"std/shop.arql\"\n",
            "WrongSectionKind",
        ),
        ("[standard]\nprofile = \"ISO\"\n", "MissingSection"),
        ("[project]\nedition = \"0.1.0\"\n", "MissingField"),
    ];
    for (input, label) in cases {
        let err = Manifest::parse(input).unwrap_err();
        let variant = match err {
            ManifestError::Syntax { .. } => "Syntax",
            ManifestError::UnknownSection { .. } => "UnknownSection",
            ManifestError::UnknownKey { .. } => "UnknownKey",
            ManifestError::DuplicateKey { .. } => "DuplicateKey",
            ManifestError::UnknownStandard { .. } => "UnknownStandard",
            ManifestError::InvalidValue { .. } => "InvalidValue",
            ManifestError::WrongSectionKind { .. } => "WrongSectionKind",
            ManifestError::MissingSection { .. } => "MissingSection",
            ManifestError::MissingField { .. } => "MissingField",
            ManifestError::DuplicateSection { .. } => "DuplicateSection",
            ManifestError::Io { .. } => "Io",
        };
        assert_eq!(variant, label, "input:\n{input}\nerr: {err}");
    }
}

#[test]
fn lockfile_round_trip_is_deterministic_and_detects_drift() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "design/main.arcl", &sample_part());
    write_file(
        dir.path(),
        "rules/local.arql",
        &width_rule("wide_enough", 25),
    );
    write_file(
        dir.path(),
        MANIFEST_FILE,
        include_str!("../manifest/packs.toml"),
    );

    let manifest = Manifest::load(dir.path()).unwrap();
    let first = Lockfile::compute(&manifest, dir.path()).unwrap();
    let rendered = first.render_toml();
    let reparsed = Lockfile::parse(&rendered).unwrap();
    assert_eq!(first, reparsed);
    assert!(first.verify(&reparsed).is_empty());
    assert_eq!(first.packs.len(), 2);
    assert_eq!(first.packs[0].name, "a-shop");
    assert_eq!(first.packs[1].name, "z-local");

    let second = Lockfile::compute(&manifest, dir.path()).unwrap();
    assert_eq!(rendered, second.render_toml());

    write_file(
        dir.path(),
        "rules/local.arql",
        &width_rule("wide_enough", 30),
    );
    let mutated = Lockfile::compute(&manifest, dir.path()).unwrap();
    let drift = first.verify(&mutated);
    assert_eq!(drift.len(), 1, "{drift:?}");
    assert!(matches!(&drift[0], LockDrift::PackHashMismatch { name, .. } if name == "z-local"));

    let mut version_changed = first.clone();
    version_changed.arc_version = "9.9.9".to_owned();
    assert!(
        first
            .verify(&version_changed)
            .iter()
            .any(|item| matches!(item, LockDrift::VersionMismatch { .. }))
    );

    let mut std_changed = first.clone();
    std_changed.standard.profile = "DIN".to_owned();
    assert!(
        first
            .verify(&std_changed)
            .iter()
            .any(|item| matches!(item, LockDrift::StandardMismatch { .. }))
    );

    let escape = Manifest::parse(
        "[project]\nname = \"esc\"\n\n[[packs]]\nname = \"bad\"\nsource = \"../outside.arql\"\n",
    )
    .unwrap();
    assert!(matches!(
        Lockfile::compute(&escape, dir.path()),
        Err(LockError::InvalidPackPath { .. })
    ));
}

#[test]
fn verify_folder_uses_manifest_spec_packs_and_lock() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "design/main.arcl", &sample_part());
    write_file(dir.path(), "spec.arql", &width_rule("min_width", 35));
    write_file(
        dir.path(),
        MANIFEST_FILE,
        "[project]\nname = \"demo\"\n\n[standard]\nprofile = \"ISO\"\n\n[[packs]]\nname = \"shop\"\nsource = \"std/shop.arql\"\n",
    );

    let manifest = Manifest::load(dir.path()).unwrap();
    assert_eq!(manifest.project.spec.as_deref(), Some("spec.arql"));
    let lock = Lockfile::compute(&manifest, dir.path()).unwrap();
    write_file(dir.path(), LOCK_FILE, &lock.render_toml());

    let ok = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&ok.stdout),
        String::from_utf8_lossy(&ok.stderr)
    );

    write_file(dir.path(), "spec.arql", &width_rule("min_width", 50));
    let fail_spec = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(fail_spec.status.code(), Some(1));
    let fail_text = String::from_utf8_lossy(&fail_spec.stdout);
    assert!(fail_text.contains("min_width"), "stdout:\n{fail_text}");

    write_file(dir.path(), "spec.arql", &width_rule("min_width", 35));
    let mut drifted_lock = lock;
    drifted_lock.standard.hash = "0".repeat(64);
    write_file(dir.path(), LOCK_FILE, &drifted_lock.render_toml());
    let fail_lock = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(fail_lock.status.code(), Some(1));
    let drift_text = String::from_utf8_lossy(&fail_lock.stdout);
    assert!(drift_text.contains("hash drift"), "stdout:\n{drift_text}");
}

#[test]
fn verify_folder_keeps_legacy_examples_compatible() {
    let dir = TempDir::new().unwrap();
    let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/parts/collar.arcl");
    write_file(
        dir.path(),
        "collar.arcl",
        &fs::read_to_string(example).unwrap(),
    );
    let out = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn verify_folder_rejects_malformed_manifest() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "main.arcl", &sample_part());
    write_file(dir.path(), MANIFEST_FILE, "[project]\nbogus = \"x\"\n");
    let out = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("unknown key `bogus`"), "stderr:\n{err}");
}

#[test]
fn manifest_and_lockfile_handle_remote_deps_and_drift() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "design/main.arcl", &sample_part());
    write_file(
        dir.path(),
        MANIFEST_FILE,
        "[project]\nname = \"remote\"\n\n[[deps]]\npackage = \"@acme/frame\"\nreq = \"^1.2.0\"\nregistry = \"https://registry.example\"\n",
    );
    let manifest = Manifest::load(dir.path()).unwrap();
    assert_eq!(manifest.deps.len(), 1);
    assert_eq!(manifest.deps[0].package.to_string(), "@acme/frame");
    assert_eq!(manifest.deps[0].req, "^1.2.0");

    let dep_ok = LockedDep {
        package: "@acme/frame".to_owned(),
        version: "1.4.0".to_owned(),
        resolved: "https://registry.example/acme/frame/1.4.0".to_owned(),
        sha256: "a".repeat(64),
    };
    let locked = Lockfile::compute_with_deps(
        &manifest,
        dir.path(),
        &FsStore,
        std::slice::from_ref(&dep_ok),
    )
    .unwrap();
    let rendered = locked.render_toml();
    assert!(rendered.contains("[[deps]]"), "{rendered}");
    let reparsed = Lockfile::parse(&rendered).unwrap();
    assert_eq!(locked, reparsed);
    assert!(locked.verify(&reparsed).is_empty());

    let dep_bad_ver = LockedDep {
        version: "2.0.0".to_owned(),
        ..dep_ok.clone()
    };
    assert!(Lockfile::compute_with_deps(&manifest, dir.path(), &FsStore, &[dep_bad_ver]).is_err());
    let dep_undeclared = LockedDep {
        package: "@acme/extra".to_owned(),
        ..dep_ok.clone()
    };
    assert!(
        Lockfile::compute_with_deps(&manifest, dir.path(), &FsStore, &[dep_undeclared]).is_err()
    );

    write_file(dir.path(), LOCK_FILE, &rendered);
    let verify_ok = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        verify_ok.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&verify_ok.stdout),
        String::from_utf8_lossy(&verify_ok.stderr)
    );

    let pack_add = Command::new(arc_bin())
        .args([
            "pack",
            "add",
            "--dir",
            dir.path().to_str().unwrap(),
            "shop",
            "--source",
            "std/shop.arql",
        ])
        .output()
        .unwrap();
    assert!(
        pack_add.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&pack_add.stdout),
        String::from_utf8_lossy(&pack_add.stderr)
    );
    let after_pack = Lockfile::parse_file(&dir.path().join(LOCK_FILE)).unwrap();
    assert_eq!(after_pack.deps, vec![dep_ok]);

    let mut missing = locked.clone();
    missing.deps.clear();
    write_file(dir.path(), LOCK_FILE, &missing.render_toml());
    let verify_missing = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(verify_missing.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&verify_missing.stdout).contains("@acme/frame"),
        "stdout:\n{}",
        String::from_utf8_lossy(&verify_missing.stdout)
    );

    let mut bad_req_lock = locked.clone();
    bad_req_lock.deps[0].version = "2.0.0".to_owned();
    write_file(dir.path(), LOCK_FILE, &bad_req_lock.render_toml());
    let verify_bad_req = Command::new(arc_bin())
        .args(["verify", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(verify_bad_req.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&verify_bad_req.stderr).contains("does not satisfy"),
        "stderr:\n{}",
        String::from_utf8_lossy(&verify_bad_req.stderr)
    );

    let mut drifted = locked.clone();
    drifted.deps[0].sha256 = "b".repeat(64);
    assert!(
        locked
            .verify(&drifted)
            .iter()
            .any(|item| matches!(item, LockDrift::DepHashMismatch { .. }))
    );

    let mut version_drifted = locked.clone();
    version_drifted.deps[0].version = "1.5.0".to_owned();
    assert!(
        locked
            .verify(&version_drifted)
            .iter()
            .any(|item| matches!(item, LockDrift::DepVersionMismatch { .. }))
    );

    assert!(
        locked
            .verify(&missing)
            .iter()
            .any(|item| matches!(item, LockDrift::MissingDep { .. }))
    );
    assert!(
        missing
            .verify(&locked)
            .iter()
            .any(|item| matches!(item, LockDrift::UnexpectedDep { .. }))
    );

    assert!(
        Manifest::parse(
            "[project]\nname = \"bad\"\n\n[[deps]]\npackage = \"BAD\"\nreq = \"^1.0\"\n"
        )
        .is_err()
    );
    assert!(
        Manifest::parse(
            "[project]\nname = \"bad\"\n\n[[deps]]\npackage = \"@acme/ok\"\nreq = \"not-a-req\"\n"
        )
        .is_err()
    );
}
