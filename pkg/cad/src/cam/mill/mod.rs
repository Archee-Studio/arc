use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::mesh::{Lbvh, TriMesh};
use arc_kernel::solid::Body;

use crate::cam::chatter::{ChatterInput, CutDirection, stabilize_cut};
use crate::cam::check::{CheckOptions, CheckReport, check_toolpath};
use crate::cam::classify::extract_mill_features;
use crate::cam::dexel_eval::{DexelOptions, DexelReport, verify_toolpath_dexel};
use crate::cam::error::CamError;
use crate::cam::gcode::{EmittedProgram, emit_gcode_with_notes};
use crate::cam::holder::{HolderProfile, resolve_holder_clearance};
use crate::cam::model::{
    Allowance, MaterialCuttingSpec, StockBox, Tool, ToolKind, solve_cutting_params,
};
use crate::cam::physics::{
    CuttingMaterial, CuttingPhysics, MillCutSpec, drilling_physics, max_ramp_deg_for,
    milling_physics,
};
use crate::cam::slice_pocket::{plan_rectangular_pocket, plan_z_level_contour};
use crate::cam::toolpath::{
    BoltCircleSpec, ContourSliceSpec, FaceMillSpec, PocketSpec, Toolpath,
    plan_bolt_circle_drilling, plan_face_milling,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MillOptions {
    pub max_rpm: f64,
    pub max_power_kw: f64,
    pub efficiency: f64,
    pub rapid_mm_min: f64,
    pub xy_allowance_mm: f64,
    pub top_allowance_mm: f64,
    pub cast_datum_only: bool,
}

impl Default for MillOptions {
    fn default() -> Self {
        Self {
            max_rpm: 12_000.0,
            max_power_kw: 15.0,
            efficiency: 0.85,
            rapid_mm_min: 10_000.0,
            xy_allowance_mm: 2.0,
            top_allowance_mm: 1.5,
            cast_datum_only: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MillOutcome {
    pub program: EmittedProgram,
    pub check: CheckReport,
    pub dexel: DexelReport,
    pub physics: CuttingPhysics,
    pub ops: Vec<String>,
    pub process: &'static str,
    pub material_name: &'static str,
    pub max_ramp_deg: f64,
    pub chatter_note: Option<String>,
    pub holder_label: &'static str,
}

fn pick_facemill_d(width: f64) -> f64 {
    if width >= 80.0 {
        50.0
    } else if width >= 40.0 {
        32.0
    } else if width >= 20.0 {
        20.0
    } else {
        12.0
    }
}

fn pick_endmill_d(width: f64, height: f64) -> f64 {
    let min_dim = width.min(height).max(4.0);
    if min_dim >= 24.0 {
        12.0
    } else if min_dim >= 12.0 {
        8.0
    } else {
        6.0
    }
}

fn shift_mesh_to_local(mesh: &TriMesh, origin: Vec3) -> Result<TriMesh, CamError> {
    let local = TriMesh {
        xs: mesh.xs.iter().map(|x| x - origin.x).collect(),
        ys: mesh.ys.iter().map(|y| y - origin.y).collect(),
        zs: mesh.zs.iter().map(|z| z - origin.z).collect(),
        indices: mesh.indices.clone(),
        topo_tags: mesh.topo_tags.clone(),
    };
    local.validate_buffers()?;
    Ok(local)
}

fn safe_power_solve(
    tool: &Tool,
    ap_mm: f64,
    ae_mm: f64,
    mat_spec: &MaterialCuttingSpec,
) -> Result<(f64, crate::cam::model::CuttingParams), CamError> {
    let mut ap = ap_mm.min(tool.flute_length_mm * 0.9).max(0.2);
    for _ in 0..8 {
        match solve_cutting_params(tool, ap, ae_mm, mat_spec) {
            Ok(params) => return Ok((ap, params)),
            Err(CamError::ExcessiveSpindlePower { .. }) => {
                ap *= 0.5;
                if ap < 0.1 {
                    return solve_cutting_params(tool, 0.1, ae_mm.min(tool.diameter_mm * 0.25), mat_spec)
                        .map(|p| (0.1, p));
                }
            }
            Err(err) => return Err(err),
        }
    }
    let fallback_ap = (ap * 0.5).max(0.1);
    Ok((fallback_ap, solve_cutting_params(tool, fallback_ap, ae_mm.min(tool.diameter_mm * 0.25), mat_spec)?))
}

fn fit_endmill_for_pocket(pocket_bounds: &Aabb3, base_d: f64) -> f64 {
    let pw = pocket_bounds.extents().x;
    let ph = pocket_bounds.extents().y;
    let limit = (pw.min(ph) * 0.4).max(2.0);
    base_d.min(limit)
}

pub fn plan_prismatic_part(
    program_name: &str,
    body: &Body,
    mesh: &TriMesh,
    material: &str,
    options: &MillOptions,
) -> Result<MillOutcome, CamError> {
    let mat = CuttingMaterial::of(material)?;
    let max_ramp_deg = max_ramp_deg_for(material);
    let raw_bounds = mesh.aabb()?;
    let ext = raw_bounds.extents();
    if ext.x <= 1.0 || ext.y <= 1.0 || ext.z <= 0.5 {
        return Err(CamError::InvalidStock {
            field: "bounds",
            reason: "part is too small for 2.5D milling",
        });
    }
    let origin = Vec3::new(raw_bounds.center().x, raw_bounds.center().y, raw_bounds.min.z);
    let local_mesh = shift_mesh_to_local(mesh, origin)?;
    let bvh = Lbvh::from_mesh(&local_mesh)?;
    let part_bounds = local_mesh.aabb()?;
    let allowance = Allowance::new(options.xy_allowance_mm, options.top_allowance_mm, 0.0)?;
    let stock = StockBox::from_part_aabb(part_bounds, allowance)?;
    let mat_spec = MaterialCuttingSpec::new(
        mat.name,
        mat.kc11_n_mm2,
        options.max_power_kw,
        options.efficiency,
    )?;

    let face_d = pick_facemill_d(ext.x.min(ext.y));
    let facemill = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: face_d,
        flutes: 4,
        flute_length_mm: (ext.z * 0.6).clamp(8.0, 40.0),
        max_rpm: options.max_rpm,
        surface_speed_m_min: mat.mill_finish_m_min,
        chip_load_mm: 0.06,
    })?;

    let end_d = pick_endmill_d(ext.x.min(ext.y), ext.z);
    let end_flute = (ext.z + 4.0).clamp(16.0, 80.0);
    let endmill = Tool::new(Tool {
        number: 2,
        kind: ToolKind::Endmill,
        diameter_mm: end_d,
        flutes: 4,
        flute_length_mm: end_flute,
        max_rpm: options.max_rpm,
        surface_speed_m_min: mat.mill_rough_m_min,
        chip_load_mm: 0.045,
    })?;

    let safe_z = stock.stock_top_z() + 12.0;
    let mut operations = Vec::new();
    let mut op_names = Vec::new();
    let mut tools = vec![facemill, endmill];

    let face_ae = (0.65 * face_d).min(face_d);
    let (face_ap, face_params) = safe_power_solve(&facemill, options.top_allowance_mm, face_ae, &mat_spec)?;
    let face_op = plan_face_milling(
        "DATUM_FACE_MILL",
        FaceMillSpec {
            stock: stock.clone(),
            tool: facemill,
            params: face_params,
            stepover_mm: face_ae,
            stepdown_mm: face_ap,
            safe_z,
            lead_in_mm: 3.0,
        },
    )?;
    op_names.push(face_op.name.clone());
    operations.push(face_op);

    let mut primary_physics = milling_physics(
        &mat,
        MillCutSpec {
            diameter_mm: face_d,
            flutes: facemill.flutes,
            ap_mm: face_ap,
            ae_mm: face_ae,
            speed_m_min: mat.mill_finish_m_min,
            fz_mm: facemill.chip_load_mm,
            stickout_mm: 3.0 * face_d.min(16.0),
            efficiency: options.efficiency,
        },
    );

    let features = extract_mill_features(body, &raw_bounds);
    let contour_step = (ext.z * 0.4).clamp(1.0, (end_flute * 0.6).max(1.0));
    let contour_ae = (0.2 * end_d).max(0.5);
    let (c_ap, contour_params) = safe_power_solve(&endmill, contour_step, contour_ae, &mat_spec)?;
    let contour_z_bot = (part_bounds.max.z - c_ap).max(part_bounds.min.z + 1.0);
    if part_bounds.max.z > contour_z_bot + 0.1 {
        let contour_name = if options.cast_datum_only { "CAST_DATUM_CONTOUR" } else { "OUTER_CONTOUR" };
        if let Ok(contour_op) = plan_z_level_contour(
            contour_name,
            &local_mesh,
            ContourSliceSpec {
                z_top: part_bounds.max.z,
                z_bottom: contour_z_bot,
                stepdown_mm: c_ap,
                stock_offset_mm: 0.25,
                corner_radius_mm: 0.0,
                safe_z,
                tool: endmill,
                params: contour_params,
            },
        ) {
            op_names.push(contour_op.name.clone());
            operations.push(contour_op);
            primary_physics = milling_physics(
                &mat,
                MillCutSpec {
                    diameter_mm: end_d,
                    flutes: endmill.flutes,
                    ap_mm: c_ap,
                    ae_mm: contour_ae,
                    speed_m_min: mat.mill_rough_m_min,
                    fz_mm: endmill.chip_load_mm,
                    stickout_mm: 3.0 * end_d,
                    efficiency: options.efficiency,
                },
            );
        }
    }

    if !options.cast_datum_only
        && let Some(pocket) = features.pockets.first()
    {
        let p_d = fit_endmill_for_pocket(pocket, end_d);
        if p_d >= 2.0 {
            let p_tool = Tool::new(Tool {
                number: 3,
                kind: ToolKind::Endmill,
                diameter_mm: p_d,
                flutes: 3,
                flute_length_mm: (pocket.extents().z + 4.0).clamp(12.0, 60.0),
                max_rpm: options.max_rpm,
                surface_speed_m_min: mat.mill_rough_m_min,
                chip_load_mm: 0.04,
            })?;
            let p_ae = (0.5 * p_d).max(0.5);
            let p_ap_want = (0.5 * p_d).min(pocket.extents().z).max(0.5);
            if let Ok((p_ap, p_params)) = safe_power_solve(&p_tool, p_ap_want, p_ae, &mat_spec)
                && let Ok(p_op) = plan_rectangular_pocket(
                    "POCKET_ROUGH",
                    PocketSpec {
                        bounds: *pocket,
                        z_top: pocket.max.z,
                        z_bottom: pocket.min.z,
                        stepover_mm: p_ae,
                        stepdown_mm: p_ap,
                        safe_z,
                        tool: p_tool,
                        params: p_params,
                    },
                )
            {
                let pocket_tp = Toolpath::new(program_name, safe_z, vec![p_op.clone()])?;
                if check_toolpath(
                    &pocket_tp,
                    &[p_tool],
                    &local_mesh,
                    &bvh,
                    &stock,
                    CheckOptions { check_cut_gouge: true, ..CheckOptions::default() },
                )
                .is_ok()
                {
                    tools.push(p_tool);
                    op_names.push(p_op.name.clone());
                    operations.push(p_op);
                }
            }
        }
    }

    if let Some(bc) = features.bolt_circles.first() {
        let drill_d = bc.hole_diameter_mm.clamp(2.0, 25.0);
        let drill_flute = (bc.depth_mm + 6.0).clamp(12.0, 120.0);
        let drill = Tool::new(Tool {
            number: 4,
            kind: ToolKind::Drill,
            diameter_mm: drill_d,
            flutes: 2,
            flute_length_mm: drill_flute,
            max_rpm: options.max_rpm.min(6000.0),
            surface_speed_m_min: (mat.mill_rough_m_min * 0.5).max(12.0),
            chip_load_mm: 0.05,
        })?;
        let r_plane_z = stock.stock_top_z() + 2.0;
        let depth_z = (r_plane_z - bc.depth_mm.min(drill_flute - 1.0)).max(part_bounds.min.z + 0.5);
        if depth_z < r_plane_z
            && let Ok((_ap, drill_params)) = safe_power_solve(&drill, (r_plane_z - depth_z).min(drill_flute), drill_d, &mat_spec)
            && let Ok(drill_op) = plan_bolt_circle_drilling(
                "BOLT_CIRCLE_DRILL",
                BoltCircleSpec {
                    center_xy: bc.center_xy,
                    pcd_mm: bc.pcd_mm,
                    hole_count: bc.hole_count,
                    start_angle_rad: bc.start_angle_rad,
                    r_plane_z,
                    depth_z,
                    peck_depth_mm: Some((1.0 * drill_d).max(2.0)),
                    safe_z,
                    tool: drill,
                    params: drill_params,
                },
            )
        {
            let drill_tp = Toolpath::new(program_name, safe_z, vec![drill_op.clone()])?;
            if check_toolpath(
                &drill_tp,
                &[drill],
                &local_mesh,
                &bvh,
                &stock,
                CheckOptions { check_cut_gouge: true, ..CheckOptions::default() },
            )
            .is_ok()
            {
                let dp = drilling_physics(
                    &mat,
                    drill_d,
                    drill.surface_speed_m_min,
                    drill.chip_load_mm * 2.0,
                    options.efficiency,
                );
                primary_physics.force_n = primary_physics.force_n.max(dp.force_n);
                primary_physics.power_kw = primary_physics.power_kw.max(dp.power_kw);
                tools.push(drill);
                op_names.push(drill_op.name.clone());
                operations.push(drill_op);
            }
        }
    }

    let (_stab, chatter_action) = stabilize_cut(
        ChatterInput {
            diameter_mm: end_d,
            flutes: endmill.flutes,
            stickout_mm: 3.0 * end_d,
            ae_mm: contour_ae,
            kt_n_mm2: mat.kc11_n_mm2,
            kr_ratio: 0.35,
            damping_ratio: 0.035,
            direction: CutDirection::ClimbMill,
        },
        contour_params.spindle_rpm,
        options.max_rpm,
        c_ap,
    );
    let chatter_note = chatter_action.gcode_note();

    let tp = Toolpath::new(program_name, safe_z, operations)?;
    let check = check_toolpath(
        &tp,
        &tools,
        &local_mesh,
        &bvh,
        &stock,
        CheckOptions { check_cut_gouge: true, ..CheckOptions::default() },
    )?;
    let holder_res = resolve_holder_clearance(
        &tp,
        0.5 * end_d,
        (3.0 * end_d).max(16.0),
        HolderProfile::Er20,
        &local_mesh,
        &bvh,
    );
    let holder_label = holder_res.map_or("ER20", |h| h.profile.label());
    let dexel = verify_toolpath_dexel(
        &tp,
        &tools,
        &stock,
        &local_mesh,
        DexelOptions {
            step_mm: None,
            rapid_mm_min: options.rapid_mm_min,
            hourly_rate_usd: 75.0,
            taylor_life_min: primary_physics.taylor_life_min.max(1.0),
            fail_on_gouge: false,
            fail_on_rapid_crash: true,
        },
    )?;

    let mut notes = vec![
        primary_physics.header_line(),
        format!("RAMP LIMIT: MAX {max_ramp_deg:.1} DEG"),
        format!(
            "DEXEL: REM={:.0}MM3 GOUGE={:.3}MM CUSP={:.3}MM AIR={:.1}% COST=${:.2} HOLDER={holder_label}",
            dexel.remaining_stock_mm3,
            dexel.max_gouge_mm,
            dexel.max_cusp_mm,
            dexel.air_cut_pct,
            dexel.estimated_cost_usd
        ),
    ];
    if let Some(ref cn) = chatter_note {
        notes.push(cn.clone());
    }
    for warn in &primary_physics.warnings {
        notes.push(format!("WARN: {}", warn.to_ascii_uppercase()));
    }
    let program = emit_gcode_with_notes(&tp, options.rapid_mm_min, &notes)?;
    let process = if options.cast_datum_only { "cast_finish" } else { "mill" };

    Ok(MillOutcome {
        program,
        check,
        dexel,
        physics: primary_physics,
        ops: op_names,
        process,
        material_name: mat.name,
        max_ramp_deg,
        chatter_note,
        holder_label,
    })
}
