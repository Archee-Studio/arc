use acadrust::{CadDocument, EntityType, Line, Vector3};
use serde_json::{Value, json};

use crate::drawings::{read, same, written};
use crate::host::{Host, batch, landed, person, undo};

const FORMS: [&str; 2] = ["dxf", "dwg"];

fn step(kind: &str, handles: &[String], params: Value) -> Value {
    json!([{"id": kind, "author": "user", "kind": kind, "handles": handles, "params": params}])
}

fn groups(doc: &CadDocument) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = doc
        .groups()
        .map(|own| {
            own.entities
                .iter()
                .map(|held| format!("{:X}", held.value()))
                .collect()
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_group_made_split_and_taken_back_survives_a_reload() {
    for ext in FORMS {
        let mut doc = CadDocument::new();
        let lines: Vec<String> = (0..4)
            .map(|at| {
                let y = f64::from(at) * 5.0;
                let line = Line::from_points(Vector3::new(0.0, y, 0.0), Vector3::new(30.0, y, 0.0));
                let handle = doc.add_entity(EntityType::Line(line)).unwrap();
                format!("{:X}", handle.value())
            })
            .collect();
        let bytes = written(&doc, ext);
        let before = read(&bytes, ext);
        let mut host = Host::new(bytes, ext);
        let make = step("group", &lines[..3], json!({"action": "make"}));
        landed(&host.send(&batch(&person("a"), "make", 0, make)));
        assert_eq!(
            groups(&read(&host.save(), ext)),
            [lines[..3].to_vec()],
            "{ext}"
        );
        let gone = step("delete", &lines[..1], json!({}));
        landed(&host.send(&batch(&person("b"), "gone", 1, gone)));
        assert_eq!(
            groups(&read(&host.save(), ext)),
            [lines[1..3].to_vec()],
            "{ext}"
        );
        host.checkpoint();
        host.restart();
        landed(&host.send(&undo(&person("b"), "back", 2)));
        assert_eq!(
            groups(&read(&host.save(), ext)),
            [lines[..3].to_vec()],
            "{ext}"
        );
        let split = step("group", &lines[..3], json!({"action": "split"}));
        landed(&host.send(&batch(&person("a"), "split", 3, split)));
        assert!(groups(&read(&host.save(), ext)).is_empty(), "{ext}");
        landed(&host.send(&undo(&person("a"), "whole", 4)));
        assert_eq!(
            groups(&read(&host.save(), ext)),
            [lines[..3].to_vec()],
            "{ext}"
        );
        landed(&host.send(&undo(&person("a"), "first", 5)));
        let after = read(&host.save(), ext);
        assert!(groups(&after).is_empty(), "{ext}");
        same(&before, &after).unwrap();
    }
}
