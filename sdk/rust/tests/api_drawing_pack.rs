use arc_sdk::drawing_pack::{
    DrawingPackagePlan, MachinePackInput, PackFactCategory, PackJointSpec, PackPartSpec,
    PartSource, RequiredFact, SheetKind, SymmetryGroup, plan_drawing_package,
};

fn part(
    id: &str,
    name: &str,
    source: PartSource,
    span_mm: f64,
    min_feature_mm: f64,
    quantity: u32,
    symmetry_group: Option<&str>,
) -> PackPartSpec {
    PackPartSpec {
        part_id: id.to_owned(),
        name: name.to_owned(),
        source,
        span_mm,
        min_feature_mm,
        quantity,
        symmetry_group: symmetry_group.map(str::to_owned),
    }
}

fn joint(
    id: &str,
    name: &str,
    parts: &[&str],
    cluster_span_mm: f64,
    min_feature_mm: f64,
    is_kinematic: bool,
    range_deg: Option<(f64, f64)>,
) -> PackJointSpec {
    PackJointSpec {
        joint_id: id.to_owned(),
        name: name.to_owned(),
        parts: parts.iter().map(|s| (*s).to_owned()).collect(),
        cluster_span_mm,
        min_feature_mm,
        is_kinematic,
        range_deg,
    }
}

fn fact(id: &str, owner: &str, min_feature_mm: f64, category: PackFactCategory) -> RequiredFact {
    RequiredFact {
        fact_id: id.to_owned(),
        owner: owner.to_owned(),
        min_feature_mm,
        category,
    }
}

fn delta_robot_input() -> MachinePackInput {
    use PackFactCategory::{Envelope, Fastener, FinishGdt, JointFit, Kinematic, PartGeometry};
    use PartSource::{Manufactured, Purchased};
    MachinePackInput {
        machine_name: "Delta Robot D3".to_owned(),
        overall_span_mm: 920.0,
        parts: vec![
            part("base_plate", "Base Plate", Manufactured, 420.0, 10.0, 1, None),
            part("cheek", "Motor Cheek", Manufactured, 140.0, 5.0, 3, Some("delta_legs")),
            part("upper_arm", "Upper Arm", Manufactured, 270.0, 6.0, 3, Some("delta_legs")),
            part("platform", "Moving Platform", Manufactured, 160.0, 6.0, 1, None),
            part("bearing_6805", "Bearing 6805-2RS", Purchased, 37.0, 4.0, 6, None),
            part("m5_shcs", "M5x16 SHCS", Purchased, 16.0, 5.0, 18, None),
        ],
        joints: vec![
            joint("shoulder_joint", "Shoulder", &["cheek", "upper_arm", "bearing_6805", "m5_shcs"], 110.0, 4.5, true, Some((-45.0, 70.0))),
            joint("elbow_joint", "Elbow", &["upper_arm", "bearing_6805", "m5_shcs"], 85.0, 4.2, true, Some((-60.0, 60.0))),
            joint("platform_joint", "Platform", &["platform", "m5_shcs"], 95.0, 4.0, true, Some((-35.0, 35.0))),
        ],
        symmetries: vec![SymmetryGroup {
            group_id: "delta_legs".to_owned(),
            count: 3,
            angular_step_deg: 120.0,
            representative_part: "upper_arm".to_owned(),
            flatten_rotation_deg: 120.0,
        }],
        has_kinematics: true,
        facts: vec![
            fact("env_overall_reach", "delta", 30.0, Envelope),
            fact("env_mount_bcd", "base_plate", 24.0, Envelope),
            fact("kin_arm_length", "upper_arm", 25.0, Kinematic),
            fact("kin_shoulder_range", "shoulder_joint", 20.0, Kinematic),
            fact("jnt_shoulder_bearing_fit", "shoulder_joint", 4.5, JointFit),
            fact("jnt_elbow_pin_fit", "elbow_joint", 4.2, JointFit),
            fact("jnt_platform_ball_fit", "platform_joint", 4.0, JointFit),
            fact("fast_shoulder_m5", "m5_shcs", 5.0, Fastener),
            fact("fast_bearing_seat", "bearing_6805", 4.0, JointFit),
            fact("prt_base_plate_profile", "base_plate", 10.0, PartGeometry),
            fact("prt_cheek_bore_ra", "cheek", 5.0, FinishGdt),
            fact("prt_upper_arm_datum", "upper_arm", 6.0, FinishGdt),
            fact("prt_platform_flatness", "platform", 6.0, FinishGdt),
        ],
    }
}

fn gearbox_input() -> MachinePackInput {
    use PackFactCategory::{Envelope, Fastener, FinishGdt, JointFit, PartGeometry};
    use PartSource::{Manufactured, Purchased};
    MachinePackInput {
        machine_name: "Two-Stage Helical Gearbox".to_owned(),
        overall_span_mm: 460.0,
        parts: vec![
            part("housing", "Gearbox Housing", Manufactured, 360.0, 8.0, 1, None),
            part("input_pinion", "Input Pinion", Manufactured, 140.0, 5.0, 1, None),
            part("driven_gear", "Driven Gear", Manufactured, 240.0, 6.0, 1, None),
            part("bearing_6206", "Bearing 6206", Purchased, 62.0, 6.0, 4, None),
            part("m8_bolt", "M8x25 Hex Bolt", Purchased, 25.0, 5.5, 12, None),
        ],
        joints: vec![joint(
            "main_shaft_bearing",
            "Main Shaft Bearing",
            &["housing", "driven_gear", "bearing_6206", "m8_bolt"],
            130.0,
            5.5,
            false,
            None,
        )],
        symmetries: Vec::new(),
        has_kinematics: false,
        facts: vec![
            fact("env_gearbox_length", "gearbox", 16.0, Envelope),
            fact("jnt_bearing_bore_fit", "main_shaft_bearing", 5.5, JointFit),
            fact("fast_flange_m8", "m8_bolt", 5.5, Fastener),
            fact("prt_housing_datum", "housing", 8.0, FinishGdt),
            fact("prt_pinion_tooth_ra", "input_pinion", 5.0, PartGeometry),
            fact("prt_driven_gear_runout", "driven_gear", 6.0, FinishGdt),
        ],
    }
}

fn assert_all_covered_facts_readable(input: &MachinePackInput, plan: &DrawingPackagePlan) {
    for sheet in &plan.sheets {
        for fid in &sheet.covered_facts {
            let req = input.facts.iter().find(|f| &f.fact_id == fid);
            assert!(req.is_some(), "missing fact {fid}");
            if let Some(f) = req {
                assert!(
                    f.min_feature_mm * sheet.scale_ratio >= 4.0,
                    "fact {fid} on {} has {} * {} < 4.0",
                    sheet.sheet_id,
                    f.min_feature_mm,
                    sheet.scale_ratio
                );
            }
        }
    }
}

#[test]
fn delta_robot_decomposes_into_ga_motion_sections_and_manufactured_details() {
    let input = delta_robot_input();
    let plan = plan_drawing_package(&input);

    assert!(plan.all_facts_readable, "uncovered: {:?}", plan.uncovered_facts);
    assert!((plan.fact_coverage_pct - 100.0).abs() < 1e-6);
    assert!(plan.uncovered_facts.is_empty());
    assert_all_covered_facts_readable(&input, &plan);

    let ga = plan.sheets.first();
    assert!(ga.is_some());
    if let Some(s) = ga {
        assert_eq!(s.kind, SheetKind::GeneralArrangement);
        assert_eq!(s.sheet_no, 1);
        assert_eq!(s.folded_symmetry_label.as_deref(), Some("3x"));
        assert_eq!(s.flattened_angle_deg, Some(120.0));
        assert_eq!(s.scale_str, "1:5");
    }

    assert_eq!(
        plan.sheets.iter().filter(|s| s.kind == SheetKind::MotionDiagram).count(),
        1
    );

    let sections: Vec<&str> = plan
        .sheets
        .iter()
        .filter(|s| s.kind == SheetKind::JointSection)
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(sections.len(), 3);
    assert!(sections.iter().any(|t| t.contains("Shoulder")));
    assert!(sections.iter().any(|t| t.contains("Elbow")));
    assert!(sections.iter().any(|t| t.contains("Platform")));
    for sheet in plan.sheets.iter().filter(|s| s.kind == SheetKind::JointSection) {
        assert_eq!(sheet.scale_str, "1:1");
    }

    let details: Vec<&str> = plan
        .sheets
        .iter()
        .filter(|s| s.kind == SheetKind::PartDetail)
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(details.len(), 4);
    assert!(details.iter().any(|t| t.contains("Base Plate")));
    assert!(details.iter().any(|t| t.contains("Motor Cheek")));
    assert!(details.iter().any(|t| t.contains("Upper Arm")));
    assert!(details.iter().any(|t| t.contains("Moving Platform")));
    assert!(!details.iter().any(|t| t.contains("Bearing 6805")));
    assert!(!details.iter().any(|t| t.contains("M5x16 SHCS")));
    assert_eq!(plan.sheets.len(), 9);
}

#[test]
fn gearbox_emits_planar_ga_section_and_manufactured_details_only() {
    let input = gearbox_input();
    let plan = plan_drawing_package(&input);

    assert!(plan.all_facts_readable, "uncovered: {:?}", plan.uncovered_facts);
    assert!((plan.fact_coverage_pct - 100.0).abs() < 1e-6);
    assert!(plan.uncovered_facts.is_empty());
    assert_all_covered_facts_readable(&input, &plan);

    let ga = plan.sheets.first();
    assert!(ga.is_some());
    if let Some(s) = ga {
        assert_eq!(s.kind, SheetKind::GeneralArrangement);
        assert_eq!(s.folded_symmetry_label, None);
        assert_eq!(s.flattened_angle_deg, None);
        assert_eq!(s.scale_str, "1:2");
    }

    assert_eq!(
        plan.sheets.iter().filter(|s| s.kind == SheetKind::MotionDiagram).count(),
        0
    );
    assert_eq!(
        plan.sheets.iter().filter(|s| s.kind == SheetKind::JointSection).count(),
        1
    );

    let details: Vec<&str> = plan
        .sheets
        .iter()
        .filter(|s| s.kind == SheetKind::PartDetail)
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(details.len(), 3);
    assert!(details.iter().any(|t| t.contains("Gearbox Housing")));
    assert!(details.iter().any(|t| t.contains("Input Pinion")));
    assert!(details.iter().any(|t| t.contains("Driven Gear")));
    assert!(!details.iter().any(|t| t.contains("M8x25 Hex Bolt")));
    assert!(!details.iter().any(|t| t.contains("Bearing 6206")));
    for sheet in plan.sheets.iter().filter(|s| s.kind == SheetKind::PartDetail) {
        assert!(matches!(sheet.scale_str.as_str(), "1:1" | "1:2"));
    }
    assert_eq!(plan.sheets.len(), 5);
}

#[test]
fn unreadable_feature_even_at_one_to_one_is_reported_as_uncovered() {
    let input = MachinePackInput {
        machine_name: "Sensor Bracket".to_owned(),
        overall_span_mm: 120.0,
        parts: vec![part("bracket", "Bracket", PartSource::Manufactured, 120.0, 1.5, 1, None)],
        joints: Vec::new(),
        symmetries: Vec::new(),
        has_kinematics: false,
        facts: vec![
            fact("env_width", "bracket", 12.0, PackFactCategory::Envelope),
            fact("micro_chamfer", "bracket", 1.5, PackFactCategory::PartGeometry),
        ],
    };

    let plan = plan_drawing_package(&input);
    assert!(!plan.all_facts_readable);
    assert_eq!(plan.uncovered_facts, vec!["micro_chamfer".to_owned()]);
    assert!((plan.fact_coverage_pct - 50.0).abs() < 1e-6);
}
