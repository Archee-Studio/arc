use acadrust::{DxfWriter, Line};
use serde_json::json;

use super::*;

fn drawing() -> (Vec<u8>, Vec<Handle>) {
    let mut doc = CadDocument::new();
    let lines = (0..1024)
        .map(|at| {
            let y = f64::from(at);
            let line = Line::from_coords(0.0, y, 0.0, 5.0, y, 0.0);
            doc.add_entity(EntityType::Line(line)).unwrap()
        })
        .collect();
    (DxfWriter::new(&doc).write_to_vec().unwrap(), lines)
}

fn moving(handle: Handle, dx: f64) -> Edit {
    Edit {
        ops: serde_json::from_value(json!([{
            "id": "a", "kind": "move", "handles": [format!("{:X}", handle.value())],
            "params": {"dx": dx, "dy": -0.125}
        }]))
        .unwrap(),
        view: None,
    }
}

fn changes(sheet: &LiveSheet, edit: &Edit) -> (Vec<Change<State>>, Option<u64>) {
    let draft = sheet.draft(edit);
    assert!(draft.dropped.is_empty());
    let changes = draft
        .after
        .into_iter()
        .map(|(key, after)| Change {
            before: sheet.state(&key),
            key,
            after,
        })
        .collect();
    (changes, draft.next_handle)
}

fn commit(sheet: &mut LiveSheet, edit: &Edit) -> Vec<Change<State>> {
    let (changes, next) = changes(sheet, edit);
    sheet.keeps(&changes, next).unwrap();
    sheet.apply(&changes, next);
    changes
}

fn reverse(sheet: &mut LiveSheet, mut changes: Vec<Change<State>>) {
    for change in &mut changes {
        std::mem::swap(&mut change.before, &mut change.after);
    }
    sheet.keeps(&changes, None).unwrap();
    sheet.apply(&changes, None);
}

#[test]
fn repeated_moves_and_undo_match_complete_round_trips() {
    let (bytes, handles) = drawing();
    let mut sheet = LiveSheet::open(bytes.clone(), "dxf").unwrap();
    let mut ops = Vec::new();
    let mut history = Vec::new();
    for handle in [handles[0], handles[1023], handles[0]] {
        let edit = moving(handle, 0.001);
        history.push(commit(&mut sheet, &edit));
        assert_eq!(sheet.scope, Scope::Line(handle));
        ops.extend(edit.ops);
        let full = crate::sheet_edit(&bytes, "dxf", None, &ops).unwrap();
        assert_eq!(sheet.clone().save().unwrap(), full.bytes);
    }
    for changes in history.into_iter().rev() {
        reverse(&mut sheet, changes);
    }
    assert_eq!(sheet.save().unwrap(), bytes);
}

#[test]
fn an_unmatched_commit_requires_whole_checks() {
    let (bytes, handles) = drawing();
    let mut sheet = LiveSheet::open(bytes.clone(), "dxf").unwrap();
    let (checked, _) = changes(&sheet, &moving(handles[0], 1.0));
    let moved = moving(handles[0], 5.0);
    let (other, _) = changes(&sheet, &moved);
    sheet.keeps(&checked, None).unwrap();
    sheet.keeps(&other, None).unwrap();
    sheet.apply(&other, None);
    let next = moving(handles[1], 1.0);
    commit(&mut sheet, &next);
    assert_eq!(sheet.scope, Scope::Whole);
    let full = crate::sheet_edit(&bytes, "dxf", None, &[moved.ops, next.ops].concat()).unwrap();
    assert_eq!(sheet.save().unwrap(), full.bytes);
}

#[test]
fn topology_changes_force_whole_checks_even_after_save_and_undo() {
    let (bytes, handles) = drawing();
    let ids: Vec<_> = handles
        .iter()
        .take(3)
        .map(|id| format!("{:X}", id.value()))
        .collect();
    for op in [
        json!({"id":"d","kind":"delete","handles":[ids[0]],"params":{}}),
        json!({"id":"g","kind":"group","handles":ids,"params":{"action":"make"}}),
    ] {
        let mut sheet = LiveSheet::open(bytes.clone(), "dxf").unwrap();
        commit(&mut sheet, &moving(handles[0], 5.0));
        let before = sheet.clone().save().unwrap();
        let edit = Edit {
            ops: serde_json::from_value(json!([op])).unwrap(),
            view: None,
        };
        let changed = commit(&mut sheet, &edit);
        assert_ne!(sheet.save().unwrap(), before);
        let shifted = commit(&mut sheet, &moving(handles[9], 1.0));
        assert_eq!(sheet.scope, Scope::Whole);
        reverse(&mut sheet, shifted);
        reverse(&mut sheet, changed);
        assert_eq!(sheet.scope, Scope::Whole);
        assert!(
            handles
                .iter()
                .all(|&handle| sheet.sheet.doc.get_entity(handle).is_some())
        );
        assert!(sheet.sheet.doc.groups().next().is_none());
        let again = LiveSheet::open(sheet.save().unwrap(), "dxf").unwrap();
        assert!(
            handles
                .iter()
                .all(|&handle| again.sheet.doc.get_entity(handle).is_some())
        );
        assert!(again.sheet.doc.groups().next().is_none());
    }
}

#[test]
fn a_duplicate_handle_or_an_incoming_reference_prevents_isolation() {
    use super::super::raw::lines::Lines;

    let (bytes, handles) = drawing();
    let text = String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
    let target = handles[0].value();
    let other = format!("\n  5\n{:X}\n", handles[1].value());
    let single = |source: &str| {
        let bytes = source.as_bytes();
        Lines::index(bytes)?.single(bytes, target, handles[3].value())
    };
    assert!(single(&text).is_some());
    for replacement in [
        format!("\n  5\n{target:X}\n"),
        format!("{other}330\n{target:X}\n"),
    ] {
        let changed = text.replacen(&other, &replacement, 1);
        assert!(single(&changed).is_none());
    }
}
