use arc_cad::mcad::lift_verify::{AmbiguityQuestion, OrthoViewId};
use arc_cad::mcad::rebuild_score::{
    FactKind, GroundTruthFact, RebuildGapKind, SheetObservation, grade_drawing_pack_rebuildability,
};

const MIN_FEATURE_MM: f64 = 4.0;
const MIN_TEXT_MM: f64 = 2.5;

fn fact(
    id: &str,
    owner: &str,
    kind: FactKind,
    expected_value: &str,
    numeric_val: Option<f64>,
    tolerance: f64,
    critical_for_assembly: bool,
) -> GroundTruthFact {
    GroundTruthFact {
        id: id.to_owned(),
        owner: owner.to_owned(),
        kind,
        expected_value: expected_value.to_owned(),
        numeric_val,
        tolerance,
        critical_for_assembly,
    }
}

#[derive(Clone, Copy)]
struct SheetView<'a> {
    sheet_id: &'a str,
    view_name: &'a str,
    scale_ratio: f64,
    text_mm: f64,
}

fn obs(
    sv: SheetView<'_>,
    feature_size_mm: f64,
    observed_fact_id: &str,
    observed_value: &str,
    observed_numeric: Option<f64>,
) -> SheetObservation {
    SheetObservation {
        sheet_id: sv.sheet_id.to_owned(),
        view_name: sv.view_name.to_owned(),
        scale_ratio: sv.scale_ratio,
        feature_size_mm,
        observed_fact_id: observed_fact_id.to_owned(),
        observed_value: observed_value.to_owned(),
        observed_numeric,
        readable_text_mm: sv.text_mm,
    }
}

fn delta_robot_ground_truth() -> Vec<GroundTruthFact> {
    vec![
        fact("base_plate_od", "base_plate", FactKind::PartDimension, "520 mm", Some(520.0), 0.2, true),
        fact("effector_radius", "end_effector", FactKind::PartDimension, "62 mm", Some(62.0), 0.1, true),
        fact("shoulder_bearing_fit", "shoulder_joint", FactKind::BearingFit, "Ø50 H7/k6", Some(50.0), 0.02, true),
        fact("elbow_rod_end", "elbow_joint", FactKind::PartDimension, "12 mm", Some(12.0), 0.05, true),
        fact("cheek_bolt_m12", "motor_cheek", FactKind::BoltFastener, "M12x1.75 class 10.9", Some(12.0), 0.05, true),
        fact("bicep_length", "upper_arm", FactKind::LinkLength, "350 mm", Some(350.0), 0.1, true),
        fact("forearm_length", "lower_rod_pair", FactKind::LinkLength, "800 mm", Some(800.0), 0.1, true),
        fact("shoulder_angle_limit", "upper_arm", FactKind::AngleLimit, "-30..+85 deg", None, 0.5, true),
        fact("rod_spacing", "lower_rod_pair", FactKind::RodSpacing, "124 mm", Some(124.0), 0.1, true),
        fact("bearing_seat_ra", "shoulder_joint", FactKind::SurfaceFinish, "Ra 0.8 um", Some(0.8), 0.05, false),
        fact("seat_concentricity", "shoulder_joint", FactKind::GdtTolerance, "0.02 mm datum A", Some(0.02), 0.005, true),
        fact("base_mount_pcd", "base_plate", FactKind::MountingPattern, "6xØ10.5 PCD 480 mm", Some(480.0), 0.1, true),
        fact("arm_material", "upper_arm", FactKind::MaterialSpec, "6061-T6 anodized", None, 0.0, false),
        fact("three_arm_symmetry", "delta_assembly", FactKind::SymmetryRepeat, "3x120 deg equal", Some(120.0), 0.05, true),
    ]
}

#[test]
fn single_one_to_five_sheet_fails_honestly() {
    let gt = delta_robot_ground_truth();
    let ga_front = SheetView { sheet_id: "S1_GA_1_5", view_name: "Front", scale_ratio: 0.2, text_mm: 3.0 };
    let ga_section = SheetView { sheet_id: "S1_GA_1_5", view_name: "Section", scale_ratio: 0.2, text_mm: 3.0 };
    let ga_small_text = SheetView { sheet_id: "S1_GA_1_5", view_name: "Section", scale_ratio: 0.2, text_mm: 2.5 };
    let ga_tiny_text = SheetView { sheet_id: "S1_GA_1_5", view_name: "Front", scale_ratio: 0.2, text_mm: 1.8 };
    let single_sheet = vec![
        obs(ga_front, 520.0, "base_plate_od", "520 mm", Some(520.0)),
        obs(ga_front, 350.0, "bicep_length", "350 mm", Some(350.0)),
        obs(ga_section, 800.0, "forearm_length", "800 mm", Some(800.0)),
        obs(ga_small_text, 12.0, "elbow_rod_end", "12 mm", Some(12.0)),
        obs(ga_front, 124.0, "rod_spacing", "80 mm", Some(80.0)),
        obs(ga_tiny_text, 10.0, "seat_concentricity", "0.02 mm datum A", Some(0.02)),
        obs(ga_front, 480.0, "base_mount_pcd", "6xØ10.5 PCD 480 mm", Some(480.0)),
    ];
    let ambiguities = vec![AmbiguityQuestion {
        feature_label: "cheek_plate_thickness".to_owned(),
        view: OrthoViewId::Front,
        question: "Cheek plate thickness is unspecified in the single 1:5 sheet.".to_owned(),
        candidates: vec!["specify_thickness_mm".to_owned()],
    }];

    let report = grade_drawing_pack_rebuildability(
        &gt,
        &single_sheet,
        &ambiguities,
        MIN_FEATURE_MM,
        MIN_TEXT_MM,
    );

    assert!(!report.assembly_buildable);
    assert_eq!(report.total_facts, 14);
    assert_eq!(report.rebuilt_correctly, 4);
    assert!(report.rebuildability_pct < 50.0);

    let elbow_gap = report.gaps.iter().find(|g| g.fact_id == "elbow_rod_end");
    assert!(elbow_gap.is_some());
    if let Some(g) = elbow_gap {
        match g.kind {
            RebuildGapKind::UnreadableScale { paper_mm, min_required_mm } => {
                assert!((paper_mm - 2.4).abs() < 1e-9);
                assert!((min_required_mm - MIN_FEATURE_MM).abs() < 1e-9);
            }
            _ => unreachable!(),
        }
        assert!(g.remediation.contains("~1:1"));
    }

    let bolt_gap = report.gaps.iter().find(|g| g.fact_id == "cheek_bolt_m12");
    assert!(matches!(bolt_gap.map(|g| &g.kind), Some(RebuildGapKind::MissingFromAllSheets)));

    let fit_gap = report.gaps.iter().find(|g| g.fact_id == "shoulder_bearing_fit");
    assert!(matches!(fit_gap.map(|g| &g.kind), Some(RebuildGapKind::MissingFromAllSheets)));
    assert!(fit_gap.is_some_and(|g| g.remediation.contains("~1:1 joint section sheet")));

    let spacing_gap = report.gaps.iter().find(|g| g.fact_id == "rod_spacing");
    assert!(matches!(
        spacing_gap.map(|g| &g.kind),
        Some(RebuildGapKind::ValueDisagreement { expected, observed })
            if expected == "124 mm" && observed == "80 mm"
    ));

    let conc_gap = report.gaps.iter().find(|g| g.fact_id == "seat_concentricity");
    assert!(matches!(conc_gap.map(|g| &g.kind), Some(RebuildGapKind::UnreadableScale { .. })));

    let amb_gap = report.gaps.iter().find(|g| g.fact_id == "cheek_plate_thickness");
    assert!(matches!(amb_gap.map(|g| &g.kind), Some(RebuildGapKind::AmbiguousProjection { .. })));

    assert!(!report.blind_reconstructed_map.contains_key("elbow_rod_end"));
    assert!(!report.blind_reconstructed_map.contains_key("cheek_bolt_m12"));
    assert!(!report.blind_reconstructed_map.contains_key("shoulder_bearing_fit"));
    assert_eq!(
        report.blind_reconstructed_map.get("rod_spacing").map(String::as_str),
        Some("80 mm")
    );
}

#[test]
fn proper_multi_sheet_delta_pack_scores_hundred_percent() {
    let gt = delta_robot_ground_truth();
    let ga_front = SheetView { sheet_id: "S1_GA_1_5", view_name: "Front", scale_ratio: 0.2, text_mm: 3.5 };
    let ga_top = SheetView { sheet_id: "S1_GA_1_5", view_name: "Top", scale_ratio: 0.2, text_mm: 3.5 };
    let ga_unreadable = SheetView { sheet_id: "S1_GA_1_5", view_name: "Front", scale_ratio: 0.2, text_mm: 2.5 };
    let motion_elev = SheetView { sheet_id: "S2_MOTION_1_5", view_name: "Elevation", scale_ratio: 0.2, text_mm: 3.5 };
    let motion_env = SheetView { sheet_id: "S2_MOTION_1_5", view_name: "Envelope", scale_ratio: 0.2, text_mm: 3.5 };
    let shoulder_sec = SheetView { sheet_id: "S3_SHOULDER_1_1", view_name: "Section_AA", scale_ratio: 1.0, text_mm: 3.0 };
    let shoulder_det = SheetView { sheet_id: "S3_SHOULDER_1_1", view_name: "Detail_B", scale_ratio: 1.0, text_mm: 3.0 };
    let elbow_sec = SheetView { sheet_id: "S4_ELBOW_1_1", view_name: "Section_CC", scale_ratio: 1.0, text_mm: 3.0 };
    let part_det = SheetView { sheet_id: "S5_PART_DETAIL_1_2", view_name: "TitleBlock", scale_ratio: 0.5, text_mm: 3.5 };
    let multi_sheet = vec![
        obs(ga_front, 520.0, "base_plate_od", "520 mm", Some(520.0)),
        obs(ga_top, 62.0, "effector_radius", "62 mm", Some(62.0)),
        obs(ga_top, 120.0, "three_arm_symmetry", "3x120 deg equal", Some(120.0)),
        obs(ga_top, 480.0, "base_mount_pcd", "6xØ10.5 PCD 480 mm", Some(480.0)),
        obs(motion_elev, 350.0, "bicep_length", "350 mm", Some(350.0)),
        obs(motion_elev, 800.0, "forearm_length", "800 mm", Some(800.0)),
        obs(motion_env, 115.0, "shoulder_angle_limit", "-30..+85 deg", None),
        obs(shoulder_sec, 50.0, "shoulder_bearing_fit", "Ø50 H7/k6", Some(50.0)),
        obs(shoulder_sec, 12.0, "cheek_bolt_m12", "M12x1.75 class 10.9", Some(12.0)),
        obs(shoulder_det, 20.0, "bearing_seat_ra", "Ra 0.8 um", Some(0.8)),
        obs(shoulder_det, 50.0, "seat_concentricity", "0.02 mm datum A", Some(0.02)),
        obs(ga_unreadable, 12.0, "elbow_rod_end", "12 mm", Some(12.0)),
        obs(elbow_sec, 12.0, "elbow_rod_end", "12 mm", Some(12.0)),
        obs(elbow_sec, 124.0, "rod_spacing", "124 mm", Some(124.0)),
        obs(part_det, 40.0, "arm_material", "6061-T6 anodized", None),
    ];

    let report = grade_drawing_pack_rebuildability(
        &gt,
        &multi_sheet,
        &[],
        MIN_FEATURE_MM,
        MIN_TEXT_MM,
    );

    assert!(report.assembly_buildable);
    assert_eq!(report.total_facts, 14);
    assert_eq!(report.rebuilt_correctly, 14);
    assert!((report.rebuildability_pct - 100.0).abs() < 1e-12);
    assert!(report.gaps.is_empty());
    assert_eq!(report.blind_reconstructed_map.len(), 14);
}

#[test]
fn catches_iso_fit_class_mismatch_and_cross_sheet_conflict() {
    let gt = vec![
        fact("bore_fit", "housing", FactKind::BearingFit, "Ø50 H7/k6", Some(50.0), 0.02, true),
        fact("span_len", "frame", FactKind::PartDimension, "200 mm", Some(200.0), 0.1, true),
    ];
    let s1_sec = SheetView { sheet_id: "S1", view_name: "Section", scale_ratio: 1.0, text_mm: 3.0 };
    let s1_front = SheetView { sheet_id: "S1", view_name: "Front", scale_ratio: 0.5, text_mm: 3.0 };
    let s2_top = SheetView { sheet_id: "S2", view_name: "Top", scale_ratio: 0.5, text_mm: 3.0 };
    let sheets = vec![
        obs(s1_sec, 50.0, "bore_fit", "Ø50 H7/g6", Some(50.0)),
        obs(s1_front, 200.0, "span_len", "200 mm", Some(200.0)),
        obs(s2_top, 200.0, "span_len", "205 mm", Some(205.0)),
    ];

    let report = grade_drawing_pack_rebuildability(&gt, &sheets, &[], MIN_FEATURE_MM, MIN_TEXT_MM);

    assert!(!report.assembly_buildable);
    assert_eq!(report.rebuilt_correctly, 0);
    assert_eq!(report.gaps.len(), 2);
    assert!(matches!(
        report.gaps.first().map(|g| &g.kind),
        Some(RebuildGapKind::ValueDisagreement { expected, observed })
            if expected == "Ø50 H7/k6" && observed == "Ø50 H7/g6"
    ));
    assert!(matches!(
        report.gaps.get(1).map(|g| &g.kind),
        Some(RebuildGapKind::ValueDisagreement { expected, observed })
            if expected == "200 mm" && observed == "205 mm"
    ));
}

#[test]
fn non_critical_single_gap_over_99_9_percent_still_buildable() {
    let mut gt = Vec::new();
    let mut sheets = Vec::new();
    let s1_det = SheetView { sheet_id: "S1", view_name: "Detail", scale_ratio: 1.0, text_mm: 3.0 };
    for i in 0..1001_usize {
        let id = format!("f_{i}");
        let critical = i != 1000;
        gt.push(fact(&id, "assy", FactKind::PartDimension, "100 mm", Some(100.0), 0.1, critical));
        if critical {
            sheets.push(obs(s1_det, 100.0, &id, "100 mm", Some(100.0)));
        }
    }

    let report = grade_drawing_pack_rebuildability(&gt, &sheets, &[], MIN_FEATURE_MM, MIN_TEXT_MM);

    assert_eq!(report.total_facts, 1001);
    assert_eq!(report.rebuilt_correctly, 1000);
    assert!(report.rebuildability_pct >= 99.9);
    assert_eq!(report.gaps.len(), 1);
    assert!(report.assembly_buildable);
}

#[test]
fn ambiguity_alone_blocks_assembly_buildable_and_empty_truth_passes() {
    let ok = grade_drawing_pack_rebuildability(&[], &[], &[], MIN_FEATURE_MM, MIN_TEXT_MM);
    assert!(ok.assembly_buildable);
    assert!((ok.rebuildability_pct - 100.0).abs() < 1e-12);
    assert!(ok.gaps.is_empty());

    let amb = vec![AmbiguityQuestion {
        feature_label: "boss_hole".to_owned(),
        view: OrthoViewId::Top,
        question: "Through hole or blind hole?".to_owned(),
        candidates: vec!["through_hole".to_owned(), "blind_hole".to_owned()],
    }];
    let blocked = grade_drawing_pack_rebuildability(&[], &[], &amb, MIN_FEATURE_MM, MIN_TEXT_MM);
    assert!(!blocked.assembly_buildable);
    assert_eq!(blocked.gaps.len(), 1);
}
