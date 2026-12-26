use acadrust::objects::{ObjectType, SortEntitiesTable};
use acadrust::xdata::XDataValue;
use acadrust::{DxfReader, EntityType};
use std::io::Cursor;

use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Hatch, Item, Lead, STACK, Sheet, Sign, Words};

#[test]
fn sortents_orders_hatch_below_wipeout_below_lines_and_text() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Words(Words {
        at: P2::new(15.0, 15.0),
        text: "LABEL".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    }));
    sheet.items.push(Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(0.0, 0.0), P2::new(30.0, 0.0)),
    }));
    sheet.items.push(Item::Shade {
        points: vec![
            P2::new(10.0, 10.0),
            P2::new(20.0, 10.0),
            P2::new(20.0, 20.0),
            P2::new(10.0, 20.0),
        ],
        gray: 1.0,
    });
    sheet.items.push(Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(0.0, 0.0), 0.0),
            (P2::new(30.0, 0.0), 0.0),
            (P2::new(30.0, 30.0), 0.0),
            (P2::new(0.0, 30.0), 0.0),
        ]],
        turn: std::f64::consts::FRAC_PI_4,
        gap: 2.5,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    }));
    let bytes = crate::outfile::dxf(&sheet).expect("dxf writes");
    let doc = DxfReader::from_reader(Cursor::new(bytes))
        .expect("reader")
        .read()
        .expect("reads");
    let entities: Vec<&EntityType> = doc.model_space_entities().collect();
    let idx_hatch = entities
        .iter()
        .position(|e| matches!(e, EntityType::Hatch(_)))
        .expect("hatch");
    let idx_wipe = entities
        .iter()
        .position(|e| matches!(e, EntityType::Wipeout(_)))
        .expect("wipeout");
    let idx_line = entities
        .iter()
        .position(|e| matches!(e, EntityType::Line(_)))
        .expect("line");
    let idx_text = entities
        .iter()
        .position(|e| matches!(e, EntityType::Text(_)))
        .expect("text");
    assert!(idx_hatch < idx_wipe, "hatch must precede wipeout");
    assert!(idx_wipe < idx_line, "wipeout must precede line");
    assert!(idx_line < idx_text, "line must precede text");
    let has_sortents = doc
        .objects
        .values()
        .any(|obj| matches!(obj, ObjectType::SortEntitiesTable(t) if t.len() >= 4));
    assert!(has_sortents, "expected SORTENTSTABLE with >= 4 entries");
    let ms_handle = doc.block_records.get("*Model_Space").expect("ms").handle;
    let dict_handle = doc
        .extension_dictionary_handle(ms_handle)
        .expect("ms xdict");
    let has_key = matches!(
        doc.objects.get(&dict_handle),
        Some(ObjectType::Dictionary(d)) if d.get(SortEntitiesTable::DICTIONARY_KEY).is_some()
    );
    assert!(has_key, "ACAD_SORTENTS must be registered on *Model_Space");
}

#[test]
fn stacked_fit_label_emits_single_mtext_and_normalizes_tolerance_syntax() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Words(Words {
        at: P2::new(50.0, 50.0),
        text: format!("\u{2300}135 H7 {STACK}+0,040{STACK} 0{STACK}"),
        height: 5.0,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Dim,
    }));
    let bytes = crate::outfile::dxf(&sheet).expect("dxf writes");
    let doc = DxfReader::from_reader(Cursor::new(bytes))
        .expect("reader")
        .read()
        .expect("reads");
    let mtexts: Vec<_> = doc
        .model_space_entities()
        .filter_map(|e| match e {
            EntityType::MText(m) => Some(m),
            _ => None,
        })
        .collect();
    let texts: Vec<_> = doc
        .model_space_entities()
        .filter_map(|e| match e {
            EntityType::Text(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(texts.len(), 0, "must not split fit label into loose TEXT");
    assert_eq!(mtexts.len(), 1, "expected single cohesive MTEXT");
    assert_eq!(mtexts[0].value, "%%c135 H7 {\\H0.6x;\\S+0,040^0;}");

    let sym = format!("36 JS9 {STACK}+0,031{STACK}-0,031{STACK}");
    assert_eq!(crate::outfile::coded(&sym), "36 JS9 %%p0,031");
}

#[test]
fn leader_preserves_custom_arrow_size_in_dstyle_xdata() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Lead(Lead {
        points: vec![P2::new(0.0, 0.0), P2::new(20.0, 10.0)],
        dot: false,
        arrow: 4.5,
    }));
    let bytes = crate::outfile::dxf(&sheet).expect("dxf writes");
    let doc = DxfReader::from_reader(Cursor::new(bytes))
        .expect("reader")
        .read()
        .expect("reads");
    let leader = doc
        .model_space_entities()
        .find_map(|e| match e {
            EntityType::Leader(l) => Some(l),
            _ => None,
        })
        .expect("leader");
    let rec = leader
        .common
        .extended_data
        .get_record("ACAD")
        .expect("ACAD DSTYLE xdata");
    assert!(
        rec.values
            .iter()
            .any(|v| matches!(v, XDataValue::Real(r) if (*r - 4.5).abs() < 1e-6)),
        "expected DIMASZ 4.5 in xdata: {:?}",
        rec.values
    );
}

#[test]
fn redundant_empty_finish_parens_are_stripped_while_marked_symbol_stays() {
    let make_finish = |at: P2| {
        Item::Sign(Box::new(Sign {
            name: "ARC_FINISH",
            at,
            turn: 0.0,
            parts: Vec::new(),
            tags: Vec::new(),
            leads: Vec::new(),
            code: None,
            grid: None,
            layer: None,
        }))
    };
    let paren = |ch: &str, x: f64| {
        Item::Words(Words {
            at: P2::new(x, 4.5),
            text: ch.to_owned(),
            height: 7.0,
            turn: 0.0,
            anchor: Anchor::Left,
            ink: Ink::Text,
        })
    };
    let bare = vec![
        make_finish(P2::new(7.0, 3.0)),
        paren("(", 20.0),
        paren(")", 32.5),
    ];
    let dropped = super::skip_redundant_parens(&bare);
    assert_eq!(dropped, vec![false, true, true]);

    let with_mark = vec![
        make_finish(P2::new(7.0, 3.0)),
        paren("(", 20.0),
        Item::Stroke(Stroke {
            ink: Ink::Dim,
            path: Path2::Line(P2::new(26.0, 3.0), P2::new(23.1, 8.0)),
        }),
        paren(")", 32.5),
    ];
    assert_eq!(super::skip_redundant_parens(&with_mark), vec![false; 4]);
}
