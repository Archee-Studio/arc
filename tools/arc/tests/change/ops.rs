mod batch;
mod callouts;
mod marks;
mod placing;
mod polyline;
mod rhythm;
mod studio;
use crate::suite;
mod swings;
mod ties;
mod turns;

use std::collections::BTreeMap;

use acadrust::entities::{BoundaryEdge, EntityType, Line};
use acadrust::{CadDocument, DxfReader, DxfWriter, Vector3};
use arc_geom::sheet::ops::SheetOp;
use serde_json::{Value, json};

use studio::{close, scene_of};
use suite::fixture;

#[test]
fn a_moved_line_leaves_every_other_record_as_it_was() {
    let case = json!({
        "layers": [{"n": "OUTLINE", "lw": 50, "lt": "Continuous", "c": 7}],
        "items": [
            {"h": "a", "t": "L", "p": [0, 0, 10, 0], "l": 0},
            {"h": "b", "t": "C", "p": [40, 40], "r": 5, "l": 0}
        ]
    });
    let (bytes, handles, _) = fixture(&case);
    let op: SheetOp = serde_json::from_value(json!({
        "id": "1", "author": "user", "kind": "move",
        "handles": [handles["a"]], "params": {"dx": 3, "dy": 4}
    }))
    .unwrap();
    let edited = arc::sheet_edit(&bytes, "dxf", None, &[op]).unwrap();
    assert_eq!(edited.applied, 1);
    let (old, new) = (
        String::from_utf8(bytes).unwrap(),
        String::from_utf8(edited.bytes).unwrap(),
    );
    let record = |text: &str, handle: &str| -> String {
        let lines: Vec<&str> = text.lines().collect();
        let pairs: Vec<(&str, &str)> = lines
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[code, value]| (code.trim(), value.trim_end()))
            .collect();
        let at = pairs
            .iter()
            .position(|(code, value)| *code == "5" && *value == handle)
            .unwrap();
        let start = pairs[..at]
            .iter()
            .rposition(|(code, _)| *code == "0")
            .unwrap();
        let end = pairs[at..]
            .iter()
            .position(|(code, _)| *code == "0")
            .unwrap()
            + at;
        pairs[start..end]
            .iter()
            .map(|(code, value)| format!("{code}={value}"))
            .collect::<Vec<_>>()
            .join("|")
    };
    let scene = scene_of(new.as_bytes());
    let moved = scene["e"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["h"] == json!(handles["a"]))
        .unwrap();
    assert!(
        close(&json!([3, 4, 13, 4]), moved.get("p"), 1e-6),
        "{moved}"
    );
    assert_eq!(record(&old, &handles["b"]), record(&new, &handles["b"]));
    assert_ne!(record(&old, &handles["a"]), record(&new, &handles["a"]));
    let changed = old.lines().zip(new.lines()).filter(|(a, b)| a != b).count();
    assert_eq!(old.lines().count(), new.lines().count());
    assert!(changed <= 4, "{changed}");
}

#[test]
fn a_failed_op_leaves_the_batch_and_the_drawing_whole() {
    let case = json!({
        "layers": [{"n": "OUTLINE", "lw": 50, "lt": "Continuous", "c": 7}],
        "items": [{"h": "a", "t": "L", "p": [0, 0, 10, 0], "l": 0}]
    });
    let (bytes, handles, _) = fixture(&case);
    let ops: Vec<SheetOp> = serde_json::from_value(json!([
        {"id": "1", "author": "user", "kind": "copy", "handles": [handles["a"]],
         "params": {"dx": 0, "dy": 5, "new_handles": ["~1.0"]}},
        {"id": "2", "author": "user", "kind": "set_props", "handles": ["~1.0"],
         "params": {"layer": "NOPE"}},
        {"id": "3", "author": "user", "kind": "rotate", "handles": ["~1.0"],
         "params": {"angle": 90, "cx": 0, "cy": 5}},
        {"id": "4", "author": "user", "kind": "delete", "handles": ["FFFFF"], "params": {}}
    ]))
    .unwrap();
    let edited = arc::sheet_edit(&bytes, "dxf", None, &ops).unwrap();
    assert_eq!(edited.applied, 2);
    let dropped: Vec<&str> = edited.dropped.iter().map(|drop| drop.op.as_str()).collect();
    assert_eq!(dropped, ["2", "4"]);
    let copy = &edited.handle_map["~1.0"];
    let scene = scene_of(&edited.bytes);
    let lines: Vec<&Value> = scene["e"].as_array().unwrap().iter().collect();
    let turned = lines.iter().find(|item| item["h"] == json!(copy)).unwrap();
    assert!(
        close(&json!([0, 5, 0, 15]), turned.get("p"), 1e-6),
        "{turned}"
    );
    assert_eq!(lines.len(), 2);
}

fn one_line() -> (Vec<u8>, BTreeMap<String, String>) {
    let case = json!({
        "layers": [
            {"n": "OUTLINE", "lw": 50, "lt": "Continuous", "c": 7},
            {"n": "HIDDEN", "lw": 25, "lt": "Continuous", "c": 2}
        ],
        "items": [
            {"h": "a", "t": "L", "p": [0, 0, 10, 0], "l": 0},
            {"h": "b", "t": "C", "p": [40, 40], "r": 5, "l": 0}
        ]
    });
    let (bytes, handles, _) = fixture(&case);
    (bytes, handles)
}

fn ops(value: Value) -> Vec<SheetOp> {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_copy_names_every_copy_or_none_and_never_an_existing_handle() {
    let (bytes, handles) = one_line();
    let edited = arc::sheet_edit(
        &bytes,
        "dxf",
        None,
        &ops(json!([
            {"id": "1", "author": "user", "kind": "copy", "handles": [handles["a"], handles["b"]],
             "params": {"dx": 0, "dy": 5, "new_handles": ["~1.0"]}},
            {"id": "2", "author": "user", "kind": "copy", "handles": [handles["a"]],
             "params": {"dx": 0, "dy": 5, "new_handles": [handles["b"]]}},
            {"id": "3", "author": "user", "kind": "copy", "handles": [handles["a"], handles["b"]],
             "params": {"dx": 0, "dy": 5}}
        ])),
    )
    .unwrap();
    let dropped: Vec<&str> = edited.dropped.iter().map(|drop| drop.op.as_str()).collect();
    assert_eq!(dropped, ["1", "2"]);
    assert_eq!(edited.applied, 1);
    assert!(edited.handle_map.is_empty());
    let scene = scene_of(&edited.bytes);
    let shifted = scene["e"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| close(&json!([0, 5, 10, 5]), item.get("p"), 1e-6))
        .count();
    assert_eq!(shifted, 1, "{scene}");
}

#[test]
fn a_hatch_ring_without_area_is_refused() {
    let (bytes, _) = one_line();
    let edited = arc::sheet_edit(
        &bytes,
        "dxf", None,
        &ops(json!([
            {"id": "1", "author": "user", "kind": "create", "handles": [],
             "params": {"cmd": "hatch", "new_handles": ["~1.0"], "items": [
                {"t": "H", "ls": [[0, 0, 10, 0, 20, 0, 0, 0]], "pn": "SOLID", "layer": "OUTLINE"}]}},
            {"id": "2", "author": "user", "kind": "create", "handles": [],
             "params": {"cmd": "hatch", "new_handles": ["~2.0"], "items": [
                {"t": "H", "ls": [[0, 0, 10, 0, 10, 10, 0, 10, 0, 0], [2, 2, 4, 2, 4, 4]],
                 "pn": "SOLID", "layer": "OUTLINE"}]}}
        ])),
    )
    .unwrap();
    let dropped: Vec<&str> = edited.dropped.iter().map(|drop| drop.op.as_str()).collect();
    assert_eq!(dropped, ["1"]);
    assert_eq!(edited.applied, 1);
    let doc = DxfReader::from_reader(std::io::Cursor::new(edited.bytes))
        .and_then(DxfReader::read)
        .unwrap();
    let hatch = doc
        .entities()
        .find_map(|entity| match entity {
            EntityType::Hatch(own) => Some(own.clone()),
            _ => None,
        })
        .unwrap();
    let flags: Vec<u32> = hatch.paths.iter().map(|path| path.flags.bits()).collect();
    assert_eq!(flags, [3, 2]);
    let BoundaryEdge::Polyline(outer) = &hatch.paths[0].edges[0] else {
        panic!("the outer ring is a polyline");
    };
    assert_eq!(outer.vertices.len(), 4);
}

#[test]
fn a_new_current_layer_lands_in_a_header_that_had_none() {
    let (bytes, _) = one_line();
    let text = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.trim() == "$CLAYER")
        .unwrap();
    let stripped: String = lines
        .iter()
        .enumerate()
        .filter(|(index, _)| !(at - 1..=at + 2).contains(index))
        .map(|(_, line)| format!("{line}\n"))
        .collect();
    assert!(!stripped.contains("$CLAYER"));
    let edited = arc::sheet_edit(
        stripped.as_bytes(),
        "dxf",
        None,
        &ops(
            json!([{"id": "1", "author": "user", "kind": "layer", "handles": [],
            "params": {"action": "current", "name": "HIDDEN"}}]),
        ),
    )
    .unwrap();
    assert_eq!(edited.applied, 1, "{:?}", edited.dropped);
    let out = String::from_utf8(edited.bytes).unwrap();
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    let at = lines.iter().position(|line| *line == "$CLAYER").unwrap();
    assert_eq!(lines[at + 1..=at + 2], ["8", "HIDDEN"]);
    let ends = lines.iter().position(|line| *line == "ENDSEC").unwrap();
    assert!(at < ends);
}

#[test]
fn a_file_without_a_header_still_takes_new_entities() {
    let (bytes, handles) = one_line();
    let text = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let name = lines
        .iter()
        .position(|line| line.trim() == "HEADER")
        .unwrap();
    let end = name
        + lines[name..]
            .iter()
            .position(|line| line.trim() == "ENDSEC")
            .unwrap();
    let bare: String = lines
        .iter()
        .enumerate()
        .filter(|(index, _)| !(name - 3..=end).contains(index))
        .map(|(_, line)| format!("{line}\n"))
        .collect();
    assert!(!bare.contains("$HANDSEED"));
    let edited = arc::sheet_edit(
        bare.as_bytes(),
        "dxf",
        None,
        &ops(
            json!([{"id": "1", "author": "user", "kind": "copy", "handles": [handles["a"]],
            "params": {"dx": 0, "dy": 5, "new_handles": ["~1.0"]}}]),
        ),
    )
    .unwrap();
    assert_eq!(edited.applied, 1, "{:?}", edited.dropped);
    let scene = scene_of(&edited.bytes);
    let copy = scene["e"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["h"] == json!(edited.handle_map["~1.0"]))
        .unwrap();
    assert!(close(&json!([0, 5, 10, 5]), copy.get("p"), 1e-6), "{copy}");
}

fn dimension_of(bytes: &[u8], handle: &str) -> (String, f64) {
    let doc = DxfReader::from_reader(std::io::Cursor::new(bytes.to_vec()))
        .and_then(DxfReader::read)
        .unwrap();
    let handle = acadrust::Handle::new(u64::from_str_radix(handle, 16).unwrap());
    let Some(EntityType::Dimension(size)) = doc.get_entity(handle) else {
        panic!("{handle:?} is not a dimension");
    };
    let base = size.base();
    let words = doc
        .block_records
        .get(&base.block_name)
        .map(|own| own.entity_handles.clone())
        .unwrap_or_default()
        .iter()
        .find_map(|at| match doc.get_entity(*at) {
            Some(EntityType::Text(own)) => Some(own.height),
            _ => None,
        })
        .unwrap();
    (base.style_name.clone(), words)
}

#[test]
fn a_dimension_takes_the_drawings_own_style_and_keeps_it_on_refit() {
    let mut doc = CadDocument::new();
    doc.dim_styles
        .add(acadrust::tables::DimStyle::new("ISO-25"))
        .unwrap();
    doc.header.current_dimstyle_name = "ISO-25".to_owned();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let made = arc::sheet_edit(
        &bytes,
        "dxf",
        None,
        &ops(
            json!([{"id": "1", "author": "user", "kind": "create", "handles": [],
            "params": {"cmd": "dimension", "new_handles": ["~1.0"], "items": [
                {"t": "D", "dm": "linear", "p": [0, 0, 40, 0], "at": [20, 10], "layer": "0"}]}}]),
        ),
    )
    .unwrap();
    assert_eq!(made.applied, 1, "{:?}", made.dropped);
    let handle = made.handle_map["~1.0"].clone();
    assert_eq!(
        dimension_of(&made.bytes, &handle),
        ("ISO-25".to_owned(), 3.5)
    );

    let refit = arc::sheet_edit(
        &made.bytes,
        "dxf",
        None,
        &ops(
            json!([{"id": "2", "author": "user", "kind": "replace", "handles": [handle],
            "params": {"cmd": "geometry", "items": [
                {"t": "D", "dm": "linear", "p": [0, 0, 60, 0], "at": [30, 12], "layer": "0"}]}}]),
        ),
    )
    .unwrap();
    assert_eq!(refit.applied, 1, "{:?}", refit.dropped);
    assert_eq!(
        dimension_of(&refit.bytes, &handle),
        ("ISO-25".to_owned(), 3.5)
    );
}

#[test]
fn new_items_land_in_the_space_the_person_is_looking_at() {
    let mut doc = CadDocument::new();
    let line = |y: f64| Line::from_points(Vector3::new(0.0, y, 0.0), Vector3::new(9.0, y, 0.0));
    doc.add_entity(EntityType::Line(line(1.0))).unwrap();
    let mut on_paper = EntityType::Line(line(2.0));
    on_paper.common_mut().owner_handle = doc.header.paper_space_block_handle;
    doc.add_entity(on_paper).unwrap();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let batch = ops(
        json!([{"id": "1", "author": "user", "kind": "create", "handles": [],
        "params": {"cmd": "line", "new_handles": ["~1.0"], "items": [
            {"t": "L", "p": [0, 5, 9, 5], "layer": "0"}]}}]),
    );
    let path = std::env::temp_dir().join(format!("archee-spaces-{}.dxf", std::process::id()));
    let shown = |bytes: &[u8], view: Option<&str>| -> Value {
        std::fs::write(&path, bytes).unwrap();
        let packed = arc::sheet_scene(&path, view).unwrap().scene;
        serde_json::from_reader(brotli::Decompressor::new(packed.as_slice(), 4096)).unwrap()
    };
    let drawn = |bytes: &[u8], view: &str| shown(bytes, Some(view))["e"].as_array().unwrap().len();
    let names = shown(&bytes, None)["vs"].clone();
    let layout = names[1].as_str().unwrap().to_owned();
    assert_eq!(names, json!(["Model", layout]));
    assert_eq!(shown(&bytes, Some(&layout))["ly"], json!(layout));

    for (view, model, paper) in [
        (None, 2, 1),
        (Some("Model"), 2, 1),
        (Some(layout.as_str()), 1, 2),
    ] {
        let made = arc::sheet_edit(&bytes, "dxf", view, &batch).unwrap();
        assert_eq!(made.applied, 1, "{view:?} {:?}", made.dropped);
        assert_eq!(
            (drawn(&made.bytes, "Model"), drawn(&made.bytes, &layout)),
            (model, paper),
            "{view:?}"
        );
    }
    let only = shown(&bytes, Some(&layout))["e"][0]["h"].clone();
    let wipe = ops(json!([{"id": "2", "author": "user", "kind": "delete",
        "handles": [only], "params": {}}]));
    let wiped = arc::sheet_edit(&bytes, "dxf", Some(&layout), &wipe).unwrap();
    assert_eq!(wiped.applied, 1, "{:?}", wiped.dropped);
    let empty = shown(&wiped.bytes, Some(&layout));
    assert_eq!((&empty["ly"], &empty["e"]), (&json!(layout), &json!([])));
    assert_eq!(empty["vs"], json!(["Model"]));
    let gone = arc::sheet_edit(&bytes, "dxf", Some("no such layout"), &batch).unwrap();
    assert_eq!((gone.applied, gone.dropped.len()), (0, 1));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_reshaped_dimension_keeps_the_text_someone_typed() {
    let mut doc = CadDocument::new();
    let mut own = acadrust::entities::DimensionLinear::horizontal(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(35.0, 0.0, 0.0),
    );
    own.base.text = "%%c<> k6".to_owned();
    let handle = doc
        .add_entity(EntityType::Dimension(Box::new(
            acadrust::entities::Dimension::Linear(own),
        )))
        .unwrap();
    let name = format!("{:X}", handle.value());
    for ext in ["dxf", "dwg"] {
        let bytes = if ext == "dxf" {
            DxfWriter::new(&doc).write_to_vec().unwrap()
        } else {
            acadrust::DwgWriter::write_to_vec(&doc).unwrap()
        };
        let longer = arc::sheet_edit(
            &bytes,
            ext,
            None,
            &ops(
                json!([{"id": "1", "author": "user", "kind": "replace", "handles": [name],
                "params": {"cmd": "geometry", "items": [
                    {"t": "D", "dm": "linear", "p": [0, 0, 40, 0], "at": [20, 10], "layer": "0"}]}}]),
            ),
        )
        .unwrap();
        assert_eq!(longer.applied, 1, "{ext}: {:?}", longer.dropped);
        let back = if ext == "dxf" {
            acadrust::DxfReader::from_reader(std::io::Cursor::new(longer.bytes))
                .and_then(acadrust::DxfReader::read)
                .unwrap()
        } else {
            acadrust::DwgReader::from_stream(std::io::Cursor::new(longer.bytes))
                .read()
                .unwrap()
        };
        let Some(EntityType::Dimension(size)) = back.get_entity(handle) else {
            panic!("{ext}: the dimension is gone");
        };
        assert_eq!(size.base().text, "%%c<> k6", "{ext}");
        let drawn: Vec<_> = back
            .entities_in_block(&size.base().block_name)
            .filter_map(|own| match own {
                EntityType::Text(own) => Some(own.value.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(drawn, ["\u{2300}40 k6"], "{ext}");
    }
}
