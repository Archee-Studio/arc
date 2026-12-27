use acadrust::EntityType;
use arc_geom::sheet::Verdict;
use serde_json::{Value, json};

use crate::drawings::{drawing, hex, read, same, shown, written};
use crate::host::{Host, batch, edit, given, landed, ops, person, take_back, undo};
use crate::suite::{SUITE, fixture, real_op};

fn checked(case: &Value, ext: &'static str) -> Result<(), String> {
    let (bytes, handles, _) = fixture(case);
    let bytes = if ext == "dwg" {
        written(&read(&bytes, "dxf"), "dwg")
    } else {
        bytes
    };
    let op = real_op(case, &handles);
    let edited = arc::sheet_edit(&bytes, ext, None, std::slice::from_ref(&op))?;
    if !edited.dropped.is_empty() {
        return Err(format!("{:?}", edited.dropped));
    }
    let writer = person("p");
    let mut host = Host::new(bytes.clone(), ext);
    let answer = host.send(&edit(&writer, "k", 0, vec![op]));
    if !matches!(answer.verdict, Verdict::Landed { .. }) {
        return Err(format!("{:?}", answer.verdict));
    }
    if edited.applied == 0 || edited.bytes == bytes {
        return Err("the case edits nothing".to_owned());
    }
    let saved = host.save();
    if ext == "dxf" && saved != edited.bytes {
        same(&read(&edited.bytes, ext), &read(&saved, ext))?;
        return Err("the saved bytes differ from sheet_edit".to_owned());
    }
    same(&read(&edited.bytes, ext), &read(&saved, ext))?;

    host.checkpoint();
    host.restart();
    landed(&host.send(&undo(&writer, "u", 1)));
    same(&read(&bytes, ext), &read(&host.save(), ext))
        .map_err(|err| format!("undo after a reload: {err}"))?;

    let mut host = Host::new(bytes.clone(), ext);
    host.send(&edit(&writer, "k", 0, vec![real_op(case, &handles)]));
    landed(&host.send(&undo(&writer, "u", 1)));
    same(&read(&bytes, ext), &read(&host.save(), ext)).map_err(|err| format!("undo: {err}"))
}

fn suite(ext: &'static str) {
    let suite: Value = serde_json::from_str(SUITE).unwrap();
    let cases = suite["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 61);
    let still = |case: &&Value| !case["name"].as_str().unwrap().contains("changes nothing");
    let live: Vec<&Value> = cases.iter().filter(still).collect();
    assert!(live.len() >= 48, "{}", live.len());
    let wrong: Vec<String> = live
        .iter()
        .filter_map(|case| {
            let name = case["name"].as_str().unwrap();
            checked(case, ext).err().map(|err| format!("{name}: {err}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        live.len(),
        wrong.join("\n")
    );
}

#[test]
fn every_studio_action_lands_in_a_dxf_as_sheet_edit_lands_it_and_comes_back() {
    suite("dxf");
}

#[test]
fn every_studio_action_lands_in_a_dwg_as_sheet_edit_lands_it_and_comes_back() {
    suite("dwg");
}

#[test]
fn a_parts_list_moves_turns_copies_goes_and_comes_back() {
    for ext in ["dxf", "dwg"] {
        let bytes = drawing("gearbox", ext);
        let was = read(&bytes, ext);
        let table = shown(&was)
            .into_iter()
            .find(|own| matches!(own, EntityType::Table(_)))
            .map(hex)
            .unwrap();
        let placed = |bytes: &[u8], handle: &str| {
            let mut doc = read(bytes, ext);
            arc_drawing::pictured(&mut doc);
            let found = shown(&doc).into_iter().find(|own| hex(own) == handle)?;
            let EntityType::Table(own) = found else {
                panic!("{found:?}");
            };
            let picture = doc.block_records.get(&own.block_name).unwrap();
            assert!(own.block_name.starts_with("*T") && picture.entity_handles.len() > 100);
            let at = own.insertion_point;
            Some((own.block_name.clone(), [at.x, at.y]))
        };
        let (_, [x, y]) = placed(&bytes, &table).unwrap();
        let step = |kind: &str, params: Value| json!([{"id": kind, "author": "user", "kind": kind, "handles": [table], "params": params}]);
        let writer = person("p");

        let mut host = Host::new(bytes.clone(), ext);
        landed(&host.send(&batch(
            &writer,
            "m",
            0,
            step("move", json!({"dx": 5, "dy": -2})),
        )));
        let (_, at) = placed(&host.save(), &table).unwrap();
        assert!((at[0] - x - 5.0).abs() < 1e-6 && (at[1] - y + 2.0).abs() < 1e-6);
        landed(&host.send(&undo(&writer, "u", 1)));
        same(&was, &read(&host.save(), ext)).unwrap();

        let quarter = json!({"angle": 90, "cx": x, "cy": y});
        landed(&host.send(&batch(&writer, "r", 2, step("rotate", quarter))));
        landed(&host.send(&undo(&writer, "v", 3)));
        same(&was, &read(&host.save(), ext)).unwrap();

        let twin = json!({"dx": -300, "dy": 0, "new_handles": ["~1"]});
        let answer = host.send(&batch(&writer, "c", 4, step("copy", twin)));
        let twin = given(&answer, "~1");
        let saved = host.save();
        let (own, at) = placed(&saved, &twin).unwrap();
        let (block, _) = placed(&saved, &table).unwrap();
        assert!(own != block && (at[0] - x + 300.0).abs() < 1e-6);
        landed(&host.send(&undo(&writer, "w", 5)));
        assert!(placed(&host.save(), &twin).is_none());

        landed(&host.send(&batch(&writer, "d", 6, step("delete", json!({})))));
        assert!(placed(&host.save(), &table).is_none());
        landed(&host.send(&undo(&writer, "x", 7)));
        assert_eq!(placed(&host.save(), &table).unwrap().1, [x, y]);

        let size = shown(&was)
            .into_iter()
            .find(|own| matches!(own, EntityType::Dimension(_)))
            .map(hex)
            .unwrap();
        let gone = json!([{"id": "s", "author": "user", "kind": "delete", "handles": [size], "params": {}}]);
        landed(&host.send(&batch(&writer, "s", 8, gone)));
        let aside = json!({"dx": 5, "dy": -2});
        landed(&host.send(&batch(&writer, "n", 9, step("move", aside))));
        landed(&host.send(&take_back(&writer, "y", 10, 9)));
        landed(&host.send(&take_back(&writer, "z", 11, 10)));
        same(&was, &read(&host.save(), ext)).unwrap();

        for (kind, params) in [
            ("scale", json!({"factor": 2, "cx": 0, "cy": 0})),
            ("mirror", json!({"x0": 0, "y0": 0, "x1": 0, "y1": 1})),
        ] {
            let kept = arc::sheet_edit(&bytes, ext, None, &ops(step(kind, params))).unwrap();
            assert!(kept.dropped[0].reason.contains("is a table"), "{kept:?}");
        }
    }
}
