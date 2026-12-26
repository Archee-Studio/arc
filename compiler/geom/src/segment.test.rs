use super::{Point, Segment, segment_intersection};

#[test]
fn non_finite_inputs_return_none() {
    let p_ok = Segment::new(Point::new(0.0, 0.0), Point::new(10.0, 10.0));
    let q_ok = Segment::new(Point::new(0.0, 10.0), Point::new(10.0, 0.0));
    let hit = segment_intersection(p_ok, q_ok);
    assert!(hit.is_some());

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let cases = [
            (Segment::new(Point::new(bad, 0.0), p_ok.b), q_ok),
            (Segment::new(Point::new(0.0, bad), p_ok.b), q_ok),
            (Segment::new(p_ok.a, Point::new(bad, 10.0)), q_ok),
            (Segment::new(p_ok.a, Point::new(10.0, bad)), q_ok),
            (p_ok, Segment::new(Point::new(bad, 10.0), q_ok.b)),
            (p_ok, Segment::new(Point::new(0.0, bad), q_ok.b)),
            (p_ok, Segment::new(q_ok.a, Point::new(bad, 0.0))),
            (p_ok, Segment::new(q_ok.a, Point::new(10.0, bad))),
        ];
        for (p, q) in cases {
            assert!(
                segment_intersection(p, q).is_none(),
                "expected None for non-finite {bad}"
            );
        }
    }
}

#[test]
fn extreme_finite_collinear_segments_do_not_yield_nan() {
    let p = Segment::new(Point::new(-1e308, 0.0), Point::new(1e308, 0.0));
    let q = Segment::new(Point::new(0.0, 0.0), Point::new(1.0, 0.0));
    assert!(segment_intersection(p, q).is_none());
}

#[test]
fn point_segment_distance_handles_huge_and_tiny_segments() {
    let huge = Segment::new(Point::new(-1e200, 0.0), Point::new(1e200, 0.0));
    let d_huge = super::point_segment_distance(Point::new(0.0, 1e199), huge);
    assert!(d_huge.is_finite(), "got {d_huge}");
    assert!((d_huge - 1e199).abs() <= 1e185, "got {d_huge}");

    let tiny = Segment::new(Point::new(0.0, 0.0), Point::new(1e-200, 0.0));
    let closer_to_b = Point::new(1e-200, 0.0);
    let d_tiny = super::point_segment_distance(closer_to_b, tiny);
    assert_eq!(d_tiny.to_bits(), 0.0_f64.to_bits());
}

#[test]
fn segment_intersection_handles_large_finite_crossing_segments() {
    let p = Segment::new(Point::new(-1e160, 0.0), Point::new(1e160, 0.0));
    let q = Segment::new(Point::new(0.0, -1e160), Point::new(0.0, 1e160));
    let hit = segment_intersection(p, q);
    assert!(hit.is_some());
    if let Some(hit) = hit {
        assert!(hit.point.x.abs() <= 1e146 && hit.point.y.abs() <= 1e146);
        assert!((hit.t - 0.5).abs() <= 1e-12 && (hit.u - 0.5).abs() <= 1e-12);
    }
}

fn seg_intersect_ref(p: Segment, q: Segment) -> Option<super::Hit> {
    if !super::finite_point(p.a)
        || !super::finite_point(p.b)
        || !super::finite_point(q.a)
        || !super::finite_point(q.b)
    {
        return None;
    }
    let rx = p.b.x - p.a.x;
    let ry = p.b.y - p.a.y;
    let sx = q.b.x - q.a.x;
    let sy = q.b.y - q.a.y;
    let r_len = rx.hypot(ry);
    let s_len = sx.hypot(sy);
    if r_len == 0.0 || s_len == 0.0 || !r_len.is_finite() || !s_len.is_finite() {
        return None;
    }
    let (urx, ury) = (rx / r_len, ry / r_len);
    let (usx, usy) = (sx / s_len, sy / s_len);
    let sin_angle = urx * usy - ury * usx;
    if !sin_angle.is_finite() || sin_angle.abs() <= crate::EPSILON {
        return None;
    }
    let t = ((q.a.x - p.a.x) * usy - (q.a.y - p.a.y) * usx) / (sin_angle * r_len);
    let u = ((q.a.x - p.a.x) * ury - (q.a.y - p.a.y) * urx) / (sin_angle * s_len);
    let t_slack = crate::EPSILON / r_len.max(crate::EPSILON);
    let u_slack = crate::EPSILON / s_len.max(crate::EPSILON);
    if !t.is_finite()
        || !u.is_finite()
        || t < -t_slack
        || t > 1.0 + t_slack
        || u < -u_slack
        || u > 1.0 + u_slack
    {
        return None;
    }
    let (t, u) = (t.clamp(0.0, 1.0), u.clamp(0.0, 1.0));
    Some(super::Hit {
        point: Point::new(p.a.x + t * rx, p.a.y + t * ry),
        t,
        u,
    })
}

#[test]
fn sqrt_free_segment_intersection_matches_reference_over_2000_cases() {
    let mut state = 0x1234_5678_9abc_def0_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (f64::from(u32::try_from(state >> 32).unwrap_or(0)) / f64::from(u32::MAX) - 0.5) * 200.0
    };
    for case in 0..2_000_usize {
        let scale = if case.is_multiple_of(31) {
            1e10
        } else if case.is_multiple_of(37) {
            1e-6
        } else {
            1.0
        };
        let p = Segment::new(
            Point::new(next() * scale, next() * scale),
            Point::new(next() * scale, next() * scale),
        );
        let q = Segment::new(
            Point::new(next() * scale, next() * scale),
            Point::new(next() * scale, next() * scale),
        );
        match (segment_intersection(p, q), seg_intersect_ref(p, q)) {
            (Some(a), Some(b)) => {
                assert!((a.t - b.t).abs() < 1e-11, "t mismatch case {case}");
                assert!((a.u - b.u).abs() < 1e-11, "u mismatch case {case}");
                assert!(a.point.distance(b.point) < 1e-9 * scale.max(1.0));
            }
            (None, None) => {}
            (a, b) => panic!("hit mismatch case {case}: {a:?} vs {b:?}"),
        }
    }
}
