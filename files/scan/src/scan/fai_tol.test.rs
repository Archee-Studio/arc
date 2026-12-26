use super::{
    FaiFeatureSpec, FaiReport, FaiVerdict, FeatureRole, ScanAxis, ScanBounds, ScanFeature,
    ScanKind, ScanResult, infer_scan_tolerances, inspect_features, inspect_scan_against_nominal,
};

fn make_turned_scan(steps: &[(f64, f64, Option<f64>)], rms: f64, max_err: f64) -> ScanResult {
    let total_len: f64 = steps.iter().map(|s| s.1).sum();
    let max_d: f64 = steps.iter().map(|s| s.0).fold(0.0, f64::max);
    let features: Vec<ScanFeature> = steps
        .iter()
        .enumerate()
        .map(|(i, &(d, l, b))| ScanFeature::TurnedStep {
            index: i + 1,
            diameter_mm: d,
            length_mm: l,
            bore_diameter_mm: b,
        })
        .collect();
    ScanResult {
        kind: ScanKind::Turned,
        axis: ScanAxis::X,
        bounds: ScanBounds {
            min: [0.0, -0.5 * max_d, -0.5 * max_d],
            max: [total_len, 0.5 * max_d, 0.5 * max_d],
        },
        centroid: [0.5 * total_len, 0.0, 0.0],
        triangle_count: 512,
        feature_count: features.len(),
        rms_error_mm: rms,
        max_error_mm: max_err,
        features,
        arcl: String::new(),
        format: super::ScanFormat::Stl,
        alignment: None,
        scale_factor: 1.0,
        outliers_removed: 0,
        snaps: Vec::new(),
        patterns: Vec::new(),
        counterbores: Vec::new(),
        chamfers: Vec::new(),
    }
}

fn make_prismatic_scan(
    width: f64,
    height: f64,
    depth: f64,
    holes: &[(f64, f64, f64)],
    rms: f64,
) -> ScanResult {
    let mut features = vec![ScanFeature::PrismaticBlock {
        width_mm: width,
        height_mm: height,
        depth_mm: depth,
    }];
    for (i, &(x, y, d)) in holes.iter().enumerate() {
        features.push(ScanFeature::ThroughHole {
            index: i + 1,
            x_mm: x,
            y_mm: y,
            diameter_mm: d,
        });
    }
    ScanResult {
        kind: ScanKind::Prismatic,
        axis: ScanAxis::Z,
        bounds: ScanBounds {
            min: [-0.5 * width, -0.5 * height, 0.0],
            max: [0.5 * width, 0.5 * height, depth],
        },
        centroid: [0.0, 0.0, 0.5 * depth],
        triangle_count: 256,
        feature_count: features.len(),
        rms_error_mm: rms,
        max_error_mm: rms * 2.0,
        features,
        arcl: String::new(),
        format: super::ScanFormat::Stl,
        alignment: None,
        scale_factor: 1.0,
        outliers_removed: 0,
        snaps: Vec::new(),
        patterns: Vec::new(),
        counterbores: Vec::new(),
        chamfers: Vec::new(),
    }
}

#[test]
fn fai_features_classify_pass_warn_fail_and_render_markdown() {
    let specs = vec![
        FaiFeatureSpec {
            balloon: 1,
            name: "step_1_od".to_owned(),
            nominal_mm: 30.0,
            lower_tol_mm: -0.1,
            upper_tol_mm: 0.1,
            measured_mm: 30.02,
        },
        FaiFeatureSpec {
            balloon: 2,
            name: "step_2_od".to_owned(),
            nominal_mm: 50.0,
            lower_tol_mm: -0.1,
            upper_tol_mm: 0.1,
            measured_mm: 50.085,
        },
        FaiFeatureSpec {
            balloon: 3,
            name: "step_1_bore".to_owned(),
            nominal_mm: 16.0,
            lower_tol_mm: 0.0,
            upper_tol_mm: 0.018,
            measured_mm: 16.024,
        },
    ];
    let report = inspect_features("drive_cylinder", &specs);
    assert_eq!(report.total_features, 3);
    assert_eq!(report.passed, 1);
    assert_eq!(report.warned, 1);
    assert_eq!(report.failed, 1);
    assert!(!report.overall_pass);
    assert_eq!(report.rows[0].verdict, FaiVerdict::Pass);
    assert!((report.rows[0].usage_pct - 20.0).abs() < 0.01);
    assert_eq!(report.rows[1].verdict, FaiVerdict::Warn);
    assert!((report.rows[1].usage_pct - 85.0).abs() < 0.01);
    assert_eq!(report.rows[2].verdict, FaiVerdict::Fail);
    assert!((report.rows[2].deviation_mm - 0.024).abs() < 1e-6);
    assert!((report.max_abs_dev_mm - 0.085).abs() < 1e-6);
    assert!(report.markdown.contains("AS9102 Form 3"));
    assert!(report.markdown.contains("| 1 | step_1_od |"));
    assert!(report.markdown.contains("| PASS |"));
    assert!(report.markdown.contains("| WARN |"));
    assert!(report.markdown.contains("| FAIL |"));

    let json = serde_json::to_string(&report).unwrap();
    let decoded: FaiReport = serde_json::from_str(&json).unwrap();
    assert_eq!(report, decoded);
}

#[test]
fn fai_exact_tolerance_edge_is_warn_not_fail() {
    let specs = vec![FaiFeatureSpec {
        balloon: 1,
        name: "datum_od".to_owned(),
        nominal_mm: 30.0,
        lower_tol_mm: -0.1,
        upper_tol_mm: 0.1,
        measured_mm: 30.1,
    }];
    let report = inspect_features("datum_pin", &specs);
    assert!(report.overall_pass);
    assert_eq!(report.warned, 1);
    assert_eq!(report.rows[0].verdict, FaiVerdict::Warn);
    assert!((report.rows[0].usage_pct - 100.0).abs() < 0.01);
}

#[test]
fn fai_scan_against_nominal_detects_wear_on_turned_part() {
    let nominal = make_turned_scan(
        &[(30.0, 25.0, Some(14.0)), (50.0, 40.0, Some(14.0))],
        0.04,
        0.09,
    );
    let worn = make_turned_scan(
        &[(29.91, 25.01, Some(14.15)), (49.99, 40.0, Some(14.02))],
        0.05,
        0.11,
    );
    let report = inspect_scan_against_nominal(&worn, &nominal, 0.10);
    assert!(!report.overall_pass);
    assert_eq!(report.total_features, 6);
    let find = |name: &str| report.rows.iter().find(|r| r.name == name).unwrap();
    assert_eq!(find("step_1_od").verdict, FaiVerdict::Warn);
    assert!((find("step_1_od").deviation_mm - (-0.09)).abs() < 1e-6);
    assert_eq!(find("step_1_bore").verdict, FaiVerdict::Fail);
    assert_eq!(find("step_2_od").verdict, FaiVerdict::Pass);
    assert_eq!(find("step_2_length").verdict, FaiVerdict::Pass);
}

#[test]
fn fai_scan_against_nominal_matches_prismatic_holes_regardless_of_order() {
    let nominal = make_prismatic_scan(
        120.0,
        80.0,
        15.0,
        &[(-35.0, -20.0, 11.0), (35.0, 20.0, 11.0)],
        0.04,
    );
    let measured = make_prismatic_scan(
        120.05,
        79.96,
        15.02,
        &[(35.03, 20.01, 11.04), (-35.01, -20.02, 11.09)],
        0.05,
    );
    let report = inspect_scan_against_nominal(&measured, &nominal, 0.10);
    assert!(report.overall_pass);
    assert_eq!(report.total_features, 9);
    let h1 = report
        .rows
        .iter()
        .find(|r| r.name == "hole_1_diameter")
        .unwrap();
    assert_eq!(h1.verdict, FaiVerdict::Warn);
    assert!((h1.deviation_mm - 0.09).abs() < 1e-6);
    let h2 = report
        .rows
        .iter()
        .find(|r| r.name == "hole_2_diameter")
        .unwrap();
    assert_eq!(h2.verdict, FaiVerdict::Pass);
}

#[test]
fn tol_infer_assigns_iso286_fits_to_clean_turned_scan() {
    let scan = make_turned_scan(
        &[
            (30.0, 25.0, Some(14.0)),
            (50.0, 40.0, Some(14.0)),
            (36.0, 20.0, Some(14.0)),
        ],
        0.05,
        0.12,
    );
    let tols = infer_scan_tolerances(&scan);
    let find = |name: &str| tols.iter().find(|t| t.feature_name == name).unwrap();

    let s1 = find("step_1_od");
    assert_eq!(s1.role, FeatureRole::ExternalJournal);
    assert_eq!(s1.iso_code, "g6");
    assert!(s1.upper_mm < 0.0 && s1.lower_mm < s1.upper_mm);

    let s2 = find("step_2_od");
    assert_eq!(s2.role, FeatureRole::ExternalJournal);
    assert_eq!(s2.iso_code, "k6");
    assert!(s2.lower_mm > 0.0 && s2.upper_mm > s2.lower_mm);

    let s3 = find("step_3_od");
    assert_eq!(s3.iso_code, "g6");

    let bore = find("step_1_bore");
    assert_eq!(bore.role, FeatureRole::InternalBore);
    assert_eq!(bore.iso_code, "H7");
    assert!((bore.lower_mm - 0.0).abs() < 1e-9);
    assert!((bore.upper_mm - 0.018).abs() < 1e-6);

    let len = find("step_2_length");
    assert_eq!(len.role, FeatureRole::StructuralSpan);
    assert_eq!(len.iso_code, "ISO 2768-mK");
    assert!((len.upper_mm - 0.3).abs() < 1e-9);
}

#[test]
fn tol_infer_uses_h6_for_moderate_residual_and_iso2768_for_noisy_scan() {
    let mid = make_turned_scan(&[(30.0, 25.0, None), (50.0, 40.0, None)], 0.20, 0.35);
    let mid_tols = infer_scan_tolerances(&mid);
    assert_eq!(mid_tols[0].iso_code, "h6");
    assert!((mid_tols[0].upper_mm - 0.0).abs() < 1e-9);
    assert!(mid_tols[0].lower_mm < 0.0);

    let noisy = make_turned_scan(&[(30.0, 25.0, Some(14.0))], 0.45, 0.90);
    let noisy_tols = infer_scan_tolerances(&noisy);
    assert_eq!(noisy_tols[0].iso_code, "ISO 2768-mK");
    assert!((noisy_tols[0].upper_mm - 0.2).abs() < 1e-9);
    let bore = noisy_tols
        .iter()
        .find(|t| t.feature_name == "step_1_bore")
        .unwrap();
    assert_eq!(bore.iso_code, "ISO 2768-mK");
}

#[test]
fn tol_infer_handles_prismatic_clearance_holes_and_mounting_pitch() {
    let scan = make_prismatic_scan(
        120.0,
        80.0,
        15.0,
        &[(-35.0, -20.0, 11.0), (35.0, 20.0, 13.5)],
        0.04,
    );
    let tols = infer_scan_tolerances(&scan);
    let find = |name: &str| tols.iter().find(|t| t.feature_name == name).unwrap();

    let width = find("block_width");
    assert_eq!(width.role, FeatureRole::StructuralSpan);
    assert!((width.upper_mm - 0.3).abs() < 1e-9);
    assert!((find("block_depth").upper_mm - 0.2).abs() < 1e-9);

    let h1 = find("hole_1_diameter");
    assert_eq!(h1.role, FeatureRole::ClearanceHole);
    assert_eq!(h1.iso_code, "H12");
    assert!(h1.rationale.contains("M10"));
    assert!((h1.lower_mm - 0.0).abs() < 1e-9 && h1.upper_mm > 0.1);

    let h2 = find("hole_2_diameter");
    assert!(h2.rationale.contains("M12"));

    let pitch = find("pitch_hole_1_to_2");
    assert_eq!(pitch.role, FeatureRole::MountingPitch);
    assert_eq!(pitch.iso_code, "ISO 2768-mK");
    assert!((pitch.nominal_mm - 80.62).abs() < 0.05);
    assert!((pitch.upper_mm - 0.3).abs() < 1e-9);
}

#[test]
fn iso2768_mk_table_matches_every_nominal_band() {
    use super::tol_infer::iso2768_mk_tol_mm;
    let cases = [
        (2.0, 0.1),
        (3.0, 0.1),
        (6.0, 0.1),
        (18.0, 0.2),
        (30.0, 0.2),
        (80.0, 0.3),
        (120.0, 0.3),
        (250.0, 0.5),
        (400.0, 0.5),
        (750.0, 0.8),
        (1000.0, 0.8),
        (1500.0, 1.2),
        (2000.0, 1.2),
    ];
    for (nominal, expected) in cases {
        let got = iso2768_mk_tol_mm(nominal);
        assert!(
            (got - expected).abs() < 1e-9,
            "nominal={nominal}: got={got}, expected={expected}"
        );
    }
}
