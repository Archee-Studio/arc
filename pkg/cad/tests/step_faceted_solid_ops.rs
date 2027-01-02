use std::f64::consts::PI;

use arc_cad::mcad::{emit_step_mesh, lift_step, look_step, read_step};
use arc_kernel::geom::{
    extrude_profile, loft_sections, sample_arc_spine, shell_solid, sweep_profile,
    sweep_profile_with_holes, LoftSection, Profile2, ProfilePt, SolidTriSurface, SweepOptions,
    TopoId, Transform3, Vec3,
};
use arc_kernel::mesh::{validate_watertight, TriMesh};

fn check(cond: bool, msg: String) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg) }
}

fn solid_to_trimesh(solid: &SolidTriSurface) -> Result<TriMesh, String> {
    let mut mesh = TriMesh::default();
    for &p in &solid.positions {
        let _ = mesh.push_vertex(p).map_err(|e| e.to_string())?;
    }
    let fallback = TopoId::derive("arc.test.solid_ops.0.1.0", "face", "default")
        .map_err(|e| e.to_string())?;
    for (ti, &tri) in solid.triangles.iter().enumerate() {
        let tag = solid.face_topos.get(ti).copied().unwrap_or(fallback);
        mesh.push_triangle(tri, tag).map_err(|e| e.to_string())?;
    }
    Ok(mesh)
}

fn circle_section(cx: f64, cy: f64, z: f64, r: f64, segs: usize) -> LoftSection {
    let mut pts = Vec::with_capacity(segs);
    let denom = f64::from(u32::try_from(segs).unwrap_or(1));
    for i in 0..segs {
        let theta = 2.0 * PI * (f64::from(u32::try_from(i).unwrap_or(0)) / denom);
        let (s, c) = theta.sin_cos();
        pts.push(Vec3::new(cx + r * c, cy + r * s, z));
    }
    LoftSection::new(pts)
}

fn build_five_solid_ops() -> Result<Vec<(String, TriMesh, f64)>, String> {
    let mut out = Vec::new();

    let (lx, ly, lz, wall) = (0.120, 0.080, 0.050, 0.005);
    let box_outer = Profile2::new(
        vec![
            ProfilePt::sharp(0.0, 0.0),
            ProfilePt::sharp(lx, 0.0),
            ProfilePt::sharp(lx, ly),
            ProfilePt::sharp(0.0, ly),
        ],
        true,
    );
    let box_solid = extrude_profile("op.box", &box_outer, &[], lz, 0.0, 4, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let top_topo = TopoId::derive("op.box", "extrude.cap.top", "z1").map_err(|e| e.to_string())?;
    let open_box = shell_solid("op.box.open", &box_solid, wall, &[top_topo])
        .map_err(|e| e.to_string())?;
    let open_box_vol = lx * ly * lz - (lx - 2.0 * wall) * (ly - 2.0 * wall) * (lz - wall);
    out.push(("open_shell_box".to_owned(), solid_to_trimesh(&open_box)?, open_box_vol));

    let (r, h, pwall, segs) = (0.050_f64, 0.120_f64, 0.006_f64, 64_usize);
    let denom = f64::from(u32::try_from(segs).unwrap_or(1));
    let ring: Vec<ProfilePt> = (0..segs)
        .map(|i| {
            let (s, c) = (2.0 * PI * f64::from(u32::try_from(i).unwrap_or(0)) / denom).sin_cos();
            ProfilePt::sharp(r * c, r * s)
        })
        .collect();
    let cyl = extrude_profile("op.pipe_cyl", &Profile2::new(ring, true), &[], h, 0.0, 4, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let bot_topo = TopoId::derive("op.pipe_cyl", "extrude.cap.bottom", "z0").map_err(|e| e.to_string())?;
    let top_p = TopoId::derive("op.pipe_cyl", "extrude.cap.top", "z1").map_err(|e| e.to_string())?;
    let open_pipe = shell_solid("op.pipe_shell", &cyl, pwall, &[bot_topo, top_p])
        .map_err(|e| e.to_string())?;
    let open_pipe_vol = open_pipe.mass_props.volume;
    out.push(("open_shell_pipe".to_owned(), solid_to_trimesh(&open_pipe)?, open_pipe_vol));

    let half = 0.040;
    let sq = LoftSection::new(vec![
        Vec3::new(-half, -half, 0.0),
        Vec3::new(half, -half, 0.0),
        Vec3::new(half, half, 0.0),
        Vec3::new(-half, half, 0.0),
    ]);
    let circ = circle_section(0.0, 0.0, 0.100, 0.030, 32);
    let loft = loft_sections("op.sq_to_circ", &[sq, circ], 8, false, true)
        .map_err(|e| e.to_string())?;
    out.push(("square_to_circle_loft".to_owned(), solid_to_trimesh(&loft)?, loft.mass_props.volume));

    let i_beam = Profile2::new(
        vec![
            ProfilePt::sharp(-0.020, -0.025),
            ProfilePt::sharp(0.020, -0.025),
            ProfilePt::sharp(0.020, -0.019),
            ProfilePt::sharp(0.004, -0.019),
            ProfilePt::sharp(0.004, 0.019),
            ProfilePt::sharp(0.020, 0.019),
            ProfilePt::sharp(0.020, 0.025),
            ProfilePt::sharp(-0.020, 0.025),
            ProfilePt::sharp(-0.020, 0.019),
            ProfilePt::sharp(-0.004, 0.019),
            ProfilePt::sharp(-0.004, -0.019),
            ProfilePt::sharp(-0.020, -0.019),
        ],
        true,
    );
    let arc_r = 0.250;
    let arc_path = sample_arc_spine(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::UNIT_Z,
        Vec3::new(arc_r, 0.0, 0.0),
        0.5 * PI,
        32,
    )
    .map_err(|e| e.to_string())?;
    let i_solid = sweep_profile("op.i_beam_arc", &i_beam, &arc_path, 0.0, 1.0, 4, true)
        .map_err(|e| e.to_string())?;
    out.push(("ibeam_arc_sweep".to_owned(), solid_to_trimesh(&i_solid)?, i_solid.mass_props.volume));

    let duct_outer = Profile2::new(
        vec![
            ProfilePt::sharp(-0.025, -0.015),
            ProfilePt::sharp(0.025, -0.015),
            ProfilePt::sharp(0.025, 0.015),
            ProfilePt::sharp(-0.025, 0.015),
        ],
        true,
    );
    let duct_inner = Profile2::new(
        vec![
            ProfilePt::sharp(-0.020, -0.010),
            ProfilePt::sharp(0.020, -0.010),
            ProfilePt::sharp(0.020, 0.010),
            ProfilePt::sharp(-0.020, 0.010),
        ],
        true,
    );
    let duct = sweep_profile_with_holes(
        "op.rect_duct",
        &duct_outer,
        &[duct_inner],
        &arc_path,
        SweepOptions { arc_segs: 4, ..SweepOptions::default() },
    )
    .map_err(|e| e.to_string())?;
    out.push(("hollow_duct_arc_sweep".to_owned(), solid_to_trimesh(&duct)?, duct.mass_props.volume));

    Ok(out)
}

#[test]
fn faceted_step_exports_product_wrapper_for_all_solid_ops() -> Result<(), String> {
    let dump_dir = std::env::var("ARC_DUMP_FACETED_STEP_DIR").ok();
    for (name, mesh, expected_vol) in build_five_solid_ops()? {
        let wt = validate_watertight(&mesh).map_err(|e| e.to_string())?;
        check(wt.is_watertight, format!("{name}: input not watertight"))?;
        let step = emit_step_mesh(&name, &mesh).map_err(|e| e.to_string())?;
        for needle in [
            "PRODUCT(",
            "PRODUCT_DEFINITION_FORMATION(",
            "PRODUCT_DEFINITION(",
            "PRODUCT_DEFINITION_SHAPE(",
            "SHAPE_DEFINITION_REPRESENTATION(",
            "FACETED_BREP_SHAPE_REPRESENTATION(",
            "FACETED_BREP(",
            "SI_UNIT(.MILLI.,.METRE.)",
            "GEOMETRIC_REPRESENTATION_CONTEXT(3)",
        ] {
            check(step.contains(needle), format!("{name}: missing {needle}"))?;
        }
        let inspected = look_step(&step).map_err(|e| e.to_string())?;
        let lifted = lift_step(&step).map_err(|e| e.to_string())?;
        check(
            lifted.report.skipped_entities.is_empty(),
            format!("{name}: skipped {:?}", lifted.report.skipped_entities),
        )?;
        check(
            lifted.report.total_entities() == inspected.entity_count,
            format!("{name}: accounting mismatch"),
        )?;
        let vol = lifted.mesh.signed_volume().map_err(|e| e.to_string())?;
        let rel = (vol - expected_vol).abs() / expected_vol;
        check(rel < 1e-6, format!("{name}: lifted vol={vol} expected={expected_vol} rel={rel}"))?;

        let read_res = read_step(&step).map_err(|e| e.to_string())?;
        check(read_res.parts.len() == 1, format!("{name}: read_step parts={}", read_res.parts.len()))?;
        let read_rel = (read_res.total_volume - expected_vol).abs() / expected_vol;
        check(read_rel < 1e-6, format!("{name}: read_step vol={} expected={expected_vol}", read_res.total_volume))?;

        if let Some(dir) = &dump_dir {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let path = format!("{dir}/{name}.step");
            std::fs::write(&path, &step).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[test]
fn faceted_step_emits_brep_with_voids_for_closed_hollow_shell() -> Result<(), String> {
    let (lx, ly, lz, wall) = (0.120, 0.080, 0.050, 0.005);
    let box_outer = Profile2::new(
        vec![
            ProfilePt::sharp(0.0, 0.0),
            ProfilePt::sharp(lx, 0.0),
            ProfilePt::sharp(lx, ly),
            ProfilePt::sharp(0.0, ly),
        ],
        true,
    );
    let box_solid = extrude_profile("op.box_c", &box_outer, &[], lz, 0.0, 4, Transform3::IDENTITY)
        .map_err(|e| e.to_string())?;
    let closed_shell = shell_solid("op.box.closed", &box_solid, wall, &[])
        .map_err(|e| e.to_string())?;
    let expected_vol = lx * ly * lz - (lx - 2.0 * wall) * (ly - 2.0 * wall) * (lz - 2.0 * wall);
    let mesh = solid_to_trimesh(&closed_shell)?;
    let step = emit_step_mesh("closed_shell_box", &mesh).map_err(|e| e.to_string())?;
    check(step.contains("BREP_WITH_VOIDS("), "expected BREP_WITH_VOIDS for closed hollow shell".to_owned())?;
    check(step.contains("ORIENTED_CLOSED_SHELL("), "expected ORIENTED_CLOSED_SHELL".to_owned())?;
    let lifted = lift_step(&step).map_err(|e| e.to_string())?;
    check(lifted.report.skipped_entities.is_empty(), format!("skipped {:?}", lifted.report.skipped_entities))?;
    let vol = lifted.mesh.signed_volume().map_err(|e| e.to_string())?;
    let rel = (vol - expected_vol).abs() / expected_vol;
    check(rel < 1e-6, format!("closed shell vol={vol} expected={expected_vol}"))?;
    let read_res = read_step(&step).map_err(|e| e.to_string())?;
    let read_rel = (read_res.total_volume - expected_vol).abs() / expected_vol;
    check(read_rel < 1e-6, format!("read_step closed shell vol={} expected={expected_vol}", read_res.total_volume))?;
    if let Ok(dir) = std::env::var("ARC_DUMP_FACETED_STEP_DIR") {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(format!("{dir}/closed_shell_box.step"), &step).map_err(|e| e.to_string())?;
    }
    Ok(())
}
