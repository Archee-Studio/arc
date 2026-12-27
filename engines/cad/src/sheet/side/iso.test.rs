use super::super::Span;
use super::{parse_class, roughness_strip, tolerance_table, zones};
use crate::clash::clashes;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{ARROW, Item, Sheet, TEXT};
use crate::standard::Look;
use crate::tongue::Tongue;
use arc_design::{Design, Library, design};

fn load(cad: &str) -> Design {
    let src = format!("arc 0.1.0\n\npart sample {{\n  cad = {{ {cad} }}\n}}\n");
    let library = Library::load("test", &|_| Some(src.clone())).unwrap();
    design(&library, None).unwrap().0
}

fn frame_sheet((name, wide, high): (&str, f64, f64), mut items: Vec<Item>, left: f64) -> Sheet {
    let (a, b) = (P2::new(left, 10.0), P2::new(wide - 10.0, high - 10.0));
    let corners = [a, P2::new(b.x, a.y), b, P2::new(a.x, b.y)];
    for (p, q) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        items.push(Item::Stroke(Stroke {
            ink: Ink::Frame,
            path: Path2::Line(*p, *q),
        }));
    }
    Sheet {
        name: name.to_owned(),
        width: wide,
        height: high,
        scale: 1.0,
        text: TEXT,
        arrow: ARROW,
        items: Vec::new(),
        frame: items,
        told: Vec::new(),
        owed: Vec::new(),
        title: None,
        source: None,
        look: Look::usual(),
        parts: Vec::new(),
    }
}

#[test]
fn parse_class_accepts_standard_forms() {
    for (raw, want) in [
        ("m", Some('m')),
        ("M", Some('m')),
        ("f", Some('f')),
        ("c", Some('c')),
        ("v", Some('v')),
        ("mK", Some('m')),
        ("ISO 2768-mK", Some('m')),
        ("iso 2768-1 c", Some('c')),
        ("ISO 2768 f", Some('f')),
        ("x", None),
        ("", None),
        ("ISO 2768-x", None),
    ] {
        assert_eq!(parse_class(raw), want, "{raw}");
    }
}

#[test]
fn zones_draws_grid_labels_triangles_and_filing_margin() {
    let plain = load("");
    assert!(zones(&plain.root, ("A3", 420.0, 297.0)).is_none());
    let off = load("zones = false");
    assert!(zones(&off.root, ("A3", 420.0, 297.0)).is_none());

    let on = load("zones = true");
    for (paper, cols, rows) in [
        (("A4", 297.0, 210.0), 6, 'D'),
        (("A3", 420.0, 297.0), 8, 'F'),
    ] {
        let block = zones(&on.root, paper).unwrap();
        assert_eq!(block.span, Span::Outer);
        assert!((block.area.low.x - 20.0).abs() < 1e-9);
        let fills = block
            .items
            .iter()
            .filter(|item| matches!(item, Item::Fill(pts) if pts.len() == 3))
            .count();
        assert_eq!(fills, 4);
        let words: Vec<&str> = block
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Words(w) => Some(w.text.as_str()),
                _ => None,
            })
            .collect();
        for n in 1..=cols {
            let s = n.to_string();
            assert_eq!(words.iter().filter(|w| **w == s).count(), 2);
        }
        for ch in 'A'..=rows {
            let s = ch.to_string();
            assert_eq!(words.iter().filter(|w| **w == s).count(), 2);
        }
        let sheet = frame_sheet(paper, block.items, block.area.low.x);
        let found = clashes(&sheet);
        assert!(found.is_empty(), "{}: {found:?}", paper.0);
    }
}

#[test]
fn tolerance_table_uses_iso2768_values_for_all_classes() {
    let mut wrong = Vec::new();
    let off = load("iso2768 = \"m\", tolerance_table = false");
    assert!(tolerance_table(&off.root, Tongue::plain(), &mut wrong).is_none());

    for (cad, must_have) in [
        (
            "iso2768 = \"f\"",
            &["ISO 2768-f", "0.05", "0.15", "\u{b1}0.2", "\u{b1}0\u{b0}5'"][..],
        ),
        (
            "tolerance_table = true, general = \"ISO 2768-mK\"",
            &[
                "ISO 2768-m",
                "0.1",
                "0.8",
                "2",
                "\u{b1}0.5",
                "\u{b1}0\u{b0}30'",
            ][..],
        ),
        (
            "iso2768 = \"c\"",
            &[
                "ISO 2768-c",
                "0.3",
                "1.2",
                "4",
                "\u{b1}1",
                "\u{b1}1\u{b0}30'",
            ][..],
        ),
        (
            "iso2768 = \"v\"",
            &["ISO 2768-v", "-", "2.5", "8", "\u{b1}2", "\u{b1}3\u{b0}"][..],
        ),
    ] {
        let mut wrong = Vec::new();
        let design = load(cad);
        let (spot, laid) = tolerance_table(&design.root, Tongue::plain(), &mut wrong).unwrap();
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(spot, 3);
        let mut items = Vec::new();
        laid.draw(P2::new(10.0, 10.0), &mut items);
        let items: Vec<Item> = items
            .into_iter()
            .flat_map(|item| match item {
                Item::Sign(sign) => sign.placed(),
                own => vec![own],
            })
            .collect();
        let words: Vec<&str> = items
            .iter()
            .filter_map(|item| match item {
                Item::Words(w) => Some(w.text.as_str()),
                _ => None,
            })
            .collect();
        for wanted in must_have {
            assert!(
                words.contains(wanted),
                "{cad}: missing {wanted} in {words:?}"
            );
        }
        for wanted in [
            "ISO 1302 Ra",
            "Ra 12.5",
            "6.3",
            "3.2",
            "1.6",
            "0.8",
            "N10",
            "N6",
        ] {
            assert!(
                words.contains(&wanted),
                "{cad}: missing Ra strip entry {wanted} in {words:?}"
            );
        }
    }
}

#[test]
fn roughness_strip_renders_iso1302_classes_without_clashes() {
    let mut wrong = Vec::new();
    let strip = roughness_strip(Tongue::plain(), &mut wrong);
    assert!(wrong.is_empty(), "{wrong:?}");
    let mut items = Vec::new();
    strip.draw(P2::new(20.0, 20.0), &mut items);
    let sheet = frame_sheet(("A4", 297.0, 210.0), items, 10.0);
    let found = clashes(&sheet);
    assert!(found.is_empty(), "{found:?}");
}
