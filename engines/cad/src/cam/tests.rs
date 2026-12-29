use core::f64::consts::PI;

use arc_kernel::geom::{Aabb3, BrepArena, Transform3, Vec3};
use arc_kernel::mesh::{Lbvh, TessOptions, TriMesh, tessellate_solid};
use arc_sys::fs::{Fs, MemFs};
use arc_kernel::units::Dims;

use crate::cam::error::CamError;
use crate::cam::gcode::{emit_gcode, write_program};
use crate::cam::model::{
    Allowance, MaterialCuttingSpec, StockBox, Tool, ToolKind, solve_cutting_params,
};
use crate::cam::slice_pocket::{plan_rectangular_pocket, plan_z_level_contour};
use crate::cam::toolpath::{
    BoltCircleSpec, ContourSliceSpec, FaceMillSpec, Move, Operation, PocketSpec, Toolpath,
    plan_bolt_circle_drilling, plan_face_milling,
};
use crate::cam::verify::{VerifyOptions, verify_toolpath};

fn make_box_mesh(size: Vec3, center: Vec3) -> Result<(Aabb3, TriMesh, Lbvh), CamError> {
    let mut arena = BrepArena::new();
    let pose = Transform3::from_translation(center)?;
    let sid = arena.make_box("cam.test.solid", size, pose)?;
    let solid = arena.solid(sid)?;
    let aabb = solid.aabb;
    let mesh = tessellate_solid(&arena, sid, TessOptions::default())?;
    let bvh = Lbvh::from_mesh(&mesh)?;
    Ok((aabb, mesh, bvh))
}

fn check_flange() -> Result<(), CamError> {
    let (part_aabb, part_mesh, bvh) = make_box_mesh(
        Vec3::new(160.0, 160.0, 24.0),
        Vec3::new(0.0, 0.0, 12.0),
    )?;
    let allowance = Allowance::new(4.0, 2.5, 0.0)?;
    let stock = StockBox::from_part_aabb(part_aabb, allowance)?;
    let inconel = MaterialCuttingSpec::new("Inconel-718", 2800.0, 18.5, 0.82)?;

    let facemill = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 50.0,
        flutes: 5,
        flute_length_mm: 12.0,
        max_rpm: 8000.0,
        surface_speed_m_min: 38.0,
        chip_load_mm: 0.06,
    })?;
    let contour_mill = Tool::new(Tool {
        number: 2,
        kind: ToolKind::Endmill,
        diameter_mm: 12.0,
        flutes: 4,
        flute_length_mm: 32.0,
        max_rpm: 10000.0,
        surface_speed_m_min: 42.0,
        chip_load_mm: 0.045,
    })?;
    let drill_m8 = Tool::new(Tool {
        number: 3,
        kind: ToolKind::Drill,
        diameter_mm: 6.8,
        flutes: 2,
        flute_length_mm: 40.0,
        max_rpm: 6000.0,
        surface_speed_m_min: 24.0,
        chip_load_mm: 0.08,
    })?;

    let face_params = solve_cutting_params(&facemill, 1.25, 32.0, &inconel)?;
    let expected_mrr_dims = Dims::VOLUME.try_div(Dims::TIME)?;
    if face_params.mrr_quantity.dims != expected_mrr_dims
        || face_params.power_quantity.dims != Dims::POWER
        || (face_params.spindle_rpm - 38_000.0 / (PI * 50.0)).abs() >= 1e-6
        || face_params.cutting_power_kw <= 0.0
        || face_params.cutting_power_kw > 18.5
    {
        return Err(CamError::InvalidCuttingParams { field: "face_params", reason: "assertion failed" });
    }

    let contour_params = solve_cutting_params(&contour_mill, 6.0, 1.2, &inconel)?;
    let drill_params = solve_cutting_params(&drill_m8, 24.0, 6.8, &inconel)?;

    let safe_z = stock.stock_top_z() + 15.0;
    let face_op = plan_face_milling(
        "FLANGE_FACE_IN718",
        FaceMillSpec {
            stock: stock.clone(),
            tool: facemill,
            params: face_params,
            stepover_mm: 32.0,
            stepdown_mm: 1.25,
            safe_z,
            lead_in_mm: 4.0,
        },
    )?;
    let contour_op = plan_z_level_contour(
        "FLANGE_OD_CONTOUR",
        &part_mesh,
        ContourSliceSpec {
            z_top: part_aabb.max.z,
            z_bottom: 4.0,
            stepdown_mm: 5.0,
            stock_offset_mm: 0.25,
            corner_radius_mm: 8.0,
            safe_z,
            tool: contour_mill,
            params: contour_params,
        },
    )?;
    let drill_op = plan_bolt_circle_drilling(
        "FLANGE_12XM8_PCD130",
        BoltCircleSpec {
            center_xy: [0.0, 0.0],
            pcd_mm: 130.0,
            hole_count: 12,
            start_angle_rad: 0.0,
            r_plane_z: stock.stock_top_z() + 2.0,
            depth_z: 2.0,
            peck_depth_mm: Some(4.0),
            safe_z,
            tool: drill_m8,
            params: drill_params,
        },
    )?;
    if drill_op.moves.len() != 12 {
        return Err(CamError::InvalidToolpath { reason: "expected 12 bolt holes" });
    }

    let tp = Toolpath::new(
        "TURBOPUMP_HOUSING_FLANGE",
        safe_z,
        vec![face_op, contour_op, drill_op],
    )?;
    let report = verify_toolpath(
        &tp,
        &[facemill, contour_mill, drill_m8],
        &part_mesh,
        &bvh,
        &stock,
        VerifyOptions::default(),
    )?;
    if report.rapid_moves_checked < 12
        || report.cut_moves_checked < 20
        || report.min_rapid_clearance_mm <= 1.0
    {
        return Err(CamError::InvalidToolpath { reason: "unexpected verify report" });
    }

    let prog_a = emit_gcode(&tp, 12_000.0)?;
    let prog_b = emit_gcode(&tp, 12_000.0)?;
    if prog_a.digest != prog_b.digest || prog_a.gcode != prog_b.gcode {
        return Err(CamError::InvalidToolpath { reason: "non-deterministic gcode" });
    }
    for token in [
        "G21 G90 G17",
        "T01 M06",
        "T02 M06",
        "T03 M06",
        "G03 ",
        "G83 ",
        "G80",
        "M05",
        "M30",
    ] {
        if !prog_a.gcode.contains(token) {
            return Err(CamError::InvalidToolpath { reason: "missing ISO gcode token" });
        }
    }
    if prog_a.cut_distance_mm <= 500.0 || prog_a.estimated_cycle_time_sec <= 5.0 {
        return Err(CamError::InvalidToolpath { reason: "unexpected program stats" });
    }

    let mut fs = MemFs::new();
    write_program(&mut fs, "cam/turbopump_flange.nc", &prog_a)?;
    let stored = fs.read("cam/turbopump_flange.nc")?;
    if stored != prog_a.gcode.as_bytes() {
        return Err(CamError::InvalidToolpath { reason: "stored gcode mismatch" });
    }
    Ok(())
}

fn check_pocket() -> Result<(), CamError> {
    let (_floor_aabb, floor_mesh, floor_bvh) = make_box_mesh(
        Vec3::new(140.0, 90.0, 6.0),
        Vec3::new(0.0, 0.0, 3.0),
    )?;
    let full_part_aabb = Aabb3::try_new(
        Vec3::new(-70.0, -45.0, 0.0),
        Vec3::new(70.0, 45.0, 22.0),
    )?;
    let stock = StockBox::from_part_aabb(full_part_aabb, Allowance::new(2.0, 1.0, 0.0)?)?;
    let al7075 = MaterialCuttingSpec::new("Al-7075-T6", 750.0, 22.0, 0.88)?;
    let endmill = Tool::new(Tool {
        number: 4,
        kind: ToolKind::Endmill,
        diameter_mm: 10.0,
        flutes: 3,
        flute_length_mm: 30.0,
        max_rpm: 16_000.0,
        surface_speed_m_min: 320.0,
        chip_load_mm: 0.08,
    })?;
    let params = solve_cutting_params(&endmill, 4.0, 6.0, &al7075)?;
    if (params.spindle_rpm - 320_000.0 / (PI * 10.0)).abs() >= 1e-4 {
        return Err(CamError::InvalidCuttingParams { field: "spindle_rpm", reason: "rpm mismatch" });
    }

    let pocket_bounds = Aabb3::try_new(
        Vec3::new(-52.0, -30.0, 6.0),
        Vec3::new(52.0, 30.0, 22.0),
    )?;
    let safe_z = stock.stock_top_z() + 12.0;
    let pocket_op = plan_rectangular_pocket(
        "ACTUATOR_BRACKET_POCKET",
        PocketSpec {
            bounds: pocket_bounds,
            z_top: 22.0,
            z_bottom: 6.0,
            stepover_mm: 6.0,
            stepdown_mm: 4.0,
            safe_z,
            tool: endmill,
            params,
        },
    )?;

    let tp = Toolpath::new("ACTUATOR_BRACKET_7075", safe_z, vec![pocket_op])?;
    let report = verify_toolpath(
        &tp,
        &[endmill],
        &floor_mesh,
        &floor_bvh,
        &stock,
        VerifyOptions {
            check_cut_gouge: false,
            ..VerifyOptions::default()
        },
    )?;
    if report.cut_moves_checked <= 20 {
        return Err(CamError::InvalidToolpath { reason: "too few pocket moves" });
    }
    let prog = emit_gcode(&tp, 20_000.0)?;
    if !prog.gcode.contains("G03 ") || !prog.gcode.contains("G01 ") || prog.cut_distance_mm <= 1000.0 {
        return Err(CamError::InvalidToolpath { reason: "unexpected pocket gcode" });
    }

    let mut fs = MemFs::new();
    write_program(&mut fs, "cam/actuator_pocket.nc", &prog)?;
    if !fs.exists("cam/actuator_pocket.nc")? {
        return Err(CamError::InvalidToolpath { reason: "pocket file missing" });
    }
    Ok(())
}

fn check_rapid_collision() -> Result<bool, CamError> {
    let (part_aabb, part_mesh, bvh) = make_box_mesh(
        Vec3::new(100.0, 100.0, 30.0),
        Vec3::new(0.0, 0.0, 15.0),
    )?;
    let stock = StockBox::from_part_aabb(part_aabb, Allowance::new(2.0, 2.0, 0.0)?)?;
    let tool = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 16.0,
        flutes: 4,
        flute_length_mm: 40.0,
        max_rpm: 12_000.0,
        surface_speed_m_min: 120.0,
        chip_load_mm: 0.05,
    })?;
    let safe_z = stock.stock_top_z() + 10.0;
    let bad_op = Operation {
        name: "UNSAFE_RAPID".to_owned(),
        tool_number: 1,
        spindle_rpm: 2400.0,
        safe_z,
        moves: vec![
            Move::Rapid { to: Vec3::new(-70.0, 0.0, 12.0) },
            Move::Rapid { to: Vec3::new(70.0, 0.0, 12.0) },
        ],
    };
    let tp = Toolpath::new("BAD_RAPID", safe_z, vec![bad_op])?;
    let res = verify_toolpath(&tp, &[tool], &part_mesh, &bvh, &stock, VerifyOptions::default());
    Ok(matches!(res, Err(CamError::RapidCollision { .. })))
}

fn check_invalid_cases() -> Result<(), CamError> {
    let inconel = MaterialCuttingSpec::new("Inconel-718", 2800.0, 15.0, 0.85)?;
    let zero_d = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 0.0,
        flutes: 4,
        flute_length_mm: 25.0,
        max_rpm: 10_000.0,
        surface_speed_m_min: 40.0,
        chip_load_mm: 0.05,
    });
    if !matches!(zero_d, Err(CamError::InvalidTool { field: "diameter_mm", .. })) {
        return Err(CamError::InvalidToolpath { reason: "expected zero diameter error" });
    }

    let short_mill = Tool::new(Tool {
        number: 2,
        kind: ToolKind::Endmill,
        diameter_mm: 20.0,
        flutes: 4,
        flute_length_mm: 15.0,
        max_rpm: 10_000.0,
        surface_speed_m_min: 180.0,
        chip_load_mm: 0.10,
    })?;
    if !matches!(
        solve_cutting_params(&short_mill, 20.0, 10.0, &inconel),
        Err(CamError::InvalidCuttingParams { field: "ap_mm", .. })
    ) {
        return Err(CamError::InvalidToolpath { reason: "expected excessive ap error" });
    }

    let power_hungry = MaterialCuttingSpec::new("Inconel-718", 2800.0, 1.0, 0.85)?;
    if !matches!(
        solve_cutting_params(&short_mill, 10.0, 15.0, &power_hungry),
        Err(CamError::ExcessiveSpindlePower { .. })
    ) {
        return Err(CamError::InvalidToolpath { reason: "expected excessive power error" });
    }

    let (part_aabb, part_mesh, bvh) = make_box_mesh(
        Vec3::new(80.0, 80.0, 40.0),
        Vec3::new(0.0, 0.0, 20.0),
    )?;
    let stock = StockBox::from_part_aabb(part_aabb, Allowance::new(2.0, 1.0, 0.0)?)?;
    let safe_z = stock.stock_top_z() + 10.0;
    let overdepth = Operation {
        name: "TOO_DEEP".to_owned(),
        tool_number: 2,
        spindle_rpm: 2800.0,
        safe_z,
        moves: vec![
            Move::Rapid { to: Vec3::new(-55.0, 0.0, safe_z) },
            Move::Linear { to: Vec3::new(-55.0, 0.0, 10.0), feed_mm_min: 300.0 },
        ],
    };
    let tp = Toolpath::new("OVERDEPTH", safe_z, vec![overdepth])?;
    if !matches!(
        verify_toolpath(&tp, &[short_mill], &part_mesh, &bvh, &stock, VerifyOptions::default()),
        Err(CamError::FluteDepthExceeded { .. })
    ) {
        return Err(CamError::InvalidToolpath { reason: "expected flute depth error" });
    }

    let bad_arc = Operation {
        name: "BAD_ARC".to_owned(),
        tool_number: 2,
        spindle_rpm: 2800.0,
        safe_z,
        moves: vec![
            Move::Rapid { to: Vec3::new(-60.0, 0.0, safe_z) },
            Move::Linear { to: Vec3::new(-60.0, 0.0, 35.0), feed_mm_min: 200.0 },
            Move::ArcCw {
                to: Vec3::new(-50.0, 10.0, 35.0),
                center_offset_xy: [5.0, 0.0],
                feed_mm_min: 300.0,
            },
        ],
    };
    let bad_arc_tp = Toolpath::new("BAD_ARC_PROG", safe_z, vec![bad_arc])?;
    if !matches!(
        verify_toolpath(&bad_arc_tp, &[short_mill], &part_mesh, &bvh, &stock, VerifyOptions::default()),
        Err(CamError::InvalidArc { .. })
    ) {
        return Err(CamError::InvalidToolpath { reason: "expected invalid arc error" });
    }

    let gcode_cw = emit_gcode(
        &Toolpath::new(
            "CW_CHECK",
            safe_z,
            vec![Operation {
                name: "CW_QUADRANT".to_owned(),
                tool_number: 2,
                spindle_rpm: 2800.0,
                safe_z,
                moves: vec![
                    Move::Rapid { to: Vec3::new(-10.0, 0.0, safe_z) },
                    Move::Linear { to: Vec3::new(-10.0, 0.0, 35.0), feed_mm_min: 250.0 },
                    Move::ArcCw {
                        to: Vec3::new(0.0, 10.0, 35.0),
                        center_offset_xy: [10.0, 0.0],
                        feed_mm_min: 400.0,
                    },
                ],
            }],
        )?,
        15_000.0,
    )?;
    if !gcode_cw.gcode.contains("G02 ") || gcode_cw.cut_distance_mm <= 15.0 {
        return Err(CamError::InvalidToolpath { reason: "expected CW arc gcode" });
    }
    Ok(())
}

#[test]
fn turbopump_inconel_718_flange_facing_contour_and_12_bolt_m8() {
    let res = check_flange();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn al_7075_t6_humanoid_actuator_bracket_pocket() {
    let res = check_pocket();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn rejects_rapid_collision_through_solid_part() {
    let res = check_rapid_collision();
    assert!(matches!(res, Ok(true)), "{res:?}");
}

#[test]
fn rejects_invalid_tools_params_and_flute_overdepth() {
    let res = check_invalid_cases();
    assert!(res.is_ok(), "{res:?}");
}
