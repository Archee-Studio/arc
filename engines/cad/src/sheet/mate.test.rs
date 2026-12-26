use std::f64::consts::TAU;

use arc_design::{Node, Quantity, Value};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, Vertex};

use super::fits;
use crate::marks::{Size, Written};

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Outline {
    Outline {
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
    }
}

pub(super) fn len(mm: f64, fit: Option<&str>) -> Value {
    Value::Number(Quantity {
        fit: fit.map(str::to_owned),
        ..Quantity::length(mm)
    })
}

pub(super) fn turn_leaf(path: &str, x0: f64, x1: f64, r0: f64, r1: f64, pose: Pose) -> Leaf {
    Leaf::new(
        path,
        Shape::Turn {
            outline: rect(x0, r0, x1, r1),
            sweep: TAU,
        },
        pose,
    )
}

fn extrude_leaf(path: &str, length: f64, u0: f64, v0: f64, u1: f64, v1: f64, pose: Pose) -> Leaf {
    Leaf::new(
        path,
        Shape::Extrude {
            outline: rect(u0, v0, u1, v1),
            length,
        },
        pose,
    )
}

pub(super) fn labels(sizes: &[Size]) -> Vec<String> {
    sizes
        .iter()
        .map(|size| match size {
            Size::Round { label, .. } | Size::Span { label, .. } => label.clone(),
            Size::Angle { label, .. } | Size::Note { label, .. } => label.clone(),
        })
        .collect()
}

pub(super) fn node(of: &str, path: &str, facts: Vec<(&str, Value)>) -> Node {
    let mut made = Node::told(of, path.to_owned(), facts);
    made.name = path.rsplit('.').next().unwrap_or(path).to_owned();
    made
}

#[test]
fn hydraulic_pump_coupling_propagates_all_distinct_iso_fits() {
    let mut root = node("pump_coupling", "pump_coupling", Vec::new());

    let mut housing = node("housing", "pump_coupling.housing", Vec::new());
    housing.nodes.push(node(
        "cylinder",
        "pump_coupling.housing.step_a",
        vec![("d", len(110.0, Some("H7/h7")))],
    ));
    housing.nodes.push(node(
        "cylinder",
        "pump_coupling.housing.step_b",
        vec![("d", len(110.0, Some("H7/h7")))],
    ));
    housing.nodes.push(node(
        "cylinder",
        "pump_coupling.housing.pilot",
        vec![("d", len(140.0, Some("H7")))],
    ));

    let mut shaft = node("shaft", "pump_coupling.shaft", Vec::new());
    shaft.nodes.push(node(
        "cylinder",
        "pump_coupling.shaft.seat_near",
        vec![("d", len(45.0, Some("k6")))],
    ));
    shaft.nodes.push(node(
        "cylinder",
        "pump_coupling.shaft.seat_far",
        vec![("d", len(45.0, Some("k6")))],
    ));
    let mut keyway = node(
        "extrude",
        "pump_coupling.shaft.slot",
        vec![("b", len(14.0, Some("N9")))],
    );
    keyway.cut = true;
    shaft.nodes.push(keyway);

    let mut hub = node("hub", "pump_coupling.hub", Vec::new());
    hub.nodes.push(node(
        "tube",
        "pump_coupling.hub.collar",
        vec![("d", len(82.0, None)), ("bore", len(45.0, Some("H7")))],
    ));

    let mut key_node = node(
        "key",
        "pump_coupling.drive_key",
        vec![("width", len(14.0, Some("h9")))],
    );
    key_node.nodes.push(node(
        "extrude",
        "pump_coupling.drive_key.body",
        vec![("width", len(14.0, Some("h9")))],
    ));

    root.nodes.push(housing);
    root.nodes.push(shaft);
    root.nodes.push(hub);
    root.nodes.push(key_node);

    let housing_body = Body {
        path: "pump_coupling.housing".to_owned(),
        leaves: vec![
            turn_leaf(
                "pump_coupling.housing",
                0.0,
                120.0,
                55.0,
                90.0,
                Pose::default(),
            ),
            turn_leaf(
                "pump_coupling.housing.step_a#0",
                0.0,
                24.0,
                0.0,
                55.0,
                Pose::default(),
            )
            .hole(),
            turn_leaf(
                "pump_coupling.housing.step_b#0",
                80.0,
                104.0,
                0.0,
                55.0,
                Pose::default(),
            )
            .hole(),
            turn_leaf(
                "pump_coupling.housing.pilot#0",
                104.0,
                120.0,
                0.0,
                70.0,
                Pose::default(),
            )
            .hole(),
        ],
    };
    let shaft_body = Body {
        path: "pump_coupling.shaft".to_owned(),
        leaves: vec![
            turn_leaf(
                "pump_coupling.shaft.seat_near#0",
                0.0,
                30.0,
                0.0,
                22.5,
                Pose::default(),
            ),
            turn_leaf(
                "pump_coupling.shaft.seat_far#0",
                80.0,
                110.0,
                0.0,
                22.5,
                Pose::default(),
            ),
            extrude_leaf(
                "pump_coupling.shaft.slot#0",
                26.0,
                -7.0,
                17.0,
                7.0,
                22.5,
                Pose::default(),
            )
            .hole(),
        ],
    };
    let hub_body = Body {
        path: "pump_coupling.hub".to_owned(),
        leaves: vec![turn_leaf(
            "pump_coupling.hub.collar#0",
            0.0,
            30.0,
            22.5,
            41.0,
            Pose::default(),
        )],
    };
    let key_body = Body {
        path: "pump_coupling.drive_key".to_owned(),
        leaves: vec![extrude_leaf(
            "pump_coupling.drive_key.body#0",
            26.0,
            -7.0,
            17.0,
            7.0,
            26.0,
            Pose::default(),
        )],
    };

    let bodies = [housing_body, shaft_body, hub_body, key_body];
    let written = Written::new(&root);
    let (found, _owners) = fits(&root, &bodies, None, &written);
    let got = labels(&found);

    assert_eq!(
        got.iter()
            .filter(|l| l.as_str() == "\u{2300}110 H7/h7")
            .count(),
        2,
        "{got:?}"
    );
    assert_eq!(
        got.iter()
            .filter(|l| l.as_str() == "\u{2300}140 H7")
            .count(),
        1,
        "{got:?}"
    );
    assert_eq!(
        got.iter()
            .filter(|l| l.as_str() == "\u{2300}45 H7/k6")
            .count(),
        1,
        "{got:?}"
    );
    assert_eq!(
        got.iter().filter(|l| l.as_str() == "14 N9/h9").count(),
        1,
        "{got:?}"
    );
}

#[test]
fn housing_bore_inherits_h7_from_mating_bearing_outer_ring() {
    let mut root = node("mount", "mount", Vec::new());

    let mut housing = node("housing", "mount.housing", Vec::new());
    let mut bore = node(
        "cylinder",
        "mount.housing.bore",
        vec![("d", len(62.0, None))],
    );
    bore.cut = true;
    housing.nodes.push(bore);

    let mut bearing = node("bearing", "mount.bearing", Vec::new());
    let outer = node(
        "revolve",
        "mount.bearing.outer",
        vec![(
            "cad",
            Value::Record(vec![("ring".to_owned(), Value::Text("outer".to_owned()))]),
        )],
    );
    bearing.nodes.push(outer);
    root.nodes.push(housing);
    root.nodes.push(bearing);

    let housing_body = Body {
        path: "mount.housing".to_owned(),
        leaves: vec![
            turn_leaf("mount.housing", 0.0, 20.0, 31.0, 50.0, Pose::default()),
            turn_leaf(
                "mount.housing.bore#0",
                0.0,
                20.0,
                0.0,
                31.0,
                Pose::default(),
            )
            .hole(),
        ],
    };
    let bearing_body = Body {
        path: "mount.bearing".to_owned(),
        leaves: vec![turn_leaf(
            "mount.bearing.outer#0",
            0.0,
            16.0,
            25.0,
            31.0,
            Pose::default(),
        )],
    };

    let bodies = [housing_body, bearing_body];
    let written = Written::new(&root);
    let (found, _owners) = fits(&root, &bodies, None, &written);
    assert_eq!(labels(&found), vec!["\u{2300}62 H7"]);
}

#[test]
fn coaxial_same_seat_is_deduplicated_but_distinct_sites_are_kept() {
    let mut root = node("pair", "pair", Vec::new());
    let mut housing = node("housing", "pair.housing", Vec::new());
    housing.nodes.push(node(
        "cylinder",
        "pair.housing.bore_a",
        vec![("d", len(30.0, Some("H7")))],
    ));
    housing.nodes.push(node(
        "cylinder",
        "pair.housing.bore_b",
        vec![("d", len(30.0, Some("H7")))],
    ));
    housing.nodes.push(node(
        "cylinder",
        "pair.housing.bore_dup",
        vec![("d", len(30.0, Some("H7")))],
    ));
    root.nodes.push(housing);
    root.nodes.push(node("dummy", "pair.dummy", Vec::new()));

    let housing_body = Body {
        path: "pair.housing".to_owned(),
        leaves: vec![
            turn_leaf("pair.housing", 0.0, 80.0, 15.0, 30.0, Pose::default()),
            turn_leaf(
                "pair.housing.bore_a#0",
                0.0,
                20.0,
                0.0,
                15.0,
                Pose::default(),
            )
            .hole(),
            turn_leaf(
                "pair.housing.bore_dup#0",
                0.0,
                20.0,
                0.0,
                15.0,
                Pose::default(),
            )
            .hole(),
            turn_leaf(
                "pair.housing.bore_b#0",
                60.0,
                80.0,
                0.0,
                15.0,
                Pose::default(),
            )
            .hole(),
        ],
    };
    let dummy_body = Body {
        path: "pair.dummy".to_owned(),
        leaves: Vec::new(),
    };

    let bodies = [housing_body, dummy_body];
    let written = Written::new(&root);
    let (found, owners) = fits(&root, &bodies, None, &written);
    assert_eq!(labels(&found), vec!["\u{2300}30 H7", "\u{2300}30 H7"]);
    assert_eq!(owners.len(), 1);
    assert_eq!(owners.first().map(|(_, p)| p.len()), Some(3));
}

#[test]
fn journal_emits_k6_when_seated_inside_inner_ring() {
    let mut root = node("mount", "mount", Vec::new());

    let mut journal = node("journal", "mount.journal", Vec::new());
    journal.nodes.push(node(
        "cylinder",
        "mount.journal.seat",
        vec![("d", len(40.0, Some("k6")))],
    ));

    let mut roll = node("roll", "mount.roll", Vec::new());
    roll.nodes.push(node(
        "revolve",
        "mount.roll.inner",
        vec![(
            "cad",
            Value::Record(vec![("ring".to_owned(), Value::Text("inner".to_owned()))]),
        )],
    ));

    root.nodes.push(journal);
    root.nodes.push(roll);

    let journal_body = Body {
        path: "mount.journal".to_owned(),
        leaves: vec![turn_leaf(
            "mount.journal.seat#0",
            0.0,
            24.0,
            0.0,
            20.0,
            Pose::default(),
        )],
    };
    let roll_body = Body {
        path: "mount.roll".to_owned(),
        leaves: vec![turn_leaf(
            "mount.roll.inner#0",
            2.0,
            20.0,
            20.0,
            28.0,
            Pose::default(),
        )],
    };

    let bodies = [journal_body, roll_body];
    let written = Written::new(&root);
    let (found, _owners) = fits(&root, &bodies, None, &written);
    assert_eq!(labels(&found), vec!["\u{2300}40 k6"]);
}

#[test]
fn shared_long_bore_emits_spigot_and_disjoint_outer_ring_fits() {
    let mut root = node("case", "case", Vec::new());

    let mut shell = node("shell", "case.shell", Vec::new());
    let mut bore = node(
        "cylinder",
        "case.shell.bore",
        vec![("d", len(110.0, Some("H7")))],
    );
    bore.cut = true;
    shell.nodes.push(bore);

    let mut cover = node("cover", "case.cover", Vec::new());
    cover.nodes.push(node(
        "cylinder",
        "case.cover.spigot",
        vec![("d", len(110.0, Some("h7")))],
    ));

    let mut roll = node("roll", "case.roll", Vec::new());
    roll.nodes.push(node(
        "revolve",
        "case.roll.outer",
        vec![(
            "cad",
            Value::Record(vec![("ring".to_owned(), Value::Text("outer".to_owned()))]),
        )],
    ));

    root.nodes.push(shell);
    root.nodes.push(cover);
    root.nodes.push(roll);

    let shell_body = Body {
        path: "case.shell".to_owned(),
        leaves: vec![
            turn_leaf("case.shell", 0.0, 360.0, 55.0, 80.0, Pose::default()),
            turn_leaf("case.shell.bore#0", 0.0, 360.0, 0.0, 55.0, Pose::default()).hole(),
        ],
    };
    let cover_body = Body {
        path: "case.cover".to_owned(),
        leaves: vec![turn_leaf(
            "case.cover.spigot#0",
            0.0,
            12.0,
            40.0,
            55.0,
            Pose::default(),
        )],
    };
    let roll_body = Body {
        path: "case.roll".to_owned(),
        leaves: vec![turn_leaf(
            "case.roll.outer#0",
            40.0,
            70.0,
            46.0,
            55.0,
            Pose::default(),
        )],
    };

    let bodies = [shell_body, cover_body, roll_body];
    let written = Written::new(&root);
    let (found, _owners) = fits(&root, &bodies, None, &written);
    let got = labels(&found);
    assert_eq!(got, vec!["\u{2300}110 H7/h7", "\u{2300}110 H7"]);
}

#[test]
fn shared_long_bore_deduplicates_overlapping_outer_ring_with_spigot() {
    let mut root = node("case", "case", Vec::new());

    let mut shell = node("shell", "case.shell", Vec::new());
    let mut bore = node(
        "cylinder",
        "case.shell.bore",
        vec![("d", len(110.0, Some("H7")))],
    );
    bore.cut = true;
    shell.nodes.push(bore);

    let mut cover = node("cover", "case.cover", Vec::new());
    cover.nodes.push(node(
        "cylinder",
        "case.cover.spigot",
        vec![("d", len(110.0, Some("h7")))],
    ));

    let mut roll = node("roll", "case.roll", Vec::new());
    roll.nodes.push(node(
        "revolve",
        "case.roll.outer",
        vec![(
            "cad",
            Value::Record(vec![("ring".to_owned(), Value::Text("outer".to_owned()))]),
        )],
    ));

    root.nodes.push(shell);
    root.nodes.push(cover);
    root.nodes.push(roll);

    let shell_body = Body {
        path: "case.shell".to_owned(),
        leaves: vec![
            turn_leaf("case.shell", 0.0, 120.0, 55.0, 80.0, Pose::default()),
            turn_leaf("case.shell.bore#0", 0.0, 120.0, 0.0, 55.0, Pose::default()).hole(),
        ],
    };
    let cover_body = Body {
        path: "case.cover".to_owned(),
        leaves: vec![turn_leaf(
            "case.cover.spigot#0",
            0.0,
            24.0,
            40.0,
            55.0,
            Pose::default(),
        )],
    };
    let roll_body = Body {
        path: "case.roll".to_owned(),
        leaves: vec![turn_leaf(
            "case.roll.outer#0",
            0.0,
            24.0,
            46.0,
            55.0,
            Pose::default(),
        )],
    };

    let bodies = [shell_body, cover_body, roll_body];
    let written = Written::new(&root);
    let (found, _owners) = fits(&root, &bodies, None, &written);
    let got = labels(&found);
    assert_eq!(got, vec!["\u{2300}110 H7/h7"]);
}
