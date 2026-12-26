use super::*;

fn vertical_dim(a: P2, b: P2, line_x: f64) -> Dim {
    Dim {
        a,
        b,
        line: P2::new(line_x, a.y),
        turn: FRAC_PI_2,
        label: "113.4".to_owned(),
        value: 113.4,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    }
}

#[test]
fn hold_never_jumps_to_distant_collinear_feature() {
    let dim = vertical_dim(P2::new(203.0, 933.4), P2::new(203.0, 820.0), -180.0);
    let spots = [P2::new(203.0, 933.4), P2::new(-153.0, 820.0)];
    assert_eq!(hold(&dim, &spots, dim.a), P2::new(203.0, 933.4));
    assert_eq!(hold(&dim, &spots, dim.b), P2::new(203.0, 820.0));
}

#[test]
fn hold_prefers_nearest_spot_to_origin_over_closer_to_line() {
    let dim = vertical_dim(P2::new(203.0, 933.4), P2::new(203.0, 820.0), 180.0);
    let spots = [P2::new(202.0, 820.0), P2::new(196.0, 820.0)];
    assert_eq!(hold(&dim, &spots, dim.b), P2::new(202.0, 820.0));
}

#[test]
fn hold_snaps_within_reach_when_origin_is_slightly_offset() {
    let dim = vertical_dim(P2::new(203.0, 933.4), P2::new(203.0, 820.0), 220.0);
    let spots = [P2::new(207.5, 933.4), P2::new(208.0, 820.0)];
    assert_eq!(hold(&dim, &spots, dim.a), P2::new(207.5, 933.4));
    assert_eq!(hold(&dim, &spots, dim.b), P2::new(208.0, 820.0));
}

#[test]
fn hold_refuses_distant_horizontal_jump() {
    let dim = Dim {
        a: P2::new(40.0, 120.0),
        b: P2::new(80.0, 120.0),
        line: P2::new(40.0, -50.0),
        turn: 0.0,
        label: "40".to_owned(),
        value: 40.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    let spots = [P2::new(40.0, -20.0), P2::new(80.0, 118.0)];
    assert_eq!(hold(&dim, &spots, dim.a), P2::new(40.0, 120.0));
    assert_eq!(hold(&dim, &spots, dim.b), P2::new(80.0, 118.0));
}

#[test]
fn nearest_in_picks_edge_facing_dim_side_inside_around() {
    let around = Box2 {
        low: P2::new(100.0, 0.0),
        high: P2::new(500.0, 300.0),
    };
    let spots = [
        P2::new(200.0, 0.0),
        P2::new(200.0, 150.0),
        P2::new(200.0, 300.0),
        P2::new(200.0, 420.0),
        P2::new(320.0, 280.0),
        P2::new(480.0, 280.0),
    ];
    let bottom = Dim {
        a: P2::new(200.0, 0.0),
        b: P2::new(400.0, 0.0),
        line: P2::new(200.0, -20.0),
        turn: 0.0,
        label: "200".to_owned(),
        value: 200.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    assert_eq!(
        nearest_in(&bottom, &spots, bottom.a, around, P2::new(200.0, 150.0)),
        P2::new(200.0, 0.0)
    );
    let top = Dim {
        line: P2::new(200.0, 330.0),
        ..bottom
    };
    assert_eq!(
        nearest_in(&top, &spots, top.a, around, P2::new(200.0, 150.0)),
        P2::new(200.0, 300.0)
    );
    let right = vertical_dim(P2::new(500.0, 0.0), P2::new(500.0, 280.0), 540.0);
    assert_eq!(
        nearest_in(&right, &spots, right.b, around, P2::new(320.0, 280.0)),
        P2::new(480.0, 280.0)
    );
}
