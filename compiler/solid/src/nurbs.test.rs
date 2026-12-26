use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::{Continuity, NurbsCurve, NurbsError, NurbsSurface};
use crate::vector::V3;

#[test]
fn circular_arc_exact_radius_and_circle_parity() {
    let r = 12.5;
    let center = V3::new(3.0, -4.0, 7.0);
    let circle = NurbsCurve::circular_arc(center, V3::X, V3::Y, r, 0.0, TAU).unwrap();
    for i in 0..=64 {
        let u = f64::from(i) / 64.0;
        let p = circle.eval(u).unwrap();
        let rad = (p - center).size();
        assert!((rad - r).abs() < 1e-13, "u={u} rad={rad} expected={r}");
        assert!((p.z - center.z).abs() < 1e-13);
    }
    let quarter =
        NurbsCurve::circular_arc(V3::default(), V3::X, V3::Y, 5.0, 0.0, FRAC_PI_2).unwrap();
    let p_mid = quarter.eval(0.5).unwrap();
    assert!((p_mid.size() - 5.0).abs() < 1e-14);
    assert!((p_mid.x - p_mid.y).abs() < 1e-14);
}

#[test]
fn knot_insertion_preserves_curve_and_surface() {
    let r = 8.0;
    let arc = NurbsCurve::circular_arc(V3::default(), V3::X, V3::Y, r, 0.0, PI).unwrap();
    let refined = arc
        .insert_knot(0.25, 1)
        .unwrap()
        .insert_knot(0.75, 2)
        .unwrap();
    assert_eq!(refined.knots().len(), arc.knots().len() + 3);
    for i in 0..=40 {
        let u = f64::from(i) / 40.0;
        let p0 = arc.eval(u).unwrap();
        let p1 = refined.eval(u).unwrap();
        assert!((p0 - p1).size() < 1e-12, "u={u} err={}", (p0 - p1).size());
    }
    let line = NurbsCurve::line(V3::new(r, 0.0, -5.0), V3::new(r, 0.0, 5.0)).unwrap();
    let cyl = NurbsSurface::revolved(&line, V3::default(), V3::Z, PI).unwrap();
    let cyl_r = cyl
        .insert_knot_v(0.3, 1)
        .unwrap()
        .insert_knot_u(0.4, 1)
        .unwrap();
    for i in 0..=8 {
        for j in 0..=8 {
            let u = f64::from(i) / 8.0;
            let v = f64::from(j) / 8.0;
            let p0 = cyl.eval(u, v).unwrap();
            let p1 = cyl_r.eval(u, v).unwrap();
            assert!((p0 - p1).size() < 1e-12);
        }
    }
}

#[test]
fn cylinder_and_sphere_analytical_curvature() {
    let r = 6.0;
    let line = NurbsCurve::line(V3::new(r, 0.0, -10.0), V3::new(r, 0.0, 10.0)).unwrap();
    let cyl = NurbsSurface::revolved(&line, V3::default(), V3::Z, TAU).unwrap();
    for i in 1..6 {
        for j in 1..8 {
            let u = f64::from(i) / 6.0;
            let v = f64::from(j) / 8.0;
            let jet = cyl.eval_jet(u, v).unwrap();
            let rad = jet.point.x.hypot(jet.point.y);
            assert!((rad - r).abs() < 1e-12);
            assert!(jet.gaussian_k.abs() < 1e-10, "cyl K={}", jet.gaussian_k);
            assert!(
                (jet.mean_h.abs() - 0.5 / r).abs() < 1e-10,
                "cyl H={} expected={}",
                jet.mean_h,
                0.5 / r
            );
            assert!((jet.normal.size() - 1.0).abs() < 1e-13);
        }
    }
    let semi = NurbsCurve::circular_arc(V3::default(), V3::X, V3::Z, r, -FRAC_PI_2, PI).unwrap();
    let sphere = NurbsSurface::revolved(&semi, V3::default(), V3::Z, TAU).unwrap();
    let expected_k = 1.0 / (r * r);
    let expected_h = 1.0 / r;
    for i in 1..6 {
        for j in 1..8 {
            let u = 0.1 + 0.8 * f64::from(i) / 6.0;
            let v = 0.05 + 0.9 * f64::from(j) / 8.0;
            let jet = sphere.eval_jet(u, v).unwrap();
            assert!((jet.point.size() - r).abs() < 1e-12);
            assert!(
                (jet.gaussian_k - expected_k).abs() < 1e-10,
                "sphere K={} expected={expected_k}",
                jet.gaussian_k
            );
            assert!(
                (jet.mean_h.abs() - expected_h).abs() < 1e-10,
                "sphere H={} expected={expected_h}",
                jet.mean_h
            );
        }
    }
}

#[test]
fn continuity_g0_g1_g2_checks() {
    let r = 10.0;
    let a = NurbsCurve::circular_arc(V3::default(), V3::X, V3::Y, r, 0.0, FRAC_PI_2).unwrap();
    let b_g2 =
        NurbsCurve::circular_arc(V3::default(), V3::X, V3::Y, r, FRAC_PI_2, FRAC_PI_2).unwrap();
    assert_eq!(
        a.continuity(&b_g2, 1e-9, 1e-9, 1e-9).unwrap(),
        Continuity::G2
    );

    let tangent_line = NurbsCurve::line(V3::new(0.0, r, 0.0), V3::new(-10.0, r, 0.0)).unwrap();
    assert_eq!(
        a.continuity(&tangent_line, 1e-9, 1e-9, 1e-6).unwrap(),
        Continuity::G1
    );

    let corner_line = NurbsCurve::line(V3::new(0.0, r, 0.0), V3::new(0.0, 20.0, 0.0)).unwrap();
    assert_eq!(
        a.continuity(&corner_line, 1e-9, 1e-9, 1e-6).unwrap(),
        Continuity::G0
    );

    let gap_line = NurbsCurve::line(V3::new(1.0, r, 0.0), V3::new(-5.0, r, 0.0)).unwrap();
    assert_eq!(
        a.continuity(&gap_line, 1e-9, 1e-9, 1e-6).unwrap(),
        Continuity::Discontinuous
    );
}

#[test]
fn ruled_lofted_grid_and_adaptive_tessellation() {
    let c0 = NurbsCurve::circular_arc(V3::new(0.0, 0.0, 0.0), V3::X, V3::Y, 4.0, 0.0, PI).unwrap();
    let c1 = NurbsCurve::circular_arc(V3::new(0.0, 0.0, 5.0), V3::X, V3::Y, 4.0, 0.0, PI).unwrap();
    let c2 = NurbsCurve::circular_arc(V3::new(0.0, 0.0, 10.0), V3::X, V3::Y, 4.0, 0.0, PI).unwrap();
    let ruled = NurbsSurface::ruled(&c0, &c2).unwrap();
    let grid = ruled.eval_grid(17, 9).unwrap();
    assert_eq!(grid.len(), 17 * 9);
    for p in &grid {
        assert!((p.x.hypot(p.y) - 4.0).abs() < 1e-12);
    }
    let loft = NurbsSurface::lofted(&[c0, c1, c2], 2).unwrap();
    let mesh = loft.tessellate_adaptive(0.05, 4).unwrap();
    assert!(mesh.positions.len() > 25);
    assert!(mesh.indices.len() > 32);
    assert_eq!(mesh.positions.len(), mesh.normals.len());
    assert_eq!(mesh.positions.len(), mesh.uvs.len());
    assert!(NurbsCurve::new(16, vec![0.0; 34], &[(V3::X, 1.0); 17]).is_err());
    assert_eq!(
        ruled.eval(-0.1, 0.5).unwrap_err(),
        NurbsError::ParameterOutOfRange
    );
}

#[test]
fn curve_derivatives_match_finite_difference() {
    let pts = [
        (V3::new(0.0, 0.0, 0.0), 1.0),
        (V3::new(1.0, 2.5, 0.5), 1.8),
        (V3::new(3.0, 2.0, -1.0), 0.7),
        (V3::new(5.0, -0.5, 1.5), 1.3),
        (V3::new(7.0, 1.0, 0.0), 1.0),
    ];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
    let curve = NurbsCurve::new(3, knots, &pts).unwrap();
    let u = 0.37;
    let h = 1e-5;
    let [p, d1, d2] = curve.eval_ders(u).unwrap();
    let pm = curve.eval(u - h).unwrap();
    let pp = curve.eval(u + h).unwrap();
    let fd1 = (pp - pm) * (0.5 / h);
    let fd2 = (pp - p * 2.0 + pm) * (1.0 / (h * h));
    assert!((d1 - fd1).size() < 1e-6);
    assert!((d2 - fd2).size() < 1e-3);
}
