use super::fits;
use crate::marks::{Size, Written};
use arc_design::Value;
use arc_solid::{Body, Pose};

use super::tests::{labels, len, node, turn_leaf};

#[test]
fn parse_fit_label_and_fit_covers_match_only_single_sides_of_combined_fit() {
    use super::class::{FitLabel, fit_covers, parse_fit_label};

    assert_eq!(
        parse_fit_label("\u{2300}140 H7/h7"),
        Some(FitLabel::Combined {
            nominal: "140",
            hole: "H7",
            pin: "h7",
        })
    );
    assert_eq!(
        parse_fit_label("\u{2300}140 H7"),
        Some(FitLabel::Single {
            nominal: "140",
            class: "H7",
        })
    );
    assert_eq!(parse_fit_label("\u{2300}140 M12"), None);
    assert_eq!(parse_fit_label("\u{2300}140"), None);
    assert_eq!(parse_fit_label("\u{2300}140 \u{b1}0.1"), None);
    assert_eq!(parse_fit_label("14 N9/h9"), None);
    assert_eq!(parse_fit_label("\u{2300}140 H7/h7 extra"), None);

    assert!(fit_covers("\u{2300}140 H7/h7", "\u{2300}140 H7"));
    assert!(fit_covers("\u{2300}140 H7/h7", "\u{2300}140 h7"));
    assert!(fit_covers("\u{2300}170 H7/k6", "\u{2300}170 H7"));
    assert!(fit_covers("\u{2300}170 H7/k6", "\u{2300}170 k6"));
    assert!(!fit_covers("\u{2300}140 H7/h7", "\u{2300}140 g6"));
    assert!(!fit_covers("\u{2300}140 H7/h7", "\u{2300}140 h8"));
    assert!(!fit_covers("\u{2300}140 H7/h7", "\u{2300}170 H7"));
    assert!(!fit_covers("\u{2300}140 H7/h7", "\u{2300}140 H7/k6"));
    assert!(!fit_covers("\u{2300}140 H7", "\u{2300}140 h7"));
    assert!(!fit_covers("\u{2300}140 H7/h7", "\u{2300}140"));
}

#[test]
fn prune_covered_rounds_collapses_single_side_tolerances_and_keeps_distinct() {
    use arc_solid::V3;

    let round = |x0: f64, x1: f64, d: f64, label: &str| Size::Round {
        from: V3::new(x0, 0.0, 0.0),
        to: V3::new(x1, 0.0, 0.0),
        r: d / 2.0,
        label: label.to_owned(),
        value: d,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: String::new(),
        own: true,
    };

    let mut sizes = vec![
        round(0.0, 24.0, 140.0, "\u{2300}140 H7"),
        round(0.0, 24.0, 140.0, "\u{2300}140 h7"),
        round(0.0, 24.0, 140.0, "\u{2300}140 H7/h7"),
        round(0.0, 24.0, 170.0, "\u{2300}170 H7"),
        round(0.0, 24.0, 140.0, "\u{2300}140 g6"),
        round(40.0, 70.0, 140.0, "\u{2300}140 H7"),
        round(0.0, 24.0, 134.0, "\u{2300}134 H7"),
        round(0.0, 24.0, 134.0, "\u{2300}134 h7"),
    ];
    super::prune_covered_rounds(&mut sizes);
    assert_eq!(
        labels(&sizes),
        vec![
            "\u{2300}140 H7/h7",
            "\u{2300}170 H7",
            "\u{2300}140 g6",
            "\u{2300}140 H7",
            "\u{2300}134 H7",
            "\u{2300}134 h7",
        ]
    );
}

#[test]
fn mate_fits_collapses_overlapping_single_side_fits_and_merges_owners() {
    let mut root = node("asm", "asm", Vec::new());

    let mut housing = node("housing", "asm.housing", Vec::new());
    let mut bore_a = node(
        "cylinder",
        "asm.housing.bore_a",
        vec![("d", len(140.0, Some("H7")))],
    );
    bore_a.cut = true;
    let mut bore_b = node(
        "cylinder",
        "asm.housing.bore_b",
        vec![("d", len(140.0, Some("H7")))],
    );
    bore_b.cut = true;
    housing.nodes.push(bore_a);
    housing.nodes.push(bore_b);

    let mut cover = node("cover", "asm.cover", Vec::new());
    cover.nodes.push(node(
        "cylinder",
        "asm.cover.spigot",
        vec![("d", len(140.0, Some("h7")))],
    ));

    let mut shim = node("shim", "asm.shim", Vec::new());
    let mut shim_bore = node("cylinder", "asm.shim.bore", vec![("d", len(140.0, None))]);
    shim_bore.cut = true;
    shim.nodes.push(shim_bore);

    let mut roll = node("roll", "asm.roll", Vec::new());
    roll.nodes.push(node(
        "revolve",
        "asm.roll.outer",
        vec![(
            "cad",
            Value::Record(vec![("ring".to_owned(), Value::Text("outer".to_owned()))]),
        )],
    ));

    root.nodes.push(housing);
    root.nodes.push(cover);
    root.nodes.push(shim);
    root.nodes.push(roll);

    let housing_body = Body {
        path: "asm.housing".to_owned(),
        leaves: vec![
            turn_leaf("asm.housing", 0.0, 40.0, 70.0, 100.0, Pose::default()),
            turn_leaf(
                "asm.housing.bore_a#0",
                0.0,
                40.0,
                0.0,
                70.0,
                Pose::default(),
            )
            .hole(),
            turn_leaf(
                "asm.housing.bore_b#0",
                0.0,
                40.0,
                0.0,
                70.0,
                Pose::default(),
            )
            .hole(),
        ],
    };
    let cover_body = Body {
        path: "asm.cover".to_owned(),
        leaves: vec![turn_leaf(
            "asm.cover.spigot#0",
            0.0,
            10.0,
            50.0,
            70.0,
            Pose::default(),
        )],
    };
    let shim_body = Body {
        path: "asm.shim".to_owned(),
        leaves: vec![
            turn_leaf("asm.shim", 0.0, 2.0, 70.0, 95.0, Pose::default()),
            turn_leaf("asm.shim.bore#0", 0.0, 2.0, 0.0, 70.0, Pose::default()).hole(),
        ],
    };
    let roll_body = Body {
        path: "asm.roll".to_owned(),
        leaves: vec![turn_leaf(
            "asm.roll.outer#0",
            10.0,
            34.0,
            58.0,
            70.0,
            Pose::default(),
        )],
    };

    let bodies = [housing_body, cover_body, shim_body, roll_body];
    let written = Written::new(&root);
    let (found, owners) = fits(&root, &bodies, None, &written);
    assert_eq!(labels(&found), vec!["\u{2300}140 H7/h7"]);
    let paths = owners
        .iter()
        .find(|(label, _)| label == "\u{2300}140 H7/h7")
        .map(|(_, paths)| paths.as_slice())
        .unwrap_or(&[]);
    assert!(paths.iter().any(|p| p == "asm.housing.bore_a"), "{paths:?}");
    assert!(paths.iter().any(|p| p == "asm.housing.bore_b"), "{paths:?}");
    assert!(paths.iter().any(|p| p == "asm.cover.spigot"), "{paths:?}");
}
