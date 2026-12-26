use acadrust::entities::{Dimension, EntityType, Line};
use acadrust::{CadDocument, DwgWriter, DxfWriter, Handle};
use arc_geom::sheet::Diff;
use arc_geom::sheet::ops::SheetOp;

use super::super::sheet::{Form, Sheet};
use super::Doubt;
use super::SheetCheck;
use super::Verdict;
use super::judged;
use crate::change::ops;

fn sized(form: Form) -> (Vec<u8>, Handle) {
    let mut doc = CadDocument::new();
    let line = Line::from_coords(0.0, 0.0, 0.0, 40.0, 0.0, 0.0);
    doc.add_entity(EntityType::Line(line)).unwrap();
    let bytes = match form {
        Form::Dxf => DxfWriter::new(&doc).write_to_vec().unwrap(),
        Form::Dwg => DwgWriter::write_to_vec(&doc).unwrap(),
    };
    let op: SheetOp = serde_json::from_str(
        r#"{"id": "1", "kind": "create", "params": {"cmd": "dimension", "new_handles": ["~1"],
            "items": [{"t": "D", "dm": "linear", "p": [0, 0, 40, 0], "at": [20, 10], "layer": "0"}]}}"#,
    )
    .unwrap();
    let out = ops::edit(&bytes, form, None, &[op]).unwrap();
    assert_eq!(out.applied, 1, "{:?}", out.dropped);
    let handle = u64::from_str_radix(&out.handle_map["~1"], 16).unwrap();
    (out.bytes, Handle::new(handle))
}

fn size(sheet: &mut Sheet, handle: Handle) -> &mut Dimension {
    match sheet.doc.get_entity_mut(handle) {
        Some(EntityType::Dimension(own)) => own,
        other => panic!("{other:?}"),
    }
}

fn checks(verdict: &Verdict) -> Vec<SheetCheck> {
    let all = verdict.doubts().iter().map(|own| match own {
        Doubt::Failed { check, .. } => *check,
        other => panic!("{other:?}"),
    });
    all.collect()
}

#[test]
fn unread_records_and_sizes_that_say_the_wrong_length_give_a_draft() {
    for form in [Form::Dxf, Form::Dwg] {
        let (bytes, handle) = sized(form);
        let open = || Sheet::read(bytes.clone(), form).unwrap();
        let judge = |sheet: &Sheet| judged(sheet, &[], &Diff::default(), &[]);

        assert_eq!(judge(&open()), Verdict::Direct);

        let mut sheet = open();
        sheet.unread = 2;
        let own = judge(&sheet);
        assert_eq!(checks(&own), [SheetCheck::Unread]);
        assert!(own.withholds() && own.text().contains("2 records could not be read"));

        let mut sheet = open();
        size(&mut sheet, handle).base_mut().text = "99".to_owned();
        let own = judge(&sheet);
        assert_eq!(checks(&own), [SheetCheck::SizePicture], "{}", own.text());
        assert!(!own.withholds());

        let mut typed = open();
        size(&mut typed, handle).base_mut().text = "40 k6".to_owned();
        let mut typed = Sheet::read(typed.save(form).unwrap().bytes, form).unwrap();
        let longer = format!(
            r#"{{"id": "2", "kind": "replace", "handles": ["{:X}"], "params": {{"cmd": "geometry",
                "items": [{{"t": "D", "dm": "linear", "p": [0, 0, 50, 0], "at": [25, 10], "layer": "0"}}]}}}}"#,
            handle.value()
        );
        let longer: SheetOp = serde_json::from_str(&longer).unwrap();
        let out = ops::run(&mut typed, None, &[longer]).unwrap();
        assert_eq!(out.applied, 1, "{:?}", out.dropped);
        let own = judge(&typed);
        assert_eq!(
            checks(&own),
            [SheetCheck::SizeText, SheetCheck::SizeEnds],
            "{}",
            own.text()
        );

        let mut known = open();
        size(&mut known, handle).base_mut().text = "99".to_owned();
        let bytes = known.save(form).unwrap().bytes;
        let mut known = Sheet::read(bytes, form).unwrap();
        size(&mut known, handle).base_mut().common.line_weight =
            acadrust::types::LineWeight::from_value(35);
        assert_eq!(judge(&known), Verdict::Direct);
    }
}
