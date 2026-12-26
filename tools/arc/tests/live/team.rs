use arc_geom::sheet::{Refusal, Verdict};
use serde_json::{Value, json};

use crate::drawings::{drawing, hex, read, same, shown};
use crate::host::{Host, agent, batch, given, landed, person, refusal, undo};

fn one(kind: &str, handles: &[&str], params: Value) -> Value {
    json!([{"id": kind, "author": "user", "kind": kind, "handles": handles, "params": params}])
}

fn day(example: &str, ext: &'static str) {
    let bytes = drawing(example, ext);
    let doc = read(&bytes, ext);
    let lines: Vec<(String, String)> = shown(&doc)
        .into_iter()
        .filter(|own| matches!(own, acadrust::entities::EntityType::Line(_)))
        .map(|own| (hex(own), own.common().layer.clone()))
        .collect();
    assert!(lines.len() > 4, "{example} draws {} lines", lines.len());
    let (first, layer) = &lines[0];
    let (second, third) = (&lines[1].0, &lines[2].0);
    let (an, binh, helper) = (person("an"), person("binh"), agent("helper"));
    let mut host = Host::new(bytes, ext);

    let shift = one("move", &[first], json!({"dx": 2, "dy": 1}));
    assert_eq!(landed(&host.send(&batch(&an, "1", 0, shift))), 1);

    let stale = one("rotate", &[first], json!({"angle": 30, "cx": 0, "cy": 0}));
    let answer = host.send(&batch(&helper, "1", 0, stale));
    assert!(matches!(refusal(&answer), Refusal::Conflict { with } if with[0].0 == 1));

    let copy = one(
        "copy",
        &[second],
        json!({"dx": 5, "dy": 5, "new_handles": ["~1"]}),
    );
    let sent = batch(&helper, "2", 1, copy);
    let answer = host.send(&sent);
    assert_eq!(landed(&answer), 2);
    let copied = given(&answer, "~1");

    let gone = one("delete", &[third], json!({}));
    assert_eq!(landed(&host.send(&batch(&binh, "1", 1, gone))), 3);

    host.checkpoint();
    let mid = host.save();
    host.restart();
    same(&read(&mid, ext), &read(&host.save(), ext)).unwrap();

    let again = host.send(&sent);
    assert_eq!(again.verdict, answer.verdict);
    assert_eq!(host.head(), 3);

    let paint = one("set_props", &[&copied], json!({"color": 1}));
    assert_eq!(landed(&host.send(&batch(&binh, "2", 3, paint))), 4);
    let answer = host.send(&undo(&helper, "3", 4));
    assert!(matches!(refusal(&answer), Refusal::NeededBy { by, .. } if by[0].0 == 4));

    host.restart();
    assert_eq!(host.head(), 4);
    let lock = one("layer", &[], json!({"action": "lock", "name": layer}));
    assert_eq!(landed(&host.send(&batch(&an, "2", 4, lock))), 5);
    let answer = host.send(&batch(
        &binh,
        "3",
        4,
        one("move", &[first], json!({"dx": 1, "dy": 1})),
    ));
    assert!(matches!(refusal(&answer), Refusal::Blocked { with, .. } if with[0].0 >= 1));

    for (at, (who, times)) in [(&an, 2), (&binh, 2), (&helper, 1)].into_iter().enumerate() {
        for turn in 0..times {
            host.checkpoint();
            host.restart();
            let base = host.head();
            let answer = host.send(&undo(who, &format!("u{at}{turn}"), base));
            assert!(
                matches!(answer.verdict, Verdict::Landed { .. }),
                "{example}.{ext}: {:?}",
                answer.verdict
            );
        }
    }
    same(&doc, &read(&host.save(), ext)).unwrap_or_else(|err| panic!("{example}.{ext}: {err}"));
}

#[test]
fn two_people_and_an_agent_share_a_dxf() {
    day("shaft", "dxf");
    day("bracket", "dxf");
}

#[test]
fn two_people_and_an_agent_share_a_dwg() {
    day("shaft", "dwg");
    day("bracket", "dwg");
}
