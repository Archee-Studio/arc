use super::{hand_out, seated, whole};
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::marks::{Base, Size, Written};
use crate::sheet::View;
use crate::sight::Plane;
use arc_solid::{Box3, V3};

fn blank_view(name: &str, camera_name: &str, at: Option<f64>) -> View {
    View {
        name: name.to_owned(),
        camera: Camera::named(camera_name).unwrap_or_else(|| Camera {
            right: V3::X,
            up: V3::Z,
            toward: V3::new(0.0, -1.0, 0.0),
        }),
        strokes: Vec::new(),
        shades: Vec::new(),
        cut: Vec::new(),
        centers: Vec::new(),
        sizes: Vec::new(),
        title: None,
        cell: (0, 0),
        planes: Vec::new(),
        at,
        scale: None,
        fold: None,
        tips: Vec::new(),
        traces: Vec::new(),
        axes: Vec::new(),
        faced: Vec::new(),
        owners: Vec::new(),
        marks: Vec::new(),
        sketch: None,
        note: None,
    }
}

#[test]
fn keyway_span_fit_seats_on_visible_view_and_prefers_crossing_section() {
    let fit = Size::Span {
        a: V3::new(10.0, -7.0, 20.0),
        b: V3::new(10.0, 7.0, 20.0),
        around: Box3 {
            low: V3::new(0.0, -7.0, 15.0),
            high: V3::new(25.0, 7.0, 25.0),
        },
        label: "14 N9/h9".to_owned(),
        value: 14.0,
        cut: true,
        base: Base::default(),
    };
    let mut views = vec![
        blank_view("iso", "iso", None),
        blank_view("front", "front", None),
        blank_view("right", "right", None),
    ];
    let lost = seated(&mut views, vec![fit.clone()], 0.0);
    assert!(lost.is_empty());
    assert!(views[0].sizes.is_empty());
    assert!(views[1].sizes.is_empty());
    assert_eq!(views[2].sizes.len(), 1);

    let mut with_cut = vec![
        blank_view("right", "right", None),
        blank_view("section A-A", "right", Some(12.0)),
    ];
    let lost = seated(&mut with_cut, vec![fit], 0.0);
    assert!(lost.is_empty());
    assert!(with_cut[0].sizes.is_empty());
    assert_eq!(with_cut[1].sizes.len(), 1);
}

#[test]
fn round_fit_seats_on_clear_broken_out_or_intersecting_section_and_refuses_cleared_side() {
    use crate::flat::P2;
    use crate::sheet::hatch::Tone;
    use crate::sight::Plane;

    let seat = Size::Round {
        from: V3::new(-20.0, 10.0, 0.0),
        to: V3::new(20.0, 10.0, 0.0),
        r: 25.0,
        label: "\u{2300}50 k6".to_owned(),
        value: 50.0,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: "asm.pin".to_owned(),
        own: true,
    };
    let dummy_cut = Tone::all(vec![(
        0,
        vec![vec![
            (P2::new(-30.0, -30.0), 0.0),
            (P2::new(30.0, -30.0), 0.0),
            (P2::new(30.0, 30.0), 0.0),
            (P2::new(-30.0, 30.0), 0.0),
        ]],
    )]);

    let mut broken = blank_view("front", "front", None);
    broken.cut = dummy_cut.clone();
    broken.planes = vec![(
        Plane {
            at: V3::new(0.0, 0.0, 0.0),
            toward: broken.camera.toward,
        },
        Some(Box3 {
            low: V3::new(-25.0, -20.0, -30.0),
            high: V3::new(25.0, 40.0, 30.0),
        }),
    )];
    let mut views = vec![broken];
    assert!(seated(&mut views, vec![seat.clone()], 0.0).is_empty());
    assert_eq!(views[0].sizes.len(), 1);

    let mut cleared = blank_view("section_front", "front", None);
    cleared.cut = dummy_cut;
    cleared.planes = vec![(
        Plane {
            at: V3::new(0.0, -100.0, 0.0),
            toward: cleared.camera.toward,
        },
        None,
    )];
    let mut views = vec![cleared];
    assert_eq!(seated(&mut views, vec![seat], 0.0).len(), 1);
    assert!(views[0].sizes.is_empty());
}

#[test]
fn a_size_of_what_the_cut_took_away_is_not_put_on_that_view() {
    let reach = Box3 {
        low: V3::new(-50.0, -20.0, -30.0),
        high: V3::new(100.0, 20.0, 60.0),
    };
    let span = |from: f64, to: f64| Size::Span {
        a: V3::new(from, 0.0, 40.0),
        b: V3::new(to, 0.0, 40.0),
        around: reach,
        label: format!("{}", to - from),
        value: to - from,
        cut: false,
        base: Base::default(),
    };
    let views = |left: f64| {
        let mut view = blank_view("section_top", "top", None);
        let line = Path2::Line(P2::new(left, -20.0), P2::new(100.0, 20.0));
        view.strokes = vec![Stroke {
            ink: Ink::Outline,
            path: line,
        }];
        view.planes = vec![(
            Plane {
                at: V3::default(),
                toward: V3::Z,
            },
            None,
        )];
        vec![view]
    };
    let written = Written::default();
    let mut cut = views(0.0);
    let (lost, _) = hand_out(
        &mut cut,
        vec![span(-50.0, -10.0), span(0.0, 100.0)],
        &reach,
        None,
    );
    assert_eq!((cut[0].sizes.len(), lost.len()), (1, 1), "{lost:?}");
    let known = cut[0].sizes.len();
    let lost = whole(&mut cut, &reach, &written);
    let along = |size: &&Size| matches!(size, Size::Span { value, .. } if *value > 140.0);
    assert_eq!(
        cut[0].sizes.iter().filter(along).count(),
        0,
        "{known} {lost:?}"
    );
    for left in [-50.0, -49.6] {
        let mut full = views(left);
        whole(&mut full, &reach, &written);
        assert_eq!(full[0].sizes.iter().filter(along).count(), 1, "{left}");
        let mut given = views(left);
        hand_out(&mut given, vec![span(-50.0, 100.0)], &reach, None);
        assert_eq!(given[0].sizes.len(), 1, "{left}");
    }
}

#[test]
fn a_size_of_a_thing_above_the_cut_is_not_put_across_what_lies_under_it() {
    let reach = Box3 {
        low: V3::new(-50.0, -20.0, -30.0),
        high: V3::new(100.0, 20.0, 60.0),
    };
    let opening = |low: f64, high: f64| Size::Span {
        a: V3::new(0.0, 0.0, (low + high) / 2.0),
        b: V3::new(60.0, 0.0, (low + high) / 2.0),
        around: Box3 {
            low: V3::new(0.0, -10.0, low),
            high: V3::new(60.0, 10.0, high),
        },
        label: "60".to_owned(),
        value: 60.0,
        cut: true,
        base: Base::default(),
    };
    let given = |low: f64, high: f64, around: Option<Box3>| {
        let mut view = blank_view("section_top", "top", None);
        let line = Path2::Line(P2::new(-50.0, -20.0), P2::new(100.0, 20.0));
        view.strokes = vec![Stroke {
            ink: Ink::Outline,
            path: line,
        }];
        view.planes = vec![(
            Plane {
                at: V3::default(),
                toward: V3::Z,
            },
            around,
        )];
        let mut views = vec![view];
        hand_out(&mut views, vec![opening(low, high)], &reach, None);
        views[0].sizes.len()
    };
    assert_eq!(given(40.0, 50.0, None), 0);
    assert_eq!(given(-20.0, 50.0, None), 1);
    assert_eq!(given(-20.0, -10.0, None), 1);
    assert_eq!(given(40.0, 50.0, Some(reach)), 1);
}
