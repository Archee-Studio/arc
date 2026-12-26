#![cfg(test)]

use arc_cad::{Item, Lack, compose, gaps, general_limit, pdf, png, svg};
use arc_design::{Design, Library, bodies, design};
use arc_solid::Body;

fn load(text: &str) -> (Design, Vec<Body>) {
    let source = format!("arc 0.1.0\n\n{text}");
    let library = Library::load("test", &|_| Some(source.clone())).unwrap();
    let (built, _) = design(&library, None).unwrap();
    let made = bodies(&built.root).unwrap();
    (built, made)
}

fn labels(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.label.as_str()),
            Item::Angle(angle) => Some(angle.label.as_str()),
            Item::Words(words) => Some(words.text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn non_drivetrain_group_skips_oil_and_drive_requirements() {
    let text = "part clamp_jaw {\n  material = \"steel\"\n  body = block { length = 60 mm, width = 20 mm, height = 15 mm }\n}\n\npart clamp {\n  name = \"Clamp\"\n  left_jaw = clamp_jaw {}\n  right_jaw = clamp_jaw {}\n  join right_jaw on left_jaw.body.top { at = 30 mm }\n  cad = { views = [\"front\", \"top\"] }\n}\n";
    let (built, made) = load(text);
    assert!(made.len() > 1);
    let owed = gaps(&built, &made);
    assert!(owed.iter().all(|gap| gap.lack != Lack::Oil), "{owed:?}");
    assert!(
        owed.iter()
            .all(|gap| !gap.what.contains("oil") && !gap.what.contains("speeds and torques")),
        "{owed:?}"
    );
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let rendered = svg(&sheet);
    assert!(!rendered.contains("Run in without load"));
    assert!(!rendered.contains("oil level"));
}

#[test]
fn iso2768_linear_table_matches_standard() {
    let cases = [
        ('f', 0.4, None),
        ('f', 0.5, Some(0.05)),
        ('f', 3.0, Some(0.05)),
        ('f', 6.0, Some(0.05)),
        ('f', 30.0, Some(0.1)),
        ('f', 120.0, Some(0.15)),
        ('f', 400.0, Some(0.2)),
        ('f', 1000.0, Some(0.3)),
        ('f', 2000.0, Some(0.5)),
        ('f', 2001.0, None),
        ('m', 2.0, Some(0.1)),
        ('m', 5.0, Some(0.1)),
        ('m', 20.0, Some(0.2)),
        ('m', 80.0, Some(0.3)),
        ('m', 250.0, Some(0.5)),
        ('m', 600.0, Some(0.8)),
        ('m', 1500.0, Some(1.2)),
        ('m', 3000.0, Some(2.0)),
        ('m', 4001.0, None),
        ('c', 1.0, Some(0.2)),
        ('c', 4.0, Some(0.3)),
        ('c', 10.0, Some(0.5)),
        ('c', 50.0, Some(0.8)),
        ('c', 200.0, Some(1.2)),
        ('c', 500.0, Some(2.0)),
        ('c', 1200.0, Some(3.0)),
        ('c', 2500.0, Some(4.0)),
        ('v', 2.0, None),
        ('v', 4.0, Some(0.5)),
        ('v', 15.0, Some(1.0)),
        ('v', 100.0, Some(1.5)),
        ('v', 300.0, Some(2.5)),
        ('v', 800.0, Some(4.0)),
        ('v', 1500.0, Some(6.0)),
        ('v', 3500.0, Some(8.0)),
        ('M', 25.0, Some(0.2)),
        ('x', 25.0, None),
    ];
    for (class, mm, expected) in cases {
        assert_eq!(general_limit(class, mm), expected, "{class} {mm}");
    }
}

#[test]
fn slanted_arm_gets_aligned_leg_and_included_angle() {
    let text = "part arm {\n  body = extrude {\n    length = 30 mm,\n    outline = [[0 mm, 0 mm], [40 mm, 0 mm], [60 mm, 20 mm], [40 mm, 40 mm], [20 mm, 20 mm]]\n  }\n  cad = { views = [\"right\", \"front\"] }\n}\n";
    let (built, made) = load(text);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let found = labels(&sheet.items);
    assert!(found.contains(&"28.28"), "{found:?}");
    assert!(found.contains(&"90\u{b0}"), "{found:?}");
}

#[test]
fn iso_view_emits_flat_shade_items_and_opt_out_works() {
    let shaded = "part box {\n  body = block { length = 60 mm, width = 40 mm, height = 30 mm }\n  cad = { views = [\"front\", \"top\", \"iso\"] }\n}\n";
    let (built, made) = load(shaded);
    let (sheet, notes) = compose(&built, &made, &|| Vec::new());
    assert_eq!(notes, []);
    let shades: Vec<f64> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Shade { points, gray } => {
                assert_eq!(points.len(), 3);
                Some(*gray)
            }
            _ => None,
        })
        .collect();
    assert!(!shades.is_empty());
    assert!(
        shades.iter().all(|g| (0.42..=0.92).contains(g)),
        "{shades:?}"
    );
    let out_svg = svg(&sheet);
    assert!(out_svg.contains("fill:rgb("), "{out_svg}");
    assert!(pdf(&sheet).is_ok());

    let plain = "part box {\n  body = block { length = 60 mm, width = 40 mm, height = 30 mm }\n  cad = { views = [\"front\", \"top\", \"iso\"], shaded = false }\n}\n";
    let (built, made) = load(plain);
    let (sheet, notes) = compose(&built, &made, &|| Vec::new());
    assert_eq!(notes, []);
    assert!(
        !sheet
            .items
            .iter()
            .any(|item| matches!(item, Item::Shade { .. }))
    );
}

#[test]
fn iso_view_uses_material_rgb_shading_in_svg_png_and_pdf() {
    let text = "part bush {\n  material = \"brass\"\n  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n  cad = { views = [\"front\", \"top\", \"iso\"] }\n}\n";
    let (built, made) = load(text);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let tints = sheet.look.shade_tints();
    assert!(!tints.is_empty());
    assert!(tints.iter().all(|[r, g, b]| r > g && g > b), "{tints:?}");
    let out_svg = svg(&sheet);
    assert!(out_svg.contains("fill:rgb("), "{out_svg}");
    let out_png = png(&sheet).unwrap();
    assert!(out_png.starts_with(b"\x89PNG"));
    assert_eq!(out_png[25], 2);
    assert!(pdf(&sheet).is_ok());
}

#[test]
fn counted_holes_and_thru_work_on_non_plate_parts() {
    let text = "part block_part {\n  base = block { length = 80 mm, width = 40 mm, height = 20 mm }\n  h1 = cylinder { d = 8 mm, length = 20 mm, cut = true }\n  h2 = cylinder { d = 8 mm, length = 20 mm, cut = true }\n  join h1 in base.top { at = 20 mm, across = 0 mm }\n  join h2 in base.top { at = 60 mm, across = 0 mm }\n  cad = { views = [\"top\", \"front\"] }\n}\n";
    let (built, made) = load(text);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let found = labels(&sheet.items);
    assert!(found.contains(&"2x \u{2300}8"), "{found:?}");

    let thru_text = "part block_part {\n  base = block { length = 80 mm, width = 40 mm, height = 20 mm }\n  h1 = cylinder { d = 8 mm, length = 20 mm, cut = true }\n  h2 = cylinder { d = 8 mm, length = 20 mm, cut = true }\n  join h1 in base.top { at = 20 mm, across = 0 mm }\n  join h2 in base.top { at = 60 mm, across = 0 mm }\n  cad = { views = [\"top\", \"front\"], thru = true }\n}\n";
    let (built, made) = load(thru_text);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let found = labels(&sheet.items);
    assert!(found.contains(&"2x \u{2300}8 THRU"), "{found:?}");
}

#[test]
fn dxf_comment_sanitizes_newlines_without_group_code_injection() {
    let text = "part box {\n  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n  cad = { views = [\"front\"] }\n}\n";
    let (built, made) = load(text);
    let (mut sheet, _) = compose(&built, &made, &|| Vec::new());
    sheet.source = Some("line1\r\n0\r\nINJECTED\nline3\rline4".to_owned());
    let bytes = arc_cad::dxf(&sheet).unwrap();
    let dxf_text = std::str::from_utf8(&bytes).unwrap();
    let expected_prefix =
        "999\r\nline1\r\n999\r\n0\r\n999\r\nINJECTED\r\n999\r\nline3\r\n999\r\nline4\r\n";
    let rest = dxf_text.strip_prefix(expected_prefix).unwrap_or_else(|| {
        panic!(
            "unexpected prefix: {:?}",
            &dxf_text[..dxf_text.len().min(200)]
        )
    });
    assert!(
        rest.trim_start().starts_with("0\r\n"),
        "expected DXF section start after comments, got {:?}",
        &rest[..rest.len().min(40)]
    );
}

#[test]
fn dxf_frame_strokes_do_not_pollute_model_space_grid() {
    let mut sheet = arc_cad::Sheet::blank(0.5);
    sheet.width = 100.0;
    sheet.height = 100.0;
    sheet.frame.push(Item::Stroke(arc_cad::Stroke {
        ink: arc_cad::Ink::Outline,
        path: arc_cad::Path2::Line(arc_cad::P2::new(0.0, 0.0), arc_cad::P2::new(100.0, 0.0)),
    }));
    sheet.items.push(Item::Hatch(arc_cad::Hatch {
        loops: vec![vec![
            (arc_cad::P2::new(0.0, 0.0), 0.0),
            (arc_cad::P2::new(10.0, 0.0), 0.0),
            (arc_cad::P2::new(10.0, 10.0), 0.0),
            (arc_cad::P2::new(0.0, 10.0), 0.0),
        ]],
        turn: 0.0,
        gap: 2.0,
        cross: false,
        phase: 0.0,
        origin: arc_cad::P2::default(),
    }));
    let bytes = arc_cad::dxf(&sheet).unwrap();
    let doc = acadrust::DxfReader::from_reader(std::io::Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    for entity in doc.model_space_entities() {
        if let acadrust::entities::EntityType::Hatch(hatch) = entity {
            assert!(!hatch.is_associative);
            assert!(hatch.paths.iter().all(|p| p.boundary_handles.is_empty()));
        }
    }
}

#[test]
fn each_part_of_each_view_is_one_named_group() {
    let text = "part one {\n  in wide = 40 mm\n  body = block { length = wide, width = wide, height = 20 mm }\n}\npart both {\n  low = one {}\n  high = one { wide = 20 mm }\n  join high on low.body.top { centred = true }\n  cad = { views = [\"front\", \"top\"] }\n}\n";
    let (built, made) = load(text);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let read = |bytes: Vec<u8>, dwg: bool| {
        let from = std::io::Cursor::new(bytes);
        if dwg {
            acadrust::DwgReader::from_stream(from).read().unwrap()
        } else {
            let reader = acadrust::DxfReader::from_reader(from).unwrap();
            reader.read().unwrap()
        }
    };
    for doc in [
        read(arc_cad::dxf(&sheet).unwrap(), false),
        read(arc_cad::dwg(&sheet).unwrap(), true),
    ] {
        let mut names = Vec::new();
        for object in doc.objects.values() {
            if let acadrust::objects::ObjectType::Group(group) = object {
                assert!(group.entities.len() >= 3, "{group:?}");
                names.push(group.description.clone());
            }
        }
        names.sort();
        assert_eq!(names, ["both.high", "both.high", "both.low", "both.low"]);
    }
}

#[test]
fn hatch_phase_is_translation_invariant_with_view_datum() {
    use arc_cad::{Hatch, P2, turned};
    use std::f64::consts::FRAC_PI_4;

    let origin = P2::new(2.0, 3.0);
    let square = vec![
        (P2::new(0.0, 0.0), 0.0),
        (P2::new(20.0, 0.0), 0.0),
        (P2::new(20.0, 20.0), 0.0),
        (P2::new(0.0, 20.0), 0.0),
    ];
    let base = Hatch {
        loops: vec![square],
        turn: FRAC_PI_4,
        gap: 3.0,
        cross: true,
        phase: 0.25,
        origin,
    };
    let shift = P2::new(17.3, -9.7);
    let Item::Hatch(moved) = turned(&Item::Hatch(base.clone()), 0.0, shift) else {
        panic!("expected hatch item");
    };
    assert!((moved.origin.x - (origin.x + shift.x)).abs() < 1e-9);
    assert!((moved.origin.y - (origin.y + shift.y)).abs() < 1e-9);

    for angle in [base.turn, base.turn + std::f64::consts::FRAC_PI_2] {
        let up = P2::new(-angle.sin(), angle.cos());
        let expected_delta = shift.dot(up);
        let actual_delta = moved.shift_along(angle, moved.gap) - base.shift_along(angle, base.gap);
        assert!(
            (actual_delta - expected_delta).abs() < 1e-9,
            "angle={angle} actual={actual_delta} expected={expected_delta}"
        );
    }

    let make_sheet = |h: &Hatch| {
        let mut sheet = arc_cad::Sheet::blank(0.5);
        sheet.width = 100.0;
        sheet.height = 100.0;
        sheet.items.push(Item::Hatch(h.clone()));
        sheet
    };
    let base_svg = svg(&make_sheet(&base));
    let moved_svg = svg(&make_sheet(&moved));
    assert!(base_svg.contains("patternTransform="));
    assert!(moved_svg.contains("patternTransform="));

    let extract_tx_ty = |text: &str| {
        let after = text.split("translate(").nth(1)?;
        let inside = after.split(')').next()?;
        let mut parts = inside.split_whitespace();
        let tx: f64 = parts.next()?.parse().ok()?;
        let ty: f64 = parts.next()?.parse().ok()?;
        Some((tx, ty))
    };
    let (bx, by) = extract_tx_ty(&base_svg).unwrap_or((0.0, 0.0));
    let (mx, my) = extract_tx_ty(&moved_svg).unwrap_or((0.0, 0.0));
    let (sin, cos) = base.turn.sin_cos();
    let expected_my = (by - shift.dot(P2::new(-sin, cos))).rem_euclid(base.gap);
    let expected_mx = (bx - shift.dot(P2::new(-cos, -sin))).rem_euclid(base.gap);
    let wrap_diff = |a: f64, b: f64, g: f64| (a - b).rem_euclid(g).min((b - a).rem_euclid(g));
    assert!(
        wrap_diff(my, expected_my, base.gap) < 1e-3,
        "{my} vs {expected_my}"
    );
    assert!(
        wrap_diff(mx, expected_mx, base.gap) < 1e-3,
        "{mx} vs {expected_mx}"
    );

    let dxf_base = acadrust::DxfReader::from_reader(std::io::Cursor::new(
        arc_cad::dxf(&make_sheet(&base)).unwrap(),
    ))
    .unwrap()
    .read()
    .unwrap();
    let dxf_moved = acadrust::DxfReader::from_reader(std::io::Cursor::new(
        arc_cad::dxf(&make_sheet(&moved)).unwrap(),
    ))
    .unwrap()
    .read()
    .unwrap();
    let line_origins = |doc: &acadrust::CadDocument| -> Vec<(f64, f64, f64)> {
        doc.model_space_entities()
            .filter_map(|e| match e {
                acadrust::entities::EntityType::Hatch(h) => Some(h),
                _ => None,
            })
            .flat_map(|h| {
                h.pattern
                    .lines
                    .iter()
                    .map(|l| (l.angle, l.base_point.x, l.base_point.y))
            })
            .collect()
    };
    let l0 = line_origins(&dxf_base);
    let l1 = line_origins(&dxf_moved);
    assert_eq!(l0.len(), 2);
    assert_eq!(l1.len(), 2);
    for ((a0, x0, y0), (a1, x1, y1)) in l0.iter().zip(&l1) {
        assert!((a0 - a1).abs() < 1e-9);
        assert!((x1 - x0 - shift.x * 2.0).abs() < 1e-6);
        assert!((y1 - y0 - shift.y * 2.0).abs() < 1e-6);
    }
}
