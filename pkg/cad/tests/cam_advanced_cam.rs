use core::f64::consts::FRAC_PI_2;

use arc_cad::cam::flat_pattern::{
    FlatCamParams, FlatLayer, build_flat_pattern_cam, build_flat_pattern_cam_from_stations,
};
use arc_cad::cam::nesting::{NestPart, SheetStock, nest_parts_blf, verify_no_overlaps};
use arc_cad::cam::trochoidal::{TrochoidParams, TrochoidSegment, generate_trochoidal_slot};
use arc_cad::cam::{Toolpath, emit_gcode};
use arc_cad::cam::sheet_metal::{FlangeLeg, unfold_flange_chain};

#[test]
fn trochoidal_slotting_caps_radial_engagement_and_emits_gcode() {
    let params = TrochoidParams {
        start: [0.0, 0.0],
        end: [80.0, 0.0],
        slot_width_mm: 20.0,
        tool_d_mm: 10.0,
        stepover_mm: 2.5,
        feed_mm_min: 1_200.0,
        max_radial_engagement_pct: 15.0,
    };
    let path = generate_trochoidal_slot(&params);
    assert!(path.is_ok());
    if let Ok(p) = path {
        assert!((p.loop_radius_mm - 5.0).abs() < 1e-12);
        assert!(p.peak_engagement_pct <= params.max_radial_engagement_pct + 1e-9);
        assert!(p.peak_engagement_angle_rad > 0.0 && p.peak_engagement_angle_rad < FRAC_PI_2);
        assert!(p.cut_distance_mm > 0.0);
        assert!(p.reposition_distance_mm > 0.0);
        assert!(p.cycle_time_sec > 0.0);
        let arc_count = p
            .segments
            .iter()
            .filter(|s| matches!(s, TrochoidSegment::CutArc { .. }))
            .count();
        let repo_count = p
            .segments
            .iter()
            .filter(|s| matches!(s, TrochoidSegment::Reposition { .. }))
            .count();
        assert_eq!(arc_count, p.loop_count);
        assert_eq!(repo_count, p.loop_count - 1);

        let op = p.to_operation("trochoid_slot", 1, 8_000.0, 10.0, -5.0, 300.0);
        assert!(op.is_ok());
        if let Ok(op) = op {
            let tp = Toolpath::new("TROCHOID", 10.0, vec![op]);
            assert!(tp.is_ok());
            if let Ok(tp) = tp {
                let emitted = emit_gcode(&tp, 5_000.0);
                assert!(emitted.is_ok());
                if let Ok(prog) = emitted {
                    assert!(prog.gcode.contains("G03"));
                    assert!(prog.gcode.contains("G00"));
                }
            }
        }
    }

    let bad_width = TrochoidParams { slot_width_mm: 10.0, ..params };
    assert!(generate_trochoidal_slot(&bad_width).is_err());

    let bad_stepover = TrochoidParams { stepover_mm: 3.0, ..params };
    assert!(generate_trochoidal_slot(&bad_stepover).is_err());
}

#[test]
fn nesting_blf_zero_overlaps_and_high_utilization() {
    let stock = SheetStock {
        width_mm: 1_000.0,
        height_mm: 500.0,
        kerf_mm: 2.0,
        margin_mm: 5.0,
    };
    let parts = vec![
        NestPart { id: "panel_a".to_owned(), width_mm: 300.0, height_mm: 200.0, qty: 4, allow_rotate_90: true },
        NestPart { id: "gusset_b".to_owned(), width_mm: 180.0, height_mm: 120.0, qty: 6, allow_rotate_90: true },
        NestPart { id: "strap_c".to_owned(), width_mm: 240.0, height_mm: 80.0, qty: 3, allow_rotate_90: true },
    ];
    let plan = nest_parts_blf(&parts, &stock);
    assert!(plan.is_ok());
    if let Ok(p) = plan {
        assert!(p.unplaced.is_empty());
        assert_eq!(p.sheets_used, 1);
        assert_eq!(p.placements.len(), 13);
        assert!(verify_no_overlaps(&p, stock.kerf_mm));
        assert!(p.utilization_pct > 75.0, "expected >75% utilization, got {:.2}%", p.utilization_pct);
    }

    let oversized = vec![NestPart {
        id: "huge".to_owned(),
        width_mm: 2_000.0,
        height_mm: 400.0,
        qty: 1,
        allow_rotate_90: true,
    }];
    let res = nest_parts_blf(&oversized, &stock);
    assert!(res.is_ok());
    if let Ok(p) = res {
        assert_eq!(p.unplaced, vec!["huge".to_owned()]);
        assert_eq!(p.sheets_used, 0);
    }
}

#[test]
fn flat_pattern_cam_bridges_geom_and_emits_layers_and_gcode() {
    let legs = [
        FlangeLeg { length_m: 0.060, bend_angle_rad: FRAC_PI_2, inner_radius_m: 0.003 },
        FlangeLeg { length_m: 0.080, bend_angle_rad: FRAC_PI_2, inner_radius_m: 0.003 },
        FlangeLeg { length_m: 0.060, bend_angle_rad: 0.0, inner_radius_m: 0.003 },
    ];
    let pattern = unfold_flange_chain(0.002, 0.42, &legs);
    assert!(pattern.is_ok());
    let params = FlatCamParams {
        part_width_mm: 120.0,
        cut_feed_mm_min: 1_800.0,
        etch_feed_mm_min: 3_000.0,
        cut_power: 1_000,
        etch_power: 180,
        origin_mm: [10.0, 20.0],
    };
    if let Ok(pat) = pattern {
        let cam = build_flat_pattern_cam(&pat, &params);
        assert!(cam.is_ok());
        if let Ok(c) = cam {
            let cut_count = c.entities.iter().filter(|e| e.layer == FlatLayer::CutContour).count();
            let etch_count = c.entities.iter().filter(|e| e.layer == FlatLayer::EtchBendLine).count();
            let notch_count = c.entities.iter().filter(|e| e.layer == FlatLayer::ReliefNotch).count();
            assert_eq!(cut_count, 4);
            assert_eq!(etch_count, 2);
            assert_eq!(notch_count, 12);
            assert!(c.gcode.contains("(LAYER: ETCH_BEND_LINE)"));
            assert!(c.gcode.contains("(LAYER: RELIEF_NOTCH)"));
            assert!(c.gcode.contains("(LAYER: CUT_CONTOUR)"));
            assert!(c.gcode.contains("G21 G90 G17"));
            assert!(c.gcode.contains("M30"));
            assert_eq!(c.digest_hex.len(), 64);
        }
    }

    let station_cam = build_flat_pattern_cam_from_stations(
        200.0,
        &[60.0, 140.0],
        &[90.0, 90.0],
        2.0,
        5.0,
        &params,
    );
    assert!(station_cam.is_ok());
}

#[test]
fn nesting_blf_preserves_kerf_clearance_beside_taller_neighbor() {
    let stock = SheetStock {
        width_mm: 200.0,
        height_mm: 200.0,
        kerf_mm: 5.0,
        margin_mm: 0.0,
    };
    let parts = vec![
        NestPart { id: "base".to_owned(), width_mm: 100.0, height_mm: 30.0, qty: 1, allow_rotate_90: false },
        NestPart { id: "tall".to_owned(), width_mm: 40.0, height_mm: 70.0, qty: 1, allow_rotate_90: false },
        NestPart { id: "wide_above".to_owned(), width_mm: 105.0, height_mm: 25.0, qty: 1, allow_rotate_90: false },
        NestPart { id: "cap".to_owned(), width_mm: 40.0, height_mm: 20.0, qty: 1, allow_rotate_90: false },
    ];
    let plan = nest_parts_blf(&parts, &stock);
    assert!(plan.is_ok());
    if let Ok(p) = plan {
        assert!(p.unplaced.is_empty());
        assert!(verify_no_overlaps(&p, stock.kerf_mm));
    }
}

#[test]
fn rejects_nan_safe_z_in_face_and_pocket_planning() {
    use arc_cad::cam::{
        Allowance, FaceMillSpec, MaterialCuttingSpec, PocketSpec, StockBox, Tool, ToolKind,
        plan_face_milling, plan_rectangular_pocket, solve_cutting_params,
    };
    use arc_kernel::geom::{Aabb3, Vec3};

    let Ok(bounds) = Aabb3::try_new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(100.0, 100.0, 20.0)) else {
        return;
    };
    let Ok(allow) = Allowance::new(2.0, 2.0, 0.0) else { return };
    let Ok(stock) = StockBox::from_part_aabb(bounds, allow) else { return };
    let Ok(mat) = MaterialCuttingSpec::new("Al", 750.0, 20.0, 0.9) else { return };
    let Ok(tool) = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 10.0,
        flutes: 3,
        flute_length_mm: 25.0,
        max_rpm: 12_000.0,
        surface_speed_m_min: 200.0,
        chip_load_mm: 0.05,
    }) else {
        return;
    };
    let Ok(params) = solve_cutting_params(&tool, 2.0, 5.0, &mat) else { return };

    assert!(plan_face_milling(
        "nan_face",
        FaceMillSpec {
            stock,
            tool,
            params,
            stepover_mm: 5.0,
            stepdown_mm: 2.0,
            safe_z: f64::NAN,
            lead_in_mm: 1.0,
        },
    ).is_err());

    assert!(plan_rectangular_pocket(
        "nan_pocket",
        PocketSpec {
            bounds,
            z_top: 20.0,
            z_bottom: 10.0,
            stepover_mm: 5.0,
            stepdown_mm: 2.0,
            safe_z: f64::NAN,
            tool,
            params,
        },
    ).is_err());
}
