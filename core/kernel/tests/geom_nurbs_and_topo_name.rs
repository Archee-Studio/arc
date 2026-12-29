use std::f64::consts::{FRAC_PI_2, PI, TAU};

use arc_kernel::geom::nurbs::{nurbs_circular_arc, NurbsCurve, NurbsSurface};
use arc_kernel::geom::topo_name::{
    FaceSelector, FeatureOpKind, FeaturePath, TopoName, TopoRegistry,
};
use arc_kernel::geom::{GeomError, Vec3};

fn ensure(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_owned()) }
}

fn err_str(e: GeomError) -> String {
    e.to_string()
}

#[test]
fn quarter_circle_nurbs_arc_is_exact_to_sub_picometer() -> Result<(), String> {
    let center = Vec3::new(0.010, -0.020, 0.005);
    let radius = 0.050;
    let arc = nurbs_circular_arc(center, Vec3::UNIT_X, Vec3::UNIT_Y, radius, FRAC_PI_2)
        .map_err(err_str)?;

    ensure(arc.degree == 2, "arc must be degree 2")?;
    ensure(arc.control_points.len() == 3, "quarter arc must have 3 control points")?;
    let expected_w = (FRAC_PI_2 * 0.5).cos();
    let w1 = arc.weights.get(1).copied().ok_or("missing mid weight")?;
    ensure((w1 - expected_w).abs() < 1e-14, "mid weight must equal cos(sweep/2)")?;

    let samples = arc.sample_curve(17).map_err(err_str)?;
    ensure(samples.len() == 17, "expected 17 sample points")?;
    for (idx, pt) in samples.iter().copied().enumerate() {
        let dist = pt.distance(center);
        ensure(
            (dist - radius).abs() < 1e-12,
            &format!("sample {idx} radial error exceeded 1e-12: {}", (dist - radius).abs()),
        )?;
        ensure((pt.z - center.z).abs() < 1e-14, "arc must remain coplanar")?;
    }

    let p0 = arc.eval_curve(0.0).map_err(err_str)?;
    let p1 = arc.eval_curve(1.0).map_err(err_str)?;
    ensure(p0.distance(center + Vec3::UNIT_X.scale(radius)) < 1e-12, "start point mismatch")?;
    ensure(p1.distance(center + Vec3::UNIT_Y.scale(radius)) < 1e-12, "end point mismatch")?;

    let t0 = arc.eval_curve_tangent(0.0).map_err(err_str)?;
    let t1 = arc.eval_curve_tangent(1.0).map_err(err_str)?;
    ensure((t0 - Vec3::UNIT_Y).norm() < 1e-12, "start tangent must be +Y")?;
    ensure((t1 - (-Vec3::UNIT_X)).norm() < 1e-12, "end tangent must be -X")?;

    let t_mid = arc.eval_curve_tangent(0.5).map_err(err_str)?;
    let p_mid = arc.eval_curve(0.5).map_err(err_str)?;
    let radial = (p_mid - center).try_normalize().map_err(err_str)?;
    ensure(t_mid.dot(radial).abs() < 1e-12, "tangent must be orthogonal to radius")?;
    ensure((t_mid.norm() - 1.0).abs() < 1e-12, "tangent must be unit length")?;
    Ok(())
}

#[test]
fn full_circle_and_negative_sweep_arcs_remain_exact() -> Result<(), String> {
    let center = Vec3::ZERO;
    let radius = 0.030;
    let full = nurbs_circular_arc(center, Vec3::UNIT_X, Vec3::UNIT_Z, radius, TAU)
        .map_err(err_str)?;
    let samples = full.sample_curve(33).map_err(err_str)?;
    for pt in samples {
        ensure((pt.distance(center) - radius).abs() < 1e-12, "full circle radial error")?;
        ensure(pt.y.abs() < 1e-14, "full circle must stay in XZ plane")?;
    }
    let start = full.eval_curve(0.0).map_err(err_str)?;
    let end = full.eval_curve(1.0).map_err(err_str)?;
    ensure(start.distance(end) < 1e-12, "full circle must close exactly")?;

    let half_neg = nurbs_circular_arc(center, Vec3::UNIT_X, Vec3::UNIT_Y, radius, -PI)
        .map_err(err_str)?;
    let mid = half_neg.eval_curve(0.5).map_err(err_str)?;
    ensure(mid.distance(Vec3::new(0.0, -radius, 0.0)) < 1e-12, "negative sweep midpoint mismatch")?;
    Ok(())
}

#[test]
fn quadratic_nurbs_dome_has_outward_unit_normals_and_tessellates() -> Result<(), String> {
    let cps = vec![
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(-1.0, 1.0, 0.0),
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.2),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
    ];
    let weights = vec![1.0, 1.0, 1.0, 1.0, 1.5, 1.0, 1.0, 1.0, 1.0];
    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let dome = NurbsSurface::from_grid((2, 2), (3, 3), cps, weights, knots.clone(), knots)
        .map_err(err_str)?;

    let apex = dome.eval_surface(0.5, 0.5).map_err(err_str)?;
    ensure(apex.z > 0.3, "dome apex must rise above base plane")?;
    let apex_n = dome.eval_surface_normal(0.5, 0.5).map_err(err_str)?;
    ensure((apex_n - Vec3::UNIT_Z).norm() < 1e-12, "apex normal must point straight +Z")?;

    for i in 0_u32..=4 {
        let u = f64::from(i) / 4.0;
        for j in 0_u32..=4 {
            let v = f64::from(j) / 4.0;
            let n = dome.eval_surface_normal(u, v).map_err(err_str)?;
            ensure((n.norm() - 1.0).abs() < 1e-12, "surface normal must be unit length")?;
            ensure(n.z > 0.0, "dome normal must point outward (+Z hemisphere)")?;
        }
    }

    let grid = dome.sample_surface_grid(5, 5).map_err(err_str)?;
    ensure(grid.len() == 25, "expected 5x5 sampled grid")?;

    let topo = TopoName::new("bracket", FeatureOpKind::Loft, "dome_cap", FaceSelector::TopCap)
        .map_err(err_str)?
        .to_topo_id()
        .map_err(err_str)?;
    let mesh = dome.tessellate_to_solid_surface(9, 9, topo).map_err(err_str)?;
    ensure(mesh.positions.len() == 81, "expected 81 mesh vertices")?;
    ensure(mesh.triangles.len() == 128, "expected 128 triangles for 8x8 quad grid")?;
    ensure(mesh.mass_props.surface_area > 4.0, "dome surface area must exceed flat 2x2 base")?;
    ensure(mesh.face_topos.iter().all(|&id| id == topo), "all triangles must carry face topo")?;
    Ok(())
}

#[test]
fn nurbs_validation_rejects_malformed_inputs() -> Result<(), String> {
    let pts = vec![Vec3::ZERO, Vec3::UNIT_X, Vec3::UNIT_Y];
    let w = vec![1.0, 1.0, 1.0];

    let wrong_knot_len = NurbsCurve::new(2, pts.clone(), w.clone(), vec![0.0, 0.0, 1.0, 1.0]);
    ensure(wrong_knot_len.is_err(), "wrong knot length must fail")?;

    let decreasing_knots =
        NurbsCurve::new(2, pts.clone(), w.clone(), vec![0.0, 0.5, 0.2, 1.0, 1.0, 1.0]);
    ensure(decreasing_knots.is_err(), "decreasing knots must fail")?;

    let bad_weight =
        NurbsCurve::new(2, pts.clone(), vec![1.0, 0.0, 1.0], vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    ensure(bad_weight.is_err(), "zero weight must fail")?;

    let flat_domain =
        NurbsCurve::new(2, pts, w, vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    ensure(flat_domain.is_err(), "zero-width knot domain must fail")?;

    let non_ortho_arc = nurbs_circular_arc(Vec3::ZERO, Vec3::UNIT_X, Vec3::new(1.0, 1.0, 0.0), 1.0, FRAC_PI_2);
    ensure(non_ortho_arc.is_err(), "non-orthogonal arc axes must fail")?;

    let bad_surf = NurbsSurface::from_grid(
        (1, 1),
        (2, 2),
        vec![Vec3::ZERO, Vec3::UNIT_X, Vec3::UNIT_Y, Vec3::new(1.0, 1.0, 0.0)],
        vec![1.0, 1.0, 1.0, -0.5],
        vec![0.0, 0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
    );
    ensure(bad_surf.is_err(), "negative surface weight must fail")?;
    Ok(())
}

fn build_part_registry(length_mm: u32, include_fillet: bool) -> Result<TopoRegistry, String> {
    let mut reg = TopoRegistry::new();
    let _ = length_mm;
    let body = FeaturePath::new("asm/housing", FeatureOpKind::Extrude, "main_body").map_err(err_str)?;
    let _ = reg
        .register_feature_faces(
            &body,
            &[
                FaceSelector::TopCap,
                FaceSelector::BottomCap,
                FaceSelector::SideWall(0),
                FaceSelector::SideWall(1),
                FaceSelector::SideWall(2),
                FaceSelector::SideWall(3),
            ],
        )
        .map_err(err_str)?;
    let bore = FeaturePath::new("asm/housing", FeatureOpKind::BooleanCut, "shaft_bore").map_err(err_str)?;
    let _ = reg
        .register_feature_faces(&bore, &[FaceSelector::BoreWall, FaceSelector::CutFace(0)])
        .map_err(err_str)?;
    if include_fillet {
        let blend = FeaturePath::new("asm/housing", FeatureOpKind::Fillet, "top_edge_blend").map_err(err_str)?;
        let _ = reg
            .register_feature_faces(&blend, &[FaceSelector::FilletBlend(0, 1)])
            .map_err(err_str)?;
    }
    let chamfer = FeaturePath::new("asm/housing", FeatureOpKind::Chamfer, "lead_in").map_err(err_str)?;
    let _ = reg
        .register_feature_faces(&chamfer, &[FaceSelector::ChamferFace(0)])
        .map_err(err_str)?;
    Ok(reg)
}

#[test]
fn topo_registry_preserves_all_ids_across_parametric_resize() -> Result<(), String> {
    let before = build_part_registry(100, true)?;
    let after = build_part_registry(140, true)?;

    ensure(before.len() == 10, "expected 10 named faces")?;
    let diff = TopoRegistry::diff_stability(&before, &after);
    ensure(diff.is_fully_preserved(), "parametric resize must preserve all face ids")?;
    ensure(diff.preserved.len() == 10, "all 10 faces must be preserved")?;
    ensure(diff.broken.is_empty(), "zero broken faces expected")?;
    ensure(diff.added.is_empty(), "zero added faces expected")?;
    ensure((diff.preserved_ratio() - 1.0).abs() < 1e-12, "preserved ratio must be 1.0")?;

    let top = TopoName::new("asm/housing", FeatureOpKind::Extrude, "main_body", FaceSelector::TopCap)
        .map_err(err_str)?;
    let id_before = before.resolve_by_name(&top).ok_or("missing before top cap")?;
    let id_after = after.resolve_by_name(&top).ok_or("missing after top cap")?;
    ensure(id_before == id_after, "top cap id must be stable across resize")?;
    ensure(after.resolve_by_id(id_after) == Some(&top), "reverse lookup mismatch")?;
    Ok(())
}

#[test]
fn topo_registry_flags_exact_removed_and_added_faces() -> Result<(), String> {
    let before = build_part_registry(100, true)?;
    let mut after = build_part_registry(100, false)?;
    let added_name = TopoName::new("asm/housing", FeatureOpKind::Draft, "wall_draft", FaceSelector::SideWall(0))
        .map_err(err_str)?;
    let added_id = after.register(added_name.clone()).map_err(err_str)?;

    let diff = TopoRegistry::diff_stability(&before, &after);
    ensure(!diff.is_fully_preserved(), "deleting a feature must report broken refs")?;
    ensure(diff.preserved.len() == 9, "9 faces should stay preserved")?;
    ensure(diff.broken.len() == 1, "exactly 1 fillet face should be broken")?;
    let broken_tag = diff.broken.first().ok_or("missing broken tag")?;
    ensure(
        broken_tag.name.selector == FaceSelector::FilletBlend(0, 1)
            && broken_tag.name.feature_op == FeatureOpKind::Fillet,
        "broken face must be the deleted fillet blend",
    )?;
    ensure(diff.added.len() == 1, "exactly 1 draft face should be added")?;
    let added_tag = diff.added.first().ok_or("missing added tag")?;
    ensure(added_tag.id == added_id && added_tag.name == added_name, "added tag mismatch")?;
    ensure((diff.preserved_ratio() - 0.9).abs() < 1e-12, "preserved ratio must be 0.9")?;
    Ok(())
}

#[test]
fn topo_name_rejects_empty_fields_and_duplicates() -> Result<(), String> {
    let empty_part = TopoName::new("", FeatureOpKind::Extrude, "body", FaceSelector::TopCap);
    ensure(empty_part.is_err(), "empty part path must fail")?;
    let empty_feat = TopoName::new("part", FeatureOpKind::SheetBend, "", FaceSelector::BottomCap);
    ensure(empty_feat.is_err(), "empty feature name must fail")?;

    let mut reg = TopoRegistry::new();
    let wall = TopoName::new("part", FeatureOpKind::Revolve, "hub", FaceSelector::SideWall(0))
        .map_err(err_str)?;
    let id = reg.register(wall.clone()).map_err(err_str)?;
    let dup = reg.register(wall);
    ensure(dup == Err(GeomError::DuplicateTopoId(id)), "duplicate registration must fail")?;
    Ok(())
}

#[test]
fn nurbs_curve_evaluates_on_tiny_knot_domain_and_extra_end_knot() -> Result<(), String> {
    let tiny = NurbsCurve::new(
        2,
        vec![Vec3::ZERO, Vec3::new(0.5, 1.0, 0.0), Vec3::UNIT_X],
        vec![1.0, 1.0, 1.0],
        vec![0.0, 0.0, 0.0, 1.0e-12, 1.0e-12, 1.0e-12],
    )
    .map_err(err_str)?;
    let p_start = tiny.eval_curve(0.0).map_err(err_str)?;
    let p_mid = tiny.eval_curve(5.0e-13).map_err(err_str)?;
    let p_end = tiny.eval_curve(1.0e-12).map_err(err_str)?;
    ensure(p_start.distance(Vec3::ZERO) < 1e-12, "tiny domain start mismatch")?;
    ensure(p_mid.distance(Vec3::new(0.5, 0.5, 0.0)) < 1e-12, "tiny domain mid mismatch")?;
    ensure(p_end.distance(Vec3::UNIT_X) < 1e-12, "tiny domain end mismatch")?;

    let d_mid = tiny.eval_curve_derivative(5.0e-13).map_err(err_str)?;
    ensure(d_mid.is_finite() && (d_mid.x - 1.0e12).abs() < 1.0e3, "tiny domain deriv mismatch")?;

    let extra_end = NurbsCurve::new(
        2,
        vec![Vec3::ZERO, Vec3::new(0.5, 1.0, 0.0), Vec3::UNIT_X, Vec3::new(1.5, 0.0, 0.0)],
        vec![1.0, 1.0, 1.0, 1.0],
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    )
    .map_err(err_str)?;
    let end_pt = extra_end.eval_curve(1.0).map_err(err_str)?;
    ensure(end_pt.is_finite() && end_pt.distance(Vec3::UNIT_X) < 1e-12, "extra end knot eval mismatch")?;
    Ok(())
}

#[test]
fn nurbs_handles_tiny_positive_weights_and_wide_knot_domain() -> Result<(), String> {
    let tiny_w = NurbsCurve::new(
        2,
        vec![Vec3::ZERO, Vec3::new(0.5, 1.0, 0.0), Vec3::UNIT_X],
        vec![1e-20, 1e-20, 1e-20],
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    )
    .map_err(err_str)?;
    let mid = tiny_w.eval_curve(0.5).map_err(err_str)?;
    ensure(mid.distance(Vec3::new(0.5, 0.5, 0.0)) < 1e-12, "tiny weight curve mid mismatch")?;
    let deriv = tiny_w.eval_curve_derivative(0.5).map_err(err_str)?;
    ensure(deriv.is_finite() && deriv.distance(Vec3::UNIT_X) < 1e-12, "tiny weight curve deriv mismatch")?;

    let wide = NurbsCurve::new(
        1,
        vec![Vec3::ZERO, Vec3::UNIT_X],
        vec![1.0, 1.0],
        vec![-1.0e308, -1.0e308, 1.0e308, 1.0e308],
    )
    .map_err(err_str)?;
    let w_mid = wide.eval_curve(0.0).map_err(err_str)?;
    ensure(w_mid.distance(Vec3::new(0.5, 0.0, 0.0)) < 1e-12, "wide knot domain mid mismatch")?;

    let surf = NurbsSurface::from_grid(
        (1, 1),
        (2, 2),
        vec![
            Vec3::ZERO,
            Vec3::UNIT_Y,
            Vec3::UNIT_X,
            Vec3::new(1.0, 1.0, 0.0),
        ],
        vec![1e-20, 1e-20, 1e-20, 1e-20],
        vec![0.0, 0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
    )
    .map_err(err_str)?;
    let sp = surf.eval_surface(0.5, 0.5).map_err(err_str)?;
    ensure(sp.distance(Vec3::new(0.5, 0.5, 0.0)) < 1e-12, "tiny weight surface mid mismatch")?;
    let (_, su, sv) = surf.eval_surface_derivatives(0.5, 0.5).map_err(err_str)?;
    ensure(su.distance(Vec3::UNIT_X) < 1e-12, "tiny weight surface su mismatch")?;
    ensure(sv.distance(Vec3::UNIT_Y) < 1e-12, "tiny weight surface sv mismatch")?;
    Ok(())
}
