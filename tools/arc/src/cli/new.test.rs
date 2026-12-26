use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::scaffold;
use crate::cli::fmt::{FixMode, format_with_options};
use crate::cli::test::{Output, run_path};
use crate::verify::{self, CascadeErrors, Detail, FastMode, FastView, HeadroomMode};

const ALL_TEMPLATES: &[&str] = &["part", "shaft", "reducer", "mechanism"];

fn check_fmt_dir(dir: &Path) {
    let entries = fs::read_dir(dir).expect("read dir");
    for entry in entries {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("arcl") {
            continue;
        }
        let raw = fs::read_to_string(&path).expect("read arcl");
        assert!(
            !raw.contains("\n  in "),
            "template {} must use modern header params instead of `in` spam",
            path.display()
        );
        let formatted = format_with_options(&path.display().to_string(), &raw, 120, FixMode::Off)
            .expect("format arcl");
        assert_eq!(
            formatted,
            raw,
            "template {} is not `arc fmt --width 120` clean",
            path.display()
        );
    }
}

#[test]
fn every_template_passes_fmt_verify_fast_and_test() {
    for template in ALL_TEMPLATES {
        let tmp = TempDir::new().expect("tempdir");
        let target = tmp.path().join(template);
        let target_str = target.to_string_lossy().into_owned();
        let (out, ok) = scaffold(template, Some(&target_str)).expect("scaffold");
        assert!(ok, "{template}: {out}");
        assert!(
            target.join("Arc.toml").exists(),
            "{template} missing Arc.toml"
        );
        if *template != "part" {
            let spec = fs::read_to_string(target.join("spec.arcl")).expect("read spec.arcl");
            assert!(
                spec.contains("export seal"),
                "{template} spec.arcl must use export seal"
            );
        }
        check_fmt_dir(&target);

        let view = FastView {
            mode: FastMode::Text,
            detail: Detail::Slim,
            only: &[],
            headroom: HeadroomMode::Summary,
            errors: CascadeErrors::Suppress,
            diagnostics: false,
        };
        let (verify_out, verify_ok) = verify::fast(&target_str, &[], None, None, view)
            .map_err(|b| b.shown())
            .expect("verify --fast");
        assert!(verify_ok, "{template} verify --fast failed:\n{verify_out}");

        let (test_out, test_ok) = run_path(&target_str, None, &[], Output::Text).expect("arc test");
        assert!(test_ok, "{template} arc test failed:\n{test_out}");
        assert!(
            test_out.contains("passed; 0 failed"),
            "{template} unexpected test output:\n{test_out}"
        );
    }
}

#[test]
fn unknown_template_and_existing_file_errors() {
    let err = scaffold("shft", None).expect_err("unknown template must fail");
    assert!(err.contains("did you mean `shaft`?"), "{err}");

    let tmp = TempDir::new().expect("tempdir");
    let target = tmp.path().join("part");
    let target_str = target.to_string_lossy().into_owned();
    scaffold("part", Some(&target_str)).expect("first scaffold");
    let err = scaffold("part", Some(&target_str)).expect_err("refuse overwrite");
    assert!(err.contains("already exists"), "{err}");
}
