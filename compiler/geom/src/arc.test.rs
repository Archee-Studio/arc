use std::f64::consts::PI;

use super::{Arc, arc_segment_intersections};
use crate::segment::{Point, Segment};

#[test]
fn non_finite_inputs_return_empty() {
    let valid_arc = Arc {
        center: Point::new(0.0, 0.0),
        radius: 5.0,
        start: 0.0,
        end: PI,
    };
    let valid_seg = Segment::new(Point::new(-10.0, 0.0), Point::new(10.0, 0.0));
    assert_eq!(arc_segment_intersections(valid_arc, valid_seg).len(), 2);

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let cases = [
            (
                Arc {
                    center: Point::new(bad, 0.0),
                    ..valid_arc
                },
                valid_seg,
            ),
            (
                Arc {
                    center: Point::new(0.0, bad),
                    ..valid_arc
                },
                valid_seg,
            ),
            (
                Arc {
                    radius: bad,
                    ..valid_arc
                },
                valid_seg,
            ),
            (
                Arc {
                    start: bad,
                    ..valid_arc
                },
                valid_seg,
            ),
            (
                Arc {
                    end: bad,
                    ..valid_arc
                },
                valid_seg,
            ),
            (
                valid_arc,
                Segment::new(Point::new(bad, 0.0), Point::new(10.0, 0.0)),
            ),
            (
                valid_arc,
                Segment::new(Point::new(-10.0, bad), Point::new(10.0, 0.0)),
            ),
            (
                valid_arc,
                Segment::new(Point::new(-10.0, 0.0), Point::new(bad, 0.0)),
            ),
            (
                valid_arc,
                Segment::new(Point::new(-10.0, 0.0), Point::new(10.0, bad)),
            ),
        ];
        for (arc, seg) in cases {
            assert!(
                arc_segment_intersections(arc, seg).is_empty(),
                "expected empty for non-finite {bad}"
            );
        }
    }
}
