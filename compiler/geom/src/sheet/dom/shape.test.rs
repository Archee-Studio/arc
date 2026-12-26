use super::super::super::Mark;
use super::told;

fn outline(bulges: Vec<f64>, ends: &str) -> String {
    let mark = Mark::Poly {
        points: vec![204.0, 54.0, 206.0, 54.0, 206.0, 106.0, 204.0, 106.0],
        bulges,
        closed: ends == "closed",
    };
    told(&mark, 3, 40)
}

#[test]
fn a_closed_straight_outline_tells_its_width_and_height() {
    assert!(outline(Vec::new(), "closed").ends_with(" closed, 2x52"));
    assert!(outline(vec![0.0; 4], "closed").ends_with(" closed, 2x52"));
}

#[test]
fn an_open_or_a_curved_outline_tells_no_size() {
    assert!(outline(Vec::new(), "open").ends_with("204,106"));
    assert!(outline(vec![0.0, 1.0, 0.0, 0.0], "closed").ends_with(" closed"));
}
