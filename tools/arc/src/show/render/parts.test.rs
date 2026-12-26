use std::path::Path;

use super::{Export, has_output_extension, parts};
use crate::show::render::{Dossier, Form};

#[test]
fn parts_rejects_file_extension_out_without_creating_directory() {
    let dir = std::env::temp_dir().join(format!("arc_parts_out_{}", std::process::id()));
    let bad = dir.join("out.dxf");
    let bad_str = bad.to_string_lossy().into_owned();
    let design = format!("{}/tests/parts/gearbox.arcl", env!("CARGO_MANIFEST_DIR"));
    let export = Export {
        forms: &[],
        dossiers: &[],
        pmi: false,
    };
    let err = parts(&design, export, None, Some(bad_str)).expect_err("reject file path");
    assert!(err.contains("looks like a file path, not a folder"));
    assert!(!bad.exists());
    assert!(has_output_extension(Path::new("a/b/out.PDF")));
    assert!(!has_output_extension(Path::new("a/b/out.v2")));
    assert!(!has_output_extension(Path::new("outputs/sheets")));
}

#[test]
fn parts_emits_root_assembly_and_dossier_before_part_sheets() {
    let dir = std::env::temp_dir().join(format!("arc_parts_order_{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp dir");
    let design = format!("{}/tests/parts/gearbox.arcl", env!("CARGO_MANIFEST_DIR"));
    let forms = [Form::Dxf, Form::Svg];
    let dossiers = [Dossier::Typ];
    let export = Export {
        forms: &forms,
        dossiers: &dossiers,
        pmi: false,
    };
    let out_str = dir.to_string_lossy().into_owned();
    let (text, ok) = parts(&design, export, None, Some(out_str)).expect("parts render");
    assert!(ok, "{text}");
    assert!(dir.join("gearbox.dxf").is_file(), "{text}");
    assert!(dir.join("gearbox.svg").is_file(), "{text}");
    assert!(dir.join("gearbox.dossier.typ").is_file(), "{text}");
    let lines: Vec<&str> = text.lines().collect();
    let dxf_pos = lines
        .iter()
        .position(|line| line.contains("gearbox.dxf"))
        .expect("root dxf line");
    let svg_pos = lines
        .iter()
        .position(|line| line.contains("gearbox.svg"))
        .expect("root svg line");
    let typ_pos = lines
        .iter()
        .position(|line| line.contains("gearbox.dossier.typ"))
        .expect("dossier typ line");
    let first_part = lines
        .iter()
        .position(|line| {
            line.contains("gearbox.")
                && !line.contains("gearbox.dxf ")
                && !line.contains("gearbox.svg ")
                && !line.contains("gearbox.dossier.typ ")
        })
        .expect("at least one part sheet line");
    assert!(dxf_pos < typ_pos && svg_pos < typ_pos, "{text}");
    assert!(typ_pos < first_part, "{text}");
    let entries: Vec<String> = std::fs::read_dir(&dir)
        .expect("read out dir")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        entries.len() > 3,
        "expected root + dossier + parts: {entries:?}"
    );
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn found_and_alone_reuse_solved_bodies_for_single_pose_parts() {
    let design = format!("{}/tests/parts/gearbox.arcl", env!("CARGO_MANIFEST_DIR"));
    let library = crate::folder::find::library(&design).expect("gearbox library");
    let (whole, bodies) = crate::folder::find::raw_with(&library, None, &[]).expect("solve");
    let counts = super::subtree_counts(&bodies);
    let (made, _) = super::found(&whole.root, &bodies);
    assert!(!made.is_empty());
    for (idx, one) in made.iter().enumerate() {
        let prefix = one.node.path.as_str();
        let expected = bodies
            .iter()
            .filter(|body| {
                let p = body.path.split('#').next().unwrap_or("");
                p == prefix || p.strip_prefix(prefix).is_some_and(|r| r.starts_with('.'))
            })
            .count();
        assert_eq!(counts.get(prefix).copied().unwrap_or(0), expected);
        let name = super::short(&whole.root, prefix);
        let (part, own) = super::alone(&whole, name, idx + 1, one)
            .expect("alone ok")
            .expect("alone some");
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].leaves.len(), one.body.leaves.len());
        assert_eq!(part.root.path, one.node.path);
    }
}
