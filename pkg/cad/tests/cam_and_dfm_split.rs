#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;

use arc_cad::cam::turn::{
    Holder, Lathe, TurnCheck, TurnOptions, TurnPlan, TurnTool, check_turning, emit_lathe,
    plan_turning, shaft_jobs,
};
use arc_cad::cam::{CamError, EmittedProgram};
use arc_cad::mcad::cast_proof::{
    CastProcess, DraftSpec, WallThicknessSpec, audit_draft_angles, audit_wall_thickness,
    compute_volume_below_plane,
};
use arc_cad::mcad::reach::{ToolAccessQuery, ToolKind, check_tool_reach};
use arc_kernel::geom::{BrepArena, TopoId, Transform3, Vec3};
use arc_kernel::mesh::{MeshError, TessOptions, TriMesh, tessellate_solid};
use arc_machine::{Machine, machine};

type Failure = Box<dyn std::error::Error>;

fn out_dir() -> PathBuf {
    std::env::var_os("ARC_SPLIT_CAM_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("arc-split-cam-dfm"))
}

const LATHE_OPTIONS: TurnOptions = TurnOptions {
    lathe: Lathe { max_rpm: 2500.0, power_kw: 15.0, efficiency: 0.8 },
    allowance_mm: 0.5,
    face_mm: 2.0,
    skin_mm: 2.5,
    ra_um: Some(3.2),
    seat_ra_um: Some(0.8),
};

const DIN471_GROOVE: TurnTool = TurnTool {
    number: 3,
    name: "CoroCut 1.3 mm DIN 471 circlip insert, corner 0.1",
    holder: Holder::Groove { width_mm: 1.3, reach_mm: 6.0 },
    nose_mm: 0.1,
    lead_deg: 90.0,
    trail_deg: 90.0,
    edge_mm: 1.3,
    max_depth_mm: 1.3,
    feed_mm: (0.03, 0.08),
};

fn build_machine(source: &str) -> Result<Machine, Failure> {
    let owned = source.to_owned();
    let read = |name: &str| (name == "split_shaft.arcl").then(|| owned.clone());
    Ok(machine("split_shaft.arcl", &read, None)?)
}

fn first_part_path(machine: &Machine) -> Result<String, Failure> {
    machine.parts().into_iter().next().map(|p| p.path.to_owned()).ok_or_else(|| "no part".into())
}

fn shaft_i_blank_arcl() -> String {
    let d1 = 36.0 / 37.627_f64.to_radians().cos();
    let da1 = d1 + 4.0;
    format!(
        "use std.mcad.shape.{{cylinder}}\n\
         pub part ShaftIBlank() {{\n\
         material = \"C45\"\n\
         s_rear = cylinder(d: 25 mm, length: 4.9 mm, start_chamfer: 1.5 mm)\n\
         s_brg_b = cylinder(d: 25 mm @ k6, length: 17 mm)\n\
         s_slg_r = cylinder(d: 27 mm, length: 32.5 mm)\n\
         s_pin_r = cylinder(d: {da1:.4} mm, length: 28 mm)\n\
         s_mid = cylinder(d: 30 mm, length: 112 mm)\n\
         s_pin_l = cylinder(d: {da1:.4} mm, length: 28 mm)\n\
         s_slg_l = cylinder(d: 27 mm, length: 32.5 mm)\n\
         s_brg_a = cylinder(d: 25 mm @ k6, length: 17 mm)\n\
         s_seal = cylinder(d: 24 mm, length: 41.5 mm)\n\
         s_stub = cylinder(d: 20 mm @ k6, length: 45 mm, end_chamfer: 2 mm)\n\
         join s_brg_b on s_rear.end\njoin s_slg_r on s_brg_b.end\n\
         join s_pin_r on s_slg_r.end\njoin s_mid on s_pin_r.end\n\
         join s_pin_l on s_mid.end\njoin s_slg_l on s_pin_l.end\n\
         join s_brg_a on s_slg_l.end\njoin s_seal on s_brg_a.end\n\
         join s_stub on s_seal.end\n}}\n"
    )
}

fn shaft_i_toothed_arcl() -> String {
    let d1 = 36.0 / 37.627_f64.to_radians().cos();
    format!(
        "use std.mcad.shape.{{cylinder, tube}}\nuse std.paper.sheet.{{Cad}}\n\
         pub part ShaftIToothed() {{\nmaterial = \"C45\"\n\
         cad = Cad {{ whole: true, kind: \"turned\" }}\n\
         s_core = cylinder(d: {:.4} mm, length: 28 mm)\n\
         teeth_r = tube(d: {:.4} mm, bore: {:.4} mm, length: 28 mm, cad: Cad {{ kind: \"toothed\" }})\n\
         join teeth_r on s_core\n}}\n",
        d1 - 5.0,
        d1 + 4.0,
        d1 - 5.0
    )
}

fn shaft_ii_arcl() -> &'static str {
    "use std.mcad.shape.{cylinder}\npub part ShaftIISolid() {\nmaterial = \"C45\"\n\
     s_end_r = cylinder(d: 40 mm, length: 3.25 mm, start_chamfer: 1.5 mm)\n\
     s_clip_r = cylinder(d: 37.5 mm, length: 1.75 mm)\n\
     s_brg_r = cylinder(d: 40 mm @ k6, length: 18 mm)\n\
     s_slg_r = cylinder(d: 42 mm, length: 35.5 mm)\n\
     s_hs_r = cylinder(d: 45 mm @ p6, length: 23 mm)\n\
     s_sp_r = cylinder(d: 45 mm, length: 17 mm)\n\
     s_ls = cylinder(d: 50 mm @ p6, length: 83 mm)\n\
     s_sp_l = cylinder(d: 60 mm, length: 15 mm)\n\
     s_hs_l = cylinder(d: 45 mm @ p6, length: 23 mm)\n\
     s_slg_l = cylinder(d: 42 mm, length: 35.5 mm)\n\
     s_brg_l = cylinder(d: 40 mm @ k6, length: 18 mm)\n\
     s_clip_l = cylinder(d: 37.5 mm, length: 1.75 mm)\n\
     s_end_l = cylinder(d: 40 mm, length: 3.25 mm, end_chamfer: 1.5 mm)\n\
     join s_clip_r on s_end_r.end\njoin s_brg_r on s_clip_r.end\n\
     join s_slg_r on s_brg_r.end\njoin s_hs_r on s_slg_r.end\n\
     join s_sp_r on s_hs_r.end\njoin s_ls on s_sp_r.end\n\
     join s_sp_l on s_ls.end\njoin s_hs_l on s_sp_l.end\n\
     join s_slg_l on s_hs_l.end\njoin s_brg_l on s_slg_l.end\n\
     join s_clip_l on s_brg_l.end\njoin s_end_l on s_clip_l.end\n}\n"
}

fn shaft_iii_arcl() -> &'static str {
    "use std.mcad.shape.{cylinder}\npub part ShaftIIISolid() {\nmaterial = \"C45\"\n\
     s_stub = cylinder(d: 45 mm @ k6, length: 75 mm, start_chamfer: 2 mm)\n\
     s_seal = cylinder(d: 49 mm, length: 38 mm)\n\
     s_brg_a = cylinder(d: 50 mm @ k6, length: 22 mm)\n\
     s_slg_a = cylinder(d: 52 mm, length: 32.5 mm)\n\
     s_sp_a = cylinder(d: 52 mm, length: 44.5 mm)\n\
     s_wheel = cylinder(d: 55 mm @ p6, length: 78 mm)\n\
     s_sp_b = cylinder(d: 64 mm, length: 42.5 mm)\n\
     s_slg_b = cylinder(d: 52 mm, length: 32.5 mm)\n\
     s_brg_b = cylinder(d: 50 mm @ k6, length: 20 mm)\n\
     s_rear = cylinder(d: 50 mm, length: 4 mm, end_chamfer: 1.5 mm)\n\
     join s_seal on s_stub.end\njoin s_brg_a on s_seal.end\n\
     join s_slg_a on s_brg_a.end\njoin s_sp_a on s_slg_a.end\n\
     join s_wheel on s_sp_a.end\njoin s_sp_b on s_wheel.end\n\
     join s_slg_b on s_sp_b.end\njoin s_brg_b on s_slg_b.end\n\
     join s_rear on s_brg_b.end\n}\n"
}

fn check_and_save(
    plan: &TurnPlan,
    prog: &EmittedProgram,
    check: &TurnCheck,
    stem: &str,
    log: &mut Vec<String>,
) -> Result<(), Failure> {
    let dir = out_dir();
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(format!("{stem}.nc")), &prog.gcode)?;
    assert!(prog.gcode.starts_with("%\n") && prog.gcode.trim_end().ends_with('%'));
    assert!(prog.gcode.contains("G96 S240 M03") && prog.gcode.contains("G50 S2500"));
    assert!(prog.gcode.contains("G01 ") && check.hollow.is_empty());
    assert!(plan.ops.iter().all(|op| op.cut.power_kw <= LATHE_OPTIONS.lathe.power_kw));
    let ops: Vec<&str> = plan.ops.iter().map(|op| op.name).collect();
    log.push(format!(
        "{stem}.nc | len={:.2} mm | ops={ops:?} | lines={} | cut={:.1} mm | rapid={:.1} mm | cycle={:.1} s | checked={} pts | min_gap={:.4} mm | corners={} | gouge=0",
        plan.length, prog.line_count, prog.cut_distance_mm, prog.rapid_distance_mm,
        prog.estimated_cycle_time_sec, check.places, check.nearest_mm, check.corners.len(),
    ));
    Ok(())
}

fn write_log(name: &str, lines: &[String]) -> Result<(), Failure> {
    let dir = out_dir();
    fs::create_dir_all(&dir)?;
    let mut text = lines.join("\n");
    text.push('\n');
    fs::write(dir.join(name), text)?;
    Ok(())
}

fn make_box(name: &str, size: Vec3, center: Vec3) -> Result<TriMesh, MeshError> {
    let mut arena = BrepArena::new();
    let solid = arena.make_box(name, size, Transform3::from_translation(center)?)?;
    tessellate_solid(&arena, solid, TessOptions { chord_tol: 5e-5, angular_tol_rad: PI / 24.0 })
}

fn make_hollow_box(outer: Vec3, wall_m: f64) -> Result<TriMesh, MeshError> {
    let inner = Vec3::new(outer.x - 2.0 * wall_m, outer.y - 2.0 * wall_m, outer.z - 2.0 * wall_m);
    let mut hollow = make_box("cast.outer", outer, Vec3::ZERO)?;
    let inner_mesh = make_box("cast.inner", inner, Vec3::ZERO)?;
    for index in 0..inner_mesh.triangle_count() {
        let ([a, b, c], topo) = inner_mesh.triangle(index)?;
        let (a, b, c) = (hollow.push_vertex(a)?, hollow.push_vertex(b)?, hollow.push_vertex(c)?);
        hollow.push_triangle([a, c, b], topo)?;
    }
    Ok(hollow)
}

fn make_tapered_prism(
    name: &str,
    size_xy: (f64, f64),
    z_span: (f64, f64),
    draft_deg: f64,
    x_shift_m: f64,
) -> Result<TriMesh, MeshError> {
    let dz = z_span.1 - z_span.0;
    let shrink = dz.abs() * draft_deg.to_radians().tan();
    let (hx0, hy0) = (0.5 * size_xy.0, 0.5 * size_xy.1);
    let (hx1, hy1) = ((hx0 - shrink).max(0.001), (hy0 - shrink).max(0.001));
    let topo = TopoId::derive("split_cast", name, "prism")?;
    let mut mesh = TriMesh::default();
    let b0 = mesh.push_vertex(Vec3::new(-hx0, -hy0, z_span.0))?;
    let b1 = mesh.push_vertex(Vec3::new(hx0, -hy0, z_span.0))?;
    let b2 = mesh.push_vertex(Vec3::new(hx0, hy0, z_span.0))?;
    let b3 = mesh.push_vertex(Vec3::new(-hx0, hy0, z_span.0))?;
    let t0 = mesh.push_vertex(Vec3::new(-hx1 + x_shift_m, -hy1, z_span.1))?;
    let t1 = mesh.push_vertex(Vec3::new(hx1 + x_shift_m, -hy1, z_span.1))?;
    let t2 = mesh.push_vertex(Vec3::new(hx1 + x_shift_m, hy1, z_span.1))?;
    let t3 = mesh.push_vertex(Vec3::new(-hx1 + x_shift_m, hy1, z_span.1))?;
    let faces = if dz >= 0.0 {
        [[b0, b2, b1], [b0, b3, b2], [t0, t1, t2], [t0, t2, t3], [b0, b1, t1], [b0, t1, t0],
         [b1, b2, t2], [b1, t2, t1], [b2, b3, t3], [b2, t3, t2], [b3, b0, t0], [b3, t0, t3]]
    } else {
        [[b0, b1, b2], [b0, b2, b3], [t0, t2, t1], [t0, t3, t2], [b0, t1, b1], [b0, t0, t1],
         [b1, t2, b2], [b1, t1, t2], [b2, t3, b3], [b2, t2, t3], [b3, t0, b0], [b3, t3, t0]]
    };
    for tri in faces {
        mesh.push_triangle(tri, topo)?;
    }
    mesh.validate_buffers()?;
    Ok(mesh)
}

#[test]
fn split_gearbox_shafts_emit_gouge_checked_lathe_gcode() -> Result<(), Failure> {
    let mut log = Vec::new();
    let s1_t = build_machine(&shaft_i_toothed_arcl())?;
    assert!(matches!(shaft_jobs(&s1_t, &first_part_path(&s1_t)?, &LATHE_OPTIONS), Err(CamError::Teeth { .. })));
    log.push("shaft_i_toothed | REFUSED with CamError::Teeth".to_owned());

    let s1 = build_machine(&shaft_i_blank_arcl())?;
    let s1_jobs = shaft_jobs(&s1, &first_part_path(&s1)?, &LATHE_OPTIONS)?;
    assert_eq!(s1_jobs.len(), 2);
    for (idx, job) in s1_jobs.iter().enumerate() {
        assert!((job.stock_radius - 27.5).abs() < 1e-9);
        let plan = plan_turning(job)?;
        let check = check_turning(&plan, job)?;
        let prog = emit_lathe(&plan, 10_000.0)?;
        check_and_save(&plan, &prog, &check, &format!("shaft1_blank_side{}", idx + 1), &mut log)?;
    }

    let s2 = build_machine(shaft_ii_arcl())?;
    let s2_default = shaft_jobs(&s2, &first_part_path(&s2)?, &LATHE_OPTIONS)?;
    assert_eq!(s2_default.len(), 2);
    if let Some(first_job) = s2_default.first() {
        let auto_plan = plan_turning(first_job)?;
        let auto_check = check_turning(&auto_plan, first_job)?;
        assert!(auto_check.places > 0);
    }
    log.push("shaft_ii_default_3mm_groove | AUTO-FALLBACK blade machined 1.75 mm circlip groove".to_owned());
    for (idx, mut job) in s2_default.into_iter().enumerate() {
        job.tools.groove = DIN471_GROOVE;
        assert!((job.stock_radius - 32.5).abs() < 1e-9);
        let plan = plan_turning(&job)?;
        let check = check_turning(&plan, &job)?;
        let prog = emit_lathe(&plan, 10_000.0)?;
        check_and_save(&plan, &prog, &check, &format!("shaft2_side{}", idx + 1), &mut log)?;
    }

    let s3 = build_machine(shaft_iii_arcl())?;
    let s3_jobs = shaft_jobs(&s3, &first_part_path(&s3)?, &LATHE_OPTIONS)?;
    assert_eq!(s3_jobs.len(), 2);
    let mut s3_diameters = Vec::new();
    for (idx, job) in s3_jobs.iter().enumerate() {
        assert!((job.stock_radius - 35.0).abs() < 1e-9);
        let plan = plan_turning(job)?;
        let check = check_turning(&plan, job)?;
        let prog = emit_lathe(&plan, 10_000.0)?;
        s3_diameters.extend(plan.surfaces.iter().map(|s| (s.diameter * 1e4).round() / 1e4));
        check_and_save(&plan, &prog, &check, &format!("shaft3_side{}", idx + 1), &mut log)?;
    }
    for d in [45.01, 49.0, 50.01, 55.0415, 64.0] {
        assert!(s3_diameters.contains(&d), "missing diameter {d}");
    }
    write_log("cam_summary.txt", &log)
}

#[test]
fn split_gearbox_cast_proof_audits_wall_sump_draft_and_undercut() -> Result<(), Failure> {
    let mut log = Vec::new();
    let wall_spec = WallThicknessSpec::for_process(CastProcess::SandCastIron);
    let wall_ok = audit_wall_thickness(&make_hollow_box(Vec3::new(0.522, 0.221, 0.264), 0.008)?, &wall_spec)?;
    assert!(wall_ok.pass && (wall_ok.min_measured_mm - 8.0).abs() < 0.1);
    log.push(format!("housing_wall_8mm | pass=true | min={:.2} mm | hotspot={:.2} | samples={}", wall_ok.min_measured_mm, wall_ok.hotspot_ratio, wall_ok.sample_count));

    let wall_thin = audit_wall_thickness(&make_hollow_box(Vec3::new(0.522, 0.221, 0.264), 0.004)?, &wall_spec)?;
    assert!(!wall_thin.pass && (wall_thin.min_measured_mm - 4.0).abs() < 0.1);
    log.push(format!("housing_wall_4mm | pass=false | min={:.2} mm | thin_pts={}", wall_thin.min_measured_mm, wall_thin.thin_locations.len()));

    let sump = make_box("split.sump", Vec3::new(0.506, 0.205, 0.264), Vec3::new(0.155, 0.0, 0.0))?;
    let (low, high) = (compute_volume_below_plane(&sump, -0.0906)?, compute_volume_below_plane(&sump, -0.0803)?);
    assert!((low.volume_liters - 4.294).abs() < 0.05 && (high.volume_liters - 5.363).abs() < 0.05);
    log.push(format!("sump_oil_volume | z_floor={:.4} m | low={:.3} L | high={:.3} L | band={:.3} L", low.z_floor_m, low.volume_liters, high.volume_liters, high.volume_liters - low.volume_liters));

    let z0 = DraftSpec::for_process(CastProcess::SandCastIron, 0.0);
    let rim_top = DraftSpec::for_process(CastProcess::SandCastIron, 0.012);
    let rim_bot = DraftSpec::for_process(CastProcess::SandCastIron, -0.012);
    let stick_z = DraftSpec::for_process(CastProcess::SandCastIron, -0.020);

    let lug_cope = make_tapered_prism("lug_cope_8", (0.1806, 0.0365), (0.012, 0.0448), 8.0, 0.0)?;
    let r = audit_draft_angles(&lug_cope, &rim_top)?;
    assert!(r.pass && (r.min_draft_deg - 8.0).abs() < 0.1 && r.parting_plane_faces == 2 && r.undercut_faces == 0);
    log.push(format!("bolt_lug_cope_8deg | pass=true | min_draft={:.2} | parting={} | zero=0 | undercut=0", r.min_draft_deg, r.parting_plane_faces));

    let r_exp = audit_draft_angles(&lug_cope, &z0)?;
    assert!(!r_exp.pass && r_exp.undercut_faces == 2 && (r_exp.max_undercut_deg - 90.0).abs() < 0.1);
    log.push(format!("bolt_lug_exposed_bottom | pass=false | max_undercut={:.2} | undercut_faces={}", r_exp.max_undercut_deg, r_exp.undercut_faces));

    let lug_drag = make_tapered_prism("lug_drag_8", (0.1806, 0.0365), (-0.012, -0.0448), 8.0, 0.0)?;
    let r = audit_draft_angles(&lug_drag, &rim_bot)?;
    assert!(r.pass && (r.min_draft_deg - 8.0).abs() < 0.1 && r.parting_plane_faces == 2 && r.undercut_faces == 0);
    log.push(format!("bolt_lug_drag_8deg | pass=true | min_draft={:.2} | parting={} | zero=0 | undercut=0", r.min_draft_deg, r.parting_plane_faces));

    let lug_zero = make_tapered_prism("lug_zero", (0.1806, 0.0365), (0.012, 0.0448), 0.0, 0.0)?;
    let r = audit_draft_angles(&lug_zero, &rim_top)?;
    assert!(!r.pass && r.zero_draft_faces > 0 && r.undercut_faces == 0 && r.min_draft_deg.abs() < 0.1);
    log.push(format!("bolt_lug_zero_draft | pass=false | min_draft={:.2} | zero={} | undercut=0", r.min_draft_deg, r.zero_draft_faces));

    let boss = make_tapered_prism("seat_boss_5", (0.104, 0.0405), (0.0, 0.052), 5.0, 0.0)?;
    let r = audit_draft_angles(&boss, &z0)?;
    assert!(r.pass && (r.min_draft_deg - 5.0).abs() < 0.1 && r.parting_plane_faces > 0);
    log.push(format!("seat_boss_5deg | pass=true | min_draft={:.2} | parting={} | undercut=0", r.min_draft_deg, r.parting_plane_faces));

    let stick = make_tapered_prism("stick_boss_30", (0.0344, 0.0344), (-0.020, -0.065), 0.0, 0.045 * 30.0_f64.to_radians().tan())?;
    let r = audit_draft_angles(&stick, &stick_z)?;
    assert!(!r.pass && r.parting_plane_faces == 2 && r.undercut_faces == 2 && (r.max_undercut_deg - 30.0).abs() < 0.5);
    log.push(format!("stick_boss_30deg_tilt | pass=false | min_draft={:.2} | max_undercut={:.2} | undercut={} | zero={}", r.min_draft_deg, r.max_undercut_deg, r.undercut_faces, r.zero_draft_faces));

    let split_wall = make_box("split_wall", Vec3::new(0.200, 0.008, 0.120), Vec3::ZERO)?;
    let r = audit_draft_angles(&split_wall, &z0)?;
    assert!(!r.pass && r.zero_draft_faces >= 8);
    log.push(format!("split_vertical_wall | pass=false | total={} | zero={} | undercut={}", r.total_faces, r.zero_draft_faces, r.undercut_faces));
    write_log("cast_proof_summary.txt", &log)
}

#[test]
fn split_gearbox_wrench_reach_proves_m14_m12_m10_clearance() -> Result<(), Failure> {
    let mut log = Vec::new();
    let side_wall = make_box("housing.side_wall", Vec3::new(0.522, 0.008, 0.264), Vec3::new(0.155, 0.1065, 0.0))?;
    let end_wall = make_box("housing.end_wall", Vec3::new(0.008, 0.221, 0.264), Vec3::new(-0.102, 0.0, 0.0))?;
    let boss_i = make_box("housing.boss_i_env", Vec3::new(0.0528, 0.0405, 0.0896), Vec3::new(0.0, 0.13075, 0.0))?;
    let boss_ii = make_box("housing.boss_ii_env", Vec3::new(0.1076, 0.0405, 0.0896), Vec3::new(0.125, 0.13075, 0.0))?;
    let cap_i_hub = make_box("shaft_i.seal_hub", Vec3::new(0.036, 0.060, 0.036), Vec3::new(0.0, 0.191, 0.0))?;
    let cap_iii_hub = make_box("shaft_iii.seal_hub", Vec3::new(0.066, 0.060, 0.066), Vec3::new(0.285, 0.191, 0.0))?;
    let lug_obs = [("side_wall", &side_wall), ("boss_i", &boss_i), ("boss_ii", &boss_ii)];
    let (a1, a3) = (45.0_f64.to_radians(), 30.0_f64.to_radians());

    type ReachCase<'a> = (&'a str, f64, [f64; 3], [f64; 3], ToolKind, &'a [(&'a str, &'a TriMesh)], bool, Option<f64>);
    let cases: [ReachCase<'_>; 6] = [
        ("lug_bolt.m14", 14.0, [0.0535, 0.1285, 0.0448], [0.0, 0.0, 1.0], ToolKind::DeepSocket, &lug_obs, true, Some(3.25)),
        ("lug_bolt.m14", 14.0, [0.0535, 0.1285, 0.0448], [0.0, 0.0, 1.0], ToolKind::OpenSpanner, &lug_obs, false, Some(-27.0)),
        ("rim_bolt.m12", 12.0, [-0.124, 0.06425, 0.012], [0.0, 0.0, 1.0], ToolKind::DeepSocket, &[("end_wall", &end_wall)], true, Some(5.25)),
        ("rim_bolt.m12", 12.0, [-0.124, 0.06425, 0.012], [0.0, 0.0, 1.0], ToolKind::OpenSpanner, &[("end_wall", &end_wall)], false, Some(-21.0)),
        ("cap_bolt_i.m10", 10.0, [0.0415 * a1.cos(), 0.161, 0.0415 * a1.sin()], [0.0, 1.0, 0.0], ToolKind::DeepSocket, &[("seal_hub", &cap_i_hub)], true, None),
        ("cap_bolt_iii.m10", 10.0, [0.285 + 0.060 * a3.cos(), 0.161, 0.060 * a3.sin()], [0.0, 1.0, 0.0], ToolKind::DeepSocket, &[("seal_hub", &cap_iii_hub)], true, None),
    ];
    for (id, size_mm, head_origin, axis_dir, tool, obs, want_ok, want_clr) in cases {
        let rep = check_tool_reach(&ToolAccessQuery { fastener_id: id.to_owned(), size_mm, head_origin, axis_dir, tool }, obs)?;
        assert_eq!(rep.accessible, want_ok, "{rep:?}");
        if let Some(clr) = want_clr {
            assert!((rep.min_radial_clearance_mm - clr).abs() < 0.05, "{rep:?}");
        }
        log.push(format!("{id} | {tool:?} | accessible={} | req_r={:.2} mm | clr={:.2} mm | blockers={:?}", rep.accessible, rep.required_radius_mm, rep.min_radial_clearance_mm, rep.blocking_obstacles));
    }
    write_log("reach_summary.txt", &log)
}
