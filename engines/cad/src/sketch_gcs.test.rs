use std::f64::consts::{FRAC_PI_3, PI};

use super::{ConstraintKind, GcsStatus, SketchGcs};

fn dist(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    (bx - ax).hypot(by - ay)
}

#[test]
fn right_triangle_distance_and_perpendicular_closure() {
    let mut g = SketchGcs::new();
    let p0 = g.add_point(0.0, 0.0);
    let p1 = g.add_point(3.4, 0.25);
    let p2 = g.add_point(0.4, 4.3);
    let base = g.add_line(p0, p1);
    let leg = g.add_line(p0, p2);
    g.add_constraint(ConstraintKind::Fixed { entity: p0 });
    g.add_constraint(ConstraintKind::Horizontal { line: base });
    g.add_constraint(ConstraintKind::Perpendicular { a: base, b: leg });
    g.add_constraint(ConstraintKind::Distance {
        a: p0,
        b: p1,
        value: 3.0,
    });
    g.add_constraint(ConstraintKind::Distance {
        a: p0,
        b: p2,
        value: 4.0,
    });
    let res = g.solve();
    assert_eq!(res.status, GcsStatus::WellConstrained);
    assert!(res.max_residual < 1e-11, "max_res={}", res.max_residual);
    let a = g.point(p0).unwrap();
    let b = g.point(p1).unwrap();
    let c = g.point(p2).unwrap();
    assert!((dist(a.x, a.y, b.x, b.y) - 3.0).abs() < 1e-11);
    assert!((dist(a.x, a.y, c.x, c.y) - 4.0).abs() < 1e-11);
    assert!((dist(b.x, b.y, c.x, c.y) - 5.0).abs() < 1e-11);
    assert!((b.y - a.y).abs() < 1e-11);
    assert!(((b.x - a.x) * (c.x - a.x) + (b.y - a.y) * (c.y - a.y)).abs() < 1e-11);
}

#[test]
fn tangent_line_circle_and_circle_circle_closure() {
    let mut g = SketchGcs::new();
    let c1 = g.add_circle(0.0, 0.0, 2.0);
    let c2 = g.add_circle(5.5, 0.2, 1.5);
    let l0 = g.add_point(-2.0, 2.6);
    let l1 = g.add_point(4.0, 2.9);
    let l2 = g.add_line(l0, l1);
    g.add_constraint(ConstraintKind::Fixed { entity: c1 });
    g.add_constraint(ConstraintKind::TangentCircleCircle { a: c1, b: c2 });
    g.add_constraint(ConstraintKind::TangentLineCircle {
        line: l2,
        circle: c1,
    });
    g.add_constraint(ConstraintKind::Horizontal { line: l2 });
    g.add_constraint(ConstraintKind::Distance {
        a: l0,
        b: l1,
        value: 6.0,
    });
    g.add_constraint(ConstraintKind::Fixed { entity: l0 });
    let mut g2 = SketchGcs::new();
    let ca = g2.add_circle(0.0, 0.0, 2.0);
    let cb = g2.add_circle(4.7, 0.3, 1.5);
    let a = g2.add_point(-3.0, 2.4);
    let b = g2.add_point(3.0, 2.8);
    let ln = g2.add_line(a, b);
    let q = g2.add_point(0.1, 1.6);
    let r = g2.add_point(1.2, 2.2);
    g2.add_constraint(ConstraintKind::Fixed { entity: ca });
    g2.add_constraint(ConstraintKind::TangentCircleCircle { a: ca, b: cb });
    g2.add_constraint(ConstraintKind::TangentLineCircle {
        line: ln,
        circle: ca,
    });
    g2.add_constraint(ConstraintKind::Horizontal { line: ln });
    g2.add_constraint(ConstraintKind::PointOnCircle {
        point: q,
        circle: ca,
    });
    g2.add_constraint(ConstraintKind::PointOnLine { point: r, line: ln });
    let res = g2.solve();
    assert!(res.max_residual < 1e-11, "max_res={}", res.max_residual);
    let sca = g2.circle(ca).unwrap();
    let scb = g2.circle(cb).unwrap();
    let sa = g2.point(a).unwrap();
    let sb = g2.point(b).unwrap();
    let sq = g2.point(q).unwrap();
    let sr = g2.point(r).unwrap();
    assert!((dist(sca.cx, sca.cy, scb.cx, scb.cy) - (sca.r + scb.r)).abs() < 1e-11);
    assert!(((sa.y - sca.cy).abs() - sca.r).abs() < 1e-11);
    assert!((sb.y - sa.y).abs() < 1e-11);
    assert!((dist(sq.x, sq.y, sca.cx, sca.cy) - sca.r).abs() < 1e-11);
    assert!((sr.y - sa.y).abs() < 1e-11);

    let r_old = g.solve();
    assert!(matches!(r_old.status, GcsStatus::Conflicting { .. }));

    let mut gi = SketchGcs::new();
    let outer = gi.add_circle(0.0, 0.0, 5.0);
    let inner = gi.add_circle(2.4, 0.2, 1.5);
    gi.add_constraint(ConstraintKind::Fixed { entity: outer });
    gi.add_constraint(ConstraintKind::TangentCircleCircle { a: outer, b: inner });
    let res_in = gi.solve();
    assert!(res_in.max_residual < 1e-11);
    let so = gi.circle(outer).unwrap();
    let si = gi.circle(inner).unwrap();
    assert!((dist(so.cx, so.cy, si.cx, si.cy) - (so.r - si.r)).abs() < 1e-11);
}

#[test]
fn multi_island_decomposition_and_independence() {
    let mut g = SketchGcs::new();
    let mut anchors = Vec::new();
    for k in 0..12usize {
        let base_x = f64::from(u32::try_from(k).unwrap_or(0)) * 20.0;
        let p0 = g.add_point(base_x, 0.0);
        let p1 = g.add_point(base_x + 3.6, 0.4);
        let p2 = g.add_point(base_x + 0.5, 4.4);
        let l0 = g.add_line(p0, p1);
        let l1 = g.add_line(p0, p2);
        g.add_constraint(ConstraintKind::Fixed { entity: p0 });
        g.add_constraint(ConstraintKind::Horizontal { line: l0 });
        g.add_constraint(ConstraintKind::Perpendicular { a: l0, b: l1 });
        g.add_constraint(ConstraintKind::Distance {
            a: p0,
            b: p1,
            value: 3.0,
        });
        g.add_constraint(ConstraintKind::Distance {
            a: p0,
            b: p2,
            value: 4.0,
        });
        anchors.push((p0, p1, p2));
    }
    let res = g.solve();
    assert_eq!(res.islands_solved, 12);
    assert_eq!(res.status, GcsStatus::WellConstrained);
    assert!(res.max_residual < 1e-11);
    for (p0, p1, p2) in anchors {
        let a = g.point(p0).unwrap();
        let b = g.point(p1).unwrap();
        let c = g.point(p2).unwrap();
        assert!((dist(b.x, b.y, c.x, c.y) - 5.0).abs() < 1e-11);
        assert!((b.x - a.x - 3.0).abs() < 1e-11);
        assert!((c.y - a.y - 4.0).abs() < 1e-11);
    }
}

#[test]
fn under_constrained_dof_count_is_exact() {
    let mut g = SketchGcs::new();
    let _p_free = g.add_point(1.0, 2.0);
    let _c_free = g.add_circle(3.0, 4.0, 1.0);
    let p0 = g.add_point(0.0, 0.0);
    let p1 = g.add_point(2.0, 0.5);
    let l0 = g.add_line(p0, p1);
    g.add_constraint(ConstraintKind::Fixed { entity: p0 });
    g.add_constraint(ConstraintKind::Horizontal { line: l0 });
    let res = g.solve();
    assert_eq!(res.status, GcsStatus::UnderConstrained { dof: 6 });
    assert_eq!(res.dof, 6);
    assert!(res.max_residual < 1e-11);
}

#[test]
fn over_constrained_and_conflicting_diagnostics() {
    let mut over = SketchGcs::new();
    let p0 = over.add_point(0.0, 0.0);
    let p1 = over.add_point(3.2, 0.3);
    let l0 = over.add_line(p0, p1);
    over.add_constraint(ConstraintKind::Fixed { entity: p0 });
    over.add_constraint(ConstraintKind::Horizontal { line: l0 });
    let d1 = over.add_constraint(ConstraintKind::Distance {
        a: p0,
        b: p1,
        value: 3.0,
    });
    let d2 = over.add_constraint(ConstraintKind::Distance {
        a: p0,
        b: p1,
        value: 3.0,
    });
    let r_over = over.solve();
    assert!(r_over.max_residual < 1e-11);
    match r_over.status {
        GcsStatus::OverConstrained { ref redundant } => {
            assert!(redundant.contains(&d2) || redundant.contains(&d1));
        }
        other => panic!("expected OverConstrained, got {other:?}"),
    }

    let mut conf = SketchGcs::new();
    let q0 = conf.add_point(0.0, 0.0);
    let q1 = conf.add_point(3.0, 0.0);
    let f0 = conf.add_constraint(ConstraintKind::Fixed { entity: q0 });
    let f1 = conf.add_constraint(ConstraintKind::Fixed { entity: q1 });
    let d_bad = conf.add_constraint(ConstraintKind::Distance {
        a: q0,
        b: q1,
        value: 5.0,
    });
    let r_conf = conf.solve();
    match r_conf.status {
        GcsStatus::Conflicting { ref conflict_ids } => {
            assert!(conflict_ids.contains(&d_bad));
            assert!(conflict_ids.contains(&f0) || conflict_ids.contains(&f1));
        }
        other => panic!("expected Conflicting, got {other:?}"),
    }
}

#[test]
fn symmetric_midpoint_angle_parallel_equal_length_coincident() {
    let mut g = SketchGcs::new();
    let axis_a = g.add_point(0.0, -2.0);
    let axis_b = g.add_point(0.0, 2.0);
    let axis = g.add_line(axis_a, axis_b);
    let m = g.add_point(0.4, 0.3);
    let p = g.add_point(-2.3, 1.4);
    let q = g.add_point(1.9, 1.0);
    let r = g.add_point(1.9, 1.0);
    let s = g.add_point(3.1, 3.0);
    let t0 = g.add_point(5.0, 0.0);
    let t1 = g.add_point(6.5, 2.2);
    let seg_a = g.add_line(q, s);
    let seg_b = g.add_line(t0, t1);
    let base_a = g.add_point(0.0, 0.0);
    let base_b = g.add_point(1.0, 0.0);
    let base = g.add_line(base_a, base_b);
    let w0 = g.add_point(0.0, 0.0);
    let w1 = g.add_point(2.2, 2.5);
    let diag = g.add_line(w0, w1);

    g.add_constraint(ConstraintKind::Fixed { entity: axis_a });
    g.add_constraint(ConstraintKind::Fixed { entity: axis_b });
    g.add_constraint(ConstraintKind::Midpoint {
        point: m,
        line: axis,
    });
    g.add_constraint(ConstraintKind::Fixed { entity: p });
    g.add_constraint(ConstraintKind::Symmetric {
        a: p,
        b: q,
        line: axis,
    });
    g.add_constraint(ConstraintKind::Coincident { a: r, b: q });
    g.add_constraint(ConstraintKind::Fixed { entity: t0 });
    g.add_constraint(ConstraintKind::Parallel { a: seg_a, b: seg_b });
    g.add_constraint(ConstraintKind::EqualLength { a: seg_a, b: seg_b });
    g.add_constraint(ConstraintKind::Distance {
        a: q,
        b: s,
        value: 2.5,
    });
    g.add_constraint(ConstraintKind::Fixed { entity: base_a });
    g.add_constraint(ConstraintKind::Fixed { entity: base_b });
    g.add_constraint(ConstraintKind::Coincident { a: w0, b: base_a });
    g.add_constraint(ConstraintKind::Angle {
        a: base,
        b: diag,
        radians: FRAC_PI_3,
    });
    g.add_constraint(ConstraintKind::Distance {
        a: w0,
        b: w1,
        value: 4.0,
    });

    let res = g.solve();
    assert!(res.max_residual < 1e-11, "max_res={}", res.max_residual);
    let sm = g.point(m).unwrap();
    let sp = g.point(p).unwrap();
    let sq = g.point(q).unwrap();
    let sr = g.point(r).unwrap();
    let ss = g.point(s).unwrap();
    let st0 = g.point(t0).unwrap();
    let st1 = g.point(t1).unwrap();
    let sw1 = g.point(w1).unwrap();
    assert!(sm.x.abs() < 1e-11 && sm.y.abs() < 1e-11);
    assert!((sq.x + sp.x).abs() < 1e-11 && (sq.y - sp.y).abs() < 1e-11);
    assert!(dist(sr.x, sr.y, sq.x, sq.y) < 1e-11);
    assert!((dist(sq.x, sq.y, ss.x, ss.y) - 2.5).abs() < 1e-11);
    assert!((dist(st0.x, st0.y, st1.x, st1.y) - 2.5).abs() < 1e-11);
    let ang = sw1.y.atan2(sw1.x);
    assert!((ang - FRAC_PI_3).abs() < 1e-11);
    assert!(ang < PI);
}

#[test]
fn chained_200_point_linkage_converges() {
    let mut g = SketchGcs::new();
    let n = 200usize;
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let fi = f64::from(u32::try_from(i).unwrap_or(0));
        pts.push(g.add_point(fi * 1.05 + 0.03 * fi.sin(), 0.08 * (fi * 0.2).cos()));
    }
    g.add_constraint(ConstraintKind::Fixed { entity: pts[0] });
    for i in 0..(n - 1) {
        let ln = g.add_line(pts[i], pts[i + 1]);
        g.add_constraint(ConstraintKind::Distance {
            a: pts[i],
            b: pts[i + 1],
            value: 1.0,
        });
        let flag = i % 2;
        if flag == 0 {
            g.add_constraint(ConstraintKind::Horizontal { line: ln });
        } else {
            g.add_constraint(ConstraintKind::Vertical { line: ln });
        }
    }
    let res = g.solve();
    assert_eq!(res.status, GcsStatus::WellConstrained);
    assert!(res.max_residual < 1e-11, "max_res={}", res.max_residual);
}
