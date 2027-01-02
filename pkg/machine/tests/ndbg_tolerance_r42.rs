use std::f64::consts::{PI, TAU};

use arc_kernel::geom::{TopoId, Transform3, Vec3};
use arc_kernel::mesh::{AssemblyBody, TriMesh, solve_assembly_order};
use arc_machine::tolerance::{
    ChainLink, DatumFeature, DatumGeom, GdtKind, Sdt, ToleranceCallout, bearing_misalignment,
    build_drf_mask, evaluate_stackup, fit_tolerance, sample_skin_model, sdt_bound_from_callout,
    skin_radial_error, solve_drf, worst_skin_clearance_mm,
};

fn check(cond: bool, msg: String) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg) }
}

fn box_mesh(lo: Vec3, hi: Vec3) -> TriMesh {
    let xs = vec![lo.x, hi.x, hi.x, lo.x, lo.x, hi.x, hi.x, lo.x];
    let ys = vec![lo.y, lo.y, hi.y, hi.y, lo.y, lo.y, hi.y, hi.y];
    let zs = vec![lo.z, lo.z, lo.z, lo.z, hi.z, hi.z, hi.z, hi.z];
    let tris: [[u32; 3]; 12] = [
        [0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7],
        [0, 1, 5], [0, 5, 4], [2, 3, 7], [2, 7, 6],
        [1, 2, 6], [1, 6, 5], [3, 0, 4], [3, 4, 7],
    ];
    let mut indices = Vec::with_capacity(12);
    let mut topo_tags = Vec::with_capacity(12);
    for (i, t) in tris.iter().enumerate() {
        indices.push(*t);
        topo_tags.push(TopoId::from_bytes([u8::try_from(i).unwrap_or(0); 32]));
    }
    TriMesh { xs, ys, zs, indices, topo_tags }
}

fn concat_meshes(parts: &[TriMesh]) -> TriMesh {
    let mut out = TriMesh::default();
    for m in parts {
        let base = u32::try_from(out.xs.len()).unwrap_or(0);
        out.xs.extend_from_slice(&m.xs);
        out.ys.extend_from_slice(&m.ys);
        out.zs.extend_from_slice(&m.zs);
        out.indices.extend(m.indices.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
        out.topo_tags.extend_from_slice(&m.topo_tags);
    }
    out
}

fn cyl_mesh(z0: f64, z1: f64, r: f64, segs: usize) -> TriMesh {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let mut zs = Vec::new();
    let n = f64::from(u32::try_from(segs).unwrap_or(1));
    for z in [z0, z1] {
        for j in 0..segs {
            let (s, c) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / n).sin_cos();
            xs.push(r * c);
            ys.push(r * s);
            zs.push(z);
        }
    }
    let mut indices = Vec::new();
    let mut topo_tags = Vec::new();
    let s = u32::try_from(segs).unwrap_or(0);
    for j in 1..segs.saturating_sub(1) {
        let ju = u32::try_from(j).unwrap_or(0);
        indices.push([0, ju + 1, ju]);
        topo_tags.push(TopoId::from_bytes([1; 32]));
        indices.push([s, s + ju, s + ju + 1]);
        topo_tags.push(TopoId::from_bytes([2; 32]));
    }
    for j in 0..segs {
        let ju = u32::try_from(j).unwrap_or(0);
        let j2 = u32::try_from((j + 1) % segs).unwrap_or(0);
        indices.push([ju, j2, s + j2]);
        topo_tags.push(TopoId::from_bytes([3; 32]));
        indices.push([ju, s + j2, s + ju]);
        topo_tags.push(TopoId::from_bytes([3; 32]));
    }
    TriMesh { xs, ys, zs, indices, topo_tags }
}

fn body(name: &str, mesh: TriMesh, pose: Transform3, bends: bool) -> AssemblyBody {
    AssemblyBody {
        name: name.to_owned(),
        part_type: String::new(),
        mesh,
        pose,
        bends,
    }
}

#[test]
fn rigid_two_body_subassembly_extracts_together() -> Result<(), String> {
    let flywheel = cyl_mesh(-0.005, 0.005, 0.04, 24);
    let top_bar = box_mesh(Vec3::new(-0.048, -0.048, 0.005), Vec3::new(0.048, 0.048, 0.015));
    let bot_bar = box_mesh(Vec3::new(-0.048, -0.048, -0.015), Vec3::new(0.048, 0.048, -0.005));
    let side_px = box_mesh(Vec3::new(0.04, -0.048, -0.015), Vec3::new(0.048, 0.048, 0.015));
    let side_nx = box_mesh(Vec3::new(-0.048, -0.048, -0.015), Vec3::new(-0.04, 0.048, 0.015));
    let side_py = box_mesh(Vec3::new(-0.048, 0.04, -0.015), Vec3::new(0.048, 0.048, 0.015));
    let side_ny = box_mesh(Vec3::new(-0.048, -0.048, -0.015), Vec3::new(0.048, -0.04, 0.015));
    let belt_loop = concat_meshes(&[top_bar, bot_bar, side_px, side_nx, side_py, side_ny]);
    let stand = box_mesh(Vec3::new(-0.080, -0.080, -0.030), Vec3::new(0.080, 0.080, -0.018));
    let report = solve_assembly_order(
        &[
            body("stand", stand, Transform3::IDENTITY, false),
            body("flywheel", flywheel, Transform3::IDENTITY, false),
            body("belt", belt_loop, Transform3::IDENTITY, false),
        ],
        None,
        &[],
    )
    .map_err(|e| e.to_string())?;
    check(report.complete, format!("expected coupled 2-body pair to extract: {:?}", report.blocked))?;
    check(report.blocked.is_empty(), format!("blocked: {:?}", report.blocked))?;
    check(report.order.len() == 2, format!("expected 2 steps, got {}", report.order.len()))?;
    let coupled = report.order.iter().any(|s| s.with.len() == 1);
    check(coupled, format!("expected coupled 2-body step, got {:?}", report.order))?;
    Ok(())
}

#[test]
fn radial_60deg_bolt_and_cylinder_extract_along_exact_axis() -> Result<(), String> {
    let angle = 60.0_f64.to_radians();
    let pose = Transform3::from_axis_angle(Vec3::UNIT_X, angle, Vec3::ZERO)
        .map_err(|e| e.to_string())?;
    let cyl = box_mesh(Vec3::new(-0.03, -0.03, 0.0), Vec3::new(0.03, 0.03, 0.06));
    let bolt_shank = cyl_mesh(0.0, 0.025, 0.004, 16);
    let bolt_head = cyl_mesh(0.025, 0.032, 0.007, 16);
    let bolt = concat_meshes(&[bolt_shank, bolt_head]);
    let report = solve_assembly_order(
        &[
            body("cyl1", cyl, pose, false),
            body("hb1", bolt, pose, false),
        ],
        None,
        &[],
    )
    .map_err(|e| e.to_string())?;
    check(report.complete, format!("blocked: {:?}", report.blocked))?;
    check(report.blocked.is_empty(), format!("blocked: {:?}", report.blocked))?;
    Ok(())
}

#[test]
fn iso1101_drf_stackup_and_bearing_misalignment() -> Result<(), String> {
    let callout_a = ToleranceCallout {
        path: "housing.bore_a".to_owned(),
        face: "bore".to_owned(),
        kind: GdtKind::Position,
        zone_mm: 0.04,
        span_mm: 20.0,
        material: Some('M'),
        mmc_bonus_mm: 0.02,
        drf: vec![("A".to_owned(), None), ("B".to_owned(), Some('M'))],
        axis: [0.0, 0.0, 1.0],
    };
    let sdt_a = sdt_bound_from_callout(&callout_a);
    check((sdt_a.tx - 0.03).abs() < 1e-9, format!("tx={}", sdt_a.tx))?;
    check((sdt_a.rx - 0.003).abs() < 1e-9, format!("rx={}", sdt_a.rx))?;

    let callout_b = ToleranceCallout {
        path: "housing.bore_b".to_owned(),
        face: "bore".to_owned(),
        kind: GdtKind::Perpendicularity,
        zone_mm: 0.02,
        span_mm: 20.0,
        material: None,
        mmc_bonus_mm: 0.0,
        drf: vec![("A".to_owned(), None)],
        axis: [0.0, 0.0, 1.0],
    };
    let sdt_b = sdt_bound_from_callout(&callout_b);
    check((sdt_b.rx - 0.001).abs() < 1e-9, format!("rx={}", sdt_b.rx))?;

    let datums = vec![
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::Plane { normal: [0.0, 0.0, 1.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::Plane { normal: [0.0, 1.0, 0.0] }, shift_mm: 0.005 },
        DatumFeature { letter: "C".to_owned(), geom: DatumGeom::Plane { normal: [1.0, 0.0, 0.0] }, shift_mm: 0.0 },
    ];
    let (mask, shift) = build_drf_mask(&datums);
    check(mask.locked_count() == 6, format!("locked={}", mask.locked_count()))?;
    check((shift.ty - 0.005).abs() < 1e-9, format!("shift.ty={}", shift.ty))?;

    let fit = fit_tolerance("shaft_bore", 20.0, "H7", "g6").ok_or("missing ISO 286 fit")?;
    check(fit.c_min_mm > 0.0 && fit.c_max_mm > fit.c_min_mm, format!("fit={fit:?}"))?;

    let chain = vec![
        ChainLink::identity("a".to_owned(), Sdt { tx: 0.03, ..Sdt::zero() }, 1.0),
        ChainLink::identity("b".to_owned(), Sdt { tx: 0.04, ..Sdt::zero() }, 1.0),
    ];
    let report = evaluate_stackup(0.06, &chain);
    check((report.wc_half_mm - 0.07).abs() < 1e-9, format!("wc={}", report.wc_half_mm))?;
    check((report.rss_half_mm - 0.05).abs() < 1e-9, format!("rss={}", report.rss_half_mm))?;
    check(report.wc_margin_mm < 0.0, format!("wc_margin={}", report.wc_margin_mm))?;
    check(report.rss_margin_mm > 0.0, format!("rss_margin={}", report.rss_margin_mm))?;

    let mis = bearing_misalignment(
        Sdt { rx: 0.0005, tx: 0.01, ..Sdt::zero() },
        Sdt { ry: 0.0003, tx: 0.01, ..Sdt::zero() },
        100.0,
        0.0002,
        0.0001,
        10.0,
    );
    let expected_a = ((0.0005_f64 + 0.02 / 100.0) + 0.0002) * (180.0 * 60.0 / PI);
    check((mis.theta_a_wc_arcmin - expected_a).abs() < 1e-6, format!("theta_a={}", mis.theta_a_wc_arcmin))?;
    check(mis.within_limit, format!("mis={mis:?}"))?;

    let s1 = sample_skin_model(sdt_a, 0.01, 32, 0);
    let s2 = sample_skin_model(sdt_a, 0.01, 32, 0);
    check(s1 == s2, "skin-model seed:0 must be deterministic".to_owned())?;
    let first = s1.first().ok_or("empty skin samples")?;
    let r_err = skin_radial_error(first, 0.0);
    check((r_err - (first.a2_mm + first.a3_mm)).abs() < 1e-12, format!("r_err={r_err}"))?;
    let worst = worst_skin_clearance_mm(0.1, Sdt { tx: 0.02, ..Sdt::zero() }, 0.01, 32, 0);
    check((0.06..0.1).contains(&worst), format!("worst={worst}"))?;
    Ok(())
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn assert_orthonormal_rh(e1: [f64; 3], e2: [f64; 3], e3: [f64; 3]) -> Result<(), String> {
    check((dot3(e1, e1) - 1.0).abs() < 1e-12, format!("|e1|={}", dot3(e1, e1)))?;
    check((dot3(e2, e2) - 1.0).abs() < 1e-12, format!("|e2|={}", dot3(e2, e2)))?;
    check((dot3(e3, e3) - 1.0).abs() < 1e-12, format!("|e3|={}", dot3(e3, e3)))?;
    check(dot3(e1, e2).abs() < 1e-12, format!("e1.e2={}", dot3(e1, e2)))?;
    check(dot3(e2, e3).abs() < 1e-12, format!("e2.e3={}", dot3(e2, e3)))?;
    check(dot3(e3, e1).abs() < 1e-12, format!("e3.e1={}", dot3(e3, e1)))?;
    let c = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    check((dot3(c, e3) - 1.0).abs() < 1e-12, format!("det={}", dot3(c, e3)))?;
    Ok(())
}

#[test]
fn se3_drf_handles_oblique_planes_and_non_orthogonal_secondary() -> Result<(), String> {
    for deg in [30.0_f64, 45.0, 60.0] {
        let (s, c) = deg.to_radians().sin_cos();
        let n = [s, 0.0, c];
        let f = solve_drf(&[DatumFeature {
            letter: "A".to_owned(),
            geom: DatumGeom::Plane { normal: n },
            shift_mm: 0.0,
        }]);
        assert_orthonormal_rh(f.e1, f.e2, f.e3)?;
        check(f.rank == 3, format!("{deg}deg plane rank={}", f.rank))?;
        check(f.mask.locked_count() == 3, format!("{deg}deg mask={}", f.mask.locked_count()))?;
        check(!f.redundant && !f.is_full_lock, format!("{deg}deg flags"))?;
        check(dot3(f.e3, n) > 1.0 - 1e-12, format!("{deg}deg e3 alignment"))?;
        check(f.residual_norm([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]) < 1e-12, format!("{deg}deg slide e1"))?;
        check(f.residual_norm([0.0, 1.0, 0.0, 0.0, 0.0, 0.0]) < 1e-12, format!("{deg}deg slide e2"))?;
        check(f.residual_norm([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]) < 1e-12, format!("{deg}deg spin e3"))?;
        check((f.residual_norm([0.0, 0.0, 1.0, 0.0, 0.0, 0.0]) - 1.0).abs() < 1e-12, format!("{deg}deg lock e3"))?;
    }

    let (s30, c30) = 30.0_f64.to_radians().sin_cos();
    let f2 = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::Plane { normal: [0.0, 0.0, 1.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::Plane { normal: [0.0, s30, c30] }, shift_mm: 0.01 },
    ]);
    assert_orthonormal_rh(f2.e1, f2.e2, f2.e3)?;
    check(f2.rank == 5 && f2.mask.locked_count() == 5, format!("non-orth rank={}", f2.rank))?;
    check(!f2.redundant && !f2.is_full_lock, "non-orth flags".to_owned())?;
    check(f2.residual_norm([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]) < 1e-12, "x slide must remain free".to_owned())?;
    check(f2.residual_norm([0.0, 1.0, 0.0, 0.0, 0.0, 0.0]) > 0.99, "y slide must be locked".to_owned())?;
    check(f2.residual_norm([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]) > 0.99, "rz spin must be locked".to_owned())?;

    let (s45, c45) = 45.0_f64.to_radians().sin_cos();
    let f3 = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::Plane { normal: [0.0, 0.0, 1.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::Plane { normal: [0.0, s30, c30] }, shift_mm: 0.0 },
        DatumFeature { letter: "C".to_owned(), geom: DatumGeom::Plane { normal: [c45, s45, 0.0] }, shift_mm: 0.0 },
    ]);
    check(f3.rank == 6 && f3.is_full_lock && f3.mask.locked_count() == 6, format!("f3={f3:?}"))?;
    check(!f3.redundant, "f3 should not be redundant".to_owned())?;

    let f_rot = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::Plane { normal: [1.0, 1.0, 1.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::Plane { normal: [1.0, -1.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "C".to_owned(), geom: DatumGeom::Plane { normal: [1.0, 1.0, -2.0] }, shift_mm: 0.0 },
    ]);
    assert_orthonormal_rh(f_rot.e1, f_rot.e2, f_rot.e3)?;
    check(f_rot.rank == 6 && f_rot.is_full_lock, format!("f_rot rank={}", f_rot.rank))?;
    Ok(())
}

#[test]
fn se3_drf_handles_tilted_axes_parallel_pins_points_and_redundancy() -> Result<(), String> {
    let (s45, c45) = 45.0_f64.to_radians().sin_cos();
    let tilt = [s45, 0.0, c45];
    let fc = solve_drf(&[DatumFeature {
        letter: "A".to_owned(),
        geom: DatumGeom::Cylinder { axis: tilt },
        shift_mm: 0.0,
    }]);
    assert_orthonormal_rh(fc.e1, fc.e2, fc.e3)?;
    check(fc.rank == 4 && fc.mask.locked_count() == 4, format!("cyl rank={}", fc.rank))?;
    check(fc.residual_norm([0.0, 0.0, 1.0, 0.0, 0.0, 0.0]) < 1e-12, "axial slide free".to_owned())?;
    check(fc.residual_norm([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]) < 1e-12, "axial spin free".to_owned())?;

    let f_coax = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::CylinderAt { axis: tilt, point: [0.0, 0.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::CylinderAt { axis: tilt, point: [30.0 * s45, 0.0, 30.0 * c45] }, shift_mm: 0.01 },
    ]);
    check(f_coax.rank == 4 && f_coax.redundant, format!("coax={f_coax:?}"))?;
    check(f_coax.shift.tx.abs() < 1e-12 && f_coax.shift.ty.abs() < 1e-12, "redundant shift skipped".to_owned())?;

    let f_pins = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::CylinderAt { axis: [0.0, 0.0, 1.0], point: [0.0, 0.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::CylinderAt { axis: [0.0, 0.0, 1.0], point: [50.0, 0.0, 0.0] }, shift_mm: 0.0 },
    ]);
    check(f_pins.rank == 5 && !f_pins.redundant, format!("pins={f_pins:?}"))?;
    check(f_pins.residual_norm([0.0, 0.0, 1.0, 0.0, 0.0, 0.0]) < 1e-12, "z slide free for 2 pins".to_owned())?;
    check(f_pins.residual_norm([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]) > 0.99, "rz locked by 2nd pin".to_owned())?;

    let f_par = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::Plane { normal: [s45, 0.0, c45] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::Plane { normal: [-s45, 0.0, -c45] }, shift_mm: 0.02 },
    ]);
    check(f_par.rank == 3 && f_par.redundant, format!("parallel={f_par:?}"))?;

    let f_pts = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::Point { point: [0.0, 0.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::Point { point: [60.0, 0.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "C".to_owned(), geom: DatumGeom::Point { point: [0.0, 40.0, 0.0] }, shift_mm: 0.0 },
    ]);
    check(f_pts.rank == 6 && f_pts.is_full_lock && !f_pts.redundant, format!("3pt={f_pts:?}"))?;

    let f_col = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::Point { point: [0.0, 0.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::Point { point: [60.0, 0.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "C".to_owned(), geom: DatumGeom::Point { point: [120.0, 0.0, 0.0] }, shift_mm: 0.0 },
    ]);
    check(f_col.rank == 5 && f_col.redundant, format!("collinear={f_col:?}"))?;

    let f_over = solve_drf(&[
        DatumFeature { letter: "A".to_owned(), geom: DatumGeom::Plane { normal: [0.0, 0.0, 1.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "B".to_owned(), geom: DatumGeom::Plane { normal: [0.0, 1.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "C".to_owned(), geom: DatumGeom::Plane { normal: [1.0, 0.0, 0.0] }, shift_mm: 0.0 },
        DatumFeature { letter: "D".to_owned(), geom: DatumGeom::Plane { normal: [1.0, 1.0, 1.0] }, shift_mm: 0.0 },
    ]);
    check(f_over.rank == 6 && f_over.is_full_lock && f_over.redundant, format!("over={f_over:?}"))?;
    Ok(())
}
