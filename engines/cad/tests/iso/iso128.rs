use std::f64::consts::{FRAC_PI_4, PI};

use acadrust::LineWeight;
use acadrust::entities::EntityType;
use arc_cad::{Hatch, Ink, Item, P2, compose};

use crate::{dxf_doc, load};

#[test]
fn line_weights_match_profile_in_look_and_dxf_layers() {
    for (std_name, outline_mm, outline_wt, frame_mm, frame_wt, thin_mm) in [
        ("ISO", 0.50, 50_i16, 0.70, 70_i16, 0.25),
        ("GOST", 0.70, 70_i16, 0.70, 70_i16, 0.25),
        ("ASME", 0.60, 60_i16, 0.70, 70_i16, 0.30),
    ] {
        let src = format!(
            "part block_part {{\n  body = block {{ length = 60 mm, width = 40 mm, height = 30 mm }}\n  cad = {{ standard = \"{std_name}\", views = [\"front\", \"top\"] }}\n}}\n"
        );
        let (built, made) = load(&src);
        let (sheet, _) = compose(&built, &made, &|| Vec::new());
        assert!((sheet.look.pen(Ink::Outline).width - outline_mm).abs() < 1e-6);
        assert!((sheet.look.pen(Ink::Frame).width - frame_mm).abs() < 1e-6);
        assert!((sheet.look.pen(Ink::Hidden).width - thin_mm).abs() < 1e-6);
        let doc = dxf_doc(&sheet);
        let outline_layer = doc.layers.get("OUTLINE").unwrap();
        assert_eq!(
            outline_layer.line_weight,
            LineWeight::Value(outline_wt),
            "{std_name}"
        );
        let frame_layer = doc.layers.get("FRAME").unwrap();
        assert_eq!(
            frame_layer.line_weight,
            LineWeight::Value(frame_wt),
            "{std_name}"
        );
    }
}

#[test]
fn section_view_emits_iso128_hatch_in_sheet_and_dxf() {
    let src = "part bush {\n  outer = cylinder { d = 50 mm, length = 30 mm }\n  bore = cylinder { d = 24 mm, length = 30 mm, cut = true }\n  join bore in outer.end\n  cad = { standard = \"ISO\", views = [\"section\"] }\n}\n";
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let hatches: Vec<_> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(hatch) => Some(hatch),
            _ => None,
        })
        .collect();
    assert!(!hatches.is_empty());
    for hatch in hatches {
        assert!((hatch.turn.abs() - FRAC_PI_4).abs() < 1e-6);
        assert!(hatch.gap > 0.0 && hatch.gap.is_finite());
        assert!(!hatch.loops.is_empty());
    }
    let doc = dxf_doc(&sheet);
    let dxf_hatches: Vec<_> = doc
        .model_space_entities()
        .filter_map(|entity| match entity {
            EntityType::Hatch(hatch) => Some(hatch),
            _ => None,
        })
        .collect();
    assert!(!dxf_hatches.is_empty());
    for hatch in dxf_hatches {
        assert_eq!(hatch.common.layer, "HATCH");
        assert_eq!(hatch.pattern.name, "ANSI31");
        assert!(hatch.pattern_scale > 0.0 && hatch.pattern_scale.is_finite());
        assert!(!hatch.paths.is_empty());
        assert_eq!(
            hatch.is_associative,
            hatch
                .paths
                .iter()
                .all(|path| !path.boundary_handles.is_empty())
        );
    }
}

fn seg_dist_sq(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len_sq = dx.mul_add(dx, dy * dy);
    if len_sq <= 1e-18 {
        return (p.x - a.x).mul_add(p.x - a.x, (p.y - a.y) * (p.y - a.y));
    }
    let t = ((p.x - a.x).mul_add(dx, (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    let (qx, qy) = (t.mul_add(dx, a.x), t.mul_add(dy, a.y));
    (p.x - qx).mul_add(p.x - qx, (p.y - qy) * (p.y - qy))
}

fn hatch_loops_touch(a: &Hatch, b: &Hatch, eps: f64) -> bool {
    let eps_sq = eps * eps;
    for la in &a.loops {
        for lb in &b.loops {
            for (&p0, &p1) in la
                .iter()
                .map(|(p, _)| p)
                .zip(la.iter().cycle().skip(1).map(|(p, _)| p))
            {
                for (&q0, &q1) in lb
                    .iter()
                    .map(|(p, _)| p)
                    .zip(lb.iter().cycle().skip(1).map(|(p, _)| p))
                {
                    let hit = seg_dist_sq(p0, q0, q1)
                        .min(seg_dist_sq(p1, q0, q1))
                        .min(seg_dist_sq(q0, p0, p1))
                        .min(seg_dist_sq(q1, p0, p1))
                        <= eps_sq;
                    if hit {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn same_hatch_angle(a: f64, b: f64) -> bool {
    let diff = (a - b).rem_euclid(PI);
    diff.min(PI - diff) < 2.0_f64.to_radians()
}

#[test]
fn bearing_races_and_touching_solids_never_share_hatch_angle() {
    let src = r#"part unit_bearing {
  inner = revolve {
    cad = { dims = false, ring = "inner" }
    outline = [[0 mm, 20 mm], [18 mm, 20 mm], [18 mm, 27 mm], [0 mm, 27 mm]]
  }
  outer = revolve {
    cad = { dims = false, ring = "outer" }
    outline = [[0 mm, 38 mm], [18 mm, 38 mm], [18 mm, 45 mm], [0 mm, 45 mm]]
  }
  balls = revolve {
    cad = { hatch = false, dims = false, rolling = "ball" }
    outline = [[4 mm, 27.5 mm, 5 mm], [14 mm, 27.5 mm, 5 mm], [14 mm, 37.5 mm, 5 mm], [4 mm, 37.5 mm, 5 mm]]
  }
  join outer on inner
  join balls on inner
}
part shaft_part {
  body = cylinder { d = 40 mm, length = 90 mm, cad = { whole = true } }
}
part spacer_part {
  body = revolve {
    outline = [[0 mm, 20 mm], [14 mm, 20 mm], [14 mm, 28 mm], [0 mm, 28 mm]]
  }
}
part housing_part {
  body = revolve {
    outline = [[0 mm, 45 mm], [50 mm, 45 mm], [50 mm, 58 mm], [0 mm, 58 mm]]
  }
}
part cover_part {
  body = revolve {
    outline = [[0 mm, 28 mm], [12 mm, 28 mm], [12 mm, 38 mm], [16 mm, 38 mm], [16 mm, 58 mm], [0 mm, 58 mm]]
  }
}
part asm {
  shaft = shaft_part {}
  brg_a = unit_bearing {}
  brg_b = unit_bearing {}
  spacer = spacer_part {}
  housing = housing_part {}
  cover = cover_part {}
  join brg_a on shaft.body { at = 16 mm }
  join brg_b on shaft.body { at = 34 mm }
  join spacer on shaft.body { at = 52 mm }
  join housing on shaft.body { at = 16 mm }
  join cover on shaft.body { at = 0 mm }
  cad = { standard = "ISO", views = ["section"], scale = 1, hidden = false }
}"#;
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let lined: Vec<&Hatch> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(h) if h.gap > 0.0 => Some(h),
            _ => None,
        })
        .collect();
    assert!(
        lined.len() >= 5,
        "expected at least 5 hatched solids, got {}",
        lined.len()
    );
    for (i, a) in lined.iter().enumerate() {
        for (j, b) in lined.iter().enumerate().skip(i + 1) {
            if hatch_loops_touch(a, b, 0.35) {
                assert!(
                    !same_hatch_angle(a.turn, b.turn),
                    "touching hatches {i} and {j} shared angle {} vs {} (gaps {} vs {})",
                    a.turn.to_degrees(),
                    b.turn.to_degrees(),
                    a.gap,
                    b.gap
                );
            }
        }
    }
}

#[test]
fn small_bearing_races_hatch_denser_than_housing_at_half_scale() {
    let src = r#"part unit_bearing {
  inner = revolve {
    cad = { dims = false, ring = "inner" }
    outline = [[0 mm, 20 mm], [18 mm, 20 mm], [18 mm, 26 mm], [0 mm, 26 mm]]
  }
  outer = revolve {
    cad = { dims = false, ring = "outer" }
    outline = [[0 mm, 34 mm], [18 mm, 34 mm], [18 mm, 40 mm], [0 mm, 40 mm]]
  }
  join outer on inner
}
part housing_part {
  body = revolve {
    outline = [[-20 mm, 40 mm], [38 mm, 40 mm], [38 mm, 70 mm], [-20 mm, 70 mm]]
  }
}
part asm {
  brg = unit_bearing {}
  housing = housing_part {}
  join housing on brg.inner
  cad = { standard = "ISO", views = ["section"], scale = 0.5, hidden = false }
}"#;
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let lined: Vec<&Hatch> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(h) if h.gap > 0.0 => Some(h),
            _ => None,
        })
        .collect();
    assert!(
        lined.len() >= 2,
        "expected race and housing hatches, got {}",
        lined.len()
    );
    let min_gap = lined.iter().map(|h| h.gap).fold(f64::INFINITY, f64::min);
    let max_gap = lined
        .iter()
        .map(|h| h.gap)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        min_gap >= 1.2 - 1e-6,
        "non-gasket hatch collapsed below 1.2mm paper floor: {min_gap}"
    );
    assert!(
        max_gap > min_gap + 0.25,
        "expected bearing race ({min_gap}) to hatch denser than housing ({max_gap})"
    );
}

#[test]
fn short_local_breakout_stays_gently_bounded_in_sheet() {
    let src = r#"part plate {
  body = block { length = 80 mm, width = 60 mm, height = 30 mm }
  bore = cylinder { d = 14 mm, length = 16 mm, cut = true }
  join bore in body.top { centred = true }
}
part asm {
  piece = plate {}
  cad = {
    standard = "ISO"
    views = ["front"]
    scale = 1
    hidden = false
    open = [{ of = "piece", view = "front", outline = [[-12 mm, -12 mm], [12 mm, -12 mm], [12 mm, 12 mm], [-12 mm, 12 mm]] }]
  }
}"#;
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let waves: Vec<&Vec<P2>> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(stroke) if stroke.ink == Ink::Thin => match &stroke.path {
                arc_cad::Path2::Poly(pts) if pts.len() >= 4 => Some(pts),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert!(!waves.is_empty(), "expected freehand local breakout wave");
    for pts in waves {
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let len = a.to(b);
        let left = a.way(b).left();
        let max_off = pts
            .iter()
            .map(|p| P2::new(p.x - a.x, p.y - a.y).dot(left).abs())
            .fold(0.0_f64, f64::max);
        assert!(
            max_off <= len * 0.045,
            "local breakout wave bulged too wide: {max_off} over span {len}"
        );
    }
}

#[test]
fn helical_band_slant_lines_group_tightly_inside_blank() {
    let src = r#"part wheel {
  body = cylinder { d = 110 mm, length = 40 mm, cad = { slant = 20 deg } }
  bore = cylinder { d = 30 mm, length = 42 mm, cut = true }
  join bore in body.start { at = -1 mm }
  cad = { standard = "ISO", views = ["front"], scale = 1, hidden = false, dims = false }
}"#;
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let slants: Vec<(P2, P2)> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(stroke) if stroke.ink == Ink::Thin => match stroke.path {
                arc_cad::Path2::Line(a, b) => {
                    let dx = (b.x - a.x).abs();
                    let dy = (b.y - a.y).abs();
                    (dx > 2.0 && dy > 0.5).then_some((a, b))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        slants.len(),
        3,
        "expected 3 ISO 2203 slant lines, got {slants:?}"
    );
    let mut ys: Vec<f64> = slants
        .iter()
        .map(|(a, b)| f64::midpoint(a.y, b.y))
        .collect();
    ys.sort_by(f64::total_cmp);
    let spread = ys[2] - ys[0];
    assert!(
        spread <= 0.20 * 40.0 * sheet.scale,
        "slant trio spread too wide across face: {spread}"
    );
    let xs: Vec<f64> = slants.iter().flat_map(|(a, b)| [a.x, b.x]).collect();
    let x_span = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - xs.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(
        x_span <= 40.0 * sheet.scale + 1e-3,
        "slant lines overshot blank width: {x_span}"
    );
}
