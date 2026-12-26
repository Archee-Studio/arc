use super::{ROLE_AXIS, ROLE_MADE, ROLE_THIN, plan};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::outfile::build;
use crate::paper::{Dim, Item, Sheet};
use acadrust::objects::{AssociativeData, ObjectType};
use acadrust::{EntityType, Handle};

fn seg(a: (f64, f64), b: (f64, f64), ink: Ink) -> Item {
    Item::Stroke(Stroke {
        path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        ink,
    })
}

fn dim(a: (f64, f64), b: (f64, f64), y: f64, label: &str, value: f64) -> Item {
    Item::Dim(Dim {
        a: P2::new(a.0, a.1),
        b: P2::new(b.0, b.1),
        line: P2::new(a.0, y),
        turn: 0.0,
        label: label.to_owned(),
        value,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    })
}

fn linked(doc: &acadrust::CadDocument, target: Handle) -> bool {
    doc.objects.values().any(|obj| match obj {
        ObjectType::Associative(assoc) => match &assoc.data {
            AssociativeData::DimensionAssociation(link) => {
                link.associativity == 3
                    && link
                        .references
                        .iter()
                        .flatten()
                        .all(|reference| reference.xrefs == [target])
            }
            _ => false,
        },
        _ => false,
    })
}

#[test]
fn dedup_keeps_top_layer_and_preserves_dimassoc() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items = vec![
        seg((20.0, 0.0), (0.0, 0.0), Ink::Center),
        seg((0.0, 0.0), (20.0, 0.0), Ink::Hidden),
        seg((20.0 + 1e-9, -1e-9), (0.0, 1e-9), Ink::Outline),
        seg((0.0, 0.0), (20.0, 0.0), Ink::Thin),
        seg((0.0, 10.0), (20.0, 10.0), Ink::Center),
        seg((20.0, 10.0), (0.0, 10.0), Ink::Thin),
        dim((0.0, 0.0), (20.0, 0.0), -5.0, "20", 20.0),
        dim((5.0, 10.0), (15.0, 10.0), 15.0, "10", 10.0),
    ];
    let doc = build(&sheet).unwrap();
    let lines: Vec<_> = doc
        .model_space_entities()
        .filter(|entity| matches!(entity, EntityType::Line(_)))
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].common().layer, "OUTLINE");
    assert_eq!(lines[1].common().layer, "THIN");
    assert!(linked(&doc, lines[0].common().handle));
    assert!(linked(&doc, lines[1].common().handle));
}

#[test]
fn plan_merges_roles_and_skips_degenerate_or_non_line_paths() {
    let items = vec![
        seg((0.0, 0.0), (10.0, 0.0), Ink::Center),
        seg((10.0, 0.0), (0.0, 0.0), Ink::Thin),
        seg((0.0, 2.0), (10.0, 2.0), Ink::Outline),
        seg((10.0, 2.0), (0.0, 2.0), Ink::Frame),
        seg((3.0, 3.0), (3.0, 3.0), Ink::Outline),
        seg((3.0, 3.0), (3.0, 3.0), Ink::Outline),
        seg((f64::NAN, 0.0), (1.0, 0.0), Ink::Outline),
        seg((f64::INFINITY, 0.0), (1.0, 0.0), Ink::Outline),
        Item::Stroke(Stroke {
            path: Path2::Arc {
                center: P2::new(0.0, 0.0),
                radius: 5.0,
                from: 0.0,
                sweep: 1.0,
            },
            ink: Ink::Outline,
        }),
    ];
    assert_eq!(
        plan(&items, 1.0),
        vec![
            (true, 0),
            (false, ROLE_AXIS | ROLE_THIN),
            (true, 0),
            (false, ROLE_MADE),
            (false, ROLE_MADE),
            (false, ROLE_MADE),
            (false, ROLE_MADE),
            (false, ROLE_MADE),
            (false, ROLE_MADE),
        ]
    );
}
