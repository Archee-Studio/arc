use super::{
    TableFormat, evaluate_expr, evaluate_expr_with_facts, render_table, render_text, split_label,
};
use std::collections::BTreeMap;

#[test]
fn eval_arithmetic_and_trig() {
    let out = evaluate_expr("5 mm * 92 / cos(-16.2 deg)", &[]).unwrap();
    let val = out.value.unwrap();
    assert!((val - 479.02).abs() < 0.2, "got {val}");
    assert_eq!(out.unit.as_deref(), Some("mm"));
}

#[test]
fn eval_paired_iso_fit() {
    let out = evaluate_expr("120 mm @ H7/k6", &[]).unwrap();
    let fit = out.fit.as_ref().unwrap();
    assert_eq!(fit.code, "H7/k6");
    assert!(fit.min_clearance_mm.is_some());
    assert!(fit.max_clearance_mm.is_some());
    let text = render_text(&out);
    assert!(text.contains("H7/k6"), "{text}");
    assert!(text.contains("hole"), "{text}");
    assert!(text.contains("shaft"), "{text}");
}

#[test]
fn eval_temperature_conversion() {
    let out = evaluate_expr("20 degC as K", &[]).unwrap();
    let val = out.value.unwrap();
    assert!((val - 293.15).abs() < 0.05, "got {val}");
}

#[test]
fn eval_power_over_speed_yields_torque() {
    let out = evaluate_expr("10 kW / (1460 rpm)", &[]).unwrap();
    let text = render_text(&out);
    assert!(out.value.unwrap() > 60.0, "{text}");
}

#[test]
fn eval_auto_imports_std_bearing() {
    let out = evaluate_expr("bearing { size = \"6208\" }.table.outside", &[]).unwrap();
    assert_eq!(out.value, Some(80.0));
}

#[test]
fn eval_substitutes_model_facts_and_formats_table() {
    let mut facts = BTreeMap::new();
    facts.insert("out.gear.mass".to_owned(), "2 kg".to_owned());
    let (label, expr) = split_label("weight = out.gear.mass * 9.81");
    let out = evaluate_expr_with_facts(expr, &[], &facts, label).unwrap();
    assert_eq!(out.label.as_deref(), Some("weight"));
    assert!((out.value.unwrap() - 19.62).abs() < 0.05, "{}", out.text);
    let csv = render_table(&[out], TableFormat::Csv);
    assert!(
        csv.starts_with("label,value,unit,text,expr\nweight,"),
        "{csv}"
    );
}

#[test]
fn eval_preserves_utf8_and_trailing_backslash_in_strings() {
    let mut facts = BTreeMap::new();
    facts.insert("d".to_owned(), "12 mm".to_owned());
    let (rewritten, lets) = super::substitute_facts("\"Bản 17 C:\\dir\\\" + d", &facts);
    assert_eq!(rewritten, "\"Bản 17 C:\\dir\\\" + _ctx0");
    assert_eq!(lets, vec![("_ctx0".to_owned(), "12 mm".to_owned())]);
    let lit = super::value_to_arc_literal(&arc_design::Value::Text("a\\b\rc\nd\"e".to_owned()));
    assert_eq!(lit.as_deref(), Some("\"a\\b c d'e\""));
}
