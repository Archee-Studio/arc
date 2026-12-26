mod hatch;

use hatch::{compose_sheet, hatch_filled, sheet_hatch_loops};

#[test]
fn exterior_breakout_on_helical_gear_section_masks_right_hatch_and_draws_slants_and_wave() {
    let text = "arc 0.1.0\n\npart wheel {\n  body = cylinder { d = 80 mm, length = 30 mm, cad = { slant = 20 deg } }\n  bore = cylinder { d = 24 mm, length = 32 mm, cut = true }\n  join bore in body.start { at = -1 mm }\n  cad = {\n    views = [\"section\"],\n    hidden = false,\n    dims = false,\n    open = [{ of = \"body\", view = \"section\", mode = \"exterior\", outline = [[0 mm, -45 mm], [20 mm, -45 mm], [20 mm, 45 mm], [0 mm, 45 mm]] }]\n  }\n}\n";
    let (sheet, notes) = compose_sheet("exterior_helical_gear", text);
    assert_eq!(notes, []);
    let loops = sheet_hatch_loops(&sheet);
    assert!(!loops.is_empty(), "expected left-half section hatch loops");
    let outlines: Vec<&arc_cad::Path2> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Stroke(s) if s.ink == arc_cad::Ink::Outline => Some(&s.path),
            _ => None,
        })
        .collect();
    let (min_x, max_x, min_y, max_y) = outlines
        .iter()
        .flat_map(|path| match path {
            arc_cad::Path2::Line(a, b) => vec![*a, *b],
            arc_cad::Path2::Poly(pts) => pts.clone(),
            arc_cad::Path2::Arc { center, radius, .. } => vec![
                center.shift(-*radius, -*radius),
                center.shift(*radius, *radius),
            ],
            arc_cad::Path2::Ellipse { .. } | arc_cad::Path2::Bend(_) => {
                vec![path.at(0.0), path.at(0.5), path.at(1.0)]
            }
        })
        .fold(
            (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
            |(lx, hx, ly, hy), p| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
        );
    let (cx, cy) = (f64::midpoint(min_x, max_x), f64::midpoint(min_y, max_y));
    let scale = sheet.scale;
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(8.0f64.mul_add(-scale, cx), 25.0f64.mul_add(scale, cy))
        ),
        "expected left half rim hatched"
    );
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(8.0f64.mul_add(-scale, cx), 25.0f64.mul_add(-scale, cy))
        ),
        "expected lower left half rim hatched"
    );
    for iy in [-30.0, -20.0, 0.0, 20.0, 30.0] {
        for ix in [5.0, 10.0, 13.0] {
            let p = arc_cad::P2::new(ix * scale + cx, iy * scale + cy);
            assert!(
                !hatch_filled(&loops, p),
                "expected zero hatch on right half at ({ix}, {iy})"
            );
        }
    }
    let slants = sheet
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                arc_cad::Item::Stroke(s)
                    if s.ink == arc_cad::Ink::Thin
                        && matches!(s.path, arc_cad::Path2::Line(a, b)
                            if (b.x - a.x).abs() > 2.0 * scale && (b.y - a.y).abs() > 0.5 * scale)
            )
        })
        .count();
    assert_eq!(
        slants, 3,
        "expected 3 ISO 2203 slanted tooth lines on exterior half"
    );
    let has_wave = sheet.items.iter().any(|item| {
        matches!(
            item,
            arc_cad::Item::Stroke(s)
                if s.ink == arc_cad::Ink::Thin
                    && matches!(&s.path, arc_cad::Path2::Poly(pts)
                        if pts.len() >= 4
                            && pts.iter().map(|p| p.x).fold(f64::MAX, f64::min) < cx - 0.1 * scale
                            && pts.iter().map(|p| p.x).fold(f64::MIN, f64::max) > cx + 0.1 * scale)
        )
    });
    assert!(
        has_wave,
        "expected wavy ISO 128 break curve between sectioned and exterior halves"
    );
}

#[test]
fn exterior_breakout_in_assembly_preserves_housing_hatch_and_adds_gear_slants() {
    let text = "arc 0.1.0\n\npart casing {\n  body = block { length = 100 mm, width = 60 mm, height = 120 mm }\n  room = block { length = 60 mm, width = 44 mm, height = 96 mm, cut = true }\n  join room in body.front { centred = true }\n  bore = cylinder { d = 24 mm, length = 110 mm, cut = true }\n  join bore in body.left { centred = true }\n}\n\npart wheel {\n  body = cylinder { d = 80 mm, length = 30 mm, cad = { slant = 20 deg } }\n  bore = cylinder { d = 24 mm, length = 32 mm, cut = true }\n  join bore in body.start { at = -1 mm }\n}\n\npart asm {\n  housing = casing {}\n  shaft = cylinder { d = 24 mm, length = 120 mm }\n  gear = wheel {}\n  join shaft in housing.bore { at = -5 mm }\n  join gear.body in shaft { at = 45 mm }\n  cad = {\n    views = [\"section\"],\n    hidden = false,\n    auto = false,\n    open = [{ of = \"gear\", view = \"section\", mode = \"exterior\", outline = [[0 mm, -48 mm], [25 mm, -48 mm], [25 mm, 48 mm], [0 mm, 48 mm]] }]\n  }\n}\n";
    let (sheet, notes) = compose_sheet("exterior_asm_gear", text);
    assert_eq!(notes, []);
    let loops = sheet_hatch_loops(&sheet);
    assert!(loops.len() >= 2, "expected housing and gear hatch loops");
    let (min_x, max_x, min_y, max_y) = loops.iter().flat_map(|r| r.iter()).fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(lx, hx, ly, hy), (p, _)| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    );
    let (cx, cy) = (f64::midpoint(min_x, max_x), f64::midpoint(min_y, max_y));
    let scale = sheet.scale;
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(max_x - 8.0 * scale, max_y - 6.0 * scale)
        ),
        "expected housing top-right wall hatch preserved"
    );
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(max_x - 8.0 * scale, min_y + 6.0 * scale)
        ),
        "expected housing bottom-right wall hatch preserved"
    );
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(8.0f64.mul_add(-scale, cx), 25.0f64.mul_add(scale, cy))
        ),
        "expected gear left half hatched"
    );
    assert!(
        !hatch_filled(
            &loops,
            arc_cad::P2::new(8.0f64.mul_add(scale, cx), 25.0f64.mul_add(scale, cy))
        ),
        "expected gear right half unhatched"
    );
    let slants = sheet
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                arc_cad::Item::Stroke(s)
                    if s.ink == arc_cad::Ink::Thin
                        && matches!(s.path, arc_cad::Path2::Line(a, b)
                            if (b.x - a.x).abs() > 2.0 * scale && (b.y - a.y).abs() > 0.5 * scale)
            )
        })
        .count();
    assert_eq!(
        slants, 3,
        "expected 3 ISO 2203 slanted tooth lines on exterior half"
    );
}

#[test]
fn exterior_half_right_adapts_when_gear_diameter_doubles() {
    for d in [80.0_f64, 160.0_f64] {
        let text = format!(
            "arc 0.1.0\n\npart wheel {{\n  body = cylinder {{ d = {d} mm, length = 30 mm, cad = {{ slant = 20 deg }} }}\n  bore = cylinder {{ d = 24 mm, length = 32 mm, cut = true }}\n  join bore in body.start {{ at = -1 mm }}\n  cad = {{\n    views = [\"section\"],\n    hidden = false,\n    dims = false,\n    open = [{{ of = \"body\", view = \"section\", mode = \"exterior\", half = \"right\" }}]\n  }}\n}}\n"
        );
        let (sheet, notes) = compose_sheet(&format!("exterior_half_d{d}"), &text);
        assert_eq!(notes, []);
        let loops = sheet_hatch_loops(&sheet);
        assert!(
            !loops.is_empty(),
            "expected left-half section hatch loops for d={d}"
        );
        let outlines: Vec<&arc_cad::Path2> = sheet
            .items
            .iter()
            .filter_map(|item| match item {
                arc_cad::Item::Stroke(s) if s.ink == arc_cad::Ink::Outline => Some(&s.path),
                _ => None,
            })
            .collect();
        let (min_x, max_x, min_y, max_y) = outlines
            .iter()
            .flat_map(|path| match path {
                arc_cad::Path2::Line(a, b) => vec![*a, *b],
                arc_cad::Path2::Poly(pts) => pts.clone(),
                arc_cad::Path2::Arc { center, radius, .. } => vec![
                    center.shift(-*radius, -*radius),
                    center.shift(*radius, *radius),
                ],
                arc_cad::Path2::Ellipse { .. } | arc_cad::Path2::Bend(_) => {
                    vec![path.at(0.0), path.at(0.5), path.at(1.0)]
                }
            })
            .fold(
                (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
                |(lx, hx, ly, hy), p| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
            );
        let (cx, cy) = (f64::midpoint(min_x, max_x), f64::midpoint(min_y, max_y));
        let scale = sheet.scale;
        let rim = 0.35 * d;
        assert!(
            hatch_filled(
                &loops,
                arc_cad::P2::new(8.0f64.mul_add(-scale, cx), rim.mul_add(scale, cy))
            ),
            "expected upper left rim hatched for d={d}"
        );
        assert!(
            hatch_filled(
                &loops,
                arc_cad::P2::new(8.0f64.mul_add(-scale, cx), rim.mul_add(-scale, cy))
            ),
            "expected lower left rim hatched for d={d}"
        );
        for iy in [-rim, -0.25 * d, 0.0, 0.25 * d, rim] {
            for ix in [5.0, 10.0, 13.0] {
                let p = arc_cad::P2::new(ix * scale + cx, iy * scale + cy);
                assert!(
                    !hatch_filled(&loops, p),
                    "expected zero hatch on right half for d={d} at ({ix}, {iy})"
                );
            }
        }
        let slants = sheet
            .items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    arc_cad::Item::Stroke(s)
                        if s.ink == arc_cad::Ink::Thin
                            && matches!(s.path, arc_cad::Path2::Line(a, b)
                                if (b.x - a.x).abs() > 2.0 * scale && (b.y - a.y).abs() > 0.5 * scale)
                )
            })
            .count();
        assert_eq!(
            slants, 3,
            "expected 3 ISO 2203 slanted tooth lines for d={d}"
        );
        let has_wave = sheet.items.iter().any(|item| {
            matches!(
                item,
                arc_cad::Item::Stroke(s)
                    if s.ink == arc_cad::Ink::Thin
                        && matches!(&s.path, arc_cad::Path2::Poly(pts)
                            if pts.len() >= 4
                                && pts.iter().map(|p| p.x).fold(f64::MAX, f64::min) < cx - 0.1 * scale
                                && pts.iter().map(|p| p.x).fold(f64::MIN, f64::max) > cx + 0.1 * scale)
            )
        });
        assert!(has_wave, "expected wavy ISO 128 break curve for d={d}");
    }
}

#[test]
fn exterior_half_right_in_assembly_preserves_housing_hatch_and_adds_gear_slants() {
    let text = "arc 0.1.0\n\npart casing {\n  body = block { length = 100 mm, width = 60 mm, height = 120 mm }\n  room = block { length = 60 mm, width = 44 mm, height = 96 mm, cut = true }\n  join room in body.front { centred = true }\n  bore = cylinder { d = 24 mm, length = 110 mm, cut = true }\n  join bore in body.left { centred = true }\n}\n\npart wheel {\n  body = cylinder { d = 80 mm, length = 30 mm, cad = { slant = 20 deg } }\n  bore = cylinder { d = 24 mm, length = 32 mm, cut = true }\n  join bore in body.start { at = -1 mm }\n}\n\npart asm {\n  housing = casing {}\n  shaft = cylinder { d = 24 mm, length = 120 mm }\n  gear = wheel {}\n  join shaft in housing.bore { at = -5 mm }\n  join gear.body in shaft { at = 45 mm }\n  cad = {\n    views = [\"section\"],\n    hidden = false,\n    auto = false,\n    open = [{ of = \"gear\", view = \"section\", mode = \"exterior\", half = \"right\" }]\n  }\n}\n";
    let (sheet, notes) = compose_sheet("exterior_half_asm_gear", text);
    assert_eq!(notes, []);
    let loops = sheet_hatch_loops(&sheet);
    assert!(loops.len() >= 2, "expected housing and gear hatch loops");
    let (min_x, max_x, min_y, max_y) = loops.iter().flat_map(|r| r.iter()).fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(lx, hx, ly, hy), (p, _)| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    );
    let (cx, cy) = (f64::midpoint(min_x, max_x), f64::midpoint(min_y, max_y));
    let scale = sheet.scale;
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(max_x - 8.0 * scale, max_y - 6.0 * scale)
        ),
        "expected housing top-right wall hatch preserved"
    );
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(max_x - 8.0 * scale, min_y + 6.0 * scale)
        ),
        "expected housing bottom-right wall hatch preserved"
    );
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(8.0f64.mul_add(-scale, cx), 25.0f64.mul_add(scale, cy))
        ),
        "expected gear left half hatched"
    );
    assert!(
        !hatch_filled(
            &loops,
            arc_cad::P2::new(8.0f64.mul_add(scale, cx), 25.0f64.mul_add(scale, cy))
        ),
        "expected gear right half unhatched"
    );
    let slants = sheet
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                arc_cad::Item::Stroke(s)
                    if s.ink == arc_cad::Ink::Thin
                        && matches!(s.path, arc_cad::Path2::Line(a, b)
                            if (b.x - a.x).abs() > 2.0 * scale && (b.y - a.y).abs() > 0.5 * scale)
            )
        })
        .count();
    assert_eq!(
        slants, 3,
        "expected 3 ISO 2203 slanted tooth lines on exterior half"
    );
}

#[test]
fn exterior_half_right_on_composite_std_gear_emits_child_crown_slants_and_wave() {
    let text = "arc 0.1.0\nuse std/gear\n\npart out_sub {\n  shaft = cylinder { d = 30 mm, length = 100 mm }\n  gear = gear { module = 3 mm, teeth = 40, width = 30 mm, bore = 30 mm, helix = 20 deg }\n  join gear.rim in shaft { at = 35 mm }\n}\n\npart asm {\n  out = out_sub {}\n  cad = {\n    views = [\"section\"],\n    hidden = false,\n    auto = false,\n    open = [{ of = \"out.gear\", view = \"section\", mode = \"exterior\", half = \"right\" }]\n  }\n}\n";
    let (sheet, notes) = compose_sheet("exterior_composite_gear", text);
    assert_eq!(notes, []);
    let loops = sheet_hatch_loops(&sheet);
    assert!(!loops.is_empty(), "expected left-half gear hatch loops");
    let outlines: Vec<&arc_cad::Path2> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Stroke(s) if s.ink == arc_cad::Ink::Outline => Some(&s.path),
            _ => None,
        })
        .collect();
    let (min_x, max_x, min_y, max_y) = outlines
        .iter()
        .flat_map(|path| match path {
            arc_cad::Path2::Line(a, b) => vec![*a, *b],
            arc_cad::Path2::Poly(pts) => pts.clone(),
            arc_cad::Path2::Arc { center, radius, .. } => vec![
                center.shift(-*radius, -*radius),
                center.shift(*radius, *radius),
            ],
            arc_cad::Path2::Ellipse { .. } | arc_cad::Path2::Bend(_) => {
                vec![path.at(0.0), path.at(0.5), path.at(1.0)]
            }
        })
        .fold(
            (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
            |(lx, hx, ly, hy), p| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
        );
    let (cx, cy) = (f64::midpoint(min_x, max_x), f64::midpoint(min_y, max_y));
    let scale = sheet.scale;
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(8.0f64.mul_add(-scale, cx), 35.0f64.mul_add(scale, cy))
        ),
        "expected left half rim hatched"
    );
    for iy in [-40.0, -25.0, 25.0, 40.0] {
        for ix in [5.0, 10.0, 13.0] {
            let p = arc_cad::P2::new(ix * scale + cx, iy * scale + cy);
            assert!(
                !hatch_filled(&loops, p),
                "expected zero hatch on right half at ({ix}, {iy})"
            );
        }
    }
    let slants = sheet
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                arc_cad::Item::Stroke(s)
                    if s.ink == arc_cad::Ink::Thin
                        && matches!(s.path, arc_cad::Path2::Line(a, b)
                            if (b.x - a.x).abs() > 2.0 * scale && (b.y - a.y).abs() > 0.5 * scale)
            )
        })
        .count();
    assert_eq!(
        slants, 3,
        "expected 3 ISO 2203 slanted tooth lines on composite gear exterior half"
    );
    let has_wave = sheet.items.iter().any(|item| {
        matches!(
            item,
            arc_cad::Item::Stroke(s)
                if s.ink == arc_cad::Ink::Thin
                    && matches!(&s.path, arc_cad::Path2::Poly(pts)
                        if pts.len() >= 4
                            && pts.iter().map(|p| p.x).fold(f64::MAX, f64::min) < cx - 0.1 * scale
                            && pts.iter().map(|p| p.x).fold(f64::MIN, f64::max) > cx + 0.1 * scale)
        )
    });
    assert!(
        has_wave,
        "expected wavy ISO 128 break curve on composite gear"
    );
}

#[test]
fn exterior_section_top_vertical_gear_emits_right_slants_and_wave() {
    let text = "arc 0.1.0\nuse std/gear\n\npart sub {\n  shaft = cylinder { d = 30 mm, length = 100 mm }\n  wheel = gear { module = 3 mm, teeth = 40, width = 30 mm, bore = 30 mm, helix = -16.2 deg }\n  join wheel.rim in shaft { at = 35 mm }\n}\n\npart asm {\n  base = block { length = 180 mm, width = 100 mm, height = 100 mm }\n  bore = cylinder { d = 30 mm, length = 100 mm, cut = true }\n  join bore in base.front { centred = true }\n  out = sub {}\n  join out.shaft on bore { at = 0 mm, flip = true }\n  cad = {\n    views = [\"section_top\"],\n    hidden = false,\n    auto = false,\n    open = [{ of = \"out.wheel\", view = \"section_top\", mode = \"exterior\", half = \"right\" }]\n  }\n}\n";
    let (sheet, notes) = compose_sheet("exterior_section_top_vert", text);
    assert_eq!(notes, []);
    let loops = sheet_hatch_loops(&sheet);
    assert!(!loops.is_empty(), "expected left-half section hatch loops");
    let (min_x, max_x, min_y, max_y) = loops.iter().flat_map(|r| r.iter()).fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(lx, hx, ly, hy), (p, _)| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    );
    let cx = f64::midpoint(min_x, max_x);
    let cy = f64::midpoint(min_y, max_y);
    let scale = sheet.scale;
    let right_slants = sheet
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                arc_cad::Item::Stroke(s)
                    if s.ink == arc_cad::Ink::Thin
                        && matches!(s.path, arc_cad::Path2::Line(a, b)
                            if (b.y - a.y).abs() > 5.0 * scale
                                && (b.x - a.x).abs() > 1.0 * scale
                                && (b.x - a.x).abs() < (b.y - a.y).abs()
                                && f64::midpoint(a.x, b.x) > cx + 5.0 * scale)
            )
        })
        .count();
    assert_eq!(
        right_slants, 3,
        "expected 3 ISO 2203 slanted lines on right exterior half"
    );
    let has_wave = sheet.items.iter().any(|item| {
        matches!(
            item,
            arc_cad::Item::Stroke(s)
                if s.ink == arc_cad::Ink::Thin
                    && matches!(&s.path, arc_cad::Path2::Poly(pts)
                        if pts.len() >= 4
                            && pts.iter().map(|p| p.y).fold(f64::MAX, f64::min) < cy
                            && pts.iter().map(|p| p.x).fold(f64::MIN, f64::max)
                                - pts.iter().map(|p| p.x).fold(f64::MAX, f64::min)
                                > 0.1 * scale)
        )
    });
    assert!(has_wave, "expected wavy ISO 128 break curve in section_top");
}
