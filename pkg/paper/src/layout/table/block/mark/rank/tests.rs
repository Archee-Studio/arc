use super::*;
use crate::ink::norm::Number;
use crate::project::part::ring::Stand;

#[test]
fn numbers_stand_in_one_even_row_and_leaders_do_not_cross() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 100.0),
    };
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let top = area.high.y + form.out(Side::Top);
    let spot = |number: usize, tip: f64, at: f64| Spot {
        numbers: vec![number],
        up: true,
        tip: P2::new(tip, 80.0),
        center: P2::new(at, top),
    };
    let spots = vec![
        spot(1, 90.0, 20.0),
        spot(2, 30.0, 45.0),
        spot(3, 120.0, 130.0),
        spot(4, 170.0, 150.0),
    ];
    let ground = Ground {
        area,
        form,
        texts: &[],
        rules: &[],
        dims: &[],
        outlines: &[],
        walls: &[],
        shut: [false; 4],
    };
    let out = ranked(spots, &ground, &[]);
    let steps: Vec<f64> = out
        .iter()
        .zip(out.iter().skip(1))
        .map(|(a, b)| b.center.x - a.center.x)
        .collect();
    let first = steps.first().copied().unwrap_or_default();
    assert!(first > 0.0 && steps.iter().all(|step| (step - first).abs() < 1e-6));
    let leads: Vec<Seg> = out.iter().map(|own| ground.lead(own, own.center)).collect();
    for (index, one) in leads.iter().enumerate() {
        assert!(leads.iter().skip(index + 1).all(|two| !crossed(*one, *two)));
    }
}

#[test]
fn a_row_stands_beside_a_shaft_end_and_takes_the_nearest_screw() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(300.0, 140.0),
    };
    let corners = [
        (0.0, 0.0),
        (0.0, 100.0),
        (140.0, 100.0),
        (140.0, 140.0),
        (160.0, 140.0),
        (160.0, 100.0),
        (300.0, 100.0),
        (300.0, 0.0),
        (0.0, 0.0),
    ];
    let points: Vec<P2> = corners.iter().map(|(x, y)| P2::new(*x, *y)).collect();
    let outline: Vec<Seg> = points
        .iter()
        .zip(points.iter().skip(1))
        .map(|(a, b)| (*a, *b))
        .collect();
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let ground = Ground {
        area,
        form,
        texts: &[],
        rules: &outline,
        dims: &[],
        outlines: &outline,
        walls: &walls(&outline),
        shut: [false, true, true, true],
    };
    let far = P2::new(280.0, 90.0);
    let spot = |number: usize, tip: P2, at: f64| Spot {
        numbers: vec![number],
        up: true,
        tip,
        center: P2::new(at, ground.line(Side::Top)),
    };
    let spots = vec![
        spot(1, far, 60.0),
        spot(2, P2::new(150.0, 130.0), 130.0),
        spot(3, P2::new(210.0, 90.0), 200.0),
    ];
    let tip = |at: P2| crate::project::part::ring::Tip {
        at,
        beside: Vec::new(),
    };
    let wish = Wish {
        numbers: vec![1],
        tips: vec![tip(far), tip(P2::new(60.0, 90.0))],
    };
    let out = ranked(spots, &ground, &[wish]);
    assert!(out.iter().all(|own| own.center.y < area.high.y));
    let stub = Box2 {
        low: P2::new(140.0, 100.0),
        high: P2::new(160.0, 140.0),
    };
    assert!(
        out.iter()
            .all(|own| !form.space(own.center, Side::Top).meets(stub))
    );
    assert!(
        out.iter()
            .any(|own| own.numbers == [1] && own.tip.x < 100.0)
    );
}

#[test]
fn a_leader_beside_a_long_outline_costs_more_than_one_that_crosses_it() {
    let walls = walls(&[(P2::new(0.0, 0.0), P2::new(40.0, 0.0))]);
    let runs = |lead: Seg| walls.iter().any(|own| runs(lead, own));
    assert!(runs((P2::new(38.0, 1.0), P2::new(-10.0, -1.0))));
    assert!(!runs((P2::new(38.0, 1.0), P2::new(10.0, -20.0))));
    assert!(!runs((P2::new(38.0, 6.0), P2::new(-10.0, 5.0))));
}
