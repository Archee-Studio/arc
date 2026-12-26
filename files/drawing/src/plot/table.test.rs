use std::collections::BTreeMap;

use acadrust::CadDocument;
use acadrust::types::{Transform, Vector3};
use arc_cad::{Mark, Step};
use serde_json::{Value, json};

use super::Painter;
use super::way::Way;

const KEPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/plot/letters.json");
const SIGNS: &str = "abcdefghijklmpqrstuvwx";

fn told(steps: &[Step]) -> Value {
    let numbers = steps.iter().map(|step| match *step {
        Step::Move(p) => json!([0, p.x, p.y]),
        Step::Line(p) => json!([1, p.x, p.y]),
        Step::Curve(a, b, p) => json!([2, a.x, a.y, b.x, b.y, p.x, p.y]),
        Step::Close => json!([3]),
    });
    numbers.collect()
}

#[test]
fn the_page_measures_a_tolerance_frame_with_the_same_letters() {
    let doc = CadDocument::new();
    let mut painter = Painter::new(&doc).unwrap();
    let wide: BTreeMap<String, f64> = (0x20..0x7f_u32)
        .chain(0xa0..0x100)
        .chain([0x25a1, 0x2300])
        .filter_map(char::from_u32)
        .filter(|letter| painter.font.knows(*letter))
        .map(|letter| (letter.to_string(), painter.font.long(&letter.to_string())))
        .collect();
    let go = Transform::identity();
    let way = Way::plane(&go, Vector3::new(0.0, 0.0, 1.0), 0.0);
    let mut signs = BTreeMap::new();
    for code in SIGNS.chars() {
        painter.sign(code, &way, (0.0, 0.0), 1.0);
        let marks: Vec<Value> = std::mem::take(&mut painter.marks)
            .iter()
            .filter_map(|mark| match mark {
                Mark::Line { steps, .. } => Some(json!({"line": told(steps)})),
                Mark::Area(steps) => Some(json!({"fill": told(steps)})),
                _ => None,
            })
            .collect();
        if !marks.is_empty() {
            signs.insert(code.to_string(), marks);
        }
    }
    let table = json!({"tall": arc_cad::TALL, "wide": wide, "signs": signs});
    if std::env::var_os("ANNOTATIONS").is_some() {
        std::fs::write(KEPT, table.to_string()).unwrap();
    }
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(KEPT).unwrap()).unwrap();
    assert!(wide.len() > 150);
    assert!(signs.len() > 13);
    let told: Value = serde_json::from_str(&table.to_string()).unwrap();
    assert!(near(&kept, &told), "kept {kept}\ntold {told}");
}

fn near(kept: &Value, told: &Value) -> bool {
    match (kept, told) {
        (Value::Number(a), Value::Number(b)) => a
            .as_f64()
            .zip(b.as_f64())
            .is_some_and(|(a, b)| (a - b).abs() < 1e-9),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(name, a)| b.get(name).is_some_and(|b| near(a, b)))
        }
        _ => kept == told,
    }
}
