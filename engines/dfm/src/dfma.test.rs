use super::{
    DfmaFindingKind, DfmaItem, EssentialReason, FasteningMethod, FdmGeometry, FdmMaterial,
    FdmSettings, HandlingClass, InsertionClass, InspectionGate, ProcessStep, StationKind,
    SymmetryClass, estimate_fdm, format_routing_markdown, plan_routing, score_assembly,
};

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() < tol
}

#[test]
fn boothroyd_dewhurst_exact_formula_and_snap_fit_lift() {
    let before = vec![
        DfmaItem {
            name: "base_enclosure".to_owned(),
            repeat_count: 1,
            handling: HandlingClass::TwoHandsHeavy,
            symmetry: SymmetryClass::Asymmetric,
            insertion: InsertionClass::DropInClear,
            fastening: FasteningMethod::None,
            essential: EssentialReason::BasePart,
        },
        DfmaItem {
            name: "top_cover".to_owned(),
            repeat_count: 1,
            handling: HandlingClass::EasyOneHand,
            symmetry: SymmetryClass::TwoFold,
            insertion: InsertionClass::DropInClear,
            fastening: FasteningMethod::None,
            essential: EssentialReason::ServiceAccess,
        },
        DfmaItem {
            name: "threaded_fastener".to_owned(),
            repeat_count: 6,
            handling: HandlingClass::EasyOneHand,
            symmetry: SymmetryClass::Axisymmetric,
            insertion: InsertionClass::HoldDownThreaded,
            fastening: FasteningMethod::Threaded,
            essential: EssentialReason::NonEssentialConsolidatable,
        },
    ];

    let report_before = score_assembly(&before, 60.0);
    assert_eq!(report_before.total_parts, 8);
    assert_eq!(report_before.min_part_count, 2);
    let expected_eff = (3.0 * f64::from(report_before.min_part_count)) / report_before.total_time_s;
    assert!(close(report_before.efficiency, expected_eff, 1e-12));
    assert!(report_before.efficiency < 0.15);
    assert!(
        report_before
            .findings
            .iter()
            .any(|f| f.kind == DfmaFindingKind::NonEssentialFastener)
    );
    assert!(
        report_before
            .findings
            .iter()
            .any(|f| f.kind == DfmaFindingKind::LowEfficiencyAssembly)
    );
    let expected_cost = (report_before.total_time_s / 3600.0) * 60.0;
    assert!(close(report_before.labor_cost, expected_cost, 1e-12));

    let after = vec![
        DfmaItem {
            name: "base_enclosure".to_owned(),
            repeat_count: 1,
            handling: HandlingClass::EasyOneHand,
            symmetry: SymmetryClass::Axisymmetric,
            insertion: InsertionClass::SelfLocatingSnap,
            fastening: FasteningMethod::SnapFit,
            essential: EssentialReason::BasePart,
        },
        DfmaItem {
            name: "snap_cover".to_owned(),
            repeat_count: 1,
            handling: HandlingClass::EasyOneHand,
            symmetry: SymmetryClass::Axisymmetric,
            insertion: InsertionClass::SelfLocatingSnap,
            fastening: FasteningMethod::SnapFit,
            essential: EssentialReason::ServiceAccess,
        },
    ];

    let report_after = score_assembly(&after, 60.0);
    assert_eq!(report_after.total_parts, 2);
    assert_eq!(report_after.min_part_count, 2);
    assert!(close(report_after.total_time_s, 6.0, 1e-12));
    assert!(close(report_after.efficiency, 1.0, 1e-12));
    assert!(report_after.efficiency > report_before.efficiency * 5.0);
    assert!(
        !report_after
            .findings
            .iter()
            .any(|f| f.kind == DfmaFindingKind::NonEssentialFastener)
    );
    assert!(
        !report_after
            .findings
            .iter()
            .any(|f| f.kind == DfmaFindingKind::NonEssentialPart)
    );
}

#[test]
fn dfma_ranks_findings_and_flags_tangling_parts() {
    let items = vec![
        DfmaItem {
            name: "retaining_clip".to_owned(),
            repeat_count: 4,
            handling: HandlingClass::TangleNest,
            symmetry: SymmetryClass::Asymmetric,
            insertion: InsertionClass::BlindObstructedPress,
            fastening: FasteningMethod::PressFit,
            essential: EssentialReason::DifferentMaterial,
        },
        DfmaItem {
            name: "extra_spacer".to_owned(),
            repeat_count: 1,
            handling: HandlingClass::EasyOneHand,
            symmetry: SymmetryClass::Axisymmetric,
            insertion: InsertionClass::DropInClear,
            fastening: FasteningMethod::None,
            essential: EssentialReason::NonEssentialConsolidatable,
        },
    ];
    let report = score_assembly(&items, 45.0);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == DfmaFindingKind::TanglingPart)
    );
    for pair in report.findings.windows(2) {
        if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
            assert!(a.time_saving_s >= b.time_saving_s);
        }
    }
}

#[test]
fn fdm_full_infill_matches_volume_times_density_exactly() {
    let geom = FdmGeometry {
        part_volume_mm3: 48_000.0,
        surface_area_mm2: 11_200.0,
        z_height_mm: 24.0,
        overhang_area_mm2: 0.0,
        bbox_xy_mm: [80.0, 40.0],
    };
    let settings = FdmSettings {
        layer_height_mm: 0.2,
        nozzle_mm: 0.4,
        wall_loops: 3,
        top_bottom_layers: 4,
        infill_ratio: 1.0,
        print_speed_mm_s: 150.0,
        support_density: 0.0,
        machine_rate_per_hr: 4.0,
    };
    let est = estimate_fdm(FdmMaterial::Pla, &geom, &settings);
    let expected_mass_g = geom.part_volume_mm3 * 0.001 * FdmMaterial::Pla.props().density_g_cm3;
    assert!(close(est.total_volume_mm3, geom.part_volume_mm3, 1e-9));
    assert!(close(est.filament_mass_g, expected_mass_g, 1e-9));
    assert!(close(est.support_volume_mm3, 0.0, 1e-12));
    assert_eq!(est.layer_count, 120);
}

#[test]
fn fdm_bracket_shell_infill_and_flow_cap() {
    let bracket = FdmGeometry {
        part_volume_mm3: 100_000.0,
        surface_area_mm2: 16_000.0,
        z_height_mm: 20.0,
        overhang_area_mm2: 0.0,
        bbox_xy_mm: [100.0, 50.0],
    };
    let fast = FdmSettings {
        layer_height_mm: 0.2,
        nozzle_mm: 0.4,
        wall_loops: 3,
        top_bottom_layers: 4,
        infill_ratio: 0.20,
        print_speed_mm_s: 400.0,
        support_density: 0.0,
        machine_rate_per_hr: 3.5,
    };

    let pla = estimate_fdm(FdmMaterial::Pla, &bracket, &fast);
    assert!(close(pla.shell_volume_mm3, 15_200.0, 1e-9));
    assert!(close(pla.infill_volume_mm3, 16_960.0, 1e-9));
    assert!(close(pla.total_volume_mm3, 32_160.0, 1e-9));
    assert!(close(pla.filament_mass_g, 39.8784, 1e-6));
    assert!(close(pla.effective_flow_mm3_s, 21.0, 1e-12));
    assert_eq!(pla.layer_count, 100);
    assert!(pla.print_time_min > 25.0 && pla.print_time_min < 45.0);

    let pa12 = estimate_fdm(FdmMaterial::Pa12Cf, &bracket, &fast);
    assert!(close(pa12.effective_flow_mm3_s, 12.0, 1e-12));
    assert!(pa12.print_time_min > pla.print_time_min);
    assert!(pa12.filament_mass_g < pla.filament_mass_g);
    assert!(pa12.material_cost > pla.material_cost * 3.5);
    assert!(close(
        pa12.total_cost,
        pa12.material_cost + pa12.machine_cost,
        1e-12
    ));
}

#[test]
fn iso9001_routing_scrap_cascade_bottleneck_and_markdown() {
    let steps = vec![
        ProcessStep {
            op_code: "OP10".to_owned(),
            name: "Cut Stock".to_owned(),
            station: StationKind::Saw,
            setup_min: 10.0,
            cycle_min: 0.5,
            scrap_rate: 0.0,
            inspection_gate: InspectionGate::None,
            rate_per_hr: 0.0,
        },
        ProcessStep {
            op_code: "OP20".to_owned(),
            name: "Mill Profile".to_owned(),
            station: StationKind::CncMill,
            setup_min: 30.0,
            cycle_min: 4.0,
            scrap_rate: 0.02,
            inspection_gate: InspectionGate::FirstArticle,
            rate_per_hr: 0.0,
        },
        ProcessStep {
            op_code: "OP30".to_owned(),
            name: "CMM Verify".to_owned(),
            station: StationKind::InspectCmm,
            setup_min: 15.0,
            cycle_min: 1.0,
            scrap_rate: 0.05,
            inspection_gate: InspectionGate::FinalQms,
            rate_per_hr: 100.0,
        },
    ];

    let plan = plan_routing(&steps, 100);
    assert_eq!(plan.target_qty, 100);
    assert_eq!(plan.start_qty, 109);
    let op10 = plan.steps.first();
    let op20 = plan.steps.get(1);
    let op30 = plan.steps.get(2);
    assert_eq!(op30.map(|s| (s.start_qty, s.good_qty)), Some((106, 100)));
    assert_eq!(op20.map(|s| (s.start_qty, s.good_qty)), Some((109, 106)));
    assert_eq!(op10.map(|s| (s.start_qty, s.good_qty)), Some((109, 109)));
    assert_eq!(plan.bottleneck_op, "OP20");
    assert!(close(plan.bottleneck_min, 30.0 + 109.0 * 4.0, 1e-9));
    assert_eq!(op20.map(|s| s.is_bottleneck), Some(true));
    assert_eq!(op10.map(|s| s.is_bottleneck), Some(false));
    assert_eq!(plan.station_loads.len(), 3);

    let md = format_routing_markdown(&plan);
    assert!(md.contains("| Op | Operation | Station |"));
    assert!(md.contains("| OP10 | Cut Stock | Saw | 109 | 109 |"));
    assert!(md.contains("| OP20 | Mill Profile | CNC Mill | 109 | 106 |"));
    assert!(md.contains("| OP30 | CMM Verify | Inspect CMM | 106 | 100 |"));
    assert!(md.contains("| YES |"));
    assert!(md.contains("Bottleneck: OP20"));
}
