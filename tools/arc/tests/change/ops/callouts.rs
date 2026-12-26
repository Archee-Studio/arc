use acadrust::entities::attribute_definition::{HorizontalAlignment, VerticalAlignment};
use acadrust::entities::multileader::{BlockAttribute, TextAttachmentPointType};
use acadrust::entities::{
    AttributeDefinition, Block, BlockEnd, Circle, EntityType, LeaderContentType, MultiLeader,
    MultiLeaderPathType, Viewport,
};
use acadrust::tables::BlockRecord;
use acadrust::types::Color;
use acadrust::{CadDocument, DwgWriter, DxfWriter, Handle, Vector3};
use arc_geom::sheet::ops::SheetOp;
use arc_geom::sheet::{Ask, diff, snapshot};
use arc_geom::sheet::{Color as Shown, Item, Mark, Sheet};
use serde_json::{Value, json};

const fn at(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

fn block(doc: &mut CadDocument, name: &str, base: Vector3) -> Handle {
    let mut record = BlockRecord::new(name);
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let (own, head, tail) = (
        record.handle,
        record.block_entity_handle,
        record.block_end_handle,
    );
    doc.block_records.add(record).unwrap();
    let mut open = Block::new(name, base);
    open.common.handle = head;
    open.common.owner_handle = own;
    doc.add_entity(EntityType::Block(open)).unwrap();
    let mut shut = BlockEnd::new();
    shut.common.handle = tail;
    shut.common.owner_handle = own;
    doc.add_entity(EntityType::BlockEnd(shut)).unwrap();
    own
}

fn worded(text: &str, tip: Vector3, foot: Vector3) -> MultiLeader {
    let mut own = MultiLeader::with_text(text, foot + at(6.0, 1.75), vec![tip]);
    own.content_type = LeaderContentType::MText;
    own.context.text_height = 3.5;
    own.text_height = 3.5;
    own.context.arrowhead_size = 3.0;
    own.arrowhead_size = 3.0;
    own.context.text_attachment_point = TextAttachmentPointType::TopLeft;
    let root = &mut own.context.leader_roots[0];
    root.connection_point = foot;
    root.direction = at(1.0, 0.0);
    root.landing_distance = 5.0;
    own
}

struct Drawn {
    doc: CadDocument,
    words: String,
    curve: String,
    ball: String,
    bare: String,
    hidden: String,
    paper: String,
}

pub(super) fn called() -> (Vec<u8>, [String; 4]) {
    let own = drawn();
    let bytes = DxfWriter::new(&own.doc).write_to_vec().unwrap();
    (bytes, [own.words, own.curve, own.ball, own.bare])
}

fn drawn() -> Drawn {
    let mut doc = CadDocument::new();
    let put = |doc: &mut CadDocument, own: MultiLeader| -> String {
        let handle = doc
            .add_entity(EntityType::MultiLeader(Box::new(own)))
            .unwrap();
        format!("{:X}", handle.value())
    };
    let mut rim = Circle::from_center_radius(at(0.0, 0.0), 10.0);
    rim.common.color = Color::Index(3);
    doc.add_entity(EntityType::Circle(rim)).unwrap();
    let mut words = worded("4 lỗ %%c8\\Pkhoan suốt", at(10.0, 0.0), at(30.0, 20.0));
    words.context.text_color = Color::Index(1);
    words.text_frame = true;
    let words = put(&mut doc, words);
    let mut curve = worded("cong", at(0.0, 10.0), at(20.0, 60.0));
    curve.context.leader_roots[0].lines[0]
        .points
        .push(at(-10.0, 40.0));
    curve.path_type = MultiLeaderPathType::Spline;
    let curve = put(&mut doc, curve);

    let ring = block(&mut doc, "BALL", at(1.0, 0.0));
    let mut round = Circle::from_center_radius(at(1.0, 0.0), 5.0);
    round.common.owner_handle = ring;
    doc.add_entity(EntityType::Circle(round)).unwrap();
    let mut tag = AttributeDefinition::new("NO".to_owned(), "No".to_owned(), "1".to_owned());
    tag.common.owner_handle = ring;
    tag.height = 4.0;
    tag.insertion_point = at(1.0, 0.0);
    tag.alignment_point = at(1.0, 0.0);
    tag.horizontal_alignment = HorizontalAlignment::Center;
    tag.vertical_alignment = VerticalAlignment::Middle;
    let tag = doc
        .add_entity(EntityType::AttributeDefinition(tag))
        .unwrap();
    let mut ball = worded("", at(-10.0, 0.0), at(-40.0, 20.0));
    ball.content_type = LeaderContentType::Block;
    ball.context.has_text_contents = false;
    ball.set_block_content(ring, at(-50.0, 20.0));
    ball.context.block_content_scale = at(1.0, 1.0) + Vector3::new(0.0, 0.0, 1.0);
    ball.context.leader_roots[0].direction = at(-1.0, 0.0);
    ball.block_attributes = vec![BlockAttribute {
        attribute_definition_handle: Some(tag),
        ..BlockAttribute::new("12")
    }];
    let ball = put(&mut doc, ball);

    let none = block(&mut doc, "_NONE", at(0.0, 0.0));
    let mut bare = worded("trần", at(0.0, -10.0), at(20.0, -30.0));
    bare.arrowhead_handle = Some(none);
    let bare = put(&mut doc, bare);
    let mut hidden = worded("chữ thôi", at(0.0, -10.0), at(20.0, -50.0));
    hidden.path_type = MultiLeaderPathType::Invisible;
    let hidden = put(&mut doc, hidden);

    let mut window = Viewport::new();
    window.id = 2;
    window.center = at(150.0, 100.0);
    (window.width, window.height) = (200.0, 150.0);
    window.view_height = 150.0;
    window.common.owner_handle = doc.header.paper_space_block_handle;
    doc.add_entity(EntityType::Viewport(Box::new(window)))
        .unwrap();
    let mut paper = worded("trên giấy", at(100.0, 40.0), at(130.0, 20.0));
    paper.common.owner_handle = doc.header.paper_space_block_handle;
    let paper = put(&mut doc, paper);
    Drawn {
        doc,
        words,
        curve,
        ball,
        bare,
        hidden,
        paper,
    }
}

fn saved(doc: &CadDocument, kind: &str) -> Vec<u8> {
    if kind == "dxf" {
        DxfWriter::new(doc).write_to_vec().unwrap()
    } else {
        DwgWriter::write_to_vec(doc).unwrap()
    }
}

fn read(bytes: &[u8], kind: &str, about: Option<&str>) -> Sheet {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("callouts.{kind}"));
    std::fs::write(&path, bytes).unwrap();
    arc_drawing::scene(&path, about).unwrap().unwrap()
}

fn told<'a>(sheet: &'a Sheet, handle: &str) -> (Option<&'a str>, &'a [Item]) {
    let item = sheet
        .entities()
        .find(|item| item.look.handle == handle)
        .unwrap();
    let Mark::Dimension {
        block, kind, text, ..
    } = &item.mark
    else {
        panic!("{item:?}");
    };
    assert_eq!(*kind, 10);
    let held = sheet.blocks.iter().find(|own| own.name == *block).unwrap();
    (text.as_deref(), &held.items)
}

fn count(items: &[Item], of: fn(&Mark) -> bool) -> usize {
    items.iter().filter(|item| of(&item.mark)).count()
}

fn sent(bytes: &[u8], kind: &str, op: &Value) -> arc::Edited {
    let op: SheetOp = serde_json::from_value(op.clone()).unwrap();
    let edited = arc::sheet_edit(bytes, kind, None, &[op]).unwrap();
    assert!(edited.dropped.is_empty(), "{:?}", edited.dropped);
    edited
}

#[test]
fn a_callout_is_one_item_with_its_lines_and_words() {
    let own = drawn();
    for kind in ["dxf", "dwg"] {
        let bytes = saved(&own.doc, kind);
        let sheet = read(&bytes, kind, None);
        let solid = |mark: &Mark| matches!(mark, Mark::Solid(_));
        let wire = |mark: &Mark| matches!(mark, Mark::Line(_) | Mark::Poly { .. });

        let (text, items) = told(&sheet, &own.words);
        assert_eq!(text, Some("4 lỗ Ø8\nkhoan suốt"), "{kind}");
        assert_eq!((count(items, solid), count(items, wire)), (1, 3), "{kind}");
        let words = items.iter().find(|item| matches!(item.mark, Mark::Text(_)));
        assert_eq!(words.unwrap().look.color, Some(Shown::Index(1)));

        let (_, items) = told(&sheet, &own.curve);
        let bent = |mark: &Mark| matches!(mark, Mark::Poly { points, .. } if points.len() > 12);
        assert_eq!(count(items, bent), 1, "{kind}");

        let (text, items) = told(&sheet, &own.ball);
        assert_eq!(text, Some("12"), "{kind}");
        let placed = items.iter().find_map(|item| match &item.mark {
            Mark::Insert(own) => Some(own),
            _ => None,
        });
        assert_eq!(placed.unwrap().at, [-50.0, 20.0]);
        assert!(sheet.blocks.iter().any(|own| own.name == "BALL"));
        let number = items.iter().find_map(|item| match &item.mark {
            Mark::Text(own) => Some(own.at),
            _ => None,
        });
        let [x, y] = number.unwrap();
        assert!((-54.0..-50.0).contains(&x) && (17.0..20.0).contains(&y));

        let (_, items) = told(&sheet, &own.bare);
        assert_eq!((count(items, solid), count(items, wire)), (0, 2), "{kind}");
        let (text, items) = told(&sheet, &own.hidden);
        assert_eq!((text, items.len()), (Some("chữ thôi"), 1), "{kind}");
        let paper = read(&bytes, kind, Some("Layout1"));
        let (text, _) = told(&paper, &own.paper);
        assert_eq!(text, Some("trên giấy"));
        assert!(sheet.skipped.is_empty(), "{:?}", sheet.skipped);
    }
}

#[test]
fn an_agent_reads_a_callout_as_a_leader_with_its_words() {
    let own = drawn();
    let sheet = read(&saved(&own.doc, "dxf"), "dxf", Some("Model"));
    let ask = Ask {
        handles: &[own.words.as_str(), own.ball.as_str()],
        ..Ask::default()
    };
    let text = snapshot(&sheet, &ask).unwrap().text;
    for want in ["leader", "\"4 lỗ Ø8", "points at 10,0 on ", "\"12\""] {
        assert!(text.contains(want), "{want}\n{text}");
    }
}

#[test]
fn a_callout_moves_copies_and_goes_as_a_whole() {
    let own = drawn();
    for kind in ["dxf", "dwg"] {
        let bytes = saved(&own.doc, kind);
        let was = read(&bytes, kind, None);
        let sheet = read(&bytes, kind, Some("Layout1"));
        let all = [
            (&own.words, None, &was),
            (&own.curve, None, &was),
            (&own.ball, None, &was),
            (&own.paper, Some("Layout1"), &sheet),
        ];
        for (handle, about, was) in all {
            let op = json!({"id": "1", "author": "user", "kind": "move",
                "handles": [handle], "params": {"dx": 7, "dy": -3}});
            let now = read(&sent(&bytes, kind, &op).bytes, kind, about);
            let change = diff(was, &now);
            assert_eq!((change.changed, change.added, change.removed), (1, 0, 0));
            assert!(
                change.text.contains("moved 7,-3"),
                "{kind}\n{}",
                change.text
            );
        }
        let op = json!({"id": "1", "author": "user", "kind": "copy", "handles": [own.ball],
            "params": {"dx": 0, "dy": 50, "new_handles": ["~1"]}});
        let edited = sent(&bytes, kind, &op);
        let now = read(&edited.bytes, kind, None);
        let (text, items) = told(&now, &edited.handle_map["~1"]);
        assert_eq!(
            (text, items.len()),
            (Some("12"), told(&was, &own.ball).1.len())
        );
        let op = json!({"id": "1", "author": "user", "kind": "delete",
            "handles": [own.words], "params": {}});
        let now = read(&sent(&bytes, kind, &op).bytes, kind, None);
        let change = diff(&was, &now);
        assert_eq!((change.changed, change.added, change.removed), (0, 0, 1));
    }
}

#[test]
fn a_mirrored_callout_keeps_its_words_readable_and_off_its_line() {
    let own = drawn();
    let bytes = saved(&own.doc, "dxf");
    for (line, anchor, place) in [
        ([0, 0, 0, 1], 3, [-36.0, 21.75]),
        ([0, 0, 1, 0], 7, [36.0, -21.75]),
    ] {
        let [x0, y0, x1, y1] = line;
        let op = json!({"id": "1", "author": "user", "kind": "mirror",
            "handles": [own.words, own.ball], "params": {"x0": x0, "y0": y0, "x1": x1, "y1": y1}});
        let now = read(&sent(&bytes, "dxf", &op).bytes, "dxf", None);
        let (_, items) = told(&now, &own.words);
        let words = items.iter().find_map(|item| match &item.mark {
            Mark::Text(own) => Some(own),
            _ => None,
        });
        let words = words.unwrap();
        assert_eq!(words.anchor, Some(anchor));
        assert!(words.rotation.abs() < 1e-9);
        assert!((words.at[0] - place[0]).abs() < 1e-9 && (words.at[1] - place[1]).abs() < 1e-9);
        let (_, items) = told(&now, &own.ball);
        let ball = items.iter().find_map(|item| match &item.mark {
            Mark::Insert(own) => Some(own),
            _ => None,
        });
        assert_eq!(ball.unwrap().rotation, 0.0);
    }
}
