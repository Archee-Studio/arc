use super::dashed;
use arc_cad::{P2, Step};

#[test]
fn a_dashed_line_starts_and_ends_with_a_dash() {
    let line = [P2::new(0.0, 0.0), P2::new(37.0, 0.0)];
    let steps = dashed(&line, &[8.0, -2.0]).unwrap();
    let ends: Vec<f64> = steps
        .iter()
        .map(|step| match step {
            Step::Move(p) | Step::Line(p) => p.x,
            _ => f64::NAN,
        })
        .collect();
    let wanted = [0.0, 7.5, 9.5, 17.5, 19.5, 27.5, 29.5, 37.0];
    assert_eq!(ends.len(), wanted.len());
    assert!(
        ends.iter()
            .zip(wanted)
            .all(|(own, want)| (own - want).abs() < 1e-9),
        "{ends:?}"
    );
    assert!(dashed(&line, &[60.0, -2.0]).is_none());
}
