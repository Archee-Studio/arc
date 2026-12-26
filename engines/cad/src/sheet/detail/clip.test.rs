use super::{Boundary, boundary, clip_partial, clipped, face, round};
use crate::flat::{Ink, P2, Path2, Stroke};
use arc_design::Value;

#[test]
fn a_line_and_a_face_are_cut_by_the_circle() {
    let line = Path2::Line(P2::new(-10.0, 3.0), P2::new(10.0, 3.0));
    let found = clipped(&line, &|p| p.to(P2::default()) < 5.0);
    assert_eq!(found.len(), 1);
    assert!((found[0].length() - 8.0).abs() < 1e-6);
    let square = [(0.0, -9.0), (9.0, -9.0), (9.0, 9.0), (0.0, 9.0)];
    let ring = square.map(|(x, y)| (P2::new(x, y), 0.0)).to_vec();
    let half = face(&ring, &round(P2::default(), 5.0));
    let next = half.iter().cycle().skip(1);
    let area: f64 = half
        .iter()
        .zip(next)
        .map(|((a, _), (b, _))| a.x.mul_add(b.y, -(b.x * a.y)) / 2.0)
        .sum();
    assert!((area - 39.27).abs() < 0.05, "{area}");
}

#[test]
fn boundary_parses_modes_and_clips_strokes() {
    let rec = |v: Value| Value::Record(vec![("boundary".to_owned(), v)]);
    let parse = |s: &str| boundary(&rec(Value::Text(s.to_owned())));
    assert_eq!(boundary(&Value::Record(vec![])), Ok(Boundary::Wave));
    assert_eq!(parse("wave"), Ok(Boundary::Wave));
    assert_eq!(parse(" Circle "), Ok(Boundary::Circle));
    assert_eq!(parse("none"), Ok(Boundary::None));
    assert!(parse("hex").is_err() && boundary(&rec(Value::Flag(true))).is_err());
    let raw = [Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(-10.0, 0.0), P2::new(10.0, 0.0)),
    }];
    let none = clip_partial(&raw, P2::default(), 5.0, Boundary::None);
    assert!(none.len() == 1 && (none[0].path.length() - 10.0).abs() < 1e-6);
    let circle = clip_partial(&raw, P2::default(), 5.0, Boundary::Circle);
    assert!(circle.len() == 2 && circle[1].ink == Ink::Thin);
    assert!(matches!(circle[1].path, Path2::Arc { radius, .. } if (radius - 5.0).abs() < 1e-9));
    let wave = clip_partial(&raw, P2::default(), 5.0, Boundary::Wave);
    assert!(wave.len() == 2 && wave[1].ink == Ink::Thin);
    assert!(matches!(wave[1].path, Path2::Poly(_)));
}
