use std::collections::BTreeMap;
use std::io::Cursor;
use std::time::Instant;

use acadrust::entities::{Circle, EntityType, Line};
use acadrust::objects::{ObjectType, XRecord};
use acadrust::tables::Layer;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle, Vector3};
use arc_geom::sheet::Diff;
use arc_geom::sheet::ops::SheetOp;

use super::super::raw::{self, Made};
use super::super::verdict::{Doubt, SheetCheck, Verdict, judged};
use super::{Form, Sheet};
use crate::change::ops;

fn with_origin(doc: &mut CadDocument, note: &str) -> Handle {
    let root = doc.header.named_objects_dict_handle;
    let mut record = XRecord::named("ARC_ORIGIN");
    record.handle = doc.allocate_handle();
    record.owner = root;
    record.add_string(1, "source");
    record.add_string(300, note);
    let handle = record.handle;
    if let Some(names) = doc.named_objects_dictionary_mut() {
        names.add_entry("ARC_ORIGIN", handle);
        doc.objects.insert(handle, ObjectType::XRecord(record));
    }
    handle
}

fn origin_note(doc: &CadDocument) -> Option<String> {
    let handle = doc.named_objects_dictionary()?.get("ARC_ORIGIN")?;
    let ObjectType::XRecord(record) = doc.objects.get(&handle)? else {
        return None;
    };
    record.entries.iter().find_map(|entry| match &entry.value {
        acadrust::objects::XRecordValue::String(text) if entry.code == 300 => Some(text.clone()),
        _ => None,
    })
}

fn entity_block(text: &str, handle: Handle) -> &str {
    let needle = format!("\n  5\n{:X}\n", handle.value());
    let at = text.find(&needle).unwrap();
    let start = text[..at].rfind("\n  0\n").unwrap() + 1;
    let rest = &text[start + 4..];
    let end = rest
        .find("\n  0\n")
        .map_or(text.len(), |offset| start + 4 + offset + 1);
    &text[start..end]
}

fn build_fixture(count: u32) -> (CadDocument, Vec<Handle>, Handle) {
    let mut doc = CadDocument::new();
    let mut outline = Layer::new("OUTLINE");
    outline.handle = doc.allocate_handle();
    doc.layers.add(outline).unwrap();

    let mut locked = Layer::new("LOCKED");
    locked.handle = doc.allocate_handle();
    locked.flags.locked = true;
    doc.layers.add(locked).unwrap();

    let mut handles = Vec::with_capacity(usize::try_from(count).unwrap());
    for idx in 0..count {
        let x = f64::from(idx) * 10.0;
        let mut line = Line::from_coords(x, 0.0, 0.0, x + 5.0, 0.0, 0.0);
        line.common.layer = if idx + 1 == count {
            "LOCKED".to_owned()
        } else {
            "OUTLINE".to_owned()
        };
        handles.push(doc.add_entity(EntityType::Line(line)).unwrap());
    }
    let origin = with_origin(&mut doc, "part.arc@rev7");
    (doc, handles, origin)
}

#[test]
fn dxf_in_place_edit_preserves_untouched_entities_handles_owner_xdata_and_origin() {
    let (doc, handles, _origin) = build_fixture(200);
    let count = handles.len();
    let target = handles[0];
    let untouched = &handles[1..];
    let raw = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap())
        .unwrap()
        .replace("\r\n", "\n");

    let target_needle = format!("\n  5\n{:X}\n", target.value());
    let target_pos = raw.find(&target_needle).unwrap();
    let owner_marker = raw[target_pos..].find("\n100\nAcDbEntity\n").unwrap();
    let insert_102 = target_pos + owner_marker;
    let entity_end = raw[target_pos + 1..]
        .find("\n  0\n")
        .map_or(raw.len(), |off| target_pos + 1 + off + 1);
    let xdata = "1001\nGENIUS_SYM\n1000\nvend-42\n1070\n7\n";
    let custom_102 = "\n102\n{GENIUS_META\n300\nkeep-me\n102\n}";
    let mut source = String::with_capacity(raw.len() + 256);
    source.push_str(&raw[..insert_102]);
    source.push_str(custom_102);
    source.push_str(&raw[insert_102..entity_end]);
    source.push_str(xdata);
    source.push_str(&raw[entity_end..]);

    let t0 = Instant::now();
    let mut sheet = Sheet::read(source.as_bytes().to_vec(), Form::Dxf).unwrap();
    let open_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let orig_owner = sheet.doc.get_entity(target).unwrap().common().owner_handle;
    let move_op: SheetOp = serde_json::from_str(&format!(
        r#"{{"id":"m1","kind":"move","handles":["{:X}"],"params":{{"dx":3.0,"dy":4.0}}}}"#,
        target.value()
    ))
    .unwrap();
    let t1 = Instant::now();
    let out = ops::run(&mut sheet, None, &[move_op]).unwrap();
    assert_eq!(out.applied, 1, "{:?}", out.dropped);
    let saved = ops::saved(&sheet, Form::Dxf).unwrap();
    let edit_save_ms = t1.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(saved.kept, count - 1);
    assert_eq!(saved.drifts.iter().filter(|d| d.grave()).count(), 0);
    let patched = String::from_utf8(saved.bytes.clone()).unwrap();

    for handle in untouched {
        assert_eq!(
            entity_block(&source, *handle),
            entity_block(&patched, *handle),
            "untouched entity {:X} changed bytes",
            handle.value()
        );
    }

    let modified = entity_block(&patched, target);
    assert!(modified.contains(&format!("\n  5\n{:X}\n", target.value())));
    assert!(modified.contains(&format!("\n330\n{:X}\n", orig_owner.value())));
    assert!(modified.contains("1001\nGENIUS_SYM\n1000\nvend-42\n1070\n7\n"));
    assert!(modified.contains("102\n{GENIUS_META\n300\nkeep-me\n102\n}"));
    let xdata_at = modified.find("\n1001\nGENIUS_SYM\n").unwrap();
    assert!(modified[xdata_at..].find("\n100\n").is_none());

    let back = DxfReader::from_reader(Cursor::new(saved.bytes))
        .and_then(DxfReader::read)
        .unwrap();
    assert_eq!(origin_note(&back).as_deref(), Some("part.arc@rev7"));

    let old_lines: Vec<&str> = source.lines().collect();
    let new_lines: Vec<&str> = patched.lines().collect();
    let changed_lines = old_lines
        .iter()
        .zip(&new_lines)
        .filter(|(a, b)| a != b)
        .count()
        + old_lines.len().abs_diff(new_lines.len());
    assert!(changed_lines <= 6, "changed {changed_lines} lines");
    assert!(
        open_ms < 10_000.0 && edit_save_ms < 10_000.0,
        "dxf_200 slow: open={open_ms:.2}ms edit_save={edit_save_ms:.2}ms"
    );
}

#[test]
fn dxf_binary_chunk_310_does_not_poison_handle_seed() {
    let mut doc = CadDocument::new();
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 10.0, 0.0, 0.0,
        )))
        .unwrap();
    let raw = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap())
        .unwrap()
        .replace("\r\n", "\n");
    let obj_at = raw.find("\nOBJECTS\n").unwrap();
    let end_at = obj_at + raw[obj_at..].find("\n  0\nENDSEC\n").unwrap() + 1;
    let chunk = "  0\nXRECORD\n  5\n7F0\n330\n0\n100\nAcDbXrecord\n280\n1\n310\nFFFFFFFFFFFFFFFF\n";
    let text = format!("{}{chunk}{}", &raw[..end_at], &raw[end_at..]);

    let taken = raw::taken(text.as_bytes()).unwrap();
    assert!(!taken.contains(&u64::MAX));
    let mut sheet = Sheet::read(text.into_bytes(), Form::Dxf).unwrap();
    let add_op: SheetOp = serde_json::from_str(
        r#"{"id":"a1","kind":"create","params":{"cmd":"line","new_handles":["~1"],
            "items":[{"t":"L","layer":"0","p":[0,5,10,5]}]}}"#,
    )
    .unwrap();
    let out = ops::run(&mut sheet, None, &[add_op]).unwrap();
    assert_eq!(out.applied, 1, "{:?}", out.dropped);
    let saved = ops::saved(&sheet, Form::Dxf).unwrap();
    assert_eq!(saved.drifts.iter().filter(|d| d.grave()).count(), 0);
    assert!(line.value() < u64::from_str_radix(&out.handle_map["~1"], 16).unwrap());
}

#[test]
fn patch_keeps_new_subclass_before_xdata_and_preserves_unknown_102_block() {
    let mut doc = CadDocument::new();
    let other = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 10.0, 0.0, 10.0, 10.0, 0.0,
        )))
        .unwrap();
    let extra = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 20.0, 0.0, 10.0, 20.0, 0.0,
        )))
        .unwrap();
    let handle = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 10.0, 0.0, 0.0,
        )))
        .unwrap();
    doc.get_entity_mut(handle)
        .unwrap()
        .common_mut()
        .reactors
        .push(other);
    let before_bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let mut after_doc = doc.clone();
    after_doc
        .get_entity_mut(handle)
        .unwrap()
        .common_mut()
        .reactors
        .push(extra);
    if let Some(EntityType::Line(own)) = after_doc.get_entity_mut(handle) {
        own.end = Vector3::new(20.0, 0.0, 0.0);
    }
    let after_bytes = DxfWriter::new(&after_doc).write_to_vec().unwrap();
    let base = String::from_utf8(before_bytes.clone())
        .unwrap()
        .replace("\r\n", "\n");
    let needle = format!("\n  5\n{:X}\n", handle.value());
    let pos = base.find(&needle).unwrap();
    let acdb_pos = pos + base[pos..].find("\n100\nAcDbEntity\n").unwrap();
    let end_pos = base[pos + 1..]
        .find("\n  0\n")
        .map_or(base.len(), |off| pos + 1 + off + 1);
    let injected_102 = "\n102\n{CUSTOM_APP\n300\npayload\n102\n}";
    let injected_xdata = "1001\nGENIUS_TEST\n1000\nalpha\n";
    let mut source = String::new();
    source.push_str(&base[..acdb_pos]);
    source.push_str(injected_102);
    source.push_str(&base[acdb_pos..end_pos]);
    source.push_str(injected_xdata);
    source.push_str(&base[end_pos..]);

    let next = doc.next_handle();
    let patched = raw::splice(
        source.as_bytes(),
        &Made {
            bytes: &before_bytes,
            next,
        },
        &Made {
            bytes: &after_bytes,
            next: after_doc.next_handle(),
        },
        &BTreeMap::new(),
    )
    .unwrap();
    let text = String::from_utf8(patched).unwrap();
    let block = entity_block(&text, handle);
    assert!(
        block.contains("102\n{CUSTOM_APP\n300\npayload\n102\n}"),
        "{block}"
    );
    assert!(
        block.contains(&format!("\n330\n{:X}\n", extra.value())),
        "{block}"
    );
    assert!(
        block.contains("1001\nGENIUS_TEST\n1000\nalpha\n"),
        "{block}"
    );
    let xdata_at = block.find("\n1001\nGENIUS_TEST\n").unwrap();
    assert!(block[xdata_at..].find("\n100\n").is_none());

    let mut sub_after = String::from_utf8(after_bytes)
        .unwrap()
        .replace("\r\n", "\n");
    let sub_pos = sub_after.find(&needle).unwrap();
    let sub_end = sub_after[sub_pos + 1..]
        .find("\n  0\n")
        .map_or(sub_after.len(), |off| sub_pos + 1 + off + 1);
    sub_after.insert_str(sub_end, "100\nAcDbExtra\n 70\n1\n");
    let patched_sub = raw::splice(
        source.as_bytes(),
        &Made {
            bytes: &before_bytes,
            next,
        },
        &Made {
            bytes: sub_after.as_bytes(),
            next: after_doc.next_handle(),
        },
        &BTreeMap::new(),
    )
    .unwrap();
    let sub_text = String::from_utf8(patched_sub).unwrap();
    let sub_block = entity_block(&sub_text, handle);
    let extra_at = sub_block.find("\n100\nAcDbExtra\n").unwrap();
    let xdata_at = sub_block.find("\n1001\nGENIUS_TEST\n").unwrap();
    assert!(extra_at < xdata_at, "new 100 section fell after 1001 XDATA");
}

#[test]
fn dwg_edit_preserves_handles_layer_state_origin_and_mend_verdict_gate() {
    let (mut doc, handles, _origin) = build_fixture(50);
    let count = handles.len();
    let hole = doc
        .add_entity(EntityType::Circle(Circle::from_center_radius(
            Vector3::new(30.0, 30.0, 0.0),
            5.0,
        )))
        .unwrap();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();

    let lead_op: SheetOp = serde_json::from_str(
        r#"{"id":"l1","kind":"create","params":{"cmd":"leader","new_handles":["~lead"],
            "items":[{"t":"G","layer":"OUTLINE","p":[35,30,45,40,55,40]}]}}"#,
    )
    .unwrap();
    let setup = ops::edit(&bytes, Form::Dwg, None, &[lead_op]).unwrap();
    assert_eq!(setup.applied, 1, "{:?}", setup.dropped);
    let base_bytes = setup.bytes;
    let lead_hex = setup.handle_map["~lead"].clone();
    let total = count + 2;

    let t0 = Instant::now();
    let mut sheet = Sheet::read(base_bytes.clone(), Form::Dwg).unwrap();
    let open_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(sheet.doc.next_handle() >= sheet.doc.header.handle_seed);
    assert!(sheet.doc.next_handle() > hole.value());

    let locked_handle = handles[count - 1];
    let locked_op: SheetOp = serde_json::from_str(&format!(
        r#"{{"id":"lk","kind":"move","handles":["{:X}"],"params":{{"dx":1.0,"dy":0.0}}}}"#,
        locked_handle.value()
    ))
    .unwrap();
    let locked_res = ops::run(&mut sheet, None, &[locked_op]).unwrap();
    assert_eq!(locked_res.applied, 0);
    assert_eq!(locked_res.dropped.len(), 1);
    assert!(locked_res.dropped[0].reason.contains("locked"));

    let grow: SheetOp = serde_json::from_str(&format!(
        r#"{{"id":"g1","kind":"scale","handles":["{:X}"],"params":{{"factor":1.2,"cx":30.0,"cy":30.0}}}}"#,
        hole.value()
    ))
    .unwrap();
    let t1 = Instant::now();
    let out = ops::run(&mut sheet, None, std::slice::from_ref(&grow)).unwrap();
    assert_eq!(out.applied, 1, "{:?}", out.dropped);
    let saved = ops::saved(&sheet, Form::Dwg).unwrap();
    let edit_save_ms = t1.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(saved.kept, total - 1);
    assert_eq!(saved.drifts.iter().filter(|d| d.grave()).count(), 0);
    assert!(saved.current_layer.eq_ignore_ascii_case("0"));

    let back = DwgReader::from_stream(Cursor::new(saved.bytes))
        .read()
        .unwrap();
    assert_eq!(origin_note(&back).as_deref(), Some("part.arc@rev7"));
    for handle in &handles {
        assert!(back.get_entity(*handle).is_some());
    }
    assert!(back.layers.get("LOCKED").unwrap().flags.locked);

    let mut diff = Diff::default();
    diff.left.push(lead_hex);
    let draft = judged(&sheet, &[], &diff, &[]);
    let mend_op_json = draft
        .doubts()
        .iter()
        .find_map(|doubt| match doubt {
            Doubt::LeftBehind { mends, .. } => mends.first().cloned(),
            _ => None,
        })
        .unwrap();
    let mut mend_val: serde_json::Value = serde_json::from_str(&mend_op_json).unwrap();
    mend_val["id"] = serde_json::json!("mend1");
    let mend_op: SheetOp = serde_json::from_value(mend_val).unwrap();

    let mut fixed = Sheet::read(base_bytes.clone(), Form::Dwg).unwrap();
    let fixed_out = ops::run(&mut fixed, None, &[grow, mend_op]).unwrap();
    assert_eq!(fixed_out.applied, 2, "{:?}", fixed_out.dropped);
    assert_eq!(judged(&fixed, &[], &Diff::default(), &[]), Verdict::Direct);
    let fixed_saved = ops::saved(&fixed, Form::Dwg).unwrap();
    assert_eq!(fixed_saved.drifts.iter().filter(|d| d.grave()).count(), 0);

    let mut bad = Sheet::read(base_bytes, Form::Dwg).unwrap();
    bad.unread = 1;
    let withheld = judged(&bad, &[], &Diff::default(), &[]);
    assert!(withheld.withholds());
    assert!(matches!(
        withheld.doubts(),
        [Doubt::Failed {
            check: SheetCheck::Unread,
            ..
        }]
    ));
    assert!(
        open_ms < 10_000.0 && edit_save_ms < 10_000.0,
        "dwg_{total} slow: open={open_ms:.2}ms edit_save={edit_save_ms:.2}ms"
    );
}
