use std::path::Path;

use acadrust::entities::{
    Arc, Block, BlockEnd, Dimension, DimensionAngular2Ln, DimensionAngular3Pt, EntityType, Line,
    MText, Point, Solid,
};
use acadrust::tables::BlockRecord;
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle, Vector3};
use serde_json::{Value, json};

use super::marks::{matches, ran, sent, state};
use super::studio::scene_of;

const KEPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compiler/geom/tests/swings"
);
const REACH: f64 = 36.0;
const APEX: [f64; 2] = [10.0, 10.0];
const ARROW: f64 = 2.5;

fn at(turn: f64, reach: f64) -> Vector3 {
    let turn = turn.to_radians();
    Vector3::new(
        reach.mul_add(turn.cos(), APEX[0]),
        reach.mul_add(turn.sin(), APEX[1]),
        0.0,
    )
}

fn head(turn: f64, side: f64) -> EntityType {
    let base = side.mul_add((ARROW / REACH).to_degrees(), turn);
    let half = ARROW / 6.0;
    let wing = |off: f64| at(base, REACH + off);
    EntityType::Solid(Solid::new(
        wing(half),
        wing(-half),
        at(turn, REACH),
        at(turn, REACH),
    ))
}

fn words(turn: f64, off: f64, lean: f64) -> EntityType {
    let mut own = MText::new();
    "60%%d".clone_into(&mut own.value);
    own.insertion_point = at(turn, REACH + off);
    own.height = 3.0;
    own.attachment_point = acadrust::entities::AttachmentPoint::MiddleCenter;
    own.rotation = lean.to_radians();
    EntityType::MText(Box::new(own))
}

fn picture(from: f64, inline: Option<f64>, feet: [Option<f64>; 2]) -> Vec<EntityType> {
    let to = from + 60.0;
    let bend = (ARROW / REACH).to_degrees();
    let arc = |a: f64, b: f64| {
        let centre = Vector3::new(APEX[0], APEX[1], 0.0);
        EntityType::Arc(Arc::from_center_radius_angles(
            centre,
            REACH,
            a.to_radians(),
            b.to_radians(),
        ))
    };
    let mut out = Vec::new();
    for (foot, turn) in feet.into_iter().zip([from, to]) {
        if let Some(foot) = foot {
            let (a, b) = (at(turn, foot + 0.625), at(turn, REACH + 1.25));
            out.push(EntityType::Line(Line::from_points(a, b)));
        }
    }
    let mid = f64::midpoint(from, to);
    if let Some(gap) = inline {
        out.push(arc(from + bend, mid - gap));
        out.push(arc(mid + gap, to - bend));
        out.push(words(mid, 0.0, 0.0));
    } else {
        out.push(arc(from + bend, to - bend));
        out.push(words(mid, 2.1, mid - 90.0));
    }
    out.push(head(from, 1.0));
    out.push(head(to, -1.0));
    out
}

fn filed(mut size: Dimension, mut items: Vec<EntityType>, spots: &[Vector3]) -> (Vec<u8>, String) {
    let mut doc = CadDocument::new();
    items.extend(
        spots
            .iter()
            .map(|own| EntityType::Point(Point::from_coords(own.x, own.y, 0.0))),
    );
    let mut record = BlockRecord::new("*D1");
    record.handle = doc.allocate_handle();
    record.flags.anonymous = true;
    let (begin, end) = (doc.allocate_handle(), doc.allocate_handle());
    (record.block_entity_handle, record.block_end_handle) = (begin, end);
    let owner = record.handle;
    doc.block_records.add(record).unwrap();
    let origin = Vector3::new(0.0, 0.0, 0.0);
    let ends = [
        (begin, EntityType::Block(Block::new("*D1", origin))),
        (end, EntityType::BlockEnd(BlockEnd::new())),
    ];
    let items = items.into_iter().map(|own| (Handle::NULL, own));
    for (handle, mut own) in ends.into_iter().chain(items) {
        let common = own.common_mut();
        (common.handle, common.owner_handle) = (handle, owner);
        doc.add_entity(own).unwrap();
    }
    "*D1".clone_into(&mut size.base_mut().block_name);
    size.base_mut().actual_measurement = 60_f64.to_radians();
    let handle = doc
        .add_entity(EntityType::Dimension(Box::new(size)))
        .unwrap();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    (bytes, format!("{:X}", handle.value()))
}

pub(super) fn corner(inline: Option<f64>) -> (Vec<u8>, String) {
    let (a, b, apex) = (at(0.0, 30.0), at(60.0, 20.0), at(0.0, 0.0));
    let line = at(25.0, REACH);
    let mut own = DimensionAngular3Pt::new(apex, a, b);
    own.first_point = a;
    own.second_point = b;
    own.angle_vertex = apex;
    let mut size = Dimension::Angular3Pt(own);
    size.set_definition_point(line);
    let items = picture(0.0, inline, [Some(30.0), Some(20.0)]);
    filed(size, items, &[a, b, apex, line])
}

pub(super) fn lines() -> (Vec<u8>, String) {
    let (a, b) = (at(20.0, 10.0), at(20.0, 30.0));
    let (c, d) = (at(80.0, 45.0), at(80.0, 15.0));
    let line = at(40.0, REACH);
    let mut own = DimensionAngular2Ln::new(c, a, b);
    own.first_point = a;
    own.second_point = b;
    own.angle_vertex = c;
    own.dimension_arc = line;
    let mut size = Dimension::Angular2Ln(own);
    size.set_definition_point(d);
    filed(size, picture(20.0, None, [Some(30.0), None]), &[a, b, c, d])
}

fn cases(bytes: &[u8], handle: &str) -> Value {
    let before = state(&scene_of(bytes), handle);
    let xy = |own: Vector3| json!([own.x, own.y]);
    let last = before["item"]["p"].as_array().unwrap().len() / 2 - 1;
    let pieces = before["block"].as_array().unwrap();
    let text = pieces.iter().find(|own| own["t"] == "M").unwrap();
    let near = |x: f64, y: f64| {
        json!([
            text["p"][0].as_f64().unwrap() + x,
            text["p"][1].as_f64().unwrap() + y
        ])
    };
    let asks = [
        ("line out", json!({"line": xy(at(30.0, 50.0))})),
        ("line in", json!({"line": xy(at(30.0, 12.0))})),
        ("other side", json!({"line": xy(at(200.0, REACH))})),
        ("wider", json!({"index": 0, "to": xy(at(-20.0, 24.0))})),
        ("second", json!({"index": 1, "to": xy(at(50.0, 28.0))})),
        ("last", json!({"index": last, "to": xy(at(170.0, 4.0))})),
        ("closed", json!({"index": 0, "to": xy(at(0.0, 0.0))})),
        ("words", json!({"words": near(3.0, 6.0)})),
        ("words far", json!({"words": near(-10.0, -50.0)})),
        ("prefix", json!({"text": "2x<>"})),
        ("fit", json!({"text": "", "post": "<>%%p1%%d"})),
        ("typed", json!({"text": "ABC"})),
        ("measured", json!({"text": ""})),
    ];
    let cases: Vec<Value> = asks
        .iter()
        .map(|(name, ask)| ran(name, bytes, handle, ask))
        .collect();
    json!({"before": before, "cases": cases})
}

#[test]
fn an_edited_angle_is_drawn_as_the_page_draws_it() {
    let bend = 7.0;
    let wanted = [
        ("inline", corner(Some(bend))),
        ("above", corner(None)),
        ("lines", lines()),
    ];
    for (name, (bytes, handle)) in wanted {
        let own = cases(&bytes, &handle);
        let path = Path::new(KEPT).join(format!("{name}.json"));
        if std::env::var_os("ANNOTATIONS").is_some() {
            std::fs::create_dir_all(KEPT).unwrap();
            let text = serde_json::to_string(&own)
                .unwrap()
                .replace("{\"h\"", "\n{\"h\"");
            std::fs::write(&path, text).unwrap();
        }
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert!(matches(&kept, &own), "{name}\nkept {kept}\ndrawn {own}");
    }
}

#[test]
fn a_reshaped_angle_stays_a_dimension_that_measures_itself() {
    let (bytes, handle) = lines();
    let to = at(20.0 - 25.0, 30.0);
    let edited = sent(&bytes, &handle, &json!({"index": 1, "to": [to.x, to.y]}));
    assert_eq!(edited.applied, 1);
    let doc = DxfReader::from_reader(std::io::Cursor::new(edited.bytes))
        .unwrap()
        .read()
        .unwrap();
    let size = doc.entities().find_map(|entity| match entity {
        EntityType::Dimension(own) => match own.as_ref() {
            Dimension::Angular2Ln(line) => Some((own.clone(), line)),
            _ => None,
        },
        _ => None,
    });
    let (size, line) = size.unwrap();
    assert!((line.second_point - to).length() < 1e-6);
    let told = size.base().actual_measurement.to_degrees();
    let shown = scene_of(&bytes);
    let after = state(
        &scene_of(&DxfWriter::new(&doc).write_to_vec().unwrap()),
        &handle,
    );
    assert_ne!(state(&shown, &handle), after);
    let said = after["block"].as_array().unwrap().iter();
    let said = said.clone().find(|own| own["t"] == "M").unwrap()["s"]
        .as_str()
        .unwrap();
    assert_eq!(said, format!("{}°", told.round()));
}
