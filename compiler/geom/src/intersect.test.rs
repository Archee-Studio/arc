use super::{circle_circle, line_circle, line_line};
use crate::piece::Piece;
use crate::segment::{Point, Segment};

#[test]
fn line_line_intersects_large_finite_segments() {
    let p = Segment::new(Point::new(-1e160, 0.0), Point::new(1e160, 0.0));
    let q = Segment::new(Point::new(0.0, -1e160), Point::new(0.0, 1e160));
    let hits = line_line(p, q);
    assert_eq!(hits.as_slice().len(), 1);
    let Some(&pt) = hits.as_slice().first() else {
        return;
    };
    assert!(pt.x.is_finite() && pt.y.is_finite());
    assert!(pt.x.abs() <= 1e146 && pt.y.abs() <= 1e146);
}

#[test]
fn circle_circle_intersects_large_finite_circles() {
    let hits = circle_circle(Point::new(0.0, 0.0), 1e160, Point::new(1e160, 0.0), 1e160);
    assert_eq!(hits.as_slice().len(), 2);
    for pt in hits.as_slice() {
        assert!(pt.x.is_finite() && pt.y.is_finite());
        assert!((pt.x - 0.5e160).abs() <= 1e146);
    }
}

#[test]
fn line_circle_intersects_large_finite_circle() {
    let s = Segment::new(Point::new(-2e160, 0.0), Point::new(2e160, 0.0));
    let hits = line_circle(s, Point::new(0.0, 0.0), 1e160);
    assert_eq!(hits.as_slice().len(), 2);
    for pt in hits.as_slice() {
        assert!(pt.x.is_finite() && pt.y.is_finite());
        assert!((pt.x.abs() - 1e160).abs() <= 1e146);
    }
}

#[test]
fn piece_bulged_rejects_non_finite_bulge() {
    let a = Point::new(0.0, 0.0);
    let b = Point::new(10.0, 0.0);
    assert!(Piece::bulged(a, b, f64::NAN).is_none());
    assert!(Piece::bulged(a, b, f64::INFINITY).is_none());
    assert!(Piece::bulged(a, b, f64::NEG_INFINITY).is_none());
}

#[test]
fn piece_param_line_handles_tiny_and_huge_segments() {
    let huge = Piece::Line(Segment::new(Point::new(0.0, 0.0), Point::new(1e200, 0.0)));
    let t_huge = huge.param(Point::new(5e199, 0.0), 0.5);
    assert!(
        t_huge.is_finite() && (t_huge - 0.5).abs() <= 1e-12,
        "got {t_huge}"
    );

    let tiny = Piece::Line(Segment::new(Point::new(0.0, 0.0), Point::new(1e-200, 0.0)));
    let t_tiny = tiny.param(Point::new(1e-200, 0.0), 0.5);
    assert!(
        t_tiny.is_finite() && (t_tiny - 1.0).abs() <= 1e-12,
        "got {t_tiny}"
    );
}

#[test]
fn bvh_intersections_matches_brute_force_with_spanning_segment() {
    use crate::path::PointDeduper;
    use crate::shape::{Polyline, Shape, Vertex};
    let mut state = 0xfeed_face_cafe_beef_u64;
    let mut next_f = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        f64::from(u32::try_from(state >> 32).unwrap_or(0)) / f64::from(u32::MAX)
    };
    let mut verts_a = Vec::new();
    let mut verts_b = Vec::new();
    verts_b.push(Vertex {
        at: Point::new(0.0, 50.0),
        bulge: 0.0,
    });
    verts_b.push(Vertex {
        at: Point::new(100.0, 50.0),
        bulge: 0.0,
    });
    for _ in 0..80 {
        let x0 = next_f() * 100.0;
        let y0 = next_f() * 100.0;
        verts_a.push(Vertex {
            at: Point::new(x0, y0),
            bulge: 0.0,
        });
        verts_a.push(Vertex {
            at: Point::new(x0 + (next_f() - 0.5) * 20.0, y0 + (next_f() - 0.5) * 20.0),
            bulge: 0.0,
        });
        let bx0 = next_f() * 100.0;
        let by0 = next_f() * 100.0;
        verts_b.push(Vertex {
            at: Point::new(bx0, by0),
            bulge: 0.0,
        });
        verts_b.push(Vertex {
            at: Point::new(bx0 + (next_f() - 0.5) * 20.0, by0 + (next_f() - 0.5) * 20.0),
            bulge: 0.0,
        });
    }
    let sa = Shape::Polyline(Polyline {
        vertices: verts_a,
        closed: false,
    });
    let sb = Shape::Polyline(Polyline {
        vertices: verts_b,
        closed: false,
    });
    let mut expected = PointDeduper::new();
    for p in sa.path().pieces {
        for q in sb.path().pieces {
            for hit in super::piece_hits(&p, &q)
                .into_iter()
                .chain(super::shared_ends(&p, &q))
            {
                expected.push(hit);
            }
        }
    }
    let got = super::intersections(&sa, &sb);
    let exp = expected.into_vec();
    assert_eq!(got.len(), exp.len());
    for (g, e) in got.iter().zip(&exp) {
        assert!(g.distance(*e) < 1e-9, "got {g:?} vs exp {e:?}");
    }
}
