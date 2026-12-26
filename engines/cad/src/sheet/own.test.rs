use super::{along, settled};
use crate::flat::{Ink, P2, Path2, Stroke};

#[test]
fn a_circle_that_touches_a_line_of_another_part_stays_with_its_own() {
    let ring = |from: f64| Path2::Arc {
        center: P2::default(),
        radius: 85.0,
        from,
        sweep: std::f64::consts::TAU,
    };
    let split = Path2::Line(P2::new(-120.0, 0.0), P2::new(120.0, 0.0));
    let traces = [("base".into(), split.clone()), ("cover".into(), ring(0.0))];
    assert_eq!(along(&traces, &ring(0.0)).as_deref(), Some("cover"));
    assert_eq!(along(&traces, &split).as_deref(), Some("base"));
    let far = Path2::Line(P2::new(0.0, 200.0), P2::new(9.0, 200.0));
    assert_eq!(along(&traces, &far), None);
}

#[test]
fn settled_preserves_center_strokes_without_turning_them_hidden() {
    let strokes = vec![
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(0.0, 0.0), P2::new(20.0, 0.0)),
        },
        Stroke {
            ink: Ink::Center,
            path: Path2::Line(P2::new(10.0, -5.0), P2::new(10.0, 5.0)),
        },
        Stroke {
            ink: Ink::Thin,
            path: Path2::Line(P2::new(2.0, 2.0), P2::new(18.0, 2.0)),
        },
    ];
    let out = settled(&strokes);
    assert!(out.iter().all(|s| s.ink != Ink::Hidden), "{out:?}");
    assert_eq!(out.iter().filter(|s| s.ink == Ink::Center).count(), 1);
    assert_eq!(out.iter().filter(|s| s.ink == Ink::Thin).count(), 1);
}
