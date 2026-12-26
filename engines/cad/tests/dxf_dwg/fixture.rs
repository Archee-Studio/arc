use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
use std::io::Cursor;

use acadrust::{CadDocument, DwgReader, DxfReader};
use arc_cad::{
    Anchor, Angle, Dim, Grid, Hatch, Ink, Item, Lead, P2, Path2, Radius, Sheet, Sign, Slot, Stroke,
    Tag, Words,
};

pub(crate) fn read_dxf(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

pub(crate) fn read_dwg(bytes: Vec<u8>) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

pub(crate) fn p(x: f64, y: f64) -> P2 {
    P2::new(x, y)
}

fn seg(x0: f64, y0: f64, x1: f64, y1: f64, ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Line(p(x0, y0), p(x1, y1)),
    })
}

fn cell(row: usize, column: usize, across: usize, text: &str, height: f64, anchor: Anchor) -> Slot {
    Slot {
        row,
        column,
        down: 1,
        across,
        text: text.to_owned(),
        height,
        anchor,
    }
}

fn rect_loop(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(P2, f64)> {
    vec![
        (p(x0, y0), 0.0),
        (p(x1, y0), 0.0),
        (p(x1, y1), 0.0),
        (p(x0, y1), 0.0),
    ]
}

pub(crate) fn rect_edges(x0: f64, y0: f64, x1: f64, y1: f64, ink: Ink) -> Vec<Item> {
    vec![
        seg(x0, y0, x1, y0, ink),
        seg(x1, y0, x1, y1, ink),
        seg(x1, y1, x0, y1, ink),
        seg(x0, y1, x0, y0, ink),
    ]
}

fn stroke(path: Path2) -> Item {
    Item::Stroke(Stroke {
        ink: Ink::Outline,
        path,
    })
}

pub(crate) fn rich_sheet() -> Sheet {
    let mut sheet = Sheet::blank(0.5);
    sheet.name = "A3".to_owned();
    sheet.width = 420.0;
    sheet.height = 297.0;
    sheet.source = Some("part demo {\n  body = block { length = 40 mm }\n}".to_owned());

    let mut items = rect_edges(0.0, 0.0, 40.0, 20.0, Ink::Outline);
    items.extend(rect_edges(15.0, 5.0, 25.0, 15.0, Ink::Outline));
    let arc_path = |x: f64, y: f64, r: f64, from: f64, sweep: f64| {
        stroke(Path2::Arc {
            center: p(x, y),
            radius: r,
            from,
            sweep,
        })
    };
    let bend = |pts: Vec<(P2, f64)>| stroke(Path2::Bend(pts));
    let hatch = |loops: Vec<Vec<(P2, f64)>>, gap: f64, cross: bool, phase: f64, origin: P2| {
        Item::Hatch(Hatch {
            loops,
            turn: FRAC_PI_4,
            gap,
            cross,
            phase,
            origin,
        })
    };
    items.extend([
        seg(0.0, 10.0, 40.0, 10.0, Ink::Hidden),
        seg(-5.0, 10.0, 45.0, 10.0, Ink::Center),
        arc_path(20.0, 10.0, 4.0, 0.0, TAU),
        arc_path(50.0, 10.0, 6.0, 0.2, FRAC_PI_2),
        stroke(Path2::Ellipse {
            center: p(120.0, 10.0),
            major: p(8.0, 0.0),
            ratio: 0.5,
            from: 0.0,
            sweep: TAU,
        }),
        bend(vec![
            (p(60.0, 0.0), 0.0),
            (p(80.0, 0.0), 1.0),
            (p(80.0, 10.0), 0.0),
            (p(60.0, 10.0), 1.0),
            (p(60.0, 0.0), 0.0),
        ]),
        bend(vec![
            (p(0.0, 30.0), 0.5),
            (p(10.0, 30.0), -0.25),
            (p(20.0, 30.0), 0.0),
        ]),
        stroke(Path2::Poly(vec![
            p(90.0, 0.0),
            p(100.0, 0.0),
            p(100.0, 10.0),
            p(90.0, 10.0),
            p(90.0, 0.0),
        ])),
        hatch(
            vec![
                rect_loop(0.0, 0.0, 40.0, 20.0),
                rect_loop(15.0, 5.0, 25.0, 15.0),
            ],
            2.0,
            false,
            0.0,
            P2::default(),
        ),
        hatch(
            vec![rect_loop(60.0, 30.0, 70.0, 40.0)],
            2.5,
            true,
            0.25,
            p(60.0, 30.0),
        ),
        Item::Dim(Dim {
            a: p(0.0, 0.0),
            b: p(40.0, 0.0),
            line: p(20.0, -8.0),
            turn: 0.0,
            label: "80 \u{b1}0.1".to_owned(),
            value: 80.0,
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        }),
        Item::Angle(Angle {
            center: p(0.0, 0.0),
            from: 0.0,
            sweep: FRAC_PI_2,
            r: 8.0,
            starts: (5.0, 5.0),
            label: "90\u{b0}".to_owned(),
            long: None,
            spot: None,
            layer: None,
        }),
        Item::Angle(Angle {
            center: p(50.0, 10.0),
            from: 0.2,
            sweep: FRAC_PI_2,
            r: 10.0,
            starts: (6.0, 6.0),
            label: "18.85".to_owned(),
            long: Some(18.85),
            spot: None,
            layer: None,
        }),
        Item::Radius(Box::new(Radius {
            center: p(20.0, 10.0),
            tip: p(24.0, 10.0),
            whole: true,
            path: vec![p(16.0, 10.0), p(24.0, 10.0)],
            heads: vec![(p(24.0, 10.0), p(20.0, 10.0))],
            text: p(28.0, 12.0),
            turn: 0.0,
            label: "\u{2300}16".to_owned(),
            value: 16.0,
            height: 3.5,
            arrow: 3.0,
            layer: None,
        })),
        Item::Radius(Box::new(Radius {
            center: p(50.0, 10.0),
            tip: p(56.0, 10.0),
            whole: false,
            path: vec![p(50.0, 10.0), p(56.0, 10.0)],
            heads: vec![(p(56.0, 10.0), p(50.0, 10.0))],
            text: p(58.0, 12.0),
            turn: 0.0,
            label: "R12".to_owned(),
            value: 12.0,
            height: 3.5,
            arrow: 3.0,
            layer: None,
        })),
        Item::Words(Words {
            at: p(10.0, -20.0),
            text: "NOTE \u{2300}8 \u{b1}0.05 90\u{b0}".to_owned(),
            height: 3.5,
            turn: 0.0,
            anchor: Anchor::Left,
            ink: Ink::Text,
        }),
        Item::Sign(Box::new(Sign {
            name: "ARC_FRAME",
            at: p(80.0, 40.0),
            turn: 0.0,
            parts: Vec::new(),
            tags: Vec::new(),
            leads: vec![Lead {
                points: vec![p(40.0, 20.0), p(80.0, 40.0)],
                dot: false,
                arrow: 3.0,
            }],
            code: Some("{\\Fgdt;j}%%v{\\Fgdt;n}0.02%%vA".to_owned()),
            grid: None,
            layer: None,
        })),
        Item::Sign(Box::new(Sign {
            name: "ARC_DATUM",
            at: p(20.0, 25.0),
            turn: 0.0,
            parts: vec![seg(-2.0, 0.0, 2.0, 0.0, Ink::Thin)],
            tags: vec![Tag {
                name: "LETTER",
                words: Words {
                    at: p(0.0, 1.0),
                    text: "A".to_owned(),
                    height: 3.5,
                    turn: 0.0,
                    anchor: Anchor::Middle,
                    ink: Ink::Dim,
                },
            }],
            leads: vec![Lead {
                points: vec![p(20.0, 20.0), p(20.0, 25.0)],
                dot: true,
                arrow: 3.0,
            }],
            code: None,
            grid: None,
            layer: None,
        })),
        Item::Sign(Box::new(Sign {
            name: "ARC_DATUM_ALT",
            at: p(30.0, 25.0),
            turn: 0.0,
            parts: vec![seg(-1.0, 0.0, 1.0, 0.0, Ink::Dim)],
            tags: Vec::new(),
            leads: Vec::new(),
            code: None,
            grid: None,
            layer: None,
        })),
    ]);
    sheet.items = items;

    sheet.frame.push(Item::Sign(Box::new(Sign {
        name: "ARC_TABLE",
        at: p(200.0, 20.0),
        turn: 0.0,
        parts: vec![seg(0.0, 0.0, 100.0, 0.0, Ink::Frame)],
        tags: Vec::new(),
        leads: Vec::new(),
        code: None,
        layer: None,
        grid: Some(Grid {
            columns: vec![20.0, 50.0, 30.0],
            rows: vec![8.0, 8.0],
            text: 2.5,
            slots: vec![
                cell(0, 0, 1, "No", 2.5, Anchor::Middle),
                cell(0, 1, 2, "Item Header", 3.5, Anchor::Left),
                cell(1, 0, 1, "1", 2.5, Anchor::Middle),
                cell(1, 1, 1, "Shaft", 2.5, Anchor::Left),
                cell(1, 2, 1, "C45", 2.5, Anchor::Middle),
            ],
        }),
    })));
    sheet
}
