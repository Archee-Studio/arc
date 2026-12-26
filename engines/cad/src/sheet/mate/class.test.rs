use arc_solid::V3;

use super::{coaxial_covered, coaxial_overlap, prune_covered_rounds};
use crate::marks::Size;
use crate::sheet::mate::{NEAR, PARALLEL};

fn round(y0: f64, y1: f64, d: f64, label: &str) -> Size {
    Size::Round {
        from: V3::new(0.0, y0, 0.0),
        to: V3::new(0.0, y1, 0.0),
        r: d / 2.0,
        label: label.to_owned(),
        value: d,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: String::new(),
        own: true,
    }
}

fn labels(sizes: &[Size]) -> Vec<String> {
    sizes
        .iter()
        .filter_map(|s| match s {
            Size::Round { label, .. } => Some(label.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn adjacent_bore_bearing_and_spigot_collapse_to_combined_fit() {
    let mut sizes = vec![
        round(20.5, 35.5, 140.0, "\u{2300}140 H7"),
        round(41.5, 45.4, 140.0, "\u{2300}140 H7/h7"),
        round(48.58, 50.0, 140.0, "\u{2300}140 h7"),
    ];
    prune_covered_rounds(&mut sizes);
    assert_eq!(labels(&sizes), vec!["\u{2300}140 H7/h7"]);
}

#[test]
fn opposite_end_bearing_keeps_its_own_fit_while_near_end_collapses() {
    let mut sizes = vec![
        round(20.5, 35.5, 170.0, "\u{2300}170 H7"),
        round(41.0, 45.33, 170.0, "\u{2300}170 H7/h7"),
        round(47.33, 49.0, 170.0, "\u{2300}170 h7"),
        round(-264.5, -234.5, 170.0, "\u{2300}170 H7"),
        round(-279.42, -268.7, 170.0, "\u{2300}170 H7/h7"),
        round(-283.0, -281.21, 170.0, "\u{2300}170 h7"),
    ];
    prune_covered_rounds(&mut sizes);
    assert_eq!(
        labels(&sizes),
        vec!["\u{2300}170 H7/h7", "\u{2300}170 H7/h7"]
    );

    let mut single_opposite = vec![
        round(41.0, 45.33, 170.0, "\u{2300}170 H7/h7"),
        round(-264.5, -234.5, 170.0, "\u{2300}170 H7"),
    ];
    prune_covered_rounds(&mut single_opposite);
    assert_eq!(
        labels(&single_opposite),
        vec!["\u{2300}170 H7/h7", "\u{2300}170 H7"]
    );
}

#[test]
fn distinct_diameters_classes_and_unpaired_tolerances_survive() {
    let mut sizes = vec![
        round(41.5, 45.4, 140.0, "\u{2300}140 H7/h7"),
        round(48.0, 50.0, 140.0, "\u{2300}140 g6"),
        round(41.5, 45.4, 170.0, "\u{2300}170 H7"),
        round(41.5, 45.4, 134.0, "\u{2300}134 H7"),
        round(41.5, 45.4, 134.0, "\u{2300}134 h7"),
        Size::Round {
            from: V3::new(315.0, 41.5, 0.0),
            to: V3::new(315.0, 45.4, 0.0),
            r: 70.0,
            label: "\u{2300}140 H7".to_owned(),
            value: 140.0,
            hole: false,
            at: None,
            twins: Vec::new(),
            path: String::new(),
            own: true,
        },
    ];
    prune_covered_rounds(&mut sizes);
    assert_eq!(sizes.len(), 6);
}

#[test]
fn coaxial_covered_allows_mount_gap_without_relaxing_strict_overlap() {
    let a = (V3::new(0.0, 41.5, 0.0), V3::new(0.0, 45.4, 0.0));
    let b = (V3::new(0.0, 20.5, 0.0), V3::new(0.0, 35.5, 0.0));
    assert!(!coaxial_overlap(a, b, (PARALLEL, NEAR)));
    assert!(coaxial_covered(a, b, 70.0));
    let far = (V3::new(0.0, -264.5, 0.0), V3::new(0.0, -234.5, 0.0));
    assert!(!coaxial_covered(a, far, 70.0));
}

#[test]
fn fits_collapses_adjacent_bearing_and_shim_into_spigot_combined_fit() {
    use std::f64::consts::TAU;

    use arc_design::{Node, Quantity, Value};
    use arc_solid::{Body, Leaf, Outline, Pose, Shape, Vertex};

    use crate::marks::Written;
    use crate::sheet::mate::fits;

    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| Outline {
        vertices: vec![
            Vertex {
                x: x0,
                y: y0,
                bulge: 0.0,
            },
            Vertex {
                x: x1,
                y: y0,
                bulge: 0.0,
            },
            Vertex {
                x: x1,
                y: y1,
                bulge: 0.0,
            },
            Vertex {
                x: x0,
                y: y1,
                bulge: 0.0,
            },
        ],
    };
    let turn = |path: &str, x0: f64, x1: f64, r0: f64, r1: f64| {
        Leaf::new(
            path,
            Shape::Turn {
                outline: rect(x0, r0, x1, r1),
                sweep: TAU,
            },
            Pose::default(),
        )
    };
    let qty = |mm: f64, fit: Option<&str>| {
        Value::Number(Quantity {
            fit: fit.map(str::to_owned),
            ..Quantity::length(mm)
        })
    };
    let mk = |of: &str, path: &str, facts: Vec<(&str, Value)>| {
        let mut n = Node::told(of, path.to_owned(), facts);
        n.name = path.rsplit('.').next().unwrap_or(path).to_owned();
        n
    };

    let mut root = mk("g", "g", Vec::new());
    let mut housing = mk("housing", "g.housing", Vec::new());
    let mut bore = mk(
        "cylinder",
        "g.housing.bore",
        vec![("d", qty(140.0, Some("H7")))],
    );
    bore.cut = true;
    housing.nodes.push(bore);

    let mut cover = mk("cover", "g.cover", Vec::new());
    cover.nodes.push(mk(
        "cylinder",
        "g.cover.spigot",
        vec![("d", qty(140.0, Some("h7")))],
    ));

    let mut shim = mk("shim", "g.shim", Vec::new());
    let mut ring = mk(
        "tube",
        "g.shim.ring",
        vec![("d", qty(204.0, None)), ("bore", qty(140.0, None))],
    );
    ring.cut = false;
    shim.nodes.push(ring);

    let mut brg = mk("brg", "g.brg", Vec::new());
    brg.nodes.push(mk(
        "revolve",
        "g.brg.outer",
        vec![(
            "cad",
            Value::Record(vec![("ring".to_owned(), Value::Text("outer".to_owned()))]),
        )],
    ));

    root.nodes.push(housing);
    root.nodes.push(cover);
    root.nodes.push(shim);
    root.nodes.push(brg);

    let bodies = [
        Body {
            path: "g.housing".to_owned(),
            leaves: vec![
                turn("g.housing", 0.0, 360.0, 70.0, 100.0),
                turn("g.housing.bore#0", 0.0, 360.0, 0.0, 70.0).hole(),
            ],
        },
        Body {
            path: "g.cover".to_owned(),
            leaves: vec![turn("g.cover.spigot#0", -2.0, 6.5, 50.0, 70.0)],
        },
        Body {
            path: "g.shim".to_owned(),
            leaves: vec![turn("g.shim.ring#0", -2.0, -0.5, 70.0, 102.0)],
        },
        Body {
            path: "g.brg".to_owned(),
            leaves: vec![turn("g.brg.outer#0", 12.5, 38.5, 58.0, 70.0)],
        },
    ];

    let written = Written::new(&root);
    let (found, owners) = fits(&root, &bodies, None, &written);
    assert_eq!(labels(&found), vec!["\u{2300}140 H7/h7"]);
    let paths = owners
        .iter()
        .find(|(label, _)| label == "\u{2300}140 H7/h7")
        .map(|(_, ps)| ps.as_slice())
        .unwrap_or(&[]);
    assert!(paths.iter().any(|p| p == "g.housing.bore"), "{paths:?}");
    assert!(paths.iter().any(|p| p == "g.cover.spigot"), "{paths:?}");
}
