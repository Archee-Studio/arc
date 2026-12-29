use core::f64::consts::FRAC_PI_2;

use arc_cad::cam::flat_pattern::{
    FlatCamParams, FlatLayer, build_flat_pattern_cam, build_flat_pattern_cam_from_stations,
};

use arc_cad::cam::sheet_metal::{FlangeLeg, unfold_flange_chain};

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
