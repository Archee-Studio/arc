use super::{Dossier, Export, Form, spots};

#[test]
fn spots_keeps_dossier_distinct_for_dir_and_default_outputs() {
    let dir = std::env::temp_dir().join(format!("arc_spots_dir_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tmp dir");
    let dir_str = dir.to_string_lossy().replace('\\', "/");
    let dossiers = [Dossier::Pdf];
    let dossier_only = Export {
        forms: &[],
        dossiers: &dossiers,
        pmi: false,
    };

    let (sheets, reports) = spots("design/drive.arcl", None, dossier_only, Some(&dir_str));
    assert!(sheets.is_empty());
    assert_eq!(reports, vec![format!("{dir_str}/drive.dossier.pdf")]);

    let trailing = format!("{dir_str}/missing_sub/");
    let (_, reports_slash) = spots("design/drive.arcl", None, dossier_only, Some(&trailing));
    assert_eq!(
        reports_slash,
        vec![format!("{dir_str}/missing_sub/drive.dossier.pdf")]
    );

    let (_, reports_default) = spots("design/drive.arcl", None, dossier_only, None);
    assert_eq!(reports_default, vec!["design/drive.dossier.pdf".to_owned()]);

    let explicit_file = format!("{dir_str}/my-report.pdf");
    let (_, reports_explicit) = spots(
        "design/drive.arcl",
        None,
        dossier_only,
        Some(&explicit_file),
    );
    assert_eq!(reports_explicit, vec![explicit_file]);

    let forms = [Form::Dxf, Form::Pdf];
    let both = Export {
        forms: &forms,
        dossiers: &dossiers,
        pmi: false,
    };
    let (both_sheets, both_reports) = spots(
        "design/drive.arcl",
        None,
        both,
        Some(&format!("{dir_str}/drive.dxf")),
    );
    assert_eq!(
        both_sheets,
        vec![
            format!("{dir_str}/drive.dxf"),
            format!("{dir_str}/drive.pdf")
        ]
    );
    assert_eq!(both_reports, vec![format!("{dir_str}/drive.dossier.pdf")]);

    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_name_without_an_ending_takes_the_one_of_its_format() {
    for (given, wanted) in [
        ("out/plate", "out/plate.pdf"),
        ("out/plate.pdf", "out/plate.pdf"),
        ("out/", "out/"),
    ] {
        assert_eq!(super::ended(given, "pdf"), wanted);
    }
}
