use super::super::super::Mark;
use super::told;

enum Outline {
    Open,
    Closed,
}

fn outline(bulges: Vec<f64>, kind: Outline) -> String {
    let mark = Mark::Poly {
        points: vec![204.0, 54.0, 206.0, 54.0, 206.0, 106.0, 204.0, 106.0],
        bulges,
        closed: matches!(kind, Outline::Closed),
    };
    told(&mark, 3, 40)
}

#[test]
fn a_closed_straight_outline_tells_its_width_and_height() {
    assert!(outline(Vec::new(), Outline::Closed).ends_with(" closed, 2x52"));
    assert!(outline(vec![0.0; 4], Outline::Closed).ends_with(" closed, 2x52"));
}

#[test]
fn an_open_or_a_curved_outline_tells_no_size() {
    assert!(outline(Vec::new(), Outline::Open).ends_with("204,106"));
    assert!(outline(vec![0.0, 1.0, 0.0, 0.0], Outline::Closed).ends_with(" closed"));
}
