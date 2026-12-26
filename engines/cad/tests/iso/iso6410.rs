use std::f64::consts::PI;

use arc_cad::{Ink, Item, P2, Path2, Stroke, compose, shaped, threads};

use crate::load;

fn hex_outline_src(across: f64) -> String {
    let a = across * 0.5;
    let c = a / 30.0_f64.to_radians().cos();
    format!(
        "[[{c:.4} mm, 0 mm], [{:.4} mm, {a:.4} mm], [{:.4} mm, {a:.4} mm], [{:.4} mm, 0 mm], [{:.4} mm, {:.4} mm], [{:.4} mm, {:.4} mm]]",
        c * 0.5,
        -c * 0.5,
        -c,
        -c * 0.5,
        -a,
        c * 0.5,
        -a
    )
}

fn outline_strokes(sheet: &arc_cad::Sheet) -> Vec<&Stroke> {
    sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(stroke) if stroke.ink == Ink::Outline => Some(stroke),
            _ => None,
        })
        .collect()
}

fn count_thirty_deg_bevels(strokes: &[&Stroke]) -> usize {
    let sqrt3 = 3.0_f64.sqrt();
    strokes
        .iter()
        .filter(|stroke| match stroke.path {
            Path2::Line(a, b) => {
                let dx = (b.x - a.x).abs();
                let dy = (b.y - a.y).abs();
                dy > 0.2
                    && dx > 0.2
                    && (((dy / dx) - sqrt3).abs() < 0.05 || ((dx / dy) - sqrt3).abs() < 0.05)
            }
            _ => false,
        })
        .count()
}

#[test]
fn blind_tapped_hole_produces_thread_label_and_120_degree_cone() {
    let src = "part housing {\n  body = block { length = 60 mm, width = 40 mm, height = 30 mm }\n  tap = cylinder { d = 10.2 mm, length = 18 mm, cut = true, cad = { thread = { size = \"M12\", pitch = 1.75 mm, length = 15 mm } } }\n  join tap in body.top { centred = true }\n  cad = { standard = \"ISO\", views = [\"front\", \"top\"] }\n}\n";
    let (built, made) = load(src);
    let found = threads(&built.root);
    assert_eq!(found.len(), 1);
    let thread = &found[0];
    assert!(thread.hole);
    assert!((thread.major - 6.0).abs() < 1e-6);
    assert!((thread.minor - 5.1).abs() < 1e-6);
    assert!((thread.pitch - 1.75).abs() < 1e-6);

    let out = shaped(&made, &found);
    let cone = out[0].leaves.last().unwrap();
    let bounds = cone.shape.outline().bounds();
    let expected_depth = thread.minor / 60.0_f64.to_radians().tan();
    assert!(
        ((bounds.1.0 - bounds.0.0) - expected_depth).abs() < 1e-6,
        "{bounds:?} vs {expected_depth}"
    );

    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let rendered = arc_cad::svg(&sheet);
    assert!(rendered.contains("M12"), "{rendered}");
}

#[test]
fn parent_hinted_and_inferred_hex_nuts_render_three_face_double_chamfer() {
    let hex = hex_outline_src(18.0);
    let max_c = 9.0 / 30.0_f64.to_radians().cos();
    let sqrt3 = 3.0_f64.sqrt();
    for (name, nut_def) in [
        (
            "parent_hint",
            format!(
                "part nut {{\n  body = extrude {{ outline = {hex}, length = 10.8 mm }}\n  bore = cylinder {{ d = 12 mm, length = 10.8 mm, cut = true }}\n  join bore on body\n  cad = {{ whole = true, hex = 18 mm, hex_both = true }}\n}}"
            ),
        ),
        (
            "inferred_through_bore",
            format!(
                "part nut {{\n  body = extrude {{ outline = {hex}, length = 10.8 mm }}\n  bore = cylinder {{ d = 12 mm, length = 10.8 mm, cut = true }}\n  join bore on body\n  cad = {{ whole = true }}\n}}"
            ),
        ),
    ] {
        let src = format!(
            "{nut_def}\npart asm {{\n  n = nut {{}}\n  cad = {{ standard = \"ISO\", views = [\"front\"], scale = 1, hidden = false }}\n}}\n"
        );
        let (built, made) = load(&src);
        let (sheet, _) = compose(&built, &made, &|| Vec::new());
        let outlines = outline_strokes(&sheet);
        let crown_arcs = outlines
            .iter()
            .filter(|s| matches!(s.path, Path2::Arc { sweep, .. } if sweep < PI))
            .count();
        assert_eq!(crown_arcs, 6, "{name}: expected 3 crown arcs on each face");
        let bevels = count_thirty_deg_bevels(&outlines);
        assert_eq!(bevels, 4, "{name}: expected 4 30-degree bevels");
        let (mut lo_x, mut hi_x) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut lo_y, mut hi_y) = (f64::INFINITY, f64::NEG_INFINITY);
        for s in &outlines {
            for t in [0.0, 0.5, 1.0] {
                let p = s.path.at(t);
                lo_x = lo_x.min(p.x);
                hi_x = hi_x.max(p.x);
                lo_y = lo_y.min(p.y);
                hi_y = hi_y.max(p.y);
            }
        }
        let span_y = hi_y - lo_y;
        assert!(
            (span_y - 2.0 * max_c).abs() < 0.05,
            "{name}: expected across-corners height {}, got {span_y}",
            2.0 * max_c
        );
        let corner_leak = outlines.iter().any(|s| match s.path {
            Path2::Line(a, b) => [a, b].into_iter().any(|p| {
                let at_end = (p.x - lo_x).abs() < 0.05 || (p.x - hi_x).abs() < 0.05;
                let outer = (p.y - lo_y).abs() < 0.05 || (p.y - hi_y).abs() < 0.05;
                at_end && outer
            }),
            _ => false,
        });
        assert!(!corner_leak, "{name}: square 90-degree corner leaked");
        let diag_ok = outlines.iter().all(|s| match s.path {
            Path2::Line(a, b) => {
                let dx = (b.x - a.x).abs();
                let dy = (b.y - a.y).abs();
                !(dx > 0.2 && dy > 0.2)
                    || ((dy / dx) - sqrt3).abs() < 0.05
                    || ((dx / dy) - sqrt3).abs() < 0.05
            }
            _ => true,
        });
        assert!(diag_ok, "{name}: unexpected non-30-degree diagonal stroke");
    }
}

#[test]
fn partial_thread_bolt_stops_minor_lines_at_thread_length() {
    let hex = hex_outline_src(18.0);
    let src = format!(
        r#"part bolt {{
  in length = 45 mm
  in pitch = 1.75 mm
  in minor_d = 10.106 mm
  in size = "M12"
  thread = min(length, 2 * 12 mm + 6 mm)
  cad = {{ whole = true }}
  head = extrude {{ outline = {hex}, length = 7.5 mm, cad = {{ hex = 18 mm }} }}
  shank = cylinder {{ d = 12 mm, length = length, end_chamfer = 1.2 mm }}
  join head, shank
}}
part asm {{
  b = bolt {{}}
  cad = {{ standard = "ISO", views = ["front"], scale = 1, hidden = false }}
}}"#
    );
    let (built, made) = load(&src);
    let found = threads(&built.root);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].spans, vec![(15.0, 45.0)]);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let thin_thread_lines: Vec<(P2, P2)> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(stroke) if stroke.ink == Ink::Thin => match stroke.path {
                Path2::Line(a, b) if (b.x - a.x).abs() > 20.0 && (b.y - a.y).abs() < 0.05 => {
                    Some((a, b))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        thin_thread_lines.len(),
        2,
        "expected two minor-diameter lines on partial-thread bolt, got {thin_thread_lines:?}"
    );
    let expected_len = 30.0 - (1.2 - (6.0 - 10.106 * 0.5));
    for (a, b) in thin_thread_lines {
        let len = (b.x - a.x).abs();
        assert!(
            (len - expected_len).abs() < 0.05,
            "expected thread lines to stop at chamfered minor end ({expected_len:.3} mm), got {len:.3}"
        );
    }
}
