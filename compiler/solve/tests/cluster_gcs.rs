use std::time::Instant;

use arc_solve::SolveError;
use arc_solve::cluster_gcs::{decompose_sketch_clusters, solve_decomposed_sketch};
use arc_solve::sketch2d_gcs::{
    CircleId, ParametricSketch2D, PtId, SketchConstraint, solve_parametric_sketch,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct SubPlateSpec {
    tag: &'static str,
    origin_x: f64,
    origin_y: f64,
    width: f64,
    height: f64,
    margin: f64,
    bore_radius: f64,
    cbore_radius: f64,
}

struct SubPlateIds {
    corners: [PtId; 4],
    bore_c: PtId,
    cbore_c: PtId,
    holes: [PtId; 2],
    bore: CircleId,
}

fn assert_close(label: &str, actual: f64, expected: f64, tol: f64) -> TestResult {
    let err = (actual - expected).abs();
    if !actual.is_finite() || err > tol {
        return Err(format!("{label}: got {actual}, expected {expected}, err {err} > {tol}").into());
    }
    Ok(())
}

fn check_pt(
    sketch: &ParametricSketch2D,
    id: PtId,
    ex: f64,
    ey: f64,
    tol: f64,
    label: &str,
) -> TestResult {
    let pt = sketch
        .point(id)
        .ok_or_else(|| format!("missing point {label}"))?;
    assert_close(&format!("{label}.x"), pt.x, ex, tol)?;
    assert_close(&format!("{label}.y"), pt.y, ey, tol)?;
    Ok(())
}

fn add_sub_plate(
    sketch: &mut ParametricSketch2D,
    spec: &SubPlateSpec,
    anchored: bool,
) -> Result<SubPlateIds, Box<dyn std::error::Error>> {
    let t = spec.tag;
    let ox = spec.origin_x;
    let oy = spec.origin_y;
    let w = spec.width;
    let h = spec.height;
    let m = spec.margin;

    let bl = sketch.add_point(format!("{t}_bl"), ox - 3.5, oy + 2.5)?;
    let br = sketch.add_point(format!("{t}_br"), ox + w + 9.0, oy - 6.0)?;
    let tr = sketch.add_point(format!("{t}_tr"), ox + w - 7.5, oy + h + 11.0)?;
    let tl = sketch.add_point(format!("{t}_tl"), ox + 5.0, oy + h - 8.5)?;
    let bore_c = sketch.add_point(format!("{t}_bore_c"), ox + w * 0.41, oy + h * 0.62)?;
    let cbore_c = sketch.add_point(format!("{t}_cbore_c"), ox + w * 0.59, oy + h * 0.36)?;
    let h_left = sketch.add_point(format!("{t}_h_left"), ox + m + 4.0, oy + m - 3.5)?;
    let h_right = sketch.add_point(format!("{t}_h_right"), ox + w - m - 5.5, oy + m + 6.5)?;

    sketch.add_line(format!("{t}_bottom"), bl, br)?;
    sketch.add_line(format!("{t}_right"), br, tr)?;
    sketch.add_line(format!("{t}_top"), tr, tl)?;
    sketch.add_line(format!("{t}_left"), tl, bl)?;

    let bore = sketch.add_circle(
        format!("{t}_bore"),
        bore_c,
        spec.bore_radius - 3.0,
        false,
    )?;
    let cbore = sketch.add_circle(format!("{t}_cbore"), cbore_c, spec.cbore_radius, true)?;

    if anchored {
        sketch.add_constraint(SketchConstraint::FixPoint {
            pt: bl,
            x: ox,
            y: oy,
        })?;
    } else {
        sketch.add_constraint(SketchConstraint::Coincident { a: bl, b: bl })?;
    }
    sketch.add_constraint(SketchConstraint::Horizontal { a: bl, b: br })?;
    sketch.add_constraint(SketchConstraint::Vertical { a: bl, b: tl })?;
    sketch.add_constraint(SketchConstraint::Horizontal { a: tl, b: tr })?;
    sketch.add_constraint(SketchConstraint::Vertical { a: br, b: tr })?;
    sketch.add_constraint(SketchConstraint::HorizontalDist {
        a: bl,
        b: br,
        dx: w,
    })?;
    sketch.add_constraint(SketchConstraint::VerticalDist {
        a: bl,
        b: tl,
        dy: h,
    })?;
    sketch.add_constraint(SketchConstraint::Parallel {
        a0: bl,
        a1: br,
        b0: tl,
        b1: tr,
    })?;
    sketch.add_constraint(SketchConstraint::Perpendicular {
        a0: bl,
        a1: br,
        b0: bl,
        b1: tl,
    })?;
    sketch.add_constraint(SketchConstraint::Midpoint {
        mid: bore_c,
        a: bl,
        b: tr,
    })?;
    sketch.add_constraint(SketchConstraint::Concentric {
        c1: bore,
        c2: cbore,
    })?;
    sketch.add_constraint(SketchConstraint::CircleRadius {
        c: bore,
        r: spec.bore_radius,
    })?;
    sketch.add_constraint(SketchConstraint::HorizontalDist {
        a: bl,
        b: h_left,
        dx: m,
    })?;
    sketch.add_constraint(SketchConstraint::VerticalDist {
        a: bl,
        b: h_left,
        dy: m,
    })?;
    sketch.add_constraint(SketchConstraint::HorizontalDist {
        a: h_right,
        b: br,
        dx: m,
    })?;
    sketch.add_constraint(SketchConstraint::Horizontal {
        a: h_left,
        b: h_right,
    })?;

    Ok(SubPlateIds {
        corners: [bl, br, tr, tl],
        bore_c,
        cbore_c,
        holes: [h_left, h_right],
        bore,
    })
}

struct SheetFixture {
    sketch: ParametricSketch2D,
    specs: Vec<SubPlateSpec>,
    ids: Vec<SubPlateIds>,
}

fn build_six_plate_sheet() -> Result<SheetFixture, Box<dyn std::error::Error>> {
    let specs = vec![
        SubPlateSpec {
            tag: "turbopump_flange",
            origin_x: 0.0,
            origin_y: 0.0,
            width: 180.0,
            height: 120.0,
            margin: 22.0,
            bore_radius: 24.0,
            cbore_radius: 32.0,
        },
        SubPlateSpec {
            tag: "cryo_injector_plate",
            origin_x: 240.0,
            origin_y: 0.0,
            width: 150.0,
            height: 110.0,
            margin: 18.0,
            bore_radius: 19.0,
            cbore_radius: 27.0,
        },
        SubPlateSpec {
            tag: "bearing_retainer",
            origin_x: 460.0,
            origin_y: 0.0,
            width: 130.0,
            height: 95.0,
            margin: 15.0,
            bore_radius: 21.0,
            cbore_radius: 29.0,
        },
        SubPlateSpec {
            tag: "actuator_yoke_plate",
            origin_x: 0.0,
            origin_y: 180.0,
            width: 165.0,
            height: 105.0,
            margin: 20.0,
            bore_radius: 16.0,
            cbore_radius: 23.0,
        },
        SubPlateSpec {
            tag: "sensor_manifold",
            origin_x: 240.0,
            origin_y: 180.0,
            width: 140.0,
            height: 100.0,
            margin: 16.0,
            bore_radius: 14.0,
            cbore_radius: 20.0,
        },
        SubPlateSpec {
            tag: "gearbox_cover",
            origin_x: 460.0,
            origin_y: 180.0,
            width: 210.0,
            height: 140.0,
            margin: 25.0,
            bore_radius: 28.0,
            cbore_radius: 36.0,
        },
    ];
    let mut sketch = ParametricSketch2D::new();
    let mut ids = Vec::with_capacity(specs.len());
    for spec in &specs {
        ids.push(add_sub_plate(&mut sketch, spec, true)?);
    }
    Ok(SheetFixture { sketch, specs, ids })
}

#[test]
fn six_sub_plate_sheet_decomposes_into_six_clusters_and_solves() -> TestResult {
    let SheetFixture {
        mut sketch,
        specs,
        ids,
    } = build_six_plate_sheet()?;
    if sketch.points.len() != 48 {
        return Err(format!("expected 48 points, got {}", sketch.points.len()).into());
    }
    if sketch.constraints.len() != 96 {
        return Err(format!("expected 96 constraints, got {}", sketch.constraints.len()).into());
    }

    let decomp = decompose_sketch_clusters(&sketch);
    if decomp.clusters.len() != 6 || decomp.decoupled_count != 5 {
        return Err(format!("unexpected decomposition: {decomp:?}").into());
    }
    for (idx, cluster) in decomp.clusters.iter().enumerate() {
        if cluster.cluster_id != idx
            || !cluster.has_anchor
            || cluster.point_ids.len() != 8
            || cluster.circle_ids.len() != 2
            || cluster.constraint_indices.len() != 16
        {
            return Err(format!("bad cluster {idx}: {cluster:?}").into());
        }
    }

    let start = Instant::now();
    let report = solve_decomposed_sketch(&mut sketch, 200, 1e-11)?;
    let elapsed = start.elapsed();
    if report.cluster_count != 6 || !report.all_converged || report.max_residual >= 1e-9 {
        return Err(format!("cluster solve failed: {report:?}").into());
    }
    if report.per_cluster_residuals.len() != 6
        || report.per_cluster_residuals.iter().any(|&r| r >= 1e-9)
    {
        return Err(format!("cluster residual exceeded limit: {report:?}").into());
    }
    if elapsed.as_secs_f64() > 1.0 {
        return Err(format!("cluster solve too slow: {elapsed:?}").into());
    }

    for (spec, plate) in specs.iter().zip(ids.iter()) {
        let [bl, br, tr, tl] = plate.corners;
        let [h_left, h_right] = plate.holes;
        let (ox, oy, w, h, m) = (
            spec.origin_x,
            spec.origin_y,
            spec.width,
            spec.height,
            spec.margin,
        );
        check_pt(&sketch, bl, ox, oy, 1e-9, &format!("{}_bl", spec.tag))?;
        check_pt(&sketch, br, ox + w, oy, 1e-9, &format!("{}_br", spec.tag))?;
        check_pt(
            &sketch,
            tr,
            ox + w,
            oy + h,
            1e-9,
            &format!("{}_tr", spec.tag),
        )?;
        check_pt(&sketch, tl, ox, oy + h, 1e-9, &format!("{}_tl", spec.tag))?;
        check_pt(
            &sketch,
            plate.bore_c,
            ox + 0.5 * w,
            oy + 0.5 * h,
            1e-9,
            &format!("{}_bore_c", spec.tag),
        )?;
        check_pt(
            &sketch,
            plate.cbore_c,
            ox + 0.5 * w,
            oy + 0.5 * h,
            1e-9,
            &format!("{}_cbore_c", spec.tag),
        )?;
        check_pt(
            &sketch,
            h_left,
            ox + m,
            oy + m,
            1e-9,
            &format!("{}_h_left", spec.tag),
        )?;
        check_pt(
            &sketch,
            h_right,
            ox + w - m,
            oy + m,
            1e-9,
            &format!("{}_h_right", spec.tag),
        )?;
        let bore = sketch
            .circle(plate.bore)
            .ok_or_else(|| format!("missing bore for {}", spec.tag))?;
        assert_close(
            &format!("{}_bore.r", spec.tag),
            bore.radius,
            spec.bore_radius,
            1e-9,
        )?;
    }

    Ok(())
}

#[test]
fn single_coupled_sketch_matches_monolithic_solver() -> TestResult {
    let spec = SubPlateSpec {
        tag: "nozzle_flange",
        origin_x: 12.0,
        origin_y: -8.0,
        width: 192.0,
        height: 128.0,
        margin: 24.0,
        bore_radius: 26.0,
        cbore_radius: 34.0,
    };
    let mut s_cluster = ParametricSketch2D::new();
    let _ = add_sub_plate(&mut s_cluster, &spec, true)?;
    let mut s_mono = s_cluster.clone();

    let decomp = decompose_sketch_clusters(&s_cluster);
    if decomp.clusters.len() != 1 || decomp.decoupled_count != 0 {
        return Err(format!("expected single coupled cluster, got {decomp:?}").into());
    }

    let c_rep = solve_decomposed_sketch(&mut s_cluster, 200, 1e-11)?;
    let m_rep = solve_parametric_sketch(&mut s_mono, 200, 1e-11)?;

    if c_rep.cluster_count != 1 || !c_rep.all_converged || !m_rep.converged {
        return Err(format!("solve mismatch: cluster={c_rep:?}, mono={m_rep:?}").into());
    }
    if c_rep.total_iterations != m_rep.iterations {
        return Err(format!(
            "iteration mismatch: cluster={}, mono={}",
            c_rep.total_iterations, m_rep.iterations
        )
        .into());
    }
    assert_close("max_residual", c_rep.max_residual, m_rep.max_residual, 1e-15)?;

    for (idx, (pc, pm)) in s_cluster
        .points
        .iter()
        .zip(s_mono.points.iter())
        .enumerate()
    {
        assert_close(&format!("pt_{idx}.x"), pc.x, pm.x, 1e-12)?;
        assert_close(&format!("pt_{idx}.y"), pc.y, pm.y, 1e-12)?;
    }
    for (idx, (cc, cm)) in s_cluster
        .circles
        .iter()
        .zip(s_mono.circles.iter())
        .enumerate()
    {
        assert_close(&format!("circle_{idx}.r"), cc.radius, cm.radius, 1e-12)?;
    }

    Ok(())
}

#[test]
fn anchored_clusters_precede_unanchored_clusters_and_ignore_stray_points() -> TestResult {
    let mut sketch = ParametricSketch2D::new();
    let float_a0 = sketch.add_point("float_a0", 10.0, 20.0)?;
    let float_a1 = sketch.add_point("float_a1", 37.0, 24.0)?;
    sketch.add_constraint(SketchConstraint::Horizontal {
        a: float_a0,
        b: float_a1,
    })?;
    sketch.add_constraint(SketchConstraint::HorizontalDist {
        a: float_a0,
        b: float_a1,
        dx: 40.0,
    })?;

    let anch_0 = sketch.add_point("anch_0", 2.0, -3.0)?;
    let anch_1 = sketch.add_point("anch_1", 15.0, 9.0)?;
    sketch.add_constraint(SketchConstraint::FixPoint {
        pt: anch_0,
        x: 0.0,
        y: 0.0,
    })?;
    sketch.add_constraint(SketchConstraint::Vertical {
        a: anch_0,
        b: anch_1,
    })?;
    sketch.add_constraint(SketchConstraint::VerticalDist {
        a: anch_0,
        b: anch_1,
        dy: 25.0,
    })?;

    let float_b0 = sketch.add_point("float_b0", 100.0, 50.0)?;
    let float_b1 = sketch.add_point("float_b1", 118.0, 53.0)?;
    sketch.add_constraint(SketchConstraint::Distance {
        a: float_b0,
        b: float_b1,
        dist: 30.0,
    })?;

    let stray = sketch.add_point("stray_datum", 77.5, -19.25)?;

    let decomp = decompose_sketch_clusters(&sketch);
    let flags: Vec<bool> = decomp.clusters.iter().map(|c| c.has_anchor).collect();
    if flags != vec![true, false, false] || decomp.decoupled_count != 2 {
        return Err(format!("unexpected ordering: {decomp:?}").into());
    }

    let report = solve_decomposed_sketch(&mut sketch, 200, 1e-11)?;
    if report.cluster_count != 3 || !report.all_converged || report.max_residual >= 1e-9 {
        return Err(format!("mixed solve failed: {report:?}").into());
    }
    check_pt(&sketch, anch_0, 0.0, 0.0, 1e-9, "anch_0")?;
    check_pt(&sketch, anch_1, 0.0, 25.0, 1e-9, "anch_1")?;
    check_pt(&sketch, stray, 77.5, -19.25, 0.0, "stray_datum")?;

    Ok(())
}

#[test]
fn rejects_invalid_inputs() -> TestResult {
    let mut empty = ParametricSketch2D::new();
    if solve_decomposed_sketch(&mut empty, 50, 1e-9) != Err(SolveError::EmptyGcs) {
        return Err("expected EmptyGcs".into());
    }
    if solve_decomposed_sketch(&mut empty, 0, 1e-9) != Err(SolveError::InvalidMaxIter) {
        return Err("expected InvalidMaxIter".into());
    }
    if solve_decomposed_sketch(&mut empty, 50, 0.0) != Err(SolveError::InvalidTolerance { tol: 0.0 })
    {
        return Err("expected InvalidTolerance".into());
    }

    let mut bad = ParametricSketch2D::new();
    let p = bad.add_point("origin", 0.0, 0.0)?;
    bad.constraints.push(SketchConstraint::Distance {
        a: p,
        b: PtId(9),
        dist: 10.0,
    });
    if solve_decomposed_sketch(&mut bad, 50, 1e-9)
        != Err(SolveError::InvalidPointIndex { index: 9 })
    {
        return Err("expected InvalidPointIndex".into());
    }

    Ok(())
}
