use arc_design::Value;

use super::{CutKind, DimRule, Side, SpanAxis, SpanFact, Steer, ViewRole};
use crate::flat::Ink;
use crate::standard::Look;

fn rec(pairs: Vec<(&str, Value)>) -> Value {
    Value::Record(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn txt(s: &str) -> Value {
    Value::Text(s.to_owned())
}

#[test]
fn reads_view_side_and_layer() {
    let value = rec(vec![
        ("view", txt("detail A")),
        ("side", txt("right")),
        ("layer", txt("PHANTOM")),
    ]);
    let steer = Steer::read(&value).unwrap();
    assert_eq!(steer.view.as_deref(), Some("detail A"));
    assert_eq!(steer.side, Some(Side::Right));
    assert_eq!(steer.layer.as_deref(), Some("PHANTOM"));
    assert!(steer.matches_view("detail A", ViewRole::Other));
    assert!(!steer.matches_view("front", ViewRole::First));
    let look = Look::usual();
    assert_eq!(steer.layer_for(&look, Ink::Dim), "PHANTOM");
}

#[test]
fn empty_steer_matches_first_view_and_uses_look_pen() {
    let steer = Steer::read(&rec(Vec::new())).unwrap();
    assert_eq!(steer, Steer::default());
    assert!(steer.matches_view("front", ViewRole::First));
    assert!(!steer.matches_view("left", ViewRole::Other));
    let look = Look::usual();
    assert_eq!(steer.layer_for(&look, Ink::Dim), look.pen(Ink::Dim).name);
}

#[test]
fn rejects_invalid_side_or_wrong_types() {
    assert!(Steer::read(&rec(vec![("side", txt("diagonal"))])).is_err());
    assert!(Steer::read(&rec(vec![("view", Value::Flag(true))])).is_err());
    assert!(Steer::read(&rec(vec![("layer", Value::Flag(false))])).is_err());
}

#[test]
fn parses_top_bottom_aliases_and_dim_rules() {
    assert_eq!(Side::parse("top").unwrap(), Side::Above);
    assert_eq!(Side::parse("bottom").unwrap(), Side::Below);
    let depth_rule = DimRule::read(&rec(vec![
        ("kind", txt("slot_depth")),
        ("side", txt("right")),
        ("view", txt("detail A")),
    ]))
    .unwrap()
    .unwrap();
    assert!(depth_rule.matches_view("detail A"));
    assert!(!depth_rule.matches_view("front"));
    let depth_fact = SpanFact {
        cut: CutKind::Cut,
        axis: SpanAxis::Vertical,
    };
    let width_fact = SpanFact {
        cut: CutKind::Cut,
        axis: SpanAxis::Horizontal,
    };
    let solid_width = SpanFact {
        cut: CutKind::Solid,
        axis: SpanAxis::Horizontal,
    };
    assert!(depth_rule.matches_span("131 +0,2/0", depth_fact));
    assert!(!depth_rule.matches_span("32 \u{b1}0,021", width_fact));
    let width_rule = DimRule::read(&rec(vec![("label", txt("32")), ("side", txt("top"))]))
        .unwrap()
        .unwrap();
    assert!(width_rule.matches_view("front"));
    assert!(width_rule.matches_span("32 \u{b1}0,021", width_fact));
    assert!(width_rule.matches_span("32 \u{b1}0.021", width_fact));
    assert!(!width_rule.matches_span("320", solid_width));
    assert!(
        DimRule::read(&rec(vec![("length", txt("a")), ("label", txt("32"))]))
            .unwrap()
            .is_none()
    );
}
