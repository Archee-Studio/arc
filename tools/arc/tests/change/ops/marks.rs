use std::path::Path;

use arc_geom::sheet::ops::SheetOp;
use serde_json::{Value, json};

use super::studio::{close, scene_of};
use super::suite::fixture;

const SHAFT: &[u8] = include_bytes!("../../sheets/shaft-a3.dxf");
const SHEET: &[u8] = include_bytes!("../../sheets/sheet.dxf");
const KEPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compiler/geom/tests/annotations"
);
const SHAFT_PART: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts/shaft.arcl");
const FITTED: &[u8] = include_bytes!("../../sheets/fitted.dxf");
const PLATE: &[u8] = include_bytes!("../../sheets/plate.dxf");
const CHOSEN: [&str; 11] = [
    "CB", "DF", "EF", "117", "162", "6D4", "6E5", "779", "788", "737", "751",
];

fn item<'a>(scene: &'a Value, handle: &str) -> &'a Value {
    let all = scene["e"].as_array().unwrap().iter();
    let model = scene["m"].as_array().into_iter().flatten();
    all.chain(model)
        .find(|own| own["h"] == json!(handle))
        .unwrap()
}

fn block<'a>(scene: &'a Value, item: &Value) -> &'a Value {
    let mut all = scene["b"].as_array().unwrap().iter();
    &all.find(|own| own["n"] == item["bk"]).unwrap()["e"]
}

pub(super) fn state(scene: &Value, handle: &str) -> Value {
    let own = item(scene, handle);
    if own["bk"].is_null() {
        return json!({"item": own});
    }
    json!({"item": own, "block": block(scene, own)})
}

pub(super) fn sent(bytes: &[u8], handle: &str, params: &Value) -> arc::Edited {
    let mut params = params.clone();
    params["cmd"] = json!("set_dim");
    let op: SheetOp = serde_json::from_value(json!({
        "id": "1", "author": "user", "kind": "replace", "handles": [handle], "params": params
    }))
    .unwrap();
    arc::sheet_edit(bytes, "dxf", None, &[op]).unwrap()
}

pub(super) fn ran(name: &str, bytes: &[u8], handle: &str, params: &Value) -> Value {
    let edited = sent(bytes, handle, params);
    let mut case = json!({"name": name, "params": params});
    if let Some(dropped) = edited.dropped.first() {
        case["refused"] = json!(dropped.reason);
    } else {
        case["after"] = state(&scene_of(&edited.bytes), handle);
    }
    case
}

pub(super) fn straights(scene: &Value) -> Vec<Value> {
    let all = scene["e"].as_array().unwrap().iter();
    let model = scene["m"].as_array().into_iter().flatten();
    all.chain(model)
        .filter(|own| {
            own["t"] == "D"
                && own["fm"].is_array()
                && matches!(own["dt"].as_u64(), Some(0 | 1 | 3 | 4))
        })
        .cloned()
        .collect()
}

fn pair(own: &Value, at: usize) -> [f64; 2] {
    [own[at].as_f64().unwrap(), own[at + 1].as_f64().unwrap()]
}

fn across(own: &Value) -> [f64; 2] {
    let turn = if own["dt"] == json!(1) {
        let ([ax, ay], [bx, by]) = (pair(&own["p"], 0), pair(&own["p"], 2));
        (by - ay).atan2(bx - ax)
    } else {
        own["ro"].as_f64().unwrap_or(0.0).to_radians()
    };
    [turn.cos(), turn.sin()]
}

fn pushed([x, y]: [f64; 2], [ux, uy]: [f64; 2], along: f64, off: f64) -> [f64; 2] {
    [
        along.mul_add(ux, off.mul_add(-uy, x)),
        along.mul_add(uy, off.mul_add(ux, y)),
    ]
}

fn rounds(own: &Value, words: Option<[f64; 2]>) -> Vec<(&'static str, Value)> {
    let (a, b) = (pair(&own["p"], 0), pair(&own["p"], 2));
    let long = (b[0] - a[0]).hypot(b[1] - a[1]);
    let way = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
    let mut asks = vec![
        ("larger", json!({"to": pushed(b, way, long * 0.5, 0.0)})),
        ("smaller", json!({"to": pushed(b, way, long * -0.4, 0.0)})),
        (
            "turned",
            json!({"to": pushed(a, way, long * 0.8, long * 0.6)}),
        ),
        (
            "centre",
            json!({"from": pushed(a, way, long * -0.3, long * 0.2)}),
        ),
        ("prefix", json!({"text": "2x<>"})),
        ("fit", json!({"text": "", "post": "<> H7/k6"})),
        ("typed", json!({"text": "ABC"})),
        ("measured", json!({"text": ""})),
    ];
    if let Some(at) = words {
        asks.push(("words", json!({"words": [at[0] + 3.0, at[1] + 6.0]})));
        let over = [2.0f64.mul_add(a[0], -at[0]), 2.0f64.mul_add(a[1], -at[1])];
        asks.push(("words over", json!({"words": over})));
    }
    asks
}

fn asks(own: &Value, pieces: &Value) -> Vec<(&'static str, Value)> {
    if own["dt"].as_u64() > Some(2) {
        let mut pieces = pieces.as_array().unwrap().iter();
        let words = pieces.find(|own| own["t"] == "M" || own["t"] == "T");
        return rounds(own, words.map(|own| pair(&own["p"], 0)));
    }
    let way = across(own);
    let (a, b) = (pair(&own["p"], 0), pair(&own["p"], 2));
    let line = pair(&own["at"], 0);
    let along = (b[0] - a[0]).mul_add(way[0], (b[1] - a[1]) * way[1]);
    let far = |k: f64| (along.abs() * k - along.abs()) * along.signum();
    let mut asks = vec![
        ("line out", json!({"line": pushed(line, way, 0.0, 6.0)})),
        (
            "line across",
            json!({"line": pushed(line, way, 0.0, -40.0)}),
        ),
        ("longer", json!({"to": pushed(b, way, far(1.5), 0.0)})),
        (
            "short",
            json!({"to": pushed(b, way, far(1.2 / along.abs()), 0.0)}),
        ),
        ("first point", json!({"from": pushed(a, way, -3.25, 2.0)})),
        ("prefix", json!({"text": "2x<>"})),
        ("fit", json!({"text": "", "post": "%%c<> H7/k6"})),
        ("typed", json!({"text": "ABC"})),
        ("measured", json!({"text": ""})),
        (
            "deviations",
            json!({"text": "", "post": "%%c<> k6 {\\H0.6x;\\S+0,018^+0,002;}"}),
        ),
    ];
    let mut pieces = pieces.as_array().unwrap().iter();
    if let Some(words) = pieces.find(|own| own["t"] == "M" || own["t"] == "T") {
        let to = pushed(pair(&words["p"], 0), way, 2.0, 1.5);
        asks.push(("words", json!({"words": to})));
    }
    asks
}

fn drawn(bytes: &[u8], source: &str, chosen: &[&str]) -> Vec<(String, Value)> {
    let scene = scene_of(bytes);
    let mut out = Vec::new();
    for own in straights(&scene) {
        let handle = own["h"].as_str().unwrap();
        if !chosen.is_empty() && !chosen.contains(&handle) {
            continue;
        }
        let before = state(&scene, handle);
        let cases: Vec<Value> = asks(&own, &before["block"])
            .iter()
            .map(|(name, ask)| ran(name, bytes, handle, ask))
            .collect();
        out.push((
            format!("{source}-{}", handle.to_lowercase()),
            json!({"before": before, "cases": cases}),
        ));
    }
    out
}

pub(super) fn plain() -> Vec<(&'static str, Vec<u8>)> {
    let plain = |dm: &str, p: Value, at: Value| {
        json!({
            "layers": [{"n": "DIM", "lw": 25, "lt": "Continuous", "c": 7}],
            "items": [{"h": "a", "t": "D", "dm": dm, "p": p, "at": at, "l": 0}]
        })
    };
    let cases = [
        (
            "level",
            plain("linear", json!([0, 0, 40, 10]), json!([20, 30])),
        ),
        (
            "upright",
            plain("linear", json!([0, 0, 10, 40]), json!([-20, 20])),
        ),
        (
            "aligned",
            plain("aligned", json!([0, 0, 40, 30]), json!([10, 30])),
        ),
        (
            "radius",
            plain("radius", json!([0, 0, 12, 16]), json!([24, 32])),
        ),
        (
            "bore",
            plain("diameter", json!([0, 0, 12, 16]), json!([30, 28])),
        ),
    ];
    cases
        .into_iter()
        .map(|(name, case)| (name, fixture(&case).0))
        .collect()
}

fn made() -> Vec<(String, Value)> {
    let all = plain().into_iter();
    all.flat_map(|(name, bytes)| drawn(&bytes, name, &[]))
        .collect()
}

fn printed() -> Vec<u8> {
    let out = crate::place::own(module_path!()).join("printed.dxf");
    let ran = std::process::Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", SHAFT_PART, "--to", "dxf", "-o"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(ran.status.success(), "{ran:?}");
    std::fs::read(out).unwrap()
}

fn wanted() -> Vec<(String, Value)> {
    let mut all = made();
    all.extend(drawn(FITTED, "fitted", &["82"]));
    all.extend(drawn(SHAFT, "shaft", &CHOSEN));
    all.extend(drawn(SHEET, "sheet", &[]));
    all.extend(drawn(PLATE, "plate", &[]));
    all
}

pub(super) fn matches(kept: &Value, drawn: &Value) -> bool {
    match (kept, drawn) {
        (Value::Object(kept), Value::Object(drawn)) => {
            kept.len() == drawn.len()
                && kept.iter().all(|(key, kept)| {
                    drawn.get(key).is_some_and(|drawn| {
                        if key == "ro" {
                            let turn = kept.as_f64().unwrap() - drawn.as_f64().unwrap();
                            ((turn + 180.0).rem_euclid(360.0) - 180.0).abs() < 1e-4
                        } else {
                            matches(kept, drawn)
                        }
                    })
                })
        }
        (Value::Array(kept), Value::Array(drawn)) => {
            kept.len() == drawn.len() && kept.iter().zip(drawn).all(|(a, b)| matches(a, b))
        }
        _ => close(kept, Some(drawn), 1e-4),
    }
}

#[test]
fn a_size_with_a_tolerance_is_edited_on_the_sheet_arc_prints_today() {
    let sheet = printed();
    let scene = scene_of(&sheet);
    let fitted = |own: &&Value| own["ov"].as_str().is_some_and(|text| text.contains("\\S"));
    let all = straights(&scene);
    let sizes: Vec<&Value> = all.iter().filter(fitted).collect();
    assert!(!sizes.is_empty());
    for own in sizes {
        let far = pushed(pair(&own["p"], 2), across(own), 5.0, 0.0);
        let case = ran(
            "longer",
            &sheet,
            own["h"].as_str().unwrap(),
            &json!({"to": far}),
        );
        assert_eq!(case["refused"], Value::Null, "{own}");
        let words = case["after"]["block"].as_array().unwrap().iter();
        assert_eq!(words.filter(|one| one["t"] == "M").count(), 1, "{case}");
    }
}

#[test]
fn an_edited_annotation_is_drawn_as_the_page_draws_it() {
    let wanted = wanted();
    if std::env::var_os("ANNOTATIONS").is_some() {
        std::fs::create_dir_all(KEPT).unwrap();
        for (name, own) in &wanted {
            let text = serde_json::to_string(own)
                .unwrap()
                .replace("{\"h\"", "\n{\"h\"");
            std::fs::write(Path::new(KEPT).join(format!("{name}.json")), text).unwrap();
        }
    }
    let files = std::fs::read_dir(KEPT).unwrap().count();
    assert_eq!(files, wanted.len());
    assert!(files >= 20);
    for (name, own) in &wanted {
        let text = std::fs::read_to_string(Path::new(KEPT).join(format!("{name}.json"))).unwrap();
        let kept: Value = serde_json::from_str(&text).unwrap();
        assert!(matches(&kept, own), "{name}\nkept {kept}\ndrawn {own}");
    }
}
