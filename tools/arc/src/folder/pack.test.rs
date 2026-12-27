use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::{
    BUNDLED_PREFIX, PACK_FILE, PackError, PackManifest, add_pack, find_bundled_pack,
    list_packs_json, list_packs_text, load_pack, missing_pack_hint,
};
use crate::folder::lock::{LOCK_FILE, LockDrift, Lockfile};
use crate::folder::manifest::{MANIFEST_FILE, Manifest, ManifestError, StandardChoice};
use crate::folder::project::{FsStore, LoadedProject, MemoryStore, SolveMode};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

#[test]
fn standard_language_and_overlay_parse_validate_and_lock() {
    let legacy =
        Manifest::parse("[project]\nname = \"old\"\n\n[standard]\nprofile = \"ISO\"\n").unwrap();
    assert_eq!(legacy.standard.profile, StandardChoice::Named("ISO".into()));
    assert_eq!(legacy.standard.language, None);
    assert_eq!(legacy.standard.overlay, None);

    let full = Manifest::parse(
        "[project]\nname = \"ext\"\n\n[standard]\nprofile = \"ISO\"\nlanguage = \"vi\"\noverlay = \"standards/shop.arcl\"\n",
    )
    .unwrap();
    assert_eq!(full.standard.language.as_deref(), Some("vi"));
    assert_eq!(
        full.standard.overlay.as_deref(),
        Some("standards/shop.arcl")
    );

    for bad in ["../escape.arcl", "/abs/shop.arcl", "standards/shop.arql"] {
        let err = Manifest::parse(&format!(
            "[project]\nname = \"bad\"\n\n[standard]\noverlay = \"{bad}\"\n"
        ))
        .unwrap_err();
        assert!(
            matches!(err, ManifestError::InvalidValue { key: "overlay", .. }),
            "{bad}: {err}"
        );
    }

    let mut mem = MemoryStore::new();
    mem.insert(
        "proj/Arc.toml",
        "[project]\nname = \"ext\"\n\n[standard]\nprofile = \"ISO\"\nlanguage = \"vi\"\noverlay = \"standards/shop.arcl\"\n",
    );
    mem.insert(
        "proj/standards/shop.arcl",
        "arc 0.1.0\n\npart shop_std {\n  note = \"v1\"\n}\n",
    );
    let manifest = Manifest::load_with(Path::new("proj"), &mem).unwrap();
    let first = Lockfile::compute_with(&manifest, Path::new("proj"), &mem).unwrap();
    let rendered = first.render_toml();
    assert!(rendered.contains("language = \"vi\""), "{rendered}");
    assert!(
        rendered.contains("overlay = \"standards/shop.arcl\""),
        "{rendered}"
    );
    let reparsed = Lockfile::parse(&rendered).unwrap();
    assert_eq!(first, reparsed);
    assert!(first.verify(&reparsed).is_empty());

    mem.insert(
        "proj/standards/shop.arcl",
        "arc 0.1.0\n\npart shop_std {\n  note = \"v2\"\n}\n",
    );
    let changed = Lockfile::compute_with(&manifest, Path::new("proj"), &mem).unwrap();
    let drift = first.verify(&changed);
    assert_eq!(drift.len(), 1, "{drift:?}");
    assert!(matches!(drift[0], LockDrift::StandardMismatch { .. }));

    let mut legacy_mem = MemoryStore::new();
    legacy_mem.insert(
        "old/Arc.toml",
        "[project]\nname = \"old\"\n\n[standard]\nprofile = \"ISO\"\n",
    );
    let legacy_lock = Lockfile::compute_with(&legacy, Path::new("old"), &legacy_mem)
        .unwrap()
        .render_toml();
    assert!(!legacy_lock.contains("language ="), "{legacy_lock}");
    assert!(!legacy_lock.contains("overlay ="), "{legacy_lock}");
}

#[test]
fn pack_manifest_validates_sections_and_export_paths() {
    let valid = "[pack]\nname = \"sample\"\nversion = \"1.0.0\"\nkind = \"kit\"\nsummary = \"Sample kit\"\ntags = [\"a\", \"b\"]\n\n[exports]\nparts = [\"parts/one.arcl\"]\nrules = [\"rules/one.arql\"]\ntables = [\"tables/one.tsv\"]\n";
    let parsed = PackManifest::parse(valid).unwrap();
    assert_eq!(parsed.pack.name, "sample");
    assert_eq!(parsed.pack.tags, vec!["a", "b"]);
    assert_eq!(parsed.exports.parts, vec!["parts/one.arcl"]);
    assert_eq!(parsed.exports.rules, vec!["rules/one.arql"]);
    assert_eq!(parsed.exports.tables, vec!["tables/one.tsv"]);

    let traversal = "[pack]\nname = \"bad\"\nversion = \"1.0.0\"\nkind = \"kit\"\nsummary = \"bad\"\n\n[exports]\nparts = [\"../escape.arcl\"]\n";
    assert!(matches!(
        PackManifest::parse(traversal),
        Err(PackError::Invalid { .. })
    ));

    let wrong_ext = "[pack]\nname = \"bad\"\nversion = \"1.0.0\"\nkind = \"kit\"\nsummary = \"bad\"\n\n[exports]\ntables = [\"tables/one.csv\"]\n";
    assert!(matches!(
        PackManifest::parse(wrong_ext),
        Err(PackError::Invalid { .. })
    ));

    let dup = "[pack]\nname = \"bad\"\nversion = \"1.0.0\"\nkind = \"kit\"\nsummary = \"bad\"\n\n[exports]\nrules = [\"rules/a.arql\", \"rules/a.arql\"]\n";
    assert!(matches!(
        PackManifest::parse(dup),
        Err(PackError::Invalid { .. })
    ));
}

#[test]
fn directory_pack_lock_detects_part_rule_and_table_drift() {
    let mut mem = MemoryStore::new();
    mem.insert(
        "proj/Arc.toml",
        "[project]\nname = \"p\"\n\n[[packs]]\nname = \"local\"\nsource = \"./packs/local\"\n",
    );
    mem.insert(
        "proj/packs/local/Pack.toml",
        "[pack]\nname = \"local\"\nversion = \"0.2.0\"\nkind = \"kit\"\nsummary = \"Local kit\"\ntags = [\"local\"]\n\n[exports]\nparts = [\"parts/unit.arcl\"]\nrules = [\"rules/check.arql\"]\ntables = [\"tables/data.tsv\"]\n",
    );
    mem.insert(
        "proj/packs/local/parts/unit.arcl",
        "arc 0.1.0\n\npart unit {\n  body = block { length = 20 mm, width = 20 mm, height = 10 mm }\n}\n",
    );
    mem.insert(
        "proj/packs/local/rules/check.arql",
        "arc 0.1.0\n\nrule unit_ok {\n  for u in unit\n  check u.body.length >= 10 mm\n}\n",
    );
    mem.insert("proj/packs/local/tables/data.tsv", "k\tv\na\t1\n");

    let manifest = Manifest::load_with(Path::new("proj"), &mem).unwrap();
    let base = Lockfile::compute_with(&manifest, Path::new("proj"), &mem).unwrap();
    let rendered = base.render_toml();
    let reparsed = Lockfile::parse(&rendered).unwrap();
    assert_eq!(base, reparsed);
    assert_eq!(base.packs[0].version.as_deref(), Some("0.2.0"));
    assert_eq!(base.packs[0].kind.as_deref(), Some("kit"));

    for (path, content) in [
        (
            "proj/packs/local/parts/unit.arcl",
            "arc 0.1.0\n\npart unit {\n  body = block { length = 25 mm, width = 20 mm, height = 10 mm }\n}\n",
        ),
        (
            "proj/packs/local/rules/check.arql",
            "arc 0.1.0\n\nrule unit_ok {\n  for u in unit\n  check u.body.length >= 15 mm\n}\n",
        ),
        ("proj/packs/local/tables/data.tsv", "k\tv\na\t2\n"),
    ] {
        let mut drifted_mem = mem.clone();
        drifted_mem.insert(path, content);
        let drifted = Lockfile::compute_with(&manifest, Path::new("proj"), &drifted_mem).unwrap();
        let diff = base.verify(&drifted);
        assert!(
            diff.iter()
                .any(|d| matches!(d, LockDrift::PackHashMismatch { name, .. } if name == "local")),
            "expected drift for {path}: {diff:?}"
        );
    }
}

#[test]
fn bundled_drivetrain_pack_resolves_solves_and_enriches_missing_hint() {
    assert!(find_bundled_pack("drivetrain").is_some());
    let loaded = load_pack(
        "drivetrain",
        &format!("{BUNDLED_PREFIX}drivetrain"),
        Path::new("."),
        &FsStore,
    )
    .unwrap();
    assert_eq!(loaded.parts.len(), loaded.manifest.exports.parts.len());
    assert_eq!(loaded.rules.len(), 1);

    let mut missing_mem = MemoryStore::new();
    missing_mem.insert("proj/Arc.toml", "[project]\nname = \"drive\"\n");
    missing_mem.insert(
        "proj/design/main.arcl",
        "arc 0.1.0\n\nuse drivetrain/reducer_kit\n\npart demo {\n  stage = reducer_stage {}\n}\n",
    );
    let missing_proj = LoadedProject::load(Path::new("proj"), &[], &missing_mem).unwrap();
    let err = missing_proj.library("design/main.arcl").unwrap_err();
    assert!(
        err.iter()
            .any(|r| r.fix.contains("run arc pack add drivetrain")),
        "{err:?}"
    );
    assert_eq!(
        missing_pack_hint("design/drivetrain/reducer_kit.arcl", &BTreeSet::new()),
        Some("drivetrain")
    );

    for import_path in ["drivetrain/reducer_kit", "pack/drivetrain/reducer_kit"] {
        let mut mem = MemoryStore::new();
        mem.insert(
            "proj/Arc.toml",
            "[project]\nname = \"drive\"\n\n[[packs]]\nname = \"drivetrain\"\nsource = \"bundled:drivetrain\"\n",
        );
        mem.insert(
            "proj/design/main.arcl",
            format!(
                "arc 0.1.0\n\nuse {import_path}\n\npart demo {{\n  stage = reducer_stage {{}}\n}}\n"
            ),
        );
        let manifest = Manifest::load_with(Path::new("proj"), &mem).unwrap();
        let lock = Lockfile::compute_with(&manifest, Path::new("proj"), &mem).unwrap();
        mem.insert("proj/Arc.lock", lock.render_toml());

        let proj = LoadedProject::load(Path::new("proj"), &[], &mem).unwrap();
        assert!(proj.lock_drift().is_empty());
        assert!(
            proj.rules
                .iter()
                .any(|r| r.path == "pack:drivetrain/rules/drivetrain.arql"),
            "rules: {:?}",
            proj.rules.iter().map(|r| &r.path).collect::<Vec<_>>()
        );
        let (design, bodies) = proj
            .solve("design/main.arcl", None, &[], SolveMode::Full)
            .unwrap();
        assert!(!bodies.is_empty());
        assert!(design.checks.iter().all(|c| c.pass), "{:?}", design.checks);
    }
}

#[test]
fn pack_list_and_add_are_compact_and_idempotent() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        MANIFEST_FILE,
        "[project]\nname = \"demo\"\n\n[standard]\nprofile = \"ISO\"\n",
    );
    write(
        dir.path(),
        "design/main.arcl",
        "arc 0.1.0\n\nuse drivetrain/reducer_kit\n\npart demo {\n  stage = reducer_stage {}\n}\n",
    );

    let list_text = list_packs_text(dir.path());
    assert!(list_text.len() < 1024, "list too long: {}", list_text.len());
    assert!(
        list_text.contains("drivetrain | kit | 1p/1r/0t |"),
        "{list_text}"
    );

    let list_json = list_packs_json(dir.path()).unwrap();
    let parsed_rows: serde_json::Value = serde_json::from_str(&list_json).unwrap();
    assert_eq!(parsed_rows[0]["name"], "drivetrain");

    let first = add_pack(dir.path(), "drivetrain", None).unwrap();
    assert!(first.contains("added pack drivetrain"), "{first}");
    let manifest_after = fs::read_to_string(dir.path().join(MANIFEST_FILE)).unwrap();
    assert_eq!(
        manifest_after.matches("[[packs]]").count(),
        1,
        "{manifest_after}"
    );
    assert!(dir.path().join(LOCK_FILE).is_file());

    let second = add_pack(dir.path(), "drivetrain", None).unwrap();
    assert!(second.contains("already in"), "{second}");
    let manifest_twice = fs::read_to_string(dir.path().join(MANIFEST_FILE)).unwrap();
    assert_eq!(
        manifest_twice.matches("[[packs]]").count(),
        1,
        "{manifest_twice}"
    );

    let conflict = add_pack(dir.path(), "drivetrain", Some("packs/other"));
    assert!(conflict.is_err());

    let proj = LoadedProject::load(dir.path(), &[], &FsStore).unwrap();
    assert!(proj.lock_drift().is_empty());
    let (_, bodies) = proj
        .solve("design/main.arcl", None, &[], SolveMode::Full)
        .unwrap();
    assert!(!bodies.is_empty());

    let _ = PACK_FILE;
}
