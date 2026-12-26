#![cfg(test)]

use arc_cad::{Item, P2, compose};
use arc_design::{Design, Library, bodies, design};
use arc_solid::Body;

const BREATHER_TEMPLATE: &str = r#"arc 0.1.0

part breather_plug {
  name = "Breather"
  material = "Steel"
  stem = cylinder { d = 27 mm, length = 12 mm }
  collar = cylinder { d = 36.3 mm, length = 5.6 mm }
  body = cylinder { d = 32.3 mm, length = 18.0 mm }
  cap = cylinder { d = 36.3 mm, length = 6.0 mm, end_chamfer = 0.5 mm }
  bore = revolve {
    cut = true
    outline = [[0 mm, 0 mm], [22 mm, 0 mm], [22 mm, 7.65 mm], [0 mm, 7.65 mm]]
  }
  vent_chamber = revolve {
    cut = true
    outline = [[0 mm, 0 mm], [12.1 mm, 0 mm], [12.1 mm, 6.0 mm], [0 mm, 6.0 mm]]
  }
  VENT_DECL
  join collar on stem.end { centred = true }
  join body on collar.end { centred = true }
  join cap on body.end { centred = true }
  join bore in stem.start { centred = true }
  join vent_chamber in body.end { centred = true }
  VENT_JOIN
}

part asm {
  breather = breather_plug {}
  plate = block { length = 80 mm, width = 80 mm, height = 10 mm }
  hole_cut = cylinder { d = 27 mm, length = 12 mm, cut = true }
  join hole_cut in plate.top { centred = true }
  join breather.collar on plate.top { centred = true }
  cad = {
    views = [VIEW_MODE]
    scale = 1
    hidden = false
    OPEN_SPEC
  }
}
"#;

fn load(text: &str) -> (Design, Vec<Body>) {
    let library = Library::load("test", &|_| Some(text.to_owned())).unwrap();
    let (built, _) = design(&library, None).unwrap();
    let made = bodies(&built.root).unwrap();
    (built, made)
}

fn loop_area(lp: &[(P2, f64)]) -> f64 {
    lp.iter()
        .zip(lp.iter().cycle().skip(1))
        .map(|((a, _), (b, _))| a.x.mul_add(b.y, -(a.y * b.x)) * 0.5)
        .sum::<f64>()
        .abs()
}

fn breather_loop_areas(text: &str) -> Vec<f64> {
    let (built, made) = load(text);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let mut areas: Vec<f64> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(hatch) => Some(hatch),
            _ => None,
        })
        .filter(|hatch| (hatch.gap - 2.5).abs() < 0.05)
        .flat_map(|hatch| hatch.loops.iter().map(|lp| loop_area(lp)))
        .collect();
    areas.sort_by(f64::total_cmp);
    areas
}

#[test]
fn revolved_body_with_radial_cross_holes_keeps_full_and_half_section_hatching() {
    let vent_decl = "vent_holes = cylinder { d = 2.8 mm, length = 34 mm, cut = true }";
    let half_left = r#"open = [{ of = "breather", view = "left", at = 0 mm, outline = [[0 mm, -24 mm], [34 mm, -24 mm], [34 mm, 36 mm], [0 mm, 36 mm]] }]"#;
    let half_front = r#"open = [{ of = "breather", view = "front", at = 0 mm, outline = [[0 mm, -24 mm], [34 mm, -24 mm], [34 mm, 36 mm], [0 mm, 36 mm]] }]"#;

    let full_src = BREATHER_TEMPLATE
        .replace("VENT_DECL", vent_decl)
        .replace(
            "VENT_JOIN",
            "join vent_holes in body.side { at = 16.0 mm, around = [30 deg, 90 deg, 150 deg] }",
        )
        .replace("VIEW_MODE", "\"section\"")
        .replace("OPEN_SPEC", "");
    let full = breather_loop_areas(&full_src);
    assert_eq!(
        full.len(),
        2,
        "expected upper and lower full-section loops, got {full:?}"
    );
    assert!(
        (full[0] - 229.73).abs() < 1.0,
        "unexpected upper loop area: {full:?}"
    );
    assert!(
        (full[1] - 557.86).abs() < 1.0,
        "unexpected lower loop area: {full:?}"
    );

    let half_left_src = BREATHER_TEMPLATE
        .replace("VENT_DECL", vent_decl)
        .replace(
            "VENT_JOIN",
            "join vent_holes in body.side { at = 16.0 mm, around = [0 deg, 60 deg, 120 deg] }",
        )
        .replace("VIEW_MODE", "\"left\"")
        .replace("OPEN_SPEC", half_left);
    let half_l = breather_loop_areas(&half_left_src);
    assert_eq!(
        half_l.len(),
        2,
        "expected both half-section loops in left view, got {half_l:?}"
    );
    assert!(
        (half_l[0] - full[0] * 0.5).abs() < 0.5,
        "{half_l:?} vs {full:?}"
    );
    assert!(
        (half_l[1] - full[1] * 0.5).abs() < 0.5,
        "{half_l:?} vs {full:?}"
    );

    let half_front_src = BREATHER_TEMPLATE
        .replace("VENT_DECL", vent_decl)
        .replace(
            "VENT_JOIN",
            "join vent_holes in body.side { at = 16.0 mm, around = [30 deg, 90 deg, 150 deg] }",
        )
        .replace("VIEW_MODE", "\"front\"")
        .replace("OPEN_SPEC", half_front);
    let half_f = breather_loop_areas(&half_front_src);
    assert_eq!(
        half_f.len(),
        2,
        "expected both half-section loops in front view, got {half_f:?}"
    );
    assert!(
        (half_f[0] - full[0] * 0.5).abs() < 0.5,
        "{half_f:?} vs {full:?}"
    );
    assert!(
        (half_f[1] - full[1] * 0.5).abs() < 0.5,
        "{half_f:?} vs {full:?}"
    );

    let no_vents_half_src = BREATHER_TEMPLATE
        .replace("VENT_DECL", "")
        .replace("VENT_JOIN", "")
        .replace("VIEW_MODE", "\"front\"")
        .replace("OPEN_SPEC", half_front);
    let no_vents = breather_loop_areas(&no_vents_half_src);
    assert_eq!(
        no_vents.len(),
        1,
        "expected intact half-section loop with thin baffle, got {no_vents:?}"
    );
    assert!((no_vents[0] - 422.22).abs() < 1.0, "{no_vents:?}");
}
