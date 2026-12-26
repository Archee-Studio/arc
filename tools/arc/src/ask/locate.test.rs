use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::Carry;
use super::Finding;
use super::Mount;
use super::findings;

fn ring(path: &str, from: f64, to: f64, bore: f64, out: f64) -> Leaf {
    let outline = Outline::polygon(&[(from, bore), (to, bore), (to, out), (from, out)]);
    let shape = Shape::Turn {
        outline,
        sweep: TAU,
    };
    Leaf::new(path, shape, Pose::default())
}

fn body(path: &str, leaves: Vec<Leaf>) -> Body {
    Body {
        path: path.to_owned(),
        leaves,
    }
}

fn mount(path: &str, from: f64, to: f64) -> Body {
    let (inner, outer) = (format!("{path}.inner"), format!("{path}.outer"));
    body(
        path,
        vec![
            ring(&inner, from, to, 20.0, 26.0),
            ring(&outer, from, to, 30.0, 40.0),
        ],
    )
}

fn rings(bodies: &[Body], names: &[&'static str]) -> Vec<Mount<'static>> {
    let each = names.iter().filter_map(|name| {
        let body = bodies.iter().position(|body| body.path == *name)?;
        let inner: &'static str = Box::leak(format!("{name}.inner").into_boxed_str());
        let outer: &'static str = Box::leak(format!("{name}.outer").into_boxed_str());
        Some(Mount {
            body,
            inner,
            outer,
            carry: Carry::Both,
        })
    });
    each.collect()
}

fn axle() -> Body {
    body(
        "s",
        vec![
            ring("s.thread", -10.0, 0.0, 0.0, 20.0),
            ring("s.a", 0.0, 20.0, 0.0, 20.0),
            ring("s.shoulder", 20.0, 30.0, 0.0, 25.0),
            ring("s.core", 30.0, 150.0, 0.0, 24.0),
            ring("s.collar", 150.0, 160.0, 0.0, 25.0),
            ring("s.b", 160.0, 180.0, 0.0, 20.0),
            ring("s.groove", 180.0, 182.0, 0.0, 18.0),
            ring("s.end", 182.0, 190.0, 0.0, 20.0),
        ],
    )
}

fn housing() -> Body {
    body(
        "house",
        vec![
            ring("house.a", 0.0, 20.0, 40.0, 60.0),
            ring("house.step", 20.0, 30.0, 35.0, 60.0),
            ring("house.wall", 30.0, 150.0, 45.0, 60.0),
            ring("house.b", 150.0, 190.0, 40.0, 60.0),
        ],
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cover {
    Open,
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shut {
    Open,
    Closed,
}

fn line(cover: Cover, shut: Shut) -> Vec<Body> {
    let mut all = vec![
        axle(),
        housing(),
        mount("a", 0.0, 20.0),
        mount("b", 160.0, 180.0),
        body("nut", vec![ring("nut.body", -8.0, 0.0, 20.0, 28.0)]),
        body("clip", vec![ring("clip.ring", 180.0, 182.0, 18.0, 23.0)]),
        body("end", vec![ring("end.plate", 190.0, 195.0, 25.0, 60.0)]),
    ];
    if cover == Cover::Closed {
        all.push(body(
            "cover",
            vec![ring("cover.plate", -5.0, 0.0, 28.0, 45.0)],
        ));
    }
    if shut == Shut::Closed {
        all.push(body(
            "shut",
            vec![ring("shut.rim", 180.0, 185.0, 25.0, 40.0)],
        ));
    }
    all
}

fn found(bodies: &[Body], names: &[&'static str]) -> Vec<String> {
    let mounts = rings(bodies, names);
    let all = findings(bodies, &mounts, &["s.thread"]);
    all.iter().map(|one| format!("{one:?}")).collect()
}

#[test]
fn fixed_and_floating_shaft_is_held_once_each_way() {
    let bodies = line(Cover::Closed, Shut::Open);
    assert_eq!(found(&bodies, &["a", "b"]), Vec::<String>::new());
}

#[test]
fn a_second_stop_one_way_holds_the_shaft_twice() {
    let bodies = line(Cover::Closed, Shut::Closed);
    let mounts = rings(&bodies, &["a", "b"]);
    let all = findings(&bodies, &mounts, &["s.thread"]);
    let twice = |one: &Finding<'_>| matches!(one, Finding::Twice { toward, by, .. } if toward.x > 0.5 && by == &["a", "b"]);
    assert!(all.iter().any(twice), "{all:?}");
    assert_eq!(all.len(), 1, "{all:?}");
}

#[test]
fn no_stop_one_way_leaves_the_shaft_free() {
    let bodies = line(Cover::Open, Shut::Open);
    let mounts = rings(&bodies, &["a", "b"]);
    let all = findings(&bodies, &mounts, &["s.thread"]);
    let never = |one: &Finding<'_>| matches!(one, Finding::Never { axle: "s", toward, .. } if toward.x < -0.5);
    assert!(all.iter().any(never), "{all:?}");
    assert_eq!(all.len(), 1, "{all:?}");
}

#[test]
fn a_free_inner_ring_creeps() {
    let mut bodies = line(Cover::Closed, Shut::Open);
    bodies.retain(|one| one.path != "clip");
    let mounts = rings(&bodies, &["a", "b"]);
    let all = findings(&bodies, &mounts, &["s.thread"]);
    let creep = |one: &Finding<'_>| matches!(one, Finding::Creep { mount: "b", toward, .. } if toward.x > 0.5);
    assert!(all.iter().any(creep), "{all:?}");
}

#[test]
fn a_stop_that_falls_short_is_named_with_its_gap() {
    let mut bodies = line(Cover::Closed, Shut::Open);
    bodies.retain(|one| one.path != "clip");
    bodies.push(body(
        "ring",
        vec![ring("ring.tube", 180.0, 184.0, 20.0, 28.0)],
    ));
    bodies.push(body(
        "wheel",
        vec![ring("wheel.hub", 186.0, 189.0, 20.0, 30.0)],
    ));
    let mounts = rings(&bodies, &["a", "b"]);
    let all = findings(&bodies, &mounts, &["s.thread"]);
    let short = |one: &Finding<'_>| matches!(one, Finding::Creep { mount: "b", short: Some(short), .. } if short.from == "ring" && short.to == "wheel" && (short.gap - 2.0).abs() < 0.3);
    assert!(all.iter().any(short), "{all:?}");
}

fn hub(seat: f64) -> Vec<Body> {
    vec![
        body(
            "s",
            vec![
                ring("s.thread", -10.0, 0.0, 0.0, 20.0),
                ring("s.seat", 0.0, 70.0 - seat, 0.0, 20.0),
                ring("s.hub", 70.0 - seat, 70.0, 0.0, 22.5),
                ring("s.shoulder", 70.0, 80.0, 0.0, 27.0),
            ],
        ),
        mount("b", 0.0, 20.0),
        body("nut", vec![ring("nut.body", -8.0, 0.0, 20.0, 28.0)]),
        body("sleeve", vec![ring("sleeve.tube", 20.0, 40.0, 20.0, 30.0)]),
        body("wheel", vec![ring("wheel.hub", 40.0, 70.0, 22.5, 45.0)]),
    ]
}

fn seats(bodies: &[Body]) -> Vec<String> {
    let mounts = rings(bodies, &["b"]);
    let all = findings(bodies, &mounts, &["s.thread"]);
    let seat = all.iter().filter(|one| matches!(one, Finding::Seat { .. }));
    seat.map(|one| format!("{one:?}")).collect()
}

#[test]
fn a_seat_as_long_as_its_hub_lets_the_sleeve_press_the_shaft() {
    let bodies = hub(30.0);
    let mounts = rings(&bodies, &["b"]);
    let all = findings(&bodies, &mounts, &["s.thread"]);
    let seat = |one: &Finding<'_>| matches!(one, Finding::Seat { hub: "wheel", by: "sleeve", seat, long } if (seat - 30.0).abs() < 0.5 && (long - 30.0).abs() < 0.5);
    assert!(all.iter().any(seat), "{all:?}");
}

#[test]
fn a_seat_two_mm_shorter_lets_the_sleeve_press_the_hub() {
    assert_eq!(seats(&hub(28.0)), Vec::<String>::new());
}

#[test]
fn the_hub_axis_follows_the_pose() {
    let turn = Pose::new(V3::default(), V3::Z, V3::X);
    let mut bodies = hub(30.0);
    for one in &mut bodies {
        for leaf in &mut one.leaves {
            *leaf = Leaf::new(leaf.path.clone(), leaf.shape.clone(), turn.then(&leaf.pose));
        }
    }
    assert_eq!(seats(&bodies).len(), 1);
}

#[test]
fn tab_washer_radial_clearance_passes_locknut_load_while_cover_does_not() {
    for clearance in [0.25_f64, 0.50_f64] {
        let mut bodies = line(Cover::Closed, Shut::Open);
        bodies.retain(|one| one.path != "nut");
        bodies.push(body(
            "washer",
            vec![ring("washer.ring", -2.0, 0.0, 20.0 + clearance, 27.0)],
        ));
        bodies.push(body("nut", vec![ring("nut.body", -10.0, -2.0, 20.0, 28.0)]));
        assert_eq!(
            found(&bodies, &["a", "b"]),
            Vec::<String>::new(),
            "clearance {clearance} mm must still transmit axial clamp"
        );
    }
    let mut blocked = line(Cover::Closed, Shut::Open);
    blocked.retain(|one| one.path != "nut");
    blocked.push(body(
        "gap_cover",
        vec![ring("gap_cover.ring", -2.0, 0.0, 21.0, 27.0)],
    ));
    blocked.push(body("nut", vec![ring("nut.body", -10.0, -2.0, 20.0, 28.0)]));
    let mounts = rings(&blocked, &["a", "b"]);
    let all = findings(&blocked, &mounts, &["s.thread"]);
    assert!(
        all.iter()
            .any(|one| matches!(one, Finding::Never { toward, .. } if toward.x > 0.5)),
        "stationary 1.0 mm clearance ring must not act as turning clamp: {all:?}"
    );
}

#[test]
fn collar_and_neck_between_hub_and_bearing_do_not_trigger_seat_finding() {
    let bodies = vec![
        body(
            "s",
            vec![
                ring("s.seat", 0.0, 42.0, 0.0, 20.0),
                ring("s.wheel", 42.0, 120.0, 0.0, 22.5),
                ring("s.collar", 120.0, 128.0, 0.0, 27.5),
                ring("s.neck", 128.0, 137.0, 0.0, 24.0),
                ring("s.far", 137.0, 155.0, 0.0, 20.0),
            ],
        ),
        mount("near", 0.0, 20.0),
        mount("far", 137.0, 155.0),
        body("sleeve", vec![ring("sleeve.tube", 20.0, 40.0, 20.0, 28.0)]),
        body("wheel", vec![ring("wheel.hub", 40.0, 120.0, 22.5, 50.0)]),
    ];
    let mounts = rings(&bodies, &["near", "far"]);
    let all = findings(&bodies, &mounts, &[]);
    let seat_hits: Vec<_> = all
        .iter()
        .filter(|one| matches!(one, Finding::Seat { .. }))
        .collect();
    assert!(seat_hits.is_empty(), "false positive Seat: {seat_hits:?}");
}

#[test]
fn splined_shaft_hub_stays_turning_across_standard_tooth_counts() {
    for teeth in [6_u32, 8, 10, 12] {
        let mut leaves = vec![
            ring("s.thread", -10.0, 0.0, 0.0, 20.0),
            ring("s.a", 0.0, 22.0, 0.0, 20.0),
            ring("s.seat", 22.0, 80.0, 0.0, 25.0),
            ring("s.collar", 80.0, 95.0, 0.0, 30.0),
            ring("s.b", 95.0, 115.0, 0.0, 20.0),
            ring("s.groove", 115.0, 117.0, 0.0, 18.0),
            ring("s.end", 117.0, 125.0, 0.0, 20.0),
        ];
        for i in 0..teeth {
            let angle = TAU * f64::from(i) / f64::from(teeth);
            let (sin, cos) = angle.sin_cos();
            let groove = Shape::Extrude {
                outline: Outline::polygon(&[(-1.5, 22.0), (1.5, 22.0), (1.5, 26.0), (-1.5, 26.0)]),
                length: 58.0,
            };
            let pose = Pose::new(V3::new(22.0, 0.0, 0.0), V3::X, V3::new(0.0, cos, sin));
            let mut cut = Leaf::new(format!("s.spline.{i}"), groove, pose);
            cut.cut = true;
            leaves.push(cut);
        }
        let bodies = vec![
            body("s", leaves),
            body(
                "house",
                vec![
                    ring("house.a", 0.0, 20.0, 40.0, 60.0),
                    ring("house.b", 95.0, 115.0, 40.0, 60.0),
                ],
            ),
            mount("a", 0.0, 20.0),
            mount("b", 95.0, 115.0),
            body("cover_a", vec![ring("cover_a.rim", -5.0, 0.0, 28.0, 45.0)]),
            body(
                "cover_b",
                vec![ring("cover_b.rim", 115.0, 120.0, 28.0, 45.0)],
            ),
            body("hub", vec![ring("hub.body", 20.0, 80.0, 25.0, 42.0)]),
        ];
        let mounts = rings(&bodies, &["a", "b"]);
        let all = findings(&bodies, &mounts, &["s.thread"]);
        assert!(
            all.is_empty(),
            "splined shaft ({teeth} teeth) must hold cleanly: {all:?}"
        );
    }
}

fn turn_axial_centroid(body: &Body, prefix: &str) -> f64 {
    let leaf = body
        .leaves
        .iter()
        .find(|leaf| leaf.path == prefix && !leaf.cut && !leaf.fill)
        .unwrap();
    let Shape::Turn { outline, .. } = &leaf.shape else {
        panic!("expected revolved ring for {prefix}");
    };
    let verts = &outline.vertices;
    let mut area2 = 0.0;
    let mut cx_acc = 0.0;
    for i in 0..verts.len() {
        let a = &verts[i];
        let b = &verts[(i + 1) % verts.len()];
        let cross = a.x * b.y - b.x * a.y;
        area2 += cross;
        cx_acc += (a.x + b.x) * cross;
    }
    cx_acc / (3.0 * area2)
}

#[test]
fn stdlib_bearing_carries_matches_revolved_ring_shoulders() {
    use arc_design::{Library, bodies as build_bodies, design};

    let cases = [
        (
            "bearing",
            "angular_bearing { size = \"7216 AC\" }",
            Carry::End,
        ),
        (
            "bearing",
            "angular_bearing { size = \"7022 AC\" }",
            Carry::End,
        ),
        (
            "bearing",
            "angular_bearing { size = \"7305 AC\" }",
            Carry::End,
        ),
        ("roller", "taper_bearing { size = \"30307\" }", Carry::End),
        ("roller", "taper_bearing { size = \"30210\" }", Carry::End),
        (
            "roller",
            "cylinder_bearing { size = \"NU207\" }",
            Carry::None,
        ),
        (
            "roller",
            "spherical_bearing { size = \"22210\" }",
            Carry::Both,
        ),
    ];
    for (module, expr, expected) in cases {
        let source = format!("arc 0.1.0\n\nuse std/{module}\n\npart rig {{\n  b = {expr}\n}}\n");
        let library = Library::load("rig.arcl", &|_| Some(source.clone())).unwrap();
        let (built, _) = design(&library, None).unwrap();
        let placed = build_bodies(&built.root).unwrap();
        let found = super::mounts(&built, &placed);
        assert_eq!(found.len(), 1, "{expr}: {found:?}");
        let mount = found[0];
        assert_eq!(mount.carry, expected, "{expr}");
        let body = &placed[mount.body];
        let inner_cx = turn_axial_centroid(body, mount.inner);
        let outer_cx = turn_axial_centroid(body, mount.outer);
        let delta = outer_cx - inner_cx;
        match mount.carry {
            Carry::End => assert!(
                delta > 0.5,
                "{expr}: outer_cx={outer_cx}, inner_cx={inner_cx}"
            ),
            Carry::Start => assert!(
                delta < -0.5,
                "{expr}: outer_cx={outer_cx}, inner_cx={inner_cx}"
            ),
            Carry::Both | Carry::None => assert!(delta.abs() < 0.05, "{expr}: delta={delta}"),
        }
    }
}
