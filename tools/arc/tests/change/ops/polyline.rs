use serde_json::{Value, json};

use super::studio::{close, scene_of};
use super::suite::old_polyline_with;
use crate::ops::ops;

fn old_polyline() -> (Vec<u8>, String, String) {
    old_polyline_with(0, 0)
}

fn words(bytes: &[u8], word: &str) -> usize {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|line| line.trim() == word)
        .count()
}

fn handles_unique_below_seed(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let pairs: Vec<(&str, &str)> = lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[a, b]| (*a, *b))
        .collect();
    let seed = pairs
        .iter()
        .position(|pair| *pair == ("9", "$HANDSEED"))
        .map(|at| u64::from_str_radix(pairs[at + 1].1, 16).unwrap())
        .unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let header = pairs
        .iter()
        .position(|pair| *pair == ("0", "ENDSEC"))
        .unwrap();
    for (code, value) in &pairs[header..] {
        if *code == "5" {
            let handle = u64::from_str_radix(value, 16).unwrap();
            assert!(seen.insert(handle), "handle {value} twice");
            assert!(handle < seed, "handle {value} at or past the seed {seed:X}");
        }
    }
}

fn drawn_at(bytes: &[u8], handle: &str) -> Value {
    let scene = scene_of(bytes);
    scene["e"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["h"] == json!(handle))
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn an_old_polyline_moves_copies_and_deletes_with_its_vertices() {
    let (bytes, poly, line) = old_polyline();
    assert_eq!(words(&bytes, "VERTEX"), 3);
    assert_eq!(words(&bytes, "LWPOLYLINE"), 0);
    let run = |op: Value| arc::sheet_edit(&bytes, "dxf", None, &ops(json!([op]))).unwrap();

    let moved = run(json!({"id": "1", "author": "user", "kind": "move",
        "handles": [poly], "params": {"dx": 3, "dy": 0}}));
    assert_eq!(moved.applied, 1, "{:?}", moved.dropped);
    assert_eq!(
        [
            words(&moved.bytes, "POLYLINE"),
            words(&moved.bytes, "VERTEX"),
            words(&moved.bytes, "SEQEND"),
            words(&moved.bytes, "LWPOLYLINE"),
        ],
        [0, 0, 0, 1]
    );
    let shifted = drawn_at(&moved.bytes, &poly);
    assert!(
        close(&json!([3, 0, 13, 0, 13, 5]), shifted.get("p"), 1e-9),
        "{shifted}"
    );
    let kept = drawn_at(&moved.bytes, &line);
    assert!(close(&json!([0, 20, 5, 20]), kept.get("p"), 1e-9), "{kept}");
    handles_unique_below_seed(&moved.bytes);

    let copied = run(json!({"id": "1", "author": "user", "kind": "copy",
        "handles": [poly], "params": {"dx": 0, "dy": 7, "new_handles": ["~1.0"]}}));
    assert_eq!(copied.applied, 1, "{:?}", copied.dropped);
    assert_eq!(
        [
            words(&copied.bytes, "POLYLINE"),
            words(&copied.bytes, "VERTEX"),
            words(&copied.bytes, "SEQEND"),
            words(&copied.bytes, "LWPOLYLINE"),
        ],
        [1, 3, 1, 1]
    );
    let copy = drawn_at(&copied.bytes, &copied.handle_map["~1.0"]);
    assert!(
        close(&json!([0, 7, 10, 7, 10, 12]), copy.get("p"), 1e-9),
        "{copy}"
    );
    handles_unique_below_seed(&copied.bytes);

    let gone = run(json!({"id": "1", "author": "user", "kind": "delete",
        "handles": [poly], "params": {}}));
    assert_eq!(gone.applied, 1, "{:?}", gone.dropped);
    assert_eq!(
        [
            words(&gone.bytes, "POLYLINE"),
            words(&gone.bytes, "VERTEX"),
            words(&gone.bytes, "SEQEND"),
            words(&gone.bytes, "LWPOLYLINE"),
        ],
        [0, 0, 0, 0]
    );
    assert!(drawn_at(&gone.bytes, &line).is_object());
    handles_unique_below_seed(&gone.bytes);
}

#[test]
fn an_old_polyline_takes_an_offset_and_a_corner_round() {
    let (bytes, poly, line) = old_polyline();
    let run = |op: Value| arc::sheet_edit(&bytes, "dxf", None, &ops(json!([op]))).unwrap();

    let offset = run(json!({"id": "1", "author": "user", "kind": "replace",
        "handles": [poly], "params": {"cmd": "offset", "distance": 1, "new_handles": ["~1.0"]}}));
    assert_eq!(offset.applied, 1, "{:?}", offset.dropped);
    assert_eq!(words(&offset.bytes, "VERTEX"), 3);
    assert!(drawn_at(&offset.bytes, &offset.handle_map["~1.0"]).is_object());
    handles_unique_below_seed(&offset.bytes);

    let rounded = run(json!({"id": "1", "author": "user", "kind": "replace",
        "handles": [poly], "params": {"cmd": "round_vertex", "index": 1, "radius": 1}}));
    assert_eq!(rounded.applied, 1, "{:?}", rounded.dropped);
    assert_eq!(
        [
            words(&rounded.bytes, "VERTEX"),
            words(&rounded.bytes, "LWPOLYLINE")
        ],
        [0, 1]
    );
    let shape = drawn_at(&rounded.bytes, &poly);
    assert_eq!(shape["p"].as_array().map(Vec::len), Some(8), "{shape}");
    assert!(drawn_at(&rounded.bytes, &line).is_object());
    handles_unique_below_seed(&rounded.bytes);
}

fn kinds_of(bytes: &[u8]) -> [usize; 4] {
    ["POLYLINE", "VERTEX", "SEQEND", "LWPOLYLINE"].map(|word| words(bytes, word))
}

fn refused(bytes: &[u8], op: Value) -> String {
    match arc::sheet_edit(bytes, "dxf", None, &ops(json!([op]))) {
        Ok(done) => {
            assert_eq!(done.applied, 0, "this edit should not land");
            format!("{:?}", done.dropped)
        }
        Err(err) => err,
    }
}

#[test]
fn an_old_fitted_polyline_deletes_whole_and_refuses_other_edits() {
    let (bytes, poly, line) = old_polyline_with(4, 16);
    assert_eq!(kinds_of(&bytes), [1, 3, 1, 0]);
    let gone = arc::sheet_edit(
        &bytes,
        "dxf", None,
        &ops(json!([{"id": "1", "author": "user", "kind": "delete", "handles": [poly], "params": {}}])),
    )
    .unwrap();
    assert_eq!(gone.applied, 1, "{:?}", gone.dropped);
    assert_eq!(kinds_of(&gone.bytes), [0, 0, 0, 0]);
    assert!(drawn_at(&gone.bytes, &line).is_object());
    handles_unique_below_seed(&gone.bytes);

    let moved = refused(
        &bytes,
        json!({"id": "1", "author": "user", "kind": "move",
        "handles": [poly], "params": {"dx": 1, "dy": 0}}),
    );
    assert!(moved.contains("fitted"), "{moved}");
    let trim = refused(
        &bytes,
        json!({"id": "1", "author": "user", "kind": "replace",
        "handles": [line], "params": {"cmd": "trim", "edges": [poly], "x": 1, "y": 20}}),
    );
    assert!(trim.contains("fitted"), "{trim}");
}

#[test]
fn an_old_polyline_kept_whole_by_the_writer_takes_props_but_not_a_move() {
    let (bytes, poly, _) = old_polyline_with(0, 2);
    let layered = arc::sheet_edit(
        &bytes,
        "dxf",
        None,
        &ops(
            json!([{"id": "1", "author": "user", "kind": "set_props", "handles": [poly],
            "params": {"layer": "B"}}]),
        ),
    )
    .unwrap();
    assert_eq!(layered.applied, 1, "{:?}", layered.dropped);
    assert_eq!(kinds_of(&layered.bytes), [1, 3, 1, 0]);
    let text = String::from_utf8_lossy(&layered.bytes);
    let run: Vec<&str> = text
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "POLYLINE")
        .take_while(|line| *line != "LINE")
        .collect();
    let layers: Vec<&str> = run
        .windows(2)
        .filter(|pair| pair[0] == "8")
        .map(|pair| pair[1])
        .collect();
    assert_eq!(layers, ["B"; 5], "{run:?}");
    handles_unique_below_seed(&layered.bytes);

    let moved = refused(
        &bytes,
        json!({"id": "1", "author": "user", "kind": "move",
        "handles": [poly], "params": {"dx": 1, "dy": 0}}),
    );
    assert!(moved.contains("keeps as one"), "{moved}");

    let rounded = arc::sheet_edit(
        &bytes,
        "dxf",
        None,
        &ops(
            json!([{"id": "1", "author": "user", "kind": "replace", "handles": [poly],
            "params": {"cmd": "round_vertex", "index": 1, "radius": 1}}]),
        ),
    )
    .unwrap();
    assert_eq!(rounded.applied, 1, "{:?}", rounded.dropped);
    assert_eq!(kinds_of(&rounded.bytes), [0, 0, 0, 1]);
    handles_unique_below_seed(&rounded.bytes);
}
