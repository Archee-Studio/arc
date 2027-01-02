use std::f64::consts::PI;

use arc_kernel::geom::{
    extrude_profile, loft_sections, revolve_profile, sample_arc_spine, sample_filleted_path,
    shell_solid, sweep_profile, sweep_profile_with_holes, GeomError, LoftSection, Profile2,
    ProfilePt, SweepOptions, TopoId, Transform3, Vec3,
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

#[test]
fn shell_solid_closed_and_open_box_exact_volume() -> Result<(), String> {
    let lx = 0.120;
    let ly = 0.080;
    let lz = 0.050;
    let wall = 0.005;
    let outer = Profile2::new(
        vec![
            ProfilePt::sharp(0.0, 0.0),
            ProfilePt::sharp(lx, 0.0),
            ProfilePt::sharp(lx, ly),
            ProfilePt::sharp(0.0, ly),
        ],
        true,
    );
    let solid = extrude_profile("op.box", &outer, &[], lz, 0.0, 4, Transform3::IDENTITY)
        .map_err(err_str)?;

    let closed_shell = shell_solid("op.box.closed", &solid, wall, &[]).map_err(err_str)?;
    ensure(closed_shell.watertight, "closed box shell must be watertight")?;
    let expected_closed = lx * ly * lz - (lx - 2.0 * wall) * (ly - 2.0 * wall) * (lz - 2.0 * wall);
    let err_closed = (closed_shell.mass_props.volume - expected_closed).abs() / expected_closed;
    ensure(err_closed < 1e-10, &format!("closed shell rel_err={err_closed}"))?;

    let top_topo = TopoId::derive("op.box", "extrude.cap.top", "z1").map_err(err_str)?;
    let open_shell = shell_solid("op.box.open", &solid, wall, &[top_topo]).map_err(err_str)?;
    ensure(open_shell.watertight, "open box shell must be watertight")?;
    let expected_open = lx * ly * lz - (lx - 2.0 * wall) * (ly - 2.0 * wall) * (lz - wall);
    let err_open = (open_shell.mass_props.volume - expected_open).abs() / expected_open;
    ensure(err_open < 1e-10, &format!("open shell rel_err={err_open}"))?;
    ensure((open_shell.aabb.max.z - lz).abs() < 1e-12, "open rim must remain flush with top")?;

    ensure(
        shell_solid("op.box.bad", &solid, 0.0, &[]).is_err(),
        "zero thickness must be rejected",
    )?;
    ensure(
        shell_solid("op.box.thick", &solid, 0.030, &[]).is_err(),
        "collapsing thickness must be rejected",
    )?;
    Ok(())
}

#[test]
fn shell_solid_open_pipe_and_skin_shell_match_analytic() -> Result<(), String> {
    let r = 0.050;
    let h = 0.120;
    let wall = 0.006;
    let segs = 64_usize;
    let mut ring = Vec::with_capacity(segs);
    let denom = f64::from(u32::try_from(segs).unwrap_or(1));
    for i in 0..segs {
        let th = 2.0 * PI * (f64::from(u32::try_from(i).unwrap_or(0)) / denom);
        let (s, c) = th.sin_cos();
        ring.push(ProfilePt::sharp(r * c, r * s));
    }
    let cyl = extrude_profile(
        "op.pipe_cyl",
        &Profile2::new(ring, true),
        &[],
        h,
        0.0,
        4,
        Transform3::IDENTITY,
    )
    .map_err(err_str)?;
    let bot_topo = TopoId::derive("op.pipe_cyl", "extrude.cap.bottom", "z0").map_err(err_str)?;
    let top_topo = TopoId::derive("op.pipe_cyl", "extrude.cap.top", "z1").map_err(err_str)?;
    let pipe = shell_solid("op.pipe_shell", &cyl, wall, &[bot_topo, top_topo]).map_err(err_str)?;
    ensure(pipe.watertight, "open pipe shell must be watertight")?;
    let expected = PI * (r * r - (r - wall) * (r - wall)) * h;
    let rel_err = (pipe.mass_props.volume - expected).abs() / expected;
    ensure(rel_err < 0.015, &format!("pipe shell rel_err={rel_err}"))?;

    let leaf = arc_kernel::solid::Leaf::new(
        "enclosure",
        arc_kernel::solid::Shape::Extrude {
            outline: arc_kernel::solid::Outline::polygon(&[
                (0.0, 0.0),
                (0.100, 0.0),
                (0.100, 0.060),
                (0.0, 0.060),
            ]),
            length: 0.040,
        },
        arc_kernel::solid::Pose::default(),
    );
    let base_skin = arc_kernel::mesh::skin(&leaf, 0.1, arc_kernel::mesh::FINE);
    let top_surf = base_skin
        .surfaces
        .iter()
        .position(|s| {
            matches!(
                s,
                arc_kernel::mesh::Surface::Plane { at, normal }
                    if (at.x - 0.040).abs() < 1e-6 && normal.x.abs() > 0.99
            )
        })
        .ok_or_else(|| "missing top surface in skin".to_owned())?;
    let shelled_skin = arc_kernel::mesh::shell_skin(&base_skin, 0.004, &[top_surf])?;
    let vol_expected =
        0.040 * 0.100 * 0.060 - (0.040 - 0.004) * (0.100 - 0.008) * (0.060 - 0.008);
    let vol_got = shelled_skin.weight().volume.abs();
    let skin_err = (vol_got - vol_expected).abs() / vol_expected;
    ensure(skin_err < 1e-9, &format!("skin shell rel_err={skin_err}"))?;
    Ok(())
}

#[test]
fn loft_square_to_circle_transition_watertight() -> Result<(), String> {
    let half = 0.040;
    let r = 0.030;
    let h = 0.100;
    let sq = LoftSection::new(vec![
        Vec3::new(-half, -half, 0.0),
        Vec3::new(half, -half, 0.0),
        Vec3::new(half, half, 0.0),
        Vec3::new(-half, half, 0.0),
    ]);
    let circ = circle_section(0.0, 0.0, h, r, r, 32);
    let solid = loft_sections("op.sq_to_circ", &[sq, circ], 8, false, true).map_err(err_str)?;
    ensure(solid.watertight, "square-to-circle loft must be watertight")?;
    let min_vol = PI * r * r * h;
    let max_vol = (2.0 * half) * (2.0 * half) * h;
    ensure(
        solid.mass_props.volume > min_vol && solid.mass_props.volume < max_vol,
        &format!("loft vol={} not in ({min_vol}, {max_vol})", solid.mass_props.volume),
    )?;
    Ok(())
}

#[test]
fn sweep_l_section_ibeam_and_hollow_duct_along_arc_and_filleted_path() -> Result<(), String> {
    let l_sec = Profile2::new(
        vec![
            ProfilePt::sharp(0.0, 0.0),
            ProfilePt::sharp(0.040, 0.0),
            ProfilePt::sharp(0.040, 0.008),
            ProfilePt::sharp(0.008, 0.008),
            ProfilePt::sharp(0.008, 0.040),
            ProfilePt::sharp(0.0, 0.040),
        ],
        true,
    );
    let corners = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.200, 0.0, 0.0),
        Vec3::new(0.200, 0.0, 0.200),
    ];
    let bent_path = sample_filleted_path(&corners, 0.050, 16).map_err(err_str)?;
    let l_solid =
        sweep_profile("op.l_beam_bend", &l_sec, &bent_path, 0.0, 1.0, 4, true).map_err(err_str)?;
    ensure(l_solid.watertight, "L-section sweep must be watertight")?;
    ensure(l_solid.mass_props.volume > 0.0, "L-section sweep volume must be positive")?;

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
    .map_err(err_str)?;
    let i_solid =
        sweep_profile("op.i_beam_arc", &i_beam, &arc_path, 0.0, 1.0, 4, true).map_err(err_str)?;
    ensure(i_solid.watertight, "I-beam arc sweep must be watertight")?;
    let i_area = i_beam.signed_area().abs();
    let expected_i_vol = i_area * arc_r * 0.5 * PI;
    let i_err = (i_solid.mass_props.volume - expected_i_vol).abs() / expected_i_vol;
    ensure(i_err < 0.01, &format!("I-beam arc vol rel_err={i_err}"))?;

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
    .map_err(err_str)?;
    ensure(duct.watertight, "hollow rectangular duct sweep must be watertight")?;
    let duct_area = 0.050 * 0.030 - 0.040 * 0.020;
    let expected_duct_vol = duct_area * arc_r * 0.5 * PI;
    let duct_err = (duct.mass_props.volume - expected_duct_vol).abs() / expected_duct_vol;
    ensure(duct_err < 0.01, &format!("duct vol rel_err={duct_err}"))?;
    Ok(())
}
