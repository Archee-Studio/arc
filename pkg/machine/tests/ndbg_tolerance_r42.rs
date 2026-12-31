use std::f64::consts::{PI, TAU};

use arc_kernel::geom::{TopoId, Transform3, Vec3};
use arc_kernel::mesh::{AssemblyBody, TriMesh, solve_assembly_order};
use arc_machine::tolerance::{
    ChainLink, DatumFeature, DatumGeom, GdtKind, Sdt, ToleranceCallout, bearing_misalignment,
    build_drf_mask, evaluate_stackup, fit_tolerance, sample_skin_model, sdt_bound_from_callout,
    skin_radial_error, worst_skin_clearance_mm,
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
