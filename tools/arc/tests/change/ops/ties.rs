use std::path::Path;

use acadrust::entities::{EntityType, Leader, MText};
use acadrust::{CadDocument, DxfReader, DxfWriter, Vector3};
use arc_geom::sheet::ops::SheetOp;
use serde_json::{Value, json};

use super::marks::{matches, state};
use super::studio::scene_of;

const SHAFT: &[u8] = include_bytes!("../../sheets/shaft-a3.dxf");
const KEPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compiler/geom/tests/notes"
);

const CELLS: [(&str, &str); 4] = [
    ("wider", "{\\Fgdt;j}%%v%%c0,125{\\Fgdt;m}%%vA%%vB%%v"),
    ("two rows", "{\\Fgdt;j}%%v0,1%%vC^J{\\Fgdt;f}%%v0,05%%vC"),
    (
        "every sign",
        "{\\Fgdt;abcdefghijklmprstu}%%v%%p0,2%%d%%v%%v",
    ),
    ("empty", "%%v%%v"),
];

pub(super) fn noted() -> (Vec<u8>, String, String) {
    let mut doc = CadDocument::new();
    let mut words = MText::new();
    "2 lỗ Ø8".clone_into(&mut words.value);
    words.insertion_point = Vector3::new(42.0, 31.0, 0.0);
    words.height = 3.5;
    let words = doc.add_entity(EntityType::MText(Box::new(words))).unwrap();
    let points = [(10.0, 10.0), (30.0, 30.0), (40.0, 30.0)];
    let points = points.map(|(x, y)| Vector3::new(x, y, 0.0));
    let mut leader = Leader::from_vertices(points.to_vec());
    leader.annotation_handle = words;
    let leader = doc.add_entity(EntityType::Leader(leader)).unwrap();
    let name = |own: acadrust::Handle| format!("{:X}", own.value());
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    (bytes, name(words), name(leader))
}

fn sent(bytes: &[u8], handles: &[&str], params: &Value) -> arc::Edited {
    let mut params = params.clone();
    params["cmd"] = json!("set_note");
    let op: SheetOp = serde_json::from_value(json!({
        "id": "1", "author": "user", "kind": "replace", "handles": handles, "params": params
    }))
    .unwrap();
    arc::sheet_edit(bytes, "dxf", None, &[op]).unwrap()
}

pub(super) fn shown(bytes: &[u8], handles: &[&str]) -> Value {
    let scene = scene_of(bytes);
    handles.iter().map(|own| state(&scene, own)).collect()
}

fn cases(bytes: &[u8], [main, leader]: [&str; 2], cells: &[(&str, &str)]) -> Value {
    let pair = [main, leader];
    let before = shown(bytes, &pair);
    let points = before[1]["item"]["p"].as_array().unwrap();
    let last = points.len() / 2 - 1;
    let at = |index: usize| points[index].as_f64().unwrap();
    let mut asks = vec![
        (
            "tip",
            vec![leader],
            json!({"index": 0, "to": [at(0) - 4.0, at(1) - 3.0]}),
        ),
        (
            "end",
            vec![leader],
            json!({"index": last, "to": [at(2 * last) + 2.0, at(2 * last + 1) + 5.0]}),
        ),
        (
            "closed up",
            vec![leader],
            json!({"index": 0, "to": [at(2), at(3)]}),
        ),
        ("moved", vec![main, leader], json!({"by": [12.5, -6.25]})),
    ];
    for (name, text) in cells {
        asks.push((*name, vec![main], json!({"text": text})));
    }
    let cases: Vec<Value> = asks
        .iter()
        .map(|(name, handles, params)| {
            let edited = sent(bytes, handles, params);
            let mut case = json!({"name": name, "handles": handles, "params": params});
            if let Some(dropped) = edited.dropped.first() {
                case["refused"] = json!(dropped.reason);
            } else {
                case["after"] = shown(&edited.bytes, &pair);
            }
            case
        })
        .collect();
    json!({"before": before, "cases": cases})
}

#[test]
fn a_leader_and_a_frame_are_drawn_as_the_page_draws_them() {
    let (bytes, words, leader) = noted();
    let wanted = [
        ("words", cases(&bytes, [&words, &leader], &[])),
        ("round", cases(SHAFT, ["1AF", "1B0"], &CELLS)),
        ("run-out", cases(SHAFT, ["1B1", "1B2"], &CELLS)),
        ("symmetry", cases(SHAFT, ["7AC", "7AD"], &CELLS)),
    ];
    for (name, own) in wanted {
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
fn a_moved_text_stays_the_annotation_of_its_leader() {
    let (bytes, words, leader) = noted();
    let edited = sent(&bytes, &[&words, &leader], &json!({"by": [5.0, 7.0]}));
    assert_eq!(edited.applied, 1);
    let doc = DxfReader::from_reader(std::io::Cursor::new(edited.bytes))
        .unwrap()
        .read()
        .unwrap();
    let own = doc
        .entities()
        .find_map(|entity| match entity {
            EntityType::Leader(own) => Some(own),
            _ => None,
        })
        .unwrap();
    assert_eq!(format!("{:X}", own.annotation_handle.value()), words);
    let points: Vec<_> = own.vertices.iter().map(|at| (at.x, at.y)).collect();
    assert_eq!(points, [(10.0, 10.0), (35.0, 37.0), (45.0, 37.0)]);
    let other = sent(SHAFT, &["1AF", "1B2"], &json!({"by": [1.0, 1.0]}));
    assert_eq!(other.applied, 0);
}

pub(super) fn placed(bytes: &[u8], kind: &str, handles: &[&str], params: &Value) -> arc::Edited {
    let op: SheetOp = serde_json::from_value(json!({
        "id": "1", "author": "user", "kind": kind, "handles": handles, "params": params
    }))
    .unwrap();
    arc::sheet_edit(bytes, "dxf", None, &[op]).unwrap()
}

fn drawn(scene: &Value) -> Vec<Value> {
    let model = scene["m"].as_array().into_iter().flatten();
    let all = scene["e"].as_array().unwrap().iter().chain(model);
    all.filter(|own| own["fm"].is_array()).cloned().collect()
}

fn numbers(value: &Value) -> Vec<f64> {
    let all = value.as_array().unwrap().iter();
    all.map(|own| own.as_f64().unwrap()).collect()
}

#[test]
fn a_leader_moves_whole_and_its_copy_holds_the_copied_text() {
    let (bytes, words, leader) = noted();
    let moved = placed(
        &bytes,
        "move",
        &[&words, &leader],
        &json!({"dx": 5.0, "dy": 7.0}),
    );
    assert_eq!(moved.applied, 1, "{:?}", moved.dropped);
    let after = shown(&moved.bytes, &[&words, &leader]);
    assert_eq!(numbers(&after[0]["item"]["p"]), [47.0, 38.0]);
    assert_eq!(
        numbers(&after[1]["item"]["p"]),
        [15.0, 17.0, 35.0, 37.0, 45.0, 37.0]
    );
    assert_eq!(after[1]["item"]["tie"], json!(words));

    let params = json!({"dx": 100.0, "dy": 0.0, "new_handles": ["~a", "~b"]});
    let copied = placed(&bytes, "copy", &[&words, &leader], &params);
    assert_eq!(copied.applied, 1, "{:?}", copied.dropped);
    let (text, line) = (&copied.handle_map["~a"], &copied.handle_map["~b"]);
    let pair = shown(&copied.bytes, &[text, line, &leader]);
    assert_eq!(
        numbers(&pair[1]["item"]["p"]),
        [110.0, 10.0, 130.0, 30.0, 140.0, 30.0]
    );
    assert_eq!(pair[1]["item"]["tie"], json!(text));
    assert_eq!(pair[2]["item"]["tie"], json!(words));
}

#[test]
fn a_dimension_moves_and_copies_with_its_picture() {
    let scene = scene_of(SHAFT);
    let sizes: Vec<Value> = drawn(&scene).into_iter().step_by(4).collect();
    assert!(sizes.len() > 5);
    let shift = |values: &Value| -> Vec<f64> {
        let by = [30.0, -4.0].into_iter().cycle();
        numbers(values).iter().zip(by).map(|(a, b)| a + b).collect()
    };
    let near = |a: &[f64], b: &[f64]| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
    };
    for own in sizes {
        let handle = own["h"].as_str().unwrap();
        let before = state(&scene, handle);
        let by = json!({"dx": 30.0, "dy": -4.0});
        let moved = placed(SHAFT, "move", &[handle], &by);
        assert_eq!(moved.applied, 1, "{handle} {:?}", moved.dropped);
        let named = json!({"dx": 30.0, "dy": -4.0, "new_handles": ["~a"]});
        let copied = placed(SHAFT, "copy", &[handle], &named);
        assert_eq!(copied.applied, 1, "{handle} {:?}", copied.dropped);
        let there = [
            state(&scene_of(&moved.bytes), handle),
            state(&scene_of(&copied.bytes), &copied.handle_map["~a"]),
        ];
        for after in &there {
            assert!(
                near(&numbers(&after["item"]["p"]), &shift(&own["p"])),
                "{handle}"
            );
            assert_eq!(after["item"]["m"], before["item"]["m"], "{handle}");
            assert_eq!(after["item"]["ov"], before["item"]["ov"], "{handle}");
            assert_eq!(after["item"]["dl"], before["item"]["dl"], "{handle}");
            let (was, now) = (&before["block"], &after["block"]);
            let (was, now) = (was.as_array().unwrap(), now.as_array().unwrap());
            assert_eq!(was.len(), now.len(), "{handle}");
            for (was, now) in was.iter().zip(now) {
                let (was, now) = (&was["p"], &now["p"]);
                assert!(near(&numbers(now), &shift(was)), "{handle} {was} {now}");
            }
        }
        let kept = state(&scene_of(&copied.bytes), handle);
        assert_eq!(kept, before, "{handle}");
    }
}

#[test]
fn a_dimension_tells_the_distance_of_its_style() {
    let sizes = drawn(&scene_of(SHAFT));
    let rows: Vec<f64> = sizes.iter().filter_map(|own| own["dl"].as_f64()).collect();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|own| (own - 8.0).abs() < 1e-9), "{rows:?}");
}
