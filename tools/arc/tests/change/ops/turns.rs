use std::path::Path;

use serde_json::{Value, json};

use super::callouts::called;
use super::marks::{matches, plain, straights};
use super::studio::scene_of;
use super::swings::{corner, lines};
use super::ties::{noted, placed, shown};

const SHAFT: &[u8] = include_bytes!("../../sheets/shaft-a3.dxf");
const FITTED: &[u8] = include_bytes!("../../sheets/fitted.dxf");
const KEPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compiler/geom/tests/turns"
);

fn ways() -> [(&'static str, &'static str, Value); 10] {
    let turn = |angle: f64| json!({"cx": 7.0, "cy": -3.0, "angle": angle});
    let grow = |factor: f64| json!({"cx": 7.0, "cy": -3.0, "factor": factor});
    let line = |x1: f64, y1: f64| json!({"x0": 5.0, "y0": 2.0, "x1": x1, "y1": y1});
    [
        ("a little", "rotate", turn(30.0)),
        ("a quarter", "rotate", turn(90.0)),
        ("a quarter back", "rotate", turn(-90.0)),
        ("half", "rotate", turn(180.0)),
        ("far", "rotate", turn(205.0)),
        ("twice", "scale", grow(2.0)),
        ("smaller", "scale", grow(0.6)),
        ("left to right", "mirror", line(5.0, 40.0)),
        ("top to bottom", "mirror", line(40.0, 2.0)),
        ("aslant", "mirror", line(30.0, 17.0)),
    ]
}

fn cases(bytes: &[u8], handles: &[&str]) -> Value {
    let cases: Vec<Value> = ways()
        .iter()
        .map(|(name, kind, params)| {
            let edited = placed(bytes, kind, handles, params);
            let mut case = json!({"name": name, "kind": kind, "params": params});
            if let Some(dropped) = edited.dropped.first() {
                case["refused"] = json!(dropped.reason);
            } else {
                case["after"] = shown(&edited.bytes, handles);
            }
            case
        })
        .collect();
    json!({"handles": handles, "before": shown(bytes, handles), "cases": cases})
}

fn wanted() -> Vec<(String, Value)> {
    let mut all = Vec::new();
    for (name, bytes) in plain() {
        for own in straights(&scene_of(&bytes)) {
            let handle = own["h"].as_str().unwrap();
            all.push((name.to_owned(), cases(&bytes, &[handle])));
        }
    }
    for (name, (bytes, handle)) in [
        ("corner", corner(None)),
        ("corner-inline", corner(Some(6.0))),
        ("lines", lines()),
    ] {
        all.push((name.to_owned(), cases(&bytes, &[&handle])));
    }
    for handle in ["CB", "117", "162", "6D4", "779", "737", "751"] {
        let name = format!("shaft-{}", handle.to_lowercase());
        all.push((name, cases(SHAFT, &[handle])));
    }
    all.push(("fitted".to_owned(), cases(FITTED, &["82"])));
    let (bytes, words, leader) = noted();
    all.push(("words".to_owned(), cases(&bytes, &[&words, &leader])));
    all.push(("leader".to_owned(), cases(&bytes, &[&leader])));
    let (bytes, handles) = called();
    for (name, handle) in ["callout", "callout-curve", "callout-ball", "callout-bare"]
        .iter()
        .zip(&handles)
    {
        all.push(((*name).to_owned(), cases(&bytes, &[handle])));
    }
    all.push(("run-out".to_owned(), cases(SHAFT, &["1B1", "1B2"])));
    all
}

#[test]
fn a_turned_annotation_is_drawn_as_the_page_draws_it() {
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
    let (mut done, mut refused) = (0, 0);
    for (name, own) in &wanted {
        let text = std::fs::read_to_string(Path::new(KEPT).join(format!("{name}.json"))).unwrap();
        let kept: Value = serde_json::from_str(&text).unwrap();
        assert!(matches(&kept, own), "{name}\nkept {kept}\ndrawn {own}");
        for case in own["cases"].as_array().unwrap() {
            if case["refused"].is_null() {
                done += 1;
            } else {
                refused += 1;
            }
        }
    }
    assert_eq!(done + refused, wanted.len() * ways().len());
    assert!(refused * 10 < done, "{refused} of {}", done + refused);
}

#[test]
fn a_turned_dimension_reads_from_below_or_from_the_right() {
    let mut seen = 0;
    for file in std::fs::read_dir(KEPT).unwrap() {
        let path = file.unwrap().path();
        let own: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let name = path.display();
        for case in own["cases"].as_array().unwrap() {
            let Some(states) = case["after"].as_array() else {
                continue;
            };
            for piece in states
                .iter()
                .filter(|own| own["item"]["dt"].as_u64().is_some_and(|own| own <= 5))
                .filter_map(|own| own["block"].as_array())
                .flatten()
            {
                if !matches!(piece["t"].as_str(), Some("T" | "M")) || case["kind"] == "scale" {
                    continue;
                }
                let turn = piece["ro"].as_f64().unwrap_or(0.0).rem_euclid(360.0);
                seen += 1;
                assert!(
                    turn <= 90.001 || turn > 269.999,
                    "{name} {}: {turn}",
                    case["name"]
                );
            }
        }
    }
    assert!(seen > 80, "{seen}");
}
