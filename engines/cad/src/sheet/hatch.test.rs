use super::{Tone, tone};

fn thick(points: &crate::section::Loop) -> f64 {
    let (area, around) = tone::loop_metrics(points);
    2.0 * area.abs() / around.max(1e-9)
}
use crate::flat::P2;

#[test]
fn a_round_part_cut_across_is_hatched_and_a_thin_sheet_is_solid() {
    let disc = vec![(P2::new(3.0, 5.0), 1.0), (P2::new(11.0, 5.0), 1.0)];
    assert!((thick(&disc) - 4.0).abs() < 1e-9);
    let corners = [(0.0, 0.0), (50.0, 0.0), (50.0, 0.4), (0.0, 0.4)];
    let sheet = corners.map(|(x, y)| (P2::new(x, y), 0.0)).to_vec();
    let gap = |points| {
        let tones = Tone::all(vec![(0, vec![points])]);
        let mut gaps = tones
            .into_iter()
            .flat_map(|(tone, loops)| tone.hatches(loops, (1.0, crate::norm::HATCH)))
            .map(|hatch| hatch.gap);
        gaps.next().unwrap()
    };
    assert!(gap(disc) > 0.0);
    assert!(gap(sheet).abs() < 1e-9);
}

#[test]
fn more_picks_orthogonal_section_after_turning_section_to_section_top() {
    use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
        Outline::polygon(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    };
    let y_pose = |x: f64, z: f64| Pose::new(V3::new(x, 0.0, z), V3::Y, V3::Z);
    let x_pose = |y: f64, z: f64| Pose::new(V3::new(0.0, y, z), V3::X, V3::Z);
    let bar = |path: &str, len: f64, r: f64, pose: Pose| Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            path,
            Shape::Turn {
                outline: rect(-len / 2.0, 0.0, len / 2.0, r),
                sweep: std::f64::consts::TAU,
            },
            pose,
        )],
    };
    let sleeve = |path: &str, x0: f64, x1: f64, r0: f64, r1: f64, pose: Pose| Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            path,
            Shape::Turn {
                outline: rect(x0, r0, x1, r1),
                sweep: std::f64::consts::TAU,
            },
            pose,
        )],
    };
    let bodies = [
        bar("asm.mid", 200.0, 15.0, y_pose(-60.0, 0.0)),
        sleeve("asm.mid_a", -70.0, -50.0, 15.0, 25.0, y_pose(-60.0, 0.0)),
        sleeve("asm.mid_b", 50.0, 70.0, 15.0, 25.0, y_pose(-60.0, 0.0)),
        bar("asm.slow", 200.0, 15.0, y_pose(60.0, 0.0)),
        sleeve("asm.slow_a", -70.0, -50.0, 15.0, 25.0, y_pose(60.0, 0.0)),
        sleeve("asm.slow_b", 50.0, 70.0, 15.0, 25.0, y_pose(60.0, 0.0)),
        bar("asm.cross", 240.0, 12.0, x_pose(0.0, 120.0)),
        sleeve("asm.cross_a", -80.0, -60.0, 12.0, 22.0, x_pose(0.0, 120.0)),
        sleeve("asm.cross_b", 60.0, 80.0, 12.0, 22.0, x_pose(0.0, 120.0)),
    ];
    let axles = super::super::axle::axles(&bodies);
    assert_eq!(axles.len(), 3);
    let seats = [
        (V3::new(-60.0, 0.0, 0.0), V3::Y),
        (V3::new(60.0, 0.0, 0.0), V3::Y),
        (V3::new(0.0, 0.0, 120.0), V3::X),
    ];
    let extra = super::more(&["section", "front", "left"], &seats, &axles);
    assert_eq!(extra.as_deref(), Some("section"));
}

#[test]
fn offset_axis_seats_trigger_section_and_distinct_planes() {
    use arc_solid::V3;
    let seats = [
        (V3::new(0.0, 0.0, 0.0), V3::X),
        (V3::new(0.0, 80.0, 120.0), V3::X),
        (V3::new(0.0, 0.0, 120.0), V3::Y),
    ];
    let y_planes = super::offset_planes(&seats, V3::Y);
    assert_eq!(y_planes.len(), 2);
    let z_planes = super::offset_planes(&seats, V3::Z);
    assert_eq!(z_planes.len(), 2);
    let opened = super::opened(&[], vec!["top".to_owned()], &[seats[2]]);
    assert_eq!(opened, vec!["section_top".to_owned()]);
    let extra = super::more(&["section", "front", "left"], &[seats[2]], &[]);
    assert_eq!(extra.as_deref(), Some("section_top"));
}

#[test]
fn keep_extra_blocks_fourth_view_when_explicit_three_with_open_collapses_scale() {
    let load = |cad: &str| {
        let src = format!(
            "arc 0.1.0\n\npart box {{\n  cad = {{ {cad} }}\n  body = block {{ length = 40 mm, width = 40 mm, height = 40 mm }}\n}}\n"
        );
        let lib = arc_design::Library::load("test", &|_| Some(src.clone())).unwrap();
        arc_design::design(&lib, None).unwrap().0.root
    };
    let three_open = load(
        "views = [\"front\", \"section_top\", \"left\"], open = [{ of = \"body\", view = \"section_top\" }]",
    );
    assert!(!super::keep_extra(&three_open, 0.5, 0.25));
    assert!(!super::keep_extra(&three_open, 0.4, 0.25));
    assert!(super::keep_extra(&three_open, 0.5, 0.4));
    assert!(super::keep_extra(&three_open, 0.5, 0.5));
    let three_bad_open = load(
        "views = [\"front\", \"section_top\", \"left\"], open = [{ of = \"missing\", view = \"section_top\" }]",
    );
    assert!(super::keep_extra(&three_bad_open, 0.5, 0.25));
    let three_no_open = load("views = [\"front\", \"section_top\", \"left\"]");
    assert!(super::keep_extra(&three_no_open, 0.5, 0.25));
    let two_open = load(
        "views = [\"front\", \"section_top\"], open = [{ of = \"body\", view = \"section_top\" }]",
    );
    assert!(super::keep_extra(&two_open, 0.5, 0.25));
}

#[test]
fn a_window_that_shows_every_seat_guards_against_a_fourth_view() {
    use arc_solid::V3;
    let load = |src: &str| {
        let lib = arc_design::Library::load("test", &|_| Some(src.to_owned())).unwrap();
        arc_design::design(&lib, None).unwrap().0.root
    };
    let nested_open = load(
        "arc 0.1.0\n\npart inner {\n  cad = { open = [{ of = \"body\", view = \"front\" }] }\n  body = block { length = 40 mm, width = 40 mm, height = 40 mm }\n}\n\npart asm {\n  cad = { views = [\"section\", \"front\", \"left\"] }\n  box = inner {}\n}\n",
    );
    let seats_inside = [(V3::new(10.0, 0.0, 10.0), V3::X)];
    let seats_far = [(V3::new(300.0, 0.0, 300.0), V3::X)];
    let axles = [];
    assert!(super::has_resolved_open(
        &nested_open,
        &["section", "front", "left"]
    ));
    assert!(!super::keep_extra(&nested_open, 0.5, 0.25));
    assert!(!super::suppress_extra_for(
        &nested_open,
        &["section", "front", "left"],
        Some(true),
        &seats_inside,
        &axles
    ));
    assert!(!super::suppress_extra_for(
        &nested_open,
        &["front", "left"],
        None,
        &seats_inside,
        &axles
    ));

    assert!(super::suppress_extra_for(
        &nested_open,
        &["section_top", "front", "left"],
        None,
        &seats_inside,
        &axles
    ));
    assert!(!super::suppress_extra_for(
        &nested_open,
        &["section_top", "front", "left"],
        None,
        &seats_far,
        &axles
    ));

    let broken_open = load(
        "arc 0.1.0\n\npart asm {\n  cad = { views = [\"section_top\", \"front\", \"left\"], open = [{ of = \"missing\", view = \"front\" }] }\n  body = block { length = 40 mm, width = 40 mm, height = 40 mm }\n}\n",
    );
    assert!(!super::suppress_extra_for(
        &broken_open,
        &["section_top", "front", "left"],
        None,
        &seats_inside,
        &axles
    ));

    let root_opt_out = load(
        "arc 0.1.0\n\npart inner {\n  cad = { open = [{ of = \"body\", view = \"front\" }] }\n  body = block { length = 40 mm, width = 40 mm, height = 40 mm }\n}\n\npart asm {\n  cad = { views = [\"section\", \"front\", \"left\"], open = false }\n  box = inner {}\n}\n",
    );
    assert!(!super::has_resolved_open(
        &root_opt_out,
        &["section", "front", "left"]
    ));
    assert!(super::keep_extra(&root_opt_out, 0.5, 0.25));

    let both_front = load(
        "arc 0.1.0\n\npart asm {\n  cad = { views = [\"section_front\", \"front\", \"left\"] }\n}\n",
    );
    assert!(!super::suppress_extra_for(
        &both_front,
        &["section_front", "front", "left"],
        None,
        &seats_inside,
        &axles
    ));
}

proptest::proptest! {
    #[test]
    fn offset_planes_cover_every_parallel_axis_offset(
        offsets in proptest::collection::vec(-500.0_f64..=500.0, 1..=6),
    ) {
        use arc_solid::V3;
        let seats: Vec<(V3, V3)> = offsets
            .iter()
            .map(|&z| (V3::new(0.0, 0.0, z), V3::Y))
            .collect();
        let planes = super::offset_planes(&seats, V3::Z);
        for &z in &offsets {
            proptest::prop_assert!(
                planes.iter().any(|p| (p.at.dot(V3::Z) - z).abs() < super::NEAR),
                "missing plane for offset {z} in {planes:?}"
            );
        }
        for i in 0..planes.len() {
            for j in (i + 1)..planes.len() {
                proptest::prop_assert!(
                    (planes[i].at.dot(V3::Z) - planes[j].at.dot(V3::Z)).abs() >= super::NEAR
                );
            }
        }
    }
}

#[test]
fn a_seat_no_cut_reaches_is_mended_by_the_view_or_window_that_shows_it() {
    use arc_solid::V3;
    let round = |from: V3, to: V3| crate::marks::Size::Round {
        from,
        to,
        r: 20.0,
        label: "\u{2300}40 k6".to_owned(),
        value: 40.0,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: "box.pin.seat".to_owned(),
        own: true,
    };
    let deep = round(V3::new(0.0, -10.0, 0.0), V3::new(0.0, 10.0, 0.0));
    let names = ["front", "section_front", "left"];
    let said = super::mend("box", &names, std::slice::from_ref(&deep), &[]);
    assert_eq!(said, "add the view `section_top` to cad.views");
    let names = ["front", "section", "section_top"];
    let said = super::mend("box", &names, &[deep], &[]);
    assert_eq!(
        said,
        "add { of = \"pin.seat\", view = \"left\" } to cad.open"
    );
    let long = round(V3::new(-10.0, 80.0, 0.0), V3::new(10.0, 80.0, 0.0));
    let said = super::mend("box", &names, &[long], &[]);
    assert_eq!(
        said,
        "add { of = \"pin.seat\", view = \"front\" } to cad.open"
    );
}
