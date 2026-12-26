#![cfg(test)]

use std::io::Cursor;

use acadrust::{DxfReader, EntityType};
use arc_cad::{Item, P2, Path2, clashes, compose, dxf};
use arc_design::{Library, design};

fn load(src: &str) -> (arc_design::Design, Vec<arc_solid::Body>) {
    let lib = Library::load("steer.arcl", &|_| Some(src.to_owned())).unwrap();
    design(&lib, None).unwrap()
}

fn detail_circle(items: &[Item]) -> (P2, f64) {
    let circles: Vec<(P2, f64)> = items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(s) => match s.path {
                Path2::Arc {
                    center,
                    radius,
                    sweep,
                    ..
                } if (sweep - std::f64::consts::TAU).abs() < 1e-6 && radius > 15.0 => {
                    Some((center, radius))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    *circles
        .iter()
        .max_by(|a, b| a.0.x.total_cmp(&b.0.x))
        .expect("expected magnified detail circle")
}

fn tip_of(sign: &arc_cad::Sign) -> P2 {
    sign.leads
        .first()
        .and_then(|l| l.points.first().copied())
        .unwrap_or(sign.at)
}

#[test]
fn tier2_part_and_mark_custom_layers_are_declared_and_emitted_in_dxf() {
    let src = r#"arc 0.1.0

part sample {
  body = cylinder { d = 30 mm, length = 40 mm }
  cad = {
    layer = "PHANTOM",
    marks = [{ face = "body.side", ra = 3.2, layer = "GDT_CUSTOM" }]
  }
}
"#;
    let (design, bodies) = load(src);
    let (sheet, notes) = compose(&design, &bodies, &Vec::new);
    assert!(
        notes
            .iter()
            .all(|n| !n.0.contains("ignored") && !n.0.contains("left out")),
        "unexpected notes: {notes:?}"
    );
    let mark_sign = sheet
        .items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FINISH" => Some(sign),
            _ => None,
        })
        .expect("expected finish mark sign on sheet");
    assert_eq!(mark_sign.layer.as_deref(), Some("GDT_CUSTOM"));
    let bytes = dxf(&sheet).unwrap();
    let doc = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    assert!(doc.layers.get("PHANTOM").is_some(), "missing PHANTOM layer");
    assert!(
        doc.layers.get("GDT_CUSTOM").is_some(),
        "missing GDT_CUSTOM layer"
    );
    let phantom_count = doc
        .model_space_entities()
        .filter(|e| e.common().layer == "PHANTOM")
        .count();
    let custom_count = doc
        .model_space_entities()
        .filter(|e| {
            e.common().layer == "GDT_CUSTOM"
                && matches!(e, EntityType::Insert(_) | EntityType::Leader(_))
        })
        .count();
    assert!(phantom_count > 0, "no entities emitted on PHANTOM");
    assert!(custom_count > 0, "no mark entities emitted on GDT_CUSTOM");
}

#[test]
fn tier2_mark_view_and_side_steer_to_detail_view_without_collisions() {
    let src = r#"arc 0.1.0

part sample {
  left = cylinder { d = 40 mm, length = 35 mm }
  neck = cylinder { d = 28 mm, length = 12 mm }
  right = cylinder { d = 40 mm, length = 35 mm }
  join left, neck, right
  cad = {
    views = ["front"],
    details = [{ of = "neck", scale = 2 }],
    marks = [
      { face = "neck.side", ra = 1.6, view = "detail A", side = "right", layer = "GDT_CUSTOM" }
    ]
  }
}
"#;
    let (design, bodies) = load(src);
    let (sheet, notes) = compose(&design, &bodies, &Vec::new);
    assert!(
        notes
            .iter()
            .all(|n| !n.0.contains("does not show") && !n.0.contains("ignored")),
        "unexpected notes: {notes:?}"
    );
    let finish = sheet
        .items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FINISH" => Some(sign),
            _ => None,
        })
        .expect("expected finish sign on detail A");
    assert_eq!(finish.layer.as_deref(), Some("GDT_CUSTOM"));
    let (detail_center, detail_r) = detail_circle(&sheet.items);
    let tip = tip_of(finish);
    assert!(
        tip.to(detail_center) <= detail_r + 1.0,
        "expected finish tip {tip:?} inside detail A circle ({detail_center:?}, r={detail_r})"
    );
    assert!(
        clashes(&sheet).is_empty(),
        "expected zero clashes: {:?}",
        clashes(&sheet)
    );
}

#[test]
fn tier1_zero_hint_mark_prefers_detail_view_when_magnified() {
    let src = r#"arc 0.1.0

part sample {
  left = cylinder { d = 40 mm, length = 35 mm }
  neck = cylinder { d = 28 mm, length = 12 mm }
  right = cylinder { d = 40 mm, length = 35 mm }
  join left, neck, right
  cad = {
    views = ["front"],
    details = [{ of = "neck", scale = 2 }],
    marks = [
      { face = "neck.side", ra = 1.6 }
    ]
  }
}
"#;
    let (design, bodies) = load(src);
    let (sheet, notes) = compose(&design, &bodies, &Vec::new);
    assert!(
        notes
            .iter()
            .all(|n| !n.0.contains("does not show") && !n.0.contains("ignored")),
        "unexpected notes: {notes:?}"
    );
    let finish = sheet
        .items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FINISH" => Some(sign),
            _ => None,
        })
        .expect("expected finish sign on detail A");
    let (detail_center, detail_r) = detail_circle(&sheet.items);
    let tip = tip_of(finish);
    assert!(
        tip.to(detail_center) <= detail_r + 1.0,
        "expected zero-hint finish tip {tip:?} inside detail A circle ({detail_center:?}, r={detail_r})"
    );
    assert!(
        clashes(&sheet).is_empty(),
        "expected zero clashes: {:?}",
        clashes(&sheet)
    );
}
