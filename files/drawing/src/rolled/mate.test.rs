use super::{Axis, Body, Drawn, Lie, bridged, fitted, told};

#[test]
fn a_fit_is_read_only_after_a_size() {
    let read = |text: &str| fitted(text).map(|(size, fit)| format!("{size} {fit}"));
    assert_eq!(read("Ø30 H7/k6").as_deref(), Some("30 H7/k6"));
    assert_eq!(read("62 H7").as_deref(), Some("62 H7"));
    assert_eq!(read("Ø35H7/js6").as_deref(), Some("35 H7/js6"));
    assert_eq!(read("%%c40H7/k6").as_deref(), Some("40 H7/k6"));
    assert_eq!(read("Ø40 H7/k6.").as_deref(), Some("40 H7/k6"));
    assert_eq!(read("M8 x 20"), None);
    assert_eq!(read("6 lỗ"), None);
    assert_eq!(read("380"), None);
    for size in [
        "M20x1.5", "M8x20", "2x45°", "14x9", "20 H7.5", "30 H77", "R5 H7",
    ] {
        assert_eq!(read(size), None, "{size}");
    }
}

fn ring(name: &str, [inner, outer]: [f64; 2], [low, high]: [f64; 2]) -> Body {
    let half = |side: f64| {
        let (a, b) = (inner * side, outer * side);
        [
            [[a, low], [b, low]],
            [[b, low], [b, high]],
            [[b, high], [a, high]],
            [[a, high], [a, low]],
        ]
    };
    Body {
        name: name.to_owned(),
        numbered: true,
        edges: [half(-1.0), half(1.0)].concat(),
        axis: Some(Axis {
            lies: Lie::Upright,
            at: 0.0,
        }),
        home: None,
    }
}

#[test]
fn parts_on_one_axis_say_who_is_around_whom_and_who_rests_on_whom() {
    let bodies = [
        ring("1", [10.0, 20.0], [0.0, 15.0]),
        ring("2", [0.0, 10.0], [-30.0, 40.0]),
        ring("3", [10.0, 14.0], [15.0, 25.0]),
        ring("4", [50.0, 60.0], [0.0, 15.0]),
    ];
    let mut out = String::new();
    told(&mut out, &bodies, &[]);
    let lines: Vec<&str> = out.lines().skip(1).map(str::trim).collect();
    assert_eq!(
        lines,
        [
            "1 is around 2, diameter 20",
            "3 is around 2, diameter 20",
            "1 rests against 3",
        ]
    );
}

#[test]
fn a_hole_joins_two_areas_only_when_lines_run_across_it() {
    let boxed = |x: f64| {
        [
            [[x, 0.0], [x + 10.0, 0.0]],
            [[x + 10.0, 0.0], [x + 10.0, 8.0]],
            [[x + 10.0, 8.0], [x, 8.0]],
            [[x, 8.0], [x, 0.0]],
        ]
    };
    let across = [[[0.0, 0.0], [30.0, 0.0]], [[0.0, 8.0], [30.0, 8.0]]];
    assert!(bridged(&boxed(0.0), &boxed(20.0), &Drawn::of(&across)));
    assert!(!bridged(
        &boxed(0.0),
        &boxed(20.0),
        &Drawn::of(&across[..1])
    ));
    assert!(!bridged(&boxed(0.0), &boxed(20.0), &Drawn::of(&[])));
}

#[test]
fn a_part_in_the_box_of_another_is_inside_only_with_its_lines_all_around() {
    let mut frame = ring("1", [10.0, 30.0], [0.0, 40.0]);
    let mut sleeve = ring("2", [6.0, 10.0], [5.0, 35.0]);
    let mut corner = ring("3", [0.0, 2.0], [0.0, 2.0]);
    corner.axis = None;
    for own in &mut corner.edges {
        for end in own {
            end[0] += 80.0;
        }
    }
    let mut angle = ring("4", [0.0, 1.0], [0.0, 1.0]);
    angle.axis = None;
    angle.edges = vec![[[60.0, 0.0], [60.0, 50.0]], [[60.0, 50.0], [110.0, 50.0]]];
    for own in [&mut frame, &mut sleeve, &mut corner, &mut angle] {
        own.home = Some(1);
    }
    let mut out = String::new();
    told(&mut out, &[frame, sleeve, corner, angle], &[]);
    assert!(out.contains("1 is around 2, diameter 20"), "{out}");
    assert!(!out.contains("3 lies inside"), "{out}");
}
