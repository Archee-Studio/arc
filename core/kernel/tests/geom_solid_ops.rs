use std::f64::consts::PI;

use arc_kernel::geom::{
    blend_curved_edge, extrude_profile, loft_sections, max_fitting_fillet_radius, revolve_profile,
    sweep_profile, EdgeBlendKind, GeomError, LoftSection, Profile2, ProfilePt, Transform3, Vec3,
};

fn ensure(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_owned()) }
}

fn sampled_area_and_r_centroid(pts: &[(f64, f64)]) -> (f64, f64) {
    let n = pts.len();
    let mut area2 = 0.0_f64;
    let mut rc_acc = 0.0_f64;
    for i in 0..n {
        let j = (i + 1) % n;
        if let (Some(&a), Some(&b)) = (pts.get(i), pts.get(j)) {
            let cross = a.0 * b.1 - b.0 * a.1;
            area2 += cross;
            rc_acc += (a.0 + b.0) * cross;
        }
    }
    let area = 0.5 * area2;
    let rc = rc_acc / (3.0 * area2);
    (area.abs(), rc.abs())
}

fn circle_section(cx: f64, cy: f64, z: f64, rx: f64, ry: f64, segs: usize) -> LoftSection {
    let mut pts = Vec::with_capacity(segs);
    let denom = f64::from(u32::try_from(segs).unwrap_or(1));
    for i in 0..segs {
        let theta = 2.0 * PI * (f64::from(u32::try_from(i).unwrap_or(0)) / denom);
        let (s, c) = theta.sin_cos();
        pts.push(Vec3::new(cx + rx * c, cy + ry * s, z));
    }
    LoftSection::new(pts)
}

fn ring_normal(positions: &[Vec3], ring_idx: usize, m: usize) -> Option<Vec3> {
    let base_a = ring_idx * m;
    let base_b = (ring_idx + 1) * m;
    let a0 = positions.get(base_a).copied()?;
    let a1 = positions.get(base_a + 1).copied()?;
    let b0 = positions.get(base_b).copied()?;
    (a1 - a0).cross(b0 - a0).try_normalize().ok()
}

fn err_str(e: GeomError) -> String {
    e.to_string()
}

#[test]
fn helical_gear_blank_revolve_matches_pappus() -> Result<(), String> {
    let d = (7.0_f64 * PI / 180.0).tan();
    let web_half = 0.012;
    let face_half = 0.030;
    let dz_draft = (face_half - web_half) * d;
    let r_bore = 0.045;
    let r_hub_base = 0.085;
    let r_hub_web = r_hub_base + dz_draft;
    let r_rim_in_base = 0.195;
    let r_rim_in_web = r_rim_in_base - dz_draft;
    let r_tip = 0.235;

    let profile = Profile2::new(
        vec![
            ProfilePt::sharp(r_bore, -face_half),
            ProfilePt::sharp(r_hub_base, -face_half),
            ProfilePt::fillet(r_hub_web, -web_half, 0.004),
            ProfilePt::fillet(r_rim_in_web, -web_half, 0.008),
            ProfilePt::sharp(r_rim_in_base, -face_half),
            ProfilePt::sharp(r_tip, -face_half),
            ProfilePt::sharp(r_tip, face_half),
            ProfilePt::sharp(r_rim_in_base, face_half),
            ProfilePt::fillet(r_rim_in_web, web_half, 0.008),
            ProfilePt::fillet(r_hub_web, web_half, 0.004),
            ProfilePt::sharp(r_hub_base, face_half),
            ProfilePt::sharp(r_bore, face_half),
        ],
        true,
    );

    let arc_segs = 12;
    let sampled = profile.sample_points(arc_segs).map_err(err_str)?;
    let (area, r_cent) = sampled_area_and_r_centroid(&sampled);
    let pappus_vol = 2.0 * PI * r_cent * area;

    let solid = revolve_profile(
        "op.gear_blank",
        &profile,
        2.0 * PI,
        128,
        arc_segs,
        Transform3::IDENTITY,
    )
    .map_err(err_str)?;
    ensure(solid.watertight, "gear blank must be watertight")?;
    ensure(solid.mass_props.volume > 0.0, "volume must be positive")?;
    let rel_err = (solid.mass_props.volume - pappus_vol).abs() / pappus_vol;
    ensure(rel_err < 0.005, &format!("gear blank rel_err={rel_err}"))?;
    ensure(solid.mass_props.centroid.z.abs() < 1e-6, "centroid z mismatch")?;
    ensure(
        solid.mass_props.inertia_diag.z > solid.mass_props.inertia_diag.x,
        "polar inertia should exceed radial inertia",
    )?;

    let tensor = solid.inertia_tensor();
    ensure((tensor[0][1] - tensor[1][0]).abs() < 1e-12, "inertia tensor asymmetry")?;

    let half_solid =
        revolve_profile("op.gear_half", &profile, PI, 64, arc_segs, Transform3::IDENTITY)
            .map_err(err_str)?;
    ensure(half_solid.watertight, "half revolve must be watertight")?;
    let half_err = (half_solid.mass_props.volume - 0.5 * pappus_vol).abs() / (0.5 * pappus_vol);
    ensure(half_err < 0.005, &format!("half revolve rel_err={half_err}"))?;
    Ok(())
}

#[test]
fn extruded_filleted_bracket_with_hole_exact_volume() -> Result<(), String> {
    let w = 0.120;
    let h = 0.080;
    let t = 0.015;
    let r_corner = 0.010;
    let r_hole = 0.018;

    let outer = Profile2::new(
        vec![
            ProfilePt::fillet(-0.5 * w, -0.5 * h, r_corner),
            ProfilePt::fillet(0.5 * w, -0.5 * h, r_corner),
            ProfilePt::fillet(0.5 * w, 0.5 * h, r_corner),
            ProfilePt::fillet(-0.5 * w, 0.5 * h, r_corner),
        ],
        true,
    );

    let hole_segs = 48;
    let mut hole_pts = Vec::with_capacity(hole_segs);
    let denom = f64::from(u32::try_from(hole_segs).unwrap_or(1));
    for i in 0..hole_segs {
        let theta = 2.0 * PI * (f64::from(u32::try_from(i).unwrap_or(0)) / denom);
        let (s, c) = theta.sin_cos();
        hole_pts.push(ProfilePt::sharp(r_hole * c, r_hole * s));
    }
    let hole = Profile2::new(hole_pts, true);

    let solid = extrude_profile(
        "op.bracket",
        &outer,
        std::slice::from_ref(&hole),
        t,
        0.0,
        16,
        Transform3::IDENTITY,
    )
    .map_err(err_str)?;
    ensure(solid.watertight, "bracket must be watertight")?;
    let expected = (w * h - (4.0 - PI) * r_corner * r_corner - PI * r_hole * r_hole) * t;
    let rel_err = (solid.mass_props.volume - expected).abs() / expected;
    ensure(rel_err < 0.005, &format!("bracket rel_err={rel_err}"))?;

    let drafted = extrude_profile(
        "op.bracket_draft",
        &outer,
        &[hole],
        t,
        5.0 * PI / 180.0,
        12,
        Transform3::IDENTITY,
    )
    .map_err(err_str)?;
    ensure(drafted.watertight, "drafted bracket must be watertight")?;
    ensure(drafted.mass_props.volume > 0.0, "drafted volume must be positive")?;
    ensure(
        drafted.mass_props.volume < solid.mass_props.volume,
        "positive draft should taper top smaller",
    )?;
    Ok(())
}

#[test]
fn smooth_five_section_turbo_housing_loft_c1_continuous() -> Result<(), String> {
    let segs = 32;
    let sections = vec![
        circle_section(0.0, 0.0, 0.00, 0.035, 0.035, segs),
        circle_section(0.006, 0.0, 0.04, 0.055, 0.050, segs),
        circle_section(0.012, 0.004, 0.09, 0.068, 0.062, segs),
        circle_section(0.008, 0.002, 0.14, 0.048, 0.046, segs),
        circle_section(0.0, 0.0, 0.18, 0.030, 0.030, segs),
    ];
    let steps = 20;
    let smooth_loft =
        loft_sections("op.turbo_smooth", &sections, steps, true, true).map_err(err_str)?;
    let linear_loft =
        loft_sections("op.turbo_linear", &sections, steps, false, true).map_err(err_str)?;

    ensure(smooth_loft.watertight, "smooth loft must be watertight")?;
    ensure(linear_loft.watertight, "linear loft must be watertight")?;
    ensure(smooth_loft.mass_props.volume > 0.0, "loft volume must be positive")?;

    let mut max_smooth_angle = 0.0_f64;
    let mut max_linear_angle = 0.0_f64;
    for span_boundary in 1..4_usize {
        let r_before = span_boundary * steps - 1;
        let r_after = span_boundary * steps;
        if let (Some(n0), Some(n1)) = (
            ring_normal(&smooth_loft.positions, r_before, segs),
            ring_normal(&smooth_loft.positions, r_after, segs),
        ) {
            max_smooth_angle = max_smooth_angle.max(n0.dot(n1).clamp(-1.0, 1.0).acos());
        }
        if let (Some(n0), Some(n1)) = (
            ring_normal(&linear_loft.positions, r_before, segs),
            ring_normal(&linear_loft.positions, r_after, segs),
        ) {
            max_linear_angle = max_linear_angle.max(n0.dot(n1).clamp(-1.0, 1.0).acos());
        }
    }
    ensure(
        max_smooth_angle < max_linear_angle * 0.25,
        &format!("smooth={max_smooth_angle} linear={max_linear_angle}"),
    )?;
    ensure(max_smooth_angle < 0.09, &format!("smooth angle too sharp: {max_smooth_angle}"))?;
    Ok(())
}

#[test]
fn twisted_duct_sweep_along_s_curve_no_frenet_flip() -> Result<(), String> {
    let duct = Profile2::new(
        vec![
            ProfilePt::chamfer(-0.015, -0.010, 0.002),
            ProfilePt::chamfer(0.015, -0.010, 0.002),
            ProfilePt::chamfer(0.015, 0.010, 0.002),
            ProfilePt::chamfer(-0.015, 0.010, 0.002),
        ],
        true,
    );

    let path_pts = 41_usize;
    let mut path = Vec::with_capacity(path_pts);
    let denom = f64::from(u32::try_from(path_pts - 1).unwrap_or(1));
    for i in 0..path_pts {
        let t = f64::from(u32::try_from(i).unwrap_or(0)) / denom;
        let x = 0.08 * (2.0 * PI * t).sin();
        let y = 0.03 * (PI * t).sin();
        let z = 0.40 * t;
        path.push(Vec3::new(x, y, z));
    }

    let solid =
        sweep_profile("op.duct_sweep", &duct, &path, 0.5 * PI, 0.7, 4, true).map_err(err_str)?;
    ensure(solid.watertight, "sweep must be watertight")?;
    ensure(solid.mass_props.volume > 0.0, "sweep volume must be positive")?;

    for tri in &solid.triangles {
        let [a, b, c] = *tri;
        let pa = solid
            .positions
            .get(usize::try_from(a).unwrap_or(0))
            .copied()
            .unwrap_or(Vec3::ZERO);
        let pb = solid
            .positions
            .get(usize::try_from(b).unwrap_or(0))
            .copied()
            .unwrap_or(Vec3::ZERO);
        let pc = solid
            .positions
            .get(usize::try_from(c).unwrap_or(0))
            .copied()
            .unwrap_or(Vec3::ZERO);
        let area = 0.5 * (pb - pa).cross(pc - pa).norm();
        ensure(area > 1e-12, &format!("degenerate sweep triangle area={area}"))?;
    }
    Ok(())
}

#[test]
fn pipe_tee_cylinder_cylinder_blend_and_oversized_error() -> Result<(), String> {
    let r_main = 0.030;
    let r_branch = 0.020;
    let kind = EdgeBlendKind::CylinderCylinder {
        r_main_m: r_main,
        r_branch_m: r_branch,
        angle_rad: 0.5 * PI,
    };
    let wall = 0.025;
    let max_r = max_fitting_fillet_radius(kind, wall).map_err(err_str)?;
    ensure(max_r > 0.003 && max_r < 0.025, "unexpected max fitting radius")?;

    let v_segs = 12;
    let u_segs = 48;
    let blend = blend_curved_edge("op.tee_fillet", kind, 0.003, wall, u_segs, v_segs)
        .map_err(err_str)?;
    ensure(!blend.watertight, "open blend patch should not be watertight")?;
    ensure(!blend.triangles.is_empty(), "blend must emit triangles")?;

    let v_cols = v_segs + 1;
    for i in 0..u_segs {
        if let Some(&p_main) = blend.positions.get(i * v_cols) {
            let d_main = p_main.y.hypot(p_main.z);
            ensure((d_main - r_main).abs() < 1e-6, &format!("d_main={d_main}"))?;
        }
        if let Some(&p_branch) = blend.positions.get(i * v_cols + v_segs) {
            let d_branch = p_branch.x.hypot(p_branch.y);
            ensure((d_branch - r_branch).abs() < 1e-6, &format!("d_branch={d_branch}"))?;
        }
    }

    let oversized = blend_curved_edge("op.tee_too_big", kind, 0.025, wall, u_segs, v_segs);
    match oversized {
        Err(GeomError::FilletRadiusTooLarge { requested_m, max_fitting_m }) => {
            ensure((requested_m - 0.025).abs() < 1e-12, "requested_m mismatch")?;
            ensure((max_fitting_m - max_r).abs() < 1e-12, "max_fitting_m mismatch")?;
        }
        _ => return Err("expected FilletRadiusTooLarge".to_owned()),
    }

    let pp = blend_curved_edge(
        "op.pp",
        EdgeBlendKind::PlanePlane { dihedral_rad: 0.5 * PI, length_m: 0.05 },
        0.004,
        0.020,
        8,
        8,
    )
    .map_err(err_str)?;
    ensure(!pp.triangles.is_empty(), "plane-plane blend empty")?;

    let pc = blend_curved_edge(
        "op.pc",
        EdgeBlendKind::PlaneCylinder { cyl_radius_m: 0.020, is_outer: true },
        0.004,
        0.020,
        24,
        8,
    )
    .map_err(err_str)?;
    ensure(!pc.triangles.is_empty(), "plane-cylinder blend empty")?;
    Ok(())
}

#[test]
fn profile_validation_and_clamping() -> Result<(), String> {
    let bowtie = Profile2::new(
        vec![
            ProfilePt::sharp(0.0, 0.0),
            ProfilePt::sharp(1.0, 1.0),
            ProfilePt::sharp(1.0, 0.0),
            ProfilePt::sharp(0.0, 1.0),
        ],
        true,
    );
    ensure(
        matches!(bowtie.sample_points(4), Err(GeomError::SelfIntersectingProfile)),
        "expected SelfIntersectingProfile",
    )?;

    let mut cw = Profile2::new(
        vec![
            ProfilePt::fillet(0.0, 0.0, 0.5),
            ProfilePt::fillet(0.0, 0.1, 0.5),
            ProfilePt::fillet(0.1, 0.1, 0.5),
            ProfilePt::fillet(0.1, 0.0, 0.5),
        ],
        true,
    );
    ensure(cw.signed_area() < 0.0, "expected negative signed area")?;
    cw.ensure_ccw();
    ensure(cw.signed_area() > 0.0, "expected positive signed area")?;
    let clamped = cw.sample_points(8).map_err(err_str)?;
    ensure(clamped.len() > 4, "expected clamped fillet arc samples")?;
    let c = cw.centroid().map_err(err_str)?;
    ensure((c.0 - 0.05).abs() < 1e-12 && (c.1 - 0.05).abs() < 1e-12, "centroid mismatch")?;
    let (mn, mx) = cw.bounds().map_err(err_str)?;
    ensure(mn.0.abs() < 1e-12 && (mx.0 - 0.1).abs() < 1e-12, "bounds mismatch")?;
    Ok(())
}
