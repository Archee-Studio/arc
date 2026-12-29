use arc_compiler::solve::sketch2d_gcs::{
    CircleId, ParametricSketch2D, PtId, Sketch2DSolver, SketchConstraint, solve_parametric_sketch,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct PlateFixture {
    sketch: ParametricSketch2D,
    width_idx: usize,
    corners: [PtId; 4],
    bore_c: PtId,
    holes: [PtId; 4],
    bore: CircleId,
    cbore: CircleId,
}

fn assert_close(label: &str, actual: f64, expected: f64, tol: f64) -> TestResult {
    let err = (actual - expected).abs();
    if !actual.is_finite() || err > tol {
        return Err(format!("{label}: got {actual}, expected {expected}, err {err} > {tol}").into());
    }
    Ok(())
}

fn check_pt(sketch: &ParametricSketch2D, id: PtId, ex: f64, ey: f64, tol: f64, label: &str) -> TestResult {
    let pt = sketch.point(id).ok_or_else(|| format!("missing point {label}"))?;
    assert_close(&format!("{label}.x"), pt.x, ex, tol)?;
    assert_close(&format!("{label}.y"), pt.y, ey, tol)?;
    Ok(())
}

fn build_mounting_plate(width: f64, height: f64, margin: f64) -> Result<PlateFixture, Box<dyn std::error::Error>> {
    let mut s = ParametricSketch2D::new();

    let bl = s.add_point("bl", -3.0, 2.0)?;
    let br = s.add_point("br", width + 11.0, -7.0)?;
    let tr = s.add_point("tr", width - 9.0, height + 13.0)?;
    let tl = s.add_point("tl", 6.0, height - 8.0)?;

    let bore_c = s.add_point("bore_c", width * 0.42, height * 0.63)?;
    let cbore_c = s.add_point("cbore_c", width * 0.58, height * 0.37)?;

    let h_bl = s.add_point("h_bl", margin + 5.0, margin - 4.0)?;
    let h_br = s.add_point("h_br", width - margin - 6.0, margin + 7.0)?;
    let h_tr = s.add_point("h_tr", width - margin + 9.0, height - margin - 5.0)?;
    let h_tl = s.add_point("h_tl", margin - 4.0, height - margin + 6.0)?;

    s.add_line("bottom", bl, br)?;
    s.add_line("right", br, tr)?;
    s.add_line("top", tr, tl)?;
    s.add_line("left", tl, bl)?;

    let bore = s.add_circle("bore", bore_c, 18.0, false)?;
    let cbore = s.add_circle("cbore", cbore_c, 26.0, true)?;
    s.add_circle("bolt_bl", h_bl, 5.5, true)?;
    s.add_circle("bolt_br", h_br, 5.5, true)?;
    s.add_circle("bolt_tr", h_tr, 5.5, true)?;
    s.add_circle("bolt_tl", h_tl, 5.5, true)?;

    s.add_constraint(SketchConstraint::FixPoint { pt: bl, x: 0.0, y: 0.0 })?;
    s.add_constraint(SketchConstraint::Horizontal { a: bl, b: br })?;
    s.add_constraint(SketchConstraint::Vertical { a: bl, b: tl })?;
    s.add_constraint(SketchConstraint::Horizontal { a: tl, b: tr })?;
    s.add_constraint(SketchConstraint::Vertical { a: br, b: tr })?;
    let width_idx = s.add_constraint(SketchConstraint::HorizontalDist { a: bl, b: br, dx: width })?;
    s.add_constraint(SketchConstraint::VerticalDist { a: bl, b: tl, dy: height })?;

    s.add_constraint(SketchConstraint::Midpoint { mid: bore_c, a: bl, b: tr })?;
    s.add_constraint(SketchConstraint::Concentric { c1: bore, c2: cbore })?;
    s.add_constraint(SketchConstraint::CircleRadius { c: bore, r: 20.0 })?;

    s.add_constraint(SketchConstraint::HorizontalDist { a: bl, b: h_bl, dx: margin })?;
    s.add_constraint(SketchConstraint::VerticalDist { a: bl, b: h_bl, dy: margin })?;
    s.add_constraint(SketchConstraint::HorizontalDist { a: h_br, b: br, dx: margin })?;
    s.add_constraint(SketchConstraint::Horizontal { a: h_bl, b: h_br })?;
    s.add_constraint(SketchConstraint::Vertical { a: h_br, b: h_tr })?;
    s.add_constraint(SketchConstraint::VerticalDist { a: h_tr, b: tr, dy: margin })?;
    s.add_constraint(SketchConstraint::Vertical { a: h_bl, b: h_tl })?;
    s.add_constraint(SketchConstraint::Horizontal { a: h_tl, b: h_tr })?;

    Ok(PlateFixture {
        sketch: s,
        width_idx,
        corners: [bl, br, tr, tl],
        bore_c,
        holes: [h_bl, h_br, h_tr, h_tl],
        bore,
        cbore,
    })
}

#[test]
fn mounting_plate_resizes_all_features_on_single_width_change() -> TestResult {
    let PlateFixture {
        mut sketch,
        width_idx,
        corners,
        bore_c,
        holes,
        bore,
        cbore,
    } = build_mounting_plate(160.0, 120.0, 20.0)?;
    let solver = Sketch2DSolver::new(200, 1e-11);

    let r1 = solver.solve(&mut sketch)?;
    if !r1.converged || r1.max_residual >= 1e-9 {
        return Err(format!("initial solve failed: {r1:?}").into());
    }
    if r1.overconstrained || r1.dof_estimate != 0 {
        return Err(format!("expected well-constrained plate, got {r1:?}").into());
    }

    let [bl, br, tr, tl] = corners;
    let [h_bl, h_br, h_tr, h_tl] = holes;

    check_pt(&sketch, bl, 0.0, 0.0, 1e-9, "bl_160")?;
    check_pt(&sketch, br, 160.0, 0.0, 1e-9, "br_160")?;
    check_pt(&sketch, tr, 160.0, 120.0, 1e-9, "tr_160")?;
    check_pt(&sketch, tl, 0.0, 120.0, 1e-9, "tl_160")?;
    check_pt(&sketch, bore_c, 80.0, 60.0, 1e-9, "bore_160")?;
    check_pt(&sketch, h_bl, 20.0, 20.0, 1e-9, "h_bl_160")?;
    check_pt(&sketch, h_br, 140.0, 20.0, 1e-9, "h_br_160")?;
    check_pt(&sketch, h_tr, 140.0, 100.0, 1e-9, "h_tr_160")?;
    check_pt(&sketch, h_tl, 20.0, 100.0, 1e-9, "h_tl_160")?;

    let bore_obj = sketch.circle(bore).ok_or("missing bore")?;
    let cbore_obj = sketch.circle(cbore).ok_or("missing cbore")?;
    assert_close("bore.radius", bore_obj.radius, 20.0, 1e-9)?;
    let cbore_pt = sketch.point(cbore_obj.center).ok_or("missing cbore center")?;
    assert_close("cbore.x", cbore_pt.x, 80.0, 1e-9)?;
    assert_close("cbore.y", cbore_pt.y, 60.0, 1e-9)?;

    sketch.set_dimension(width_idx, 220.0)?;
    let r2 = solve_parametric_sketch(&mut sketch, 200, 1e-11)?;
    if !r2.converged || r2.max_residual >= 1e-9 {
        return Err(format!("resize solve failed: {r2:?}").into());
    }

    check_pt(&sketch, bl, 0.0, 0.0, 1e-9, "bl_220")?;
    check_pt(&sketch, br, 220.0, 0.0, 1e-9, "br_220")?;
    check_pt(&sketch, tr, 220.0, 120.0, 1e-9, "tr_220")?;
    check_pt(&sketch, tl, 0.0, 120.0, 1e-9, "tl_220")?;
    check_pt(&sketch, bore_c, 110.0, 60.0, 1e-9, "bore_220")?;
    check_pt(&sketch, h_bl, 20.0, 20.0, 1e-9, "h_bl_220")?;
    check_pt(&sketch, h_br, 200.0, 20.0, 1e-9, "h_br_220")?;
    check_pt(&sketch, h_tr, 200.0, 100.0, 1e-9, "h_tr_220")?;
    check_pt(&sketch, h_tl, 20.0, 100.0, 1e-9, "h_tl_220")?;

    let h0 = sketch.point(h_bl).ok_or("missing h0")?;
    let h1 = sketch.point(h_br).ok_or("missing h1")?;
    let h3 = sketch.point(h_tl).ok_or("missing h3")?;
    assert_close("sym_x_mid", 0.5 * (h0.x + h1.x), 110.0, 1e-9)?;
    assert_close("sym_y_mid", 0.5 * (h0.y + h3.y), 60.0, 1e-9)?;
    Ok(())
}

#[test]
fn symmetric_bolt_pattern_with_explicit_symmetry_constraints() -> TestResult {
    let mut s = ParametricSketch2D::new();
    let h_bl = s.add_point("h_bl", 27.0, 14.0)?;
    let h_br = s.add_point("h_br", 131.0, 29.0)?;
    let h_tr = s.add_point("h_tr", 149.0, 91.0)?;
    let h_tl = s.add_point("h_tl", 12.0, 108.0)?;
    let center = s.add_point("center", 72.0, 53.0)?;
    let ref_c = s.add_point("ref_c", 90.0, 70.0)?;

    let c1 = s.add_circle("bore", center, 12.0, false)?;
    let c2 = s.add_circle("ring", ref_c, 30.0, true)?;

    s.add_constraint(SketchConstraint::FixPoint { pt: h_bl, x: 20.0, y: 20.0 })?;
    let sx_idx = s.add_constraint(SketchConstraint::SymmetricX { a: h_bl, b: h_br, axis_x: 80.0 })?;
    s.add_constraint(SketchConstraint::SymmetricY { a: h_bl, b: h_tl, axis_y: 60.0 })?;
    let sx2_idx = s.add_constraint(SketchConstraint::SymmetricX { a: h_tl, b: h_tr, axis_x: 80.0 })?;
    s.add_constraint(SketchConstraint::Midpoint { mid: center, a: h_bl, b: h_tr })?;
    s.add_constraint(SketchConstraint::Concentric { c1, c2 })?;
    s.add_constraint(SketchConstraint::CircleRadius { c: c1, r: 15.0 })?;

    let r1 = solve_parametric_sketch(&mut s, 200, 1e-11)?;
    if !r1.converged || r1.max_residual >= 1e-9 || r1.overconstrained || r1.dof_estimate != 0 {
        return Err(format!("symmetry solve failed: {r1:?}").into());
    }
    check_pt(&s, h_bl, 20.0, 20.0, 1e-9, "h_bl")?;
    check_pt(&s, h_br, 140.0, 20.0, 1e-9, "h_br")?;
    check_pt(&s, h_tr, 140.0, 100.0, 1e-9, "h_tr")?;
    check_pt(&s, h_tl, 20.0, 100.0, 1e-9, "h_tl")?;
    check_pt(&s, center, 80.0, 60.0, 1e-9, "center")?;
    check_pt(&s, ref_c, 80.0, 60.0, 1e-9, "ref_c")?;

    s.set_dimension(sx_idx, 110.0)?;
    s.set_dimension(sx2_idx, 110.0)?;
    let r2 = solve_parametric_sketch(&mut s, 200, 1e-11)?;
    if !r2.converged || r2.max_residual >= 1e-9 {
        return Err(format!("symmetry resize failed: {r2:?}").into());
    }
    check_pt(&s, h_bl, 20.0, 20.0, 1e-9, "h_bl_w220")?;
    check_pt(&s, h_br, 200.0, 20.0, 1e-9, "h_br_w220")?;
    check_pt(&s, h_tr, 200.0, 100.0, 1e-9, "h_tr_w220")?;
    check_pt(&s, h_tl, 20.0, 100.0, 1e-9, "h_tl_w220")?;
    check_pt(&s, center, 110.0, 60.0, 1e-9, "center_w220")?;
    Ok(())
}

#[test]
fn conflicting_horizontal_distances_report_unconverged_and_overconstrained() -> TestResult {
    let mut s = ParametricSketch2D::new();
    let a = s.add_point("a", 0.0, 0.0)?;
    let b = s.add_point("b", 40.0, 5.0)?;

    s.add_constraint(SketchConstraint::FixPoint { pt: a, x: 0.0, y: 0.0 })?;
    s.add_constraint(SketchConstraint::HorizontalDist { a, b, dx: 50.0 })?;
    s.add_constraint(SketchConstraint::HorizontalDist { a, b, dx: 80.0 })?;

    let report = solve_parametric_sketch(&mut s, 200, 1e-9)?;
    if report.converged {
        return Err(format!("expected conflict not to converge: {report:?}").into());
    }
    if !report.overconstrained {
        return Err(format!("expected conflict to be flagged overconstrained: {report:?}").into());
    }
    assert_close("conflict_residual", report.max_residual, 15.0, 1e-6)?;
    Ok(())
}

#[test]
fn geometric_constraints_coincident_point_on_line_parallel_perp_equal_distance() -> TestResult {
    let mut s = ParametricSketch2D::new();
    let a0 = s.add_point("a0", 0.0, 0.0)?;
    let a1 = s.add_point("a1", 94.0, 7.0)?;
    let b0 = s.add_point("b0", 18.0, 44.0)?;
    let b1 = s.add_point("b1", 112.0, 58.0)?;
    let c0 = s.add_point("c0", 12.0, 46.0)?;
    let c1 = s.add_point("c1", 19.0, 129.0)?;
    let p_on = s.add_point("p_on", 47.0, 11.0)?;

    s.add_constraint(SketchConstraint::FixPoint { pt: a0, x: 0.0, y: 0.0 })?;
    s.add_constraint(SketchConstraint::FixPoint { pt: a1, x: 100.0, y: 0.0 })?;
    s.add_constraint(SketchConstraint::FixPoint { pt: b0, x: 0.0, y: 40.0 })?;
    s.add_constraint(SketchConstraint::Parallel { a0, a1, b0, b1 })?;
    s.add_constraint(SketchConstraint::EqualLength { a0, a1, b0, b1 })?;
    s.add_constraint(SketchConstraint::Coincident { a: b0, b: c0 })?;
    s.add_constraint(SketchConstraint::Perpendicular { a0, a1, b0: c0, b1: c1 })?;
    s.add_constraint(SketchConstraint::Distance { a: c0, b: c1, dist: 50.0 })?;
    s.add_constraint(SketchConstraint::PointOnLine { pt: p_on, line_a: a0, line_b: a1 })?;
    s.add_constraint(SketchConstraint::Distance { a: a0, b: p_on, dist: 35.0 })?;

    let report = solve_parametric_sketch(&mut s, 200, 1e-11)?;
    if !report.converged || report.max_residual >= 1e-9 {
        return Err(format!("geometric solve failed: {report:?}").into());
    }
    check_pt(&s, b1, 100.0, 40.0, 1e-8, "b1")?;
    check_pt(&s, c0, 0.0, 40.0, 1e-9, "c0")?;
    check_pt(&s, p_on, 35.0, 0.0, 1e-9, "p_on")?;
    let c1p = s.point(c1).ok_or("missing c1")?;
    assert_close("c1.x", c1p.x, 0.0, 1e-8)?;
    assert_close("c1.dist", (c1p.y - 40.0).abs(), 50.0, 1e-8)?;
    Ok(())
}

#[test]
fn fixed_circle_radius_conflict_is_detected() -> TestResult {
    let mut s = ParametricSketch2D::new();
    let c_pt = s.add_point("c", 0.0, 0.0)?;
    let cid = s.add_circle("fixed", c_pt, 10.0, true)?;
    s.add_constraint(SketchConstraint::FixPoint { pt: c_pt, x: 0.0, y: 0.0 })?;
    s.add_constraint(SketchConstraint::CircleRadius { c: cid, r: 25.0 })?;

    let report = solve_parametric_sketch(&mut s, 100, 1e-9)?;
    if report.converged || !report.overconstrained {
        return Err(format!("expected fixed radius conflict: {report:?}").into());
    }
    assert_close("radius_conflict_res", report.max_residual, 15.0, 1e-9)?;
    Ok(())
}

#[test]
fn distance_between_coincident_initial_points_converges() -> TestResult {
    let mut s = ParametricSketch2D::new();
    let a = s.add_point("a", 10.0, 10.0)?;
    let b = s.add_point("b", 10.0, 10.0)?;
    s.add_constraint(SketchConstraint::FixPoint { pt: a, x: 10.0, y: 10.0 })?;
    s.add_constraint(SketchConstraint::Distance { a, b, dist: 40.0 })?;

    let report = solve_parametric_sketch(&mut s, 100, 1e-11)?;
    if !report.converged || report.max_residual >= 1e-9 {
        return Err(format!("coincident init distance failed: {report:?}").into());
    }
    let bp = s.point(b).ok_or("missing b")?;
    assert_close("dist", (bp.x - 10.0).hypot(bp.y - 10.0), 40.0, 1e-9)?;
    Ok(())
}
