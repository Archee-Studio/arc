use std::f64::consts::PI;

use arc_cad::{
    Anchor, Hatch, Ink, Item, Mark, P2, Path2, Plot, Sheet, Step, Stroke, Words, compose,
};

use crate::load;

fn hatches(sheet: &Sheet) -> Vec<&Hatch> {
    sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(hatch) => Some(hatch),
            _ => None,
        })
        .collect()
}

fn strokes(sheet: &Sheet) -> Vec<&Stroke> {
    sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(stroke) => Some(stroke),
            _ => None,
        })
        .collect()
}

fn sample_loop(lp: &[(P2, f64)]) -> Vec<P2> {
    let mut pts = Vec::new();
    for ((a, bulge), (b, _)) in lp.iter().zip(lp.iter().cycle().skip(1)) {
        if bulge.abs() < 1e-6 {
            pts.push(*a);
            continue;
        }
        let chord = a.to(*b);
        let turn = 4.0 * bulge.atan();
        let half = (turn * 0.5).sin();
        if half.abs() < 1e-9 {
            pts.push(*a);
            continue;
        }
        let radius = chord / (2.0 * half.abs());
        let dir = P2::new((b.x - a.x) / chord, (b.y - a.y) / chord);
        let perp = P2::new(-dir.y, dir.x);
        let sign = if turn >= 0.0 { 1.0 } else { -1.0 };
        let mid = P2::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y));
        let off = radius
            .mul_add(radius, -(0.25 * chord * chord))
            .max(0.0)
            .sqrt();
        let center = mid.shift(perp.x * sign * off, perp.y * sign * off);
        let start = (a.y - center.y).atan2(a.x - center.x);
        let steps = 12_u32;
        for step in 0..steps {
            let angle = (turn * f64::from(step)).mul_add(1.0 / f64::from(steps), start);
            pts.push(P2::new(
                radius.mul_add(angle.cos(), center.x),
                radius.mul_add(angle.sin(), center.y),
            ));
        }
    }
    pts
}

fn inside_poly(p: P2, poly: &[P2]) -> bool {
    let mut inside = false;
    for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x) {
            inside = !inside;
        }
    }
    inside
}

fn hatch_contains_model_point(hatch: &Hatch, scale: f64, model_pt: P2) -> bool {
    let sheet_pt = P2::new(
        model_pt.x.mul_add(scale, hatch.origin.x),
        model_pt.y.mul_add(scale, hatch.origin.y),
    );
    let mut depth = 0_usize;
    for lp in &hatch.loops {
        let poly = sample_loop(lp);
        if inside_poly(sheet_pt, &poly) {
            depth += 1;
        }
    }
    !depth.is_multiple_of(2)
}

fn angle_diff_mod_pi(a: f64, b: f64) -> f64 {
    let diff = (a - b).rem_euclid(PI);
    diff.min(PI - diff)
}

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

fn stroke_box(strokes: &[&Stroke]) -> Option<(f64, f64, f64, f64)> {
    let mut lo = (f64::INFINITY, f64::INFINITY);
    let mut hi = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for stroke in strokes {
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let p = stroke.path.at(t);
            lo = (lo.0.min(p.x), lo.1.min(p.y));
            hi = (hi.0.max(p.x), hi.1.max(p.y));
        }
    }
    lo.0.is_finite().then_some((lo.0, lo.1, hi.0, hi.1))
}

#[test]
fn iso_128_44_01_longitudinal_shaft_and_fasteners_stay_unhatched() {
    let hex_head = hex_outline_src(18.0);
    let hex_nut = hex_outline_src(18.0);
    let src = format!(
        r#"part bolt {{
  head = extrude {{ outline = {hex_head}, length = 8 mm }}
  shank = cylinder {{ d = 12 mm, length = 36 mm }}
  join head on shank.end {{ centred = true }}
  cad = {{ whole = true, hex = 18 mm }}
}}
part nut {{
  body = extrude {{ outline = {hex_nut}, length = 10 mm }}
  bore = cylinder {{ d = 12 mm, length = 12 mm, cut = true }}
  join bore in body.start {{ centred = true }}
  cad = {{ whole = true, hex = 18 mm, hex_both = true }}
}}
part washer {{
  ring = cylinder {{ d = 24 mm, length = 3 mm }}
  bore = cylinder {{ d = 13 mm, length = 5 mm, cut = true }}
  join bore in ring.start {{ centred = true }}
  cad = {{ whole = true }}
}}
part asm {{
  housing = block {{ length = 90 mm, width = 70 mm, height = 50 mm }}
  shaft_bore = cylinder {{ d = 16 mm, length = 92 mm, cut = true }}
  shaft = cylinder {{ d = 16 mm, length = 90 mm }}
  pin_hole = cylinder {{ d = 8 mm, length = 30 mm, cut = true }}
  pin = cylinder {{ d = 8 mm, length = 28 mm }}
  fastener = bolt {{}}
  top_washer = washer {{}}
  top_nut = nut {{}}
  join shaft_bore in housing.left {{ centred = true }}
  join shaft in housing.left {{ centred = true }}
  join pin_hole in housing.front {{ at = 60 mm, across = 0 mm }}
  join pin in housing.front {{ at = 60 mm, across = 0 mm }}
  join fastener.shank in housing.top {{ at = 20 mm, across = 0 mm }}
  join top_washer.ring on housing.bottom {{ at = 20 mm, across = 0 mm }}
  join top_nut.body on top_washer.ring.end {{ centred = true }}
  cad = {{ standard = "ISO", views = ["section"], scale = 1, hidden = false }}
}}"#
    );
    let (built, made) = load(&src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let all_hatches = hatches(&sheet);
    assert!(
        !all_hatches.is_empty(),
        "expected housing to produce section hatching"
    );
    let housing_pts = [P2::new(45.0, 18.0), P2::new(45.0, -18.0)];
    for pt in housing_pts {
        assert!(
            all_hatches
                .iter()
                .any(|h| h.gap > 0.0 && hatch_contains_model_point(h, sheet.scale, pt)),
            "expected hatched housing at {pt:?}"
        );
    }
    let unhatched_pts = [
        ("shaft", P2::new(45.0, 0.0)),
        ("bolt_shank", P2::new(20.0, 12.0)),
        ("bolt_head", P2::new(20.0, 54.0)),
        ("washer", P2::new(20.0, -1.5)),
        ("nut", P2::new(20.0, -8.0)),
        ("pin", P2::new(60.0, 0.0)),
    ];
    for (name, pt) in unhatched_pts {
        assert!(
            !all_hatches
                .iter()
                .any(|h| hatch_contains_model_point(h, sheet.scale, pt)),
            "longitudinal {name} at {pt:?} must not be hatched"
        );
    }
}

#[test]
fn iso_128_50_03_adjacent_touching_parts_have_distinct_hatch() {
    let src = r#"part outer_ring {
  body = cylinder { d = 60 mm, length = 24 mm }
  bore = cylinder { d = 40 mm, length = 26 mm, cut = true }
  join bore in body.start { centred = true }
}
part inner_flange {
  body = cylinder { d = 40 mm, length = 24 mm }
  bore = cylinder { d = 20 mm, length = 26 mm, cut = true }
  join bore in body.start { centred = true }
}
part asm {
  outer = outer_ring {}
  inner = inner_flange {}
  join inner.body in outer.body.start { centred = true }
  cad = { standard = "ISO", views = ["section"], scale = 1, hidden = false }
}"#;
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let found: Vec<&Hatch> = hatches(&sheet)
        .into_iter()
        .filter(|h| h.gap > 0.0)
        .collect();
    assert!(
        found.len() >= 2,
        "expected separate hatches for outer ring and inner flange, got {}",
        found.len()
    );
    let outer_h = found
        .iter()
        .find(|h| hatch_contains_model_point(h, sheet.scale, P2::new(12.0, 25.0)))
        .expect("outer ring hatch");
    let inner_h = found
        .iter()
        .find(|h| hatch_contains_model_point(h, sheet.scale, P2::new(12.0, 15.0)))
        .expect("inner flange hatch");
    let angle_delta = angle_diff_mod_pi(outer_h.turn, inner_h.turn);
    let max_gap = outer_h.gap.max(inner_h.gap);
    let pitch_delta = (outer_h.gap - inner_h.gap).abs() / max_gap;
    assert!(
        angle_delta > 2.0_f64.to_radians() || pitch_delta > 0.085,
        "adjacent cut parts fused: outer=({}, {}) inner=({}, {})",
        outer_h.turn,
        outer_h.gap,
        inner_h.turn,
        inner_h.gap
    );
}

#[test]
fn iso_128_50_04_thin_gasket_fills_solid_while_normal_wall_hatches() {
    let src = r#"part gasket {
  material = "gasket"
  body = cylinder { d = 60 mm, length = 1.5 mm }
  bore = cylinder { d = 24 mm, length = 4 mm, cut = true }
  join bore in body.start { centred = true }
}
part flange {
  material = "steel"
  body = cylinder { d = 60 mm, length = 16 mm }
  bore = cylinder { d = 24 mm, length = 18 mm, cut = true }
  join bore in body.start { centred = true }
}
part asm {
  seal = gasket {}
  wall = flange {}
  join wall.body on seal.body.end { centred = true }
  cad = { standard = "ISO", views = ["section"], scale = 1, hidden = false }
}"#;
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let all_hatches = hatches(&sheet);
    let solid: Vec<&Hatch> = all_hatches
        .iter()
        .copied()
        .filter(|h| h.gap <= 1e-9)
        .collect();
    let lined: Vec<&Hatch> = all_hatches
        .iter()
        .copied()
        .filter(|h| h.gap > 0.0)
        .collect();
    assert!(!solid.is_empty(), "expected solid fill for 1.5 mm gasket");
    assert!(!lined.is_empty(), "expected standard hatch for 16 mm wall");
    let rendered = arc_cad::svg(&sheet);
    assert!(
        rendered.contains("fill:#000"),
        "expected solid black fill in rendered SVG"
    );
}

#[test]
fn iso_6410_01_thread_partial_root_arc_hex_chamfer_and_no_hidden_strokes() {
    let thread_src = r#"part block_body {
  plate = block { length = 40 mm, width = 40 mm, height = 30 mm }
  tap = cylinder {
    d = 10.2 mm
    length = 18 mm
    cut = true
    cad = { thread = { size = "M12", pitch = 1.75 mm, length = 15 mm } }
  }
  join tap in plate.right { centred = true }
}
part stud {
  shank = cylinder {
    d = 12 mm
    length = 24 mm
    cad = { thread = { size = "M12", pitch = 1.75 mm, length = 18 mm } }
  }
}
part asm {
  host = block_body {}
  bolt = stud {}
  join bolt.shank on host.plate.left { centred = true }
  cad = { standard = "ISO", views = ["front", "right", "left"], scale = 1, hidden = false }
}"#;
    let (built, made) = load(thread_src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let all_strokes = strokes(&sheet);
    assert!(
        all_strokes.iter().all(|s| s.ink != Ink::Hidden),
        "cad.hidden = false must emit zero Ink::Hidden strokes"
    );
    let partial_arcs: Vec<f64> = all_strokes
        .iter()
        .filter(|s| s.ink == Ink::Thin)
        .filter_map(|s| match s.path {
            Path2::Arc { sweep, radius, .. } if radius > 4.0 && radius < 7.0 => {
                Some(sweep.to_degrees())
            }
            _ => None,
        })
        .collect();
    assert!(
        partial_arcs.len() >= 2,
        "expected partial root arcs for bolt and tapped hole end views, got {partial_arcs:?}"
    );
    for deg in partial_arcs {
        assert!(
            (265.0..=305.0).contains(&deg),
            "expected ~270-300 deg partial root arc, got {deg} deg"
        );
    }

    let hex_head = hex_outline_src(18.0);
    let hex_src = format!(
        r#"part bolt {{
  head = extrude {{ outline = {hex_head}, length = 7.5 mm, cad = {{ hex = 18 mm }} }}
  shank = cylinder {{ d = 12 mm, length = 30 mm }}
  join shank on head.end {{ centred = true }}
}}
part asm {{
  b = bolt {{}}
  cad = {{ standard = "ISO", views = ["front"], scale = 1, hidden = false }}
}}"#
    );
    let (h_built, h_made) = load(&hex_src);
    let (h_sheet, _) = compose(&h_built, &h_made, &|| Vec::new());
    let h_strokes = strokes(&h_sheet);
    assert!(
        h_strokes.iter().all(|s| s.ink != Ink::Hidden),
        "hex elevation with hidden = false must emit zero Ink::Hidden strokes"
    );
    let outlines: Vec<&Stroke> = h_strokes
        .iter()
        .copied()
        .filter(|s| s.ink == Ink::Outline)
        .collect();
    let crowns = outlines
        .iter()
        .filter(|s| matches!(s.path, Path2::Arc { sweep, .. } if sweep < PI))
        .count();
    assert_eq!(
        crowns, 3,
        "expected 3 crown arcs on across-corners hex head"
    );
    let sqrt3 = 3.0_f64.sqrt();
    let bevels: Vec<(P2, P2)> = outlines
        .iter()
        .filter_map(|s| match s.path {
            Path2::Line(a, b) => {
                let dx = (b.x - a.x).abs();
                let dy = (b.y - a.y).abs();
                let is_30 = (dy > 0.2 && dx > 0.2)
                    && (((dy / dx) - sqrt3).abs() < 0.05 || ((dx / dy) - sqrt3).abs() < 0.05);
                is_30.then_some((a, b))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        bevels.len(),
        2,
        "expected two 30-degree chamfer bevel lines"
    );
    let (min_x, min_y, max_x, max_y) = stroke_box(&outlines).expect("head outline bounds");
    let max_c = 9.0 / 30.0_f64.to_radians().cos();
    let corner_leak = outlines.iter().any(|s| match s.path {
        Path2::Line(a, b) => [a, b].into_iter().any(|p| {
            let at_head_end = (p.x - min_x).abs() < 0.05;
            let mid_y = f64::midpoint(min_y, max_y);
            let outer_y = (p.y - mid_y).abs();
            at_head_end && outer_y > max_c - 0.15
        }),
        _ => false,
    });
    assert!(
        !corner_leak,
        "hex chamfer must clip square corners past chamfer seam (min_x={min_x}, max_x={max_x})"
    );
}

#[test]
fn iso_2203_01_helical_gear_pitch_circle_unhatched_teeth_and_breakout_slants() {
    let pitch_d = 4.0 * 24.0 / 20.0_f64.to_radians().cos();
    let pitch_r = pitch_d * 0.5;
    let src = format!(
        r#"part gear {{
  in module = 4 mm
  in teeth = 24
  in helix = 20 deg
  in pitch_d = {pitch_d:.4} mm
  in tip_d = 110 mm
  in root_d = 92 mm
  blank = cylinder {{ d = 92 mm, length = 40 mm }}
  bore = cylinder {{ d = 30 mm, length = 44 mm, cut = true }}
  crown = revolve {{
    outline = [[0 mm, 46 mm], [40 mm, 46 mm], [40 mm, 55 mm], [0 mm, 55 mm]]
    cad = {{ hatch = false, slant = 20 deg }}
  }}
  join bore in blank.start {{ centred = true }}
  join crown in blank.start {{ centred = true }}
  cad = {{ kind = "toothed" }}
}}
part shaft_part {{
  body = cylinder {{ d = 30 mm, length = 100 mm }}
}}
part asm {{
  shaft = shaft_part {{}}
  wheel = gear {{}}
  join wheel.blank in shaft.body.start {{ centred = true }}
  cad = {{
    standard = "ISO"
    views = ["section", "right"]
    scale = 1
    hidden = false
    open = [{{ of = "wheel.crown", mode = "exterior", half = "right", span = 0.2, view = "section" }}]
  }}
}}"#
    );
    let (built, made) = load(&src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let all_strokes = strokes(&sheet);
    let pitch_arcs: Vec<f64> = all_strokes
        .iter()
        .filter(|s| s.ink == Ink::Center)
        .filter_map(|s| match s.path {
            Path2::Arc { radius, .. } => Some(radius),
            _ => None,
        })
        .collect();
    assert!(
        pitch_arcs
            .iter()
            .any(|r| (*r - pitch_r * sheet.scale).abs() < 0.2),
        "expected Ink::Center pitch circle at r={}, got {pitch_arcs:?}",
        pitch_r * sheet.scale
    );

    let all_hatches = hatches(&sheet);
    assert!(
        !all_hatches.is_empty(),
        "expected gear blank to be hatched in axial section"
    );
    assert!(
        !all_hatches.iter().any(|h| hatch_contains_model_point(
            h,
            sheet.scale,
            P2::new(20.0, 50.5)
        )),
        "gear tooth crown must stay unhatched in axial section"
    );
    assert!(
        !all_hatches.iter().any(|h| hatch_contains_model_point(
            h,
            sheet.scale,
            P2::new(20.0, -50.5)
        )),
        "gear tooth crown lower half must stay unhatched in axial section"
    );

    let slanted: Vec<(P2, P2)> = all_strokes
        .iter()
        .filter(|s| s.ink == Ink::Thin)
        .filter_map(|s| match s.path {
            Path2::Line(a, b) => {
                let dx = (b.x - a.x).abs();
                let dy = (b.y - a.y).abs();
                let len = dx.hypot(dy);
                (len > 2.0 && dx > 0.3 && dy > 0.3).then_some((a, b))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        slanted.len(),
        3,
        "expected 3 thin slanted helical lines in partial breakout, got {slanted:?}"
    );
}

#[test]
fn iso_128_20_01_dense_reduced_scale_selects_tight_2_to_1_pen_group() {
    let src = r#"part housing_part {
  body = block { length = 180 mm, width = 120 mm, height = 90 mm }
  bore = cylinder { d = 40 mm, length = 184 mm, cut = true }
  join bore in body.left { centred = true }
}
part shaft_part {
  body = cylinder { d = 40 mm, length = 220 mm }
}
part asm {
  housing = housing_part {}
  shaft = shaft_part {}
  join shaft.body in housing.body.left { centred = true }
  cad = { standard = "ISO", views = ["front", "top"], scale = 0.5 }
}"#;
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    assert!(
        (sheet.scale - 0.5).abs() < 1e-6,
        "expected reduced scale 0.5, got {}",
        sheet.scale
    );
    let outline = sheet.look.pen(Ink::Outline).width;
    let thin = sheet.look.pen(Ink::Thin).width;
    assert!(
        (outline - 0.35).abs() < 1e-6,
        "expected ISO 128-20 outline pen 0.35 mm, got {outline}"
    );
    assert!(
        (thin - 0.18).abs() < 1e-6,
        "expected ISO 128-20 thin pen 0.18 mm, got {thin}"
    );
    let ratio = outline / thin;
    assert!(
        (ratio - 2.0).abs() < 0.1,
        "expected ~2:1 pen ratio, got {ratio}"
    );
}

#[test]
fn iso_128_50_05_section_hatch_breaks_around_interior_text() {
    let src = "part housing {\n  body = block { length = 100 mm, width = 80 mm, height = 60 mm }\n  bore = cylinder { d = 24 mm, length = 104 mm, cut = true }\n  join bore in body.left { centred = true }\n  cad = { standard = \"ISO\", views = [\"section\"], scale = 1, hidden = false }\n}";
    let (built, made) = load(src);
    let (mut sheet, _) = compose(&built, &made, &|| Vec::new());
    let hatch = hatches(&sheet)
        .into_iter()
        .find(|h| h.gap > 0.0)
        .expect("hatch")
        .clone();
    let probe = P2::new(50.0, 21.0);
    assert!(hatch_contains_model_point(&hatch, sheet.scale, probe));
    let at = P2::new(
        probe.x.mul_add(sheet.scale, hatch.origin.x),
        probe.y.mul_add(sheet.scale, hatch.origin.y) - 1.75,
    );
    let text = Words {
        at,
        text: "4x R8".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    };
    sheet.items.push(Item::Words(text.clone()));
    let plot = Plot::of(&sheet);
    let (lo_x, hi_x, lo_y, hi_y) = (at.x - 5.6, at.x + 5.6, at.y, at.y + text.height);
    let w = sheet.look.pen(Ink::Hatch).width;
    let hits = |a: P2, b: P2| {
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for (p, q, mn, mx) in [(a.x, b.x, lo_x, hi_x), (a.y, b.y, lo_y, hi_y)] {
            let d = q - p;
            if d.abs() < 1e-9 {
                if p <= mn || p >= mx {
                    return false;
                }
                continue;
            }
            let (s, t) = ((mn - p) / d, (mx - p) / d);
            (lo, hi) = (lo.max(s.min(t)), hi.min(s.max(t)));
            if lo >= hi {
                return false;
            }
        }
        lo < hi
    };
    let mut segs = 0_usize;
    let mut bad = Vec::new();
    for mark in &plot.marks {
        let Mark::Line { steps, width, dash } = mark else {
            continue;
        };
        let [Step::Move(a), Step::Line(b)] = steps.as_slice() else {
            continue;
        };
        if !dash.is_empty() || (*width - w).abs() > 1e-6 {
            continue;
        }
        if angle_diff_mod_pi((b.y - a.y).atan2(b.x - a.x), hatch.turn) > 0.01 {
            continue;
        }
        segs += 1;
        if hits(*a, *b) {
            bad.push((*a, *b));
        }
    }
    assert!(segs > 0, "expected hatch segments");
    assert!(bad.is_empty(), "hatch hit text box: {bad:?}");
}
