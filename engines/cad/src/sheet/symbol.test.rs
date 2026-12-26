use std::f64::consts::TAU;

use arc_design::{Library, bodies, design};
use arc_solid::{Pose, V3};

use crate::flat::{Ink, P2, Path2};
use crate::paper::Item;
use crate::sheet::{Inputs, compose};

fn no_inputs() -> Vec<arc_design::Moved> {
    Vec::new()
}

fn inputs() -> Inputs<'static> {
    &no_inputs
}

fn load_inline(source: &str) -> (arc_design::Design, Vec<arc_solid::Body>) {
    let library = Library::load("test", &|_| Some(source.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    let found = design(&library, None)
        .unwrap_or_else(|errs| panic!("design failed: {errs:?}"))
        .0;
    let made = bodies(&found.root).unwrap_or_else(|e| panic!("bodies failed: {e:?}"));
    (found, made)
}

fn load_std_and_compile(source: &str) -> (arc_design::Design, Vec<arc_solid::Body>) {
    let library = Library::load("test", &|name| {
        if name == "test" {
            return Some(source.to_owned());
        }
        let stem = name.strip_prefix("./").unwrap_or(name);
        let stem = stem.strip_prefix("std/").unwrap_or(stem);
        arc_design::bundled(&format!("std/{stem}")).map(str::to_owned)
    })
    .unwrap_or_else(|errs| panic!("load std failed: {errs:?}"));
    let found = design(&library, None)
        .unwrap_or_else(|errs| panic!("design failed: {errs:?}"))
        .0;
    let made = bodies(&found.root).unwrap_or_else(|e| panic!("bodies failed: {e:?}"));
    (found, made)
}

#[test]
fn vector_grammar_covers_primitives_styling_and_composition() {
    let source = r#"
arc 0.1.0

part gram {
  cad = {
    frame = false
    diagram = {
      front = [
        { line = [[0 mm, 0 mm], [20 mm, 0 mm, 2 mm], [20 mm, 10 mm, 2 mm], [0 mm, 10 mm]], close = true, hide = true, hatch = 45 deg, ink = "outline" },
        { line = [[-5 mm, 5 mm], [25 mm, 5 mm]], ink = "center", past = 3 mm },
        { line = [[0 mm, -2 mm], [20 mm, -2 mm]], ink = "hidden" },
        { line = [[0 mm, -4 mm], [20 mm, -4 mm]], ink = "thin" },
        { line = [[0 mm, -6 mm], [20 mm, -6 mm]], ink = "dim" },
        { line = [[0 mm, -8 mm], [20 mm, -8 mm]], ink = "frame" },
        { line = [[0 mm, -9 mm], [20 mm, -9 mm]], ink = "cut" },
        { line = [[0 mm, -9.5 mm], [20 mm, -9.5 mm]], ink = "phantom" },
        { line = [[0 mm, -10 mm], [20 mm, -10 mm]], ink = "none" },
        { circle = 8 mm, at = [10 mm, 5 mm], hide = true, hatch = { turn = 135 deg, gap = 2 mm } },
        { arc = 4 mm, at = [10 mm, 5 mm], from = 0 deg, to = 180 deg, ink = "thin" },
        { area = [[[0 mm, 20 mm], [10 mm, 20 mm], [10 mm, 28 mm], [0 mm, 28 mm]], { circle = 4 mm, at = [5 mm, 24 mm] }], hatch = { turn = 45 deg, gap = 1.5 mm, cross = true } },
        { group = [{ line = [[1 mm, 1 mm], [5 mm, 1 mm]], ink = "outline" }], mirror = "both", at = [40 mm, 5 mm], turn = 0 deg },
        { group = [{ line = [[0 mm, 0 mm], [10 mm, 0 mm]], ink = "thin" }], clip = [[2 mm, -2 mm], [8 mm, -2 mm], [8 mm, 2 mm], [2 mm, 2 mm]], at = [50 mm, 0 mm] },
        { group = [{ line = [[0 mm, 2 mm], [2 mm, 2 mm]], ink = "outline" }], flip = "x", at = [60 mm, 0 mm] },
        { circle = 2 mm, at = [5 mm, 0 mm], copies = { count = 4, turn = 90 deg, about = [0 mm, 0 mm] } },
        { line = [[0 mm, 30 mm], [3 mm, 30 mm]], copies = { count = 3, step = [5 mm, 0 mm] }, ink = "thin" },
      ]
    }
  }
}
"#;
    let (found, made) = load_inline(source);
    assert!(made.is_empty());
    let (sheet, notes) = compose(&found, &made, inputs());
    assert!(
        notes.iter().all(|n| !n.0.contains("diagram` was ignored")),
        "unexpected ignored note: {notes:?}"
    );
    let fills = sheet
        .items
        .iter()
        .filter(|i| matches!(i, Item::Shade { gray, .. } if (*gray - 1.0).abs() < 1e-6))
        .count();
    let hatches = sheet
        .items
        .iter()
        .filter(|i| matches!(i, Item::Hatch(_)))
        .count();
    assert!(fills >= 2, "expected hide fills, got {fills}");
    assert!(hatches >= 3, "expected hatches, got {hatches}");
    for ink in [
        Ink::Outline,
        Ink::Hidden,
        Ink::Center,
        Ink::Thin,
        Ink::Dim,
        Ink::Frame,
        Ink::Cut,
        Ink::Phantom,
    ] {
        assert!(
            sheet
                .items
                .iter()
                .any(|i| matches!(i, Item::Stroke(s) if s.ink == ink)),
            "missing stroke with ink {ink:?}"
        );
    }
    let has_arc = sheet.items.iter().any(|i| {
        matches!(
            i,
            Item::Stroke(s) if matches!(s.path, Path2::Arc { sweep, .. } if sweep.abs() > 0.5 && sweep.abs() < TAU - 0.1)
        )
    });
    assert!(has_arc, "expected corner fillet / arc strokes");
    let has_clipped = sheet.items.iter().any(|i| {
        matches!(
            i,
            Item::Stroke(s) if s.ink == Ink::Thin
                && matches!(s.path, Path2::Line(a, b) if (b.x - a.x - 6.0 * sheet.scale).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3)
        )
    });
    assert!(has_clipped, "expected group clip to trim line to 6 mm");
    let has_cross_hatch = sheet
        .items
        .iter()
        .any(|i| matches!(i, Item::Hatch(h) if h.cross && h.loops.len() == 2));
    assert!(
        has_cross_hatch,
        "expected cross-hatched area with circular hole"
    );
}

#[test]
fn real_3d_bearing_renders_declarative_symbol_in_section_and_end_and_keeps_solids() {
    let source = r#"
arc 0.1.0

use std/bearing

part unit {
  b = bearing { size = "6206" }
  cad = { views = ["section", "left"] }
}
"#;
    let (found, made) = load_std_and_compile(source);
    assert!(
        !made.is_empty(),
        "bearing must keep its real 3D revolve solids"
    );
    let (sheet, notes) = compose(&found, &made, inputs());
    assert!(
        notes.iter().all(|n| !n.0.contains("symbol` was ignored")),
        "unexpected ignored note: {notes:?}"
    );
    let fills = sheet
        .items
        .iter()
        .filter(|i| matches!(i, Item::Shade { gray, .. } if (*gray - 1.0).abs() < 1e-6))
        .count();
    let hatches = sheet
        .items
        .iter()
        .filter(|i| matches!(i, Item::Hatch(_)))
        .count();
    let full_circles = sheet
        .items
        .iter()
        .filter(|i| {
            matches!(
                i,
                Item::Stroke(s) if matches!(s.path, Path2::Arc { sweep, .. } if (sweep.abs() - TAU).abs() < 1e-3)
            )
        })
        .count();
    assert!(
        fills >= 4,
        "expected bearing hide masks for balls and box, got {fills}"
    );
    assert!(hatches >= 4, "expected bearing race hatches, got {hatches}");
    assert!(
        full_circles >= 8,
        "expected ball & end-view circles, got {full_circles}"
    );
}

#[test]
fn real_3d_seal_renders_declarative_symbol_and_suppresses_raw_hatch() {
    let source = r#"
arc 0.1.0

use std/seal

part unit {
  s = seal { d = 30 mm, outside = 52 mm, width = 10 mm }
  cad = { views = ["section", "left"] }
}
"#;
    let (found, made) = load_std_and_compile(source);
    assert!(
        !made.is_empty(),
        "seal must keep its real 3D revolve solids"
    );
    let (sheet, notes) = compose(&found, &made, inputs());
    assert!(
        notes.iter().all(|n| !n.0.contains("symbol` was ignored")),
        "unexpected ignored note: {notes:?}"
    );
    let cross_hatches = sheet
        .items
        .iter()
        .filter(|i| matches!(i, Item::Hatch(h) if h.cross))
        .count();
    let solid_hatches = sheet
        .items
        .iter()
        .filter(|i| matches!(i, Item::Hatch(h) if h.gap == 0.0))
        .count();
    assert_eq!(cross_hatches, 2, "expected mirrored elastomer cross-hatch");
    assert_eq!(
        solid_hatches, 2,
        "expected mirrored solid garter spring hatch"
    );
}

#[test]
fn symbol_transforms_through_nonzero_pose_and_rotation() {
    let source = r#"
arc 0.1.0

use std/bearing

part unit {
  shaft = cylinder { d = 30 mm, length = 80 mm }
  b = bearing { size = "6206" }
  join b on shaft { at = 40 mm }
  cad = { views = ["section"] }
}
"#;
    let (found, made) = load_std_and_compile(source);
    let (sheet, _) = compose(&found, &made, inputs());
    let has_circle = sheet.items.iter().any(|i| {
        matches!(
            i,
            Item::Stroke(s) if matches!(s.path, Path2::Arc { sweep, .. } if (sweep.abs() - TAU).abs() < 1e-3)
        )
    });
    assert!(
        has_circle,
        "translated bearing must still project symbol circles"
    );
    let pose = Pose {
        at: V3::new(40.0, 0.0, 20.0),
        x: V3::new(-1.0, 0.0, 0.0),
        y: V3::new(0.0, 1.0, 0.0),
        z: V3::new(0.0, 0.0, -1.0),
    };
    let cam = crate::camera::Camera::named("section").expect("section camera");
    let xf = super::place::section_xform(pose, &cam, cam.toward, V3::default())
        .expect("flipped axial pose projects cleanly");
    let p = xf.apply(P2::new(10.0, 5.0));
    assert!((p.x - 30.0).abs() < 1e-6);
    assert!((p.y - 15.0).abs() < 1e-6);
}

#[test]
fn overlay_stamps_post_projection_strokes_anchored_to_child_feature() {
    let source = r#"
arc 0.1.0

part unit {
  base = block { length = 40 mm, width = 20 mm, height = 20 mm }
  boss = cylinder { d = 10 mm, length = 15 mm }
  join boss on base.top { at = 20 mm, across = 10 mm }
  cad = {
    views = ["front"]
    overlay = {
      front = [
        { circle = 12 mm, at = "boss", ink = "dim" },
        { line = [[-5 mm, 0 mm], [5 mm, 0 mm]], at = "boss", ink = "center", past = 2 mm },
        { line = [[0 mm, 0 mm], [10 mm, 10 mm]], at = [5 mm, 5 mm], ink = "thin" },
      ]
    }
  }
}
"#;
    let (found, made) = load_inline(source);
    let (sheet, notes) = compose(&found, &made, inputs());
    assert!(
        notes.iter().all(|n| !n.0.contains("overlay` was ignored")),
        "unexpected ignored note: {notes:?}"
    );
    let dim_circle = sheet.items.iter().any(|i| {
        matches!(
            i,
            Item::Stroke(s) if s.ink == Ink::Dim
                && matches!(s.path, Path2::Arc { sweep, .. } if (sweep.abs() - TAU).abs() < 1e-3)
        )
    });
    assert!(dim_circle, "expected dim overlay circle anchored to boss");
    let thin_diag = sheet.items.iter().any(|i| {
        matches!(
            i,
            Item::Stroke(s) if s.ink == Ink::Thin
                && matches!(s.path, Path2::Line(a, b) if ((b.x - a.x) - (b.y - a.y)).abs() < 1e-3 && a.to(b) > 1.0)
        )
    });
    assert!(
        thin_diag,
        "expected thin overlay diagonal in view coordinates"
    );
}

#[test]
fn diagram_bodyless_part_renders_through_sheet_frame_and_title_pipeline() {
    let source = r#"
arc 0.1.0

part schematic {
  name = "Hydraulic block"
  code = "HYD-01"
  cad = {
    sheet = "A4"
    scale = 1
    frame = true
    diagram = {
      front = {
        title = "FRONT"
        items = [
          { line = [[0 mm, 0 mm], [60 mm, 0 mm], [60 mm, 40 mm], [0 mm, 40 mm]], close = true, hide = true },
          { circle = 16 mm, at = [30 mm, 20 mm], hatch = 45 deg },
          { line = [[0 mm, 20 mm], [60 mm, 20 mm]], ink = "center", past = 3 mm },
        ]
      }
      top = {
        title = "TOP"
        items = [
          { line = [[0 mm, 0 mm], [60 mm, 0 mm], [60 mm, 20 mm], [0 mm, 20 mm]], close = true },
        ]
      }
    }
  }
}
"#;
    let (found, made) = load_inline(source);
    assert!(made.is_empty());
    let (sheet, notes) = compose(&found, &made, inputs());
    assert_eq!(sheet.name, "A4");
    assert!(
        !sheet.frame.is_empty(),
        "expected standard frame and title block"
    );
    assert!(
        sheet
            .items
            .iter()
            .any(|i| matches!(i, Item::Words(w) if w.text == "FRONT")),
        "expected FRONT view title"
    );
    assert!(
        sheet
            .items
            .iter()
            .any(|i| matches!(i, Item::Words(w) if w.text == "TOP")),
        "expected TOP view title"
    );
    assert!(
        sheet
            .items
            .iter()
            .any(|i| matches!(i, Item::Shade { gray, .. } if (*gray - 1.0).abs() < 1e-6)),
        "expected occlusion mask from diagram"
    );
    assert!(
        sheet.items.iter().any(|i| matches!(i, Item::Hatch(_))),
        "expected hatch from diagram"
    );
    assert!(
        notes.iter().all(|n| !n.0.contains("diagram` was ignored")),
        "unexpected ignored note: {notes:?}"
    );
}

#[test]
fn rolling_bearing_symbol_emits_no_large_black_area_fills_in_pdf_or_png() {
    let source = r#"
arc 0.1.0

use std/bearing

part unit {
  b = bearing { size = "6206" }
  cad = { views = ["section", "left"] }
}
"#;
    let (found, made) = load_std_and_compile(source);
    let (sheet, _) = compose(&found, &made, inputs());
    let plot = crate::print::Plot::of(&sheet);
    for mark in &plot.marks {
        if let crate::print::Mark::Area(steps) = mark {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for step in steps {
                if let crate::print::Step::Move(p) | crate::print::Step::Line(p) = step {
                    min_x = min_x.min(p.x);
                    min_y = min_y.min(p.y);
                    max_x = max_x.max(p.x);
                    max_y = max_y.max(p.y);
                }
            }
            if min_x.is_finite() {
                let w = max_x - min_x;
                let h = max_y - min_y;
                assert!(
                    w <= 5.0 && h <= 5.0,
                    "unexpected large black Mark::Area fill ({w:.2}x{h:.2} mm)"
                );
            }
        }
    }
    let pdf_bytes = crate::pdf(&sheet).expect("pdf renders");
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    let mask_count = sheet
        .items
        .iter()
        .filter(|i| matches!(i, Item::Shade { gray, .. } if (*gray - 1.0).abs() < 1e-6))
        .count();
    assert!(
        mask_count >= 4,
        "expected white wipeout masks, got {mask_count}"
    );
    assert_eq!(sheet.look.shade_tints().len(), mask_count);
    assert!(
        sheet
            .look
            .shade_tints()
            .iter()
            .all(|rgb| rgb.iter().all(|c| (*c - 1.0).abs() < 1e-6))
    );
    let png_bytes = crate::png(&sheet).expect("png renders");
    assert!(png_bytes.starts_with(b"\x89PNG"));
}

#[test]
fn rolling_bearing_symbol_emits_dxf_wipeouts_with_hidden_frames_and_valid_dwg() {
    let source = r#"
arc 0.1.0

use std/bearing

part unit {
  b = bearing { size = "6206" }
  cad = { views = ["section", "left"] }
}
"#;
    let (found, made) = load_std_and_compile(source);
    let (sheet, _) = compose(&found, &made, inputs());
    let mask_count = sheet
        .items
        .iter()
        .filter(|i| matches!(i, Item::Shade { gray, .. } if (*gray - 1.0).abs() < 1e-6))
        .count();
    assert!(
        mask_count >= 4,
        "expected white wipeout masks, got {mask_count}"
    );
    let dxf_bytes = crate::outfile::dxf(&sheet).expect("dxf writes");
    let doc = acadrust::DxfReader::from_reader(std::io::Cursor::new(dxf_bytes))
        .expect("dxf reader opens")
        .read()
        .expect("dxf parses");
    assert_eq!(doc.wipeout_frame(), 0, "wipeout frames must be hidden");
    let wipeouts: Vec<_> = doc
        .model_space_entities()
        .filter_map(|e| match e {
            acadrust::EntityType::Wipeout(w) => Some(w),
            _ => None,
        })
        .collect();
    assert_eq!(
        wipeouts.len(),
        mask_count,
        "every white Item::Shade mask must emit a DXF WIPEOUT"
    );
    for wipeout in wipeouts {
        assert_eq!(
            wipeout.clip_type,
            acadrust::entities::WipeoutClipType::Polygonal
        );
        assert!(wipeout.world_boundary_vertices().len() >= 3);
    }
    let dwg_bytes = crate::outfile::dwg(&sheet).expect("dwg writes");
    assert!(!dwg_bytes.is_empty());
}

#[test]
fn align_hatches_normalizes_angles_mod_pi_and_solved_angle_is_order_independent() {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    let make_layer = |turns: &[f64]| {
        let ops = turns
            .iter()
            .map(|&turn| super::geom::DrawOp::Hatch {
                loops: Vec::new(),
                spec: super::geom::HatchSpec {
                    turn,
                    gap: 2.0,
                    cross: false,
                    solid: false,
                },
            })
            .collect();
        super::SymbolLayer {
            ops,
            owners: vec![None; turns.len()],
        }
    };
    let read_turns = |layer: &super::SymbolLayer| -> Vec<f64> {
        layer
            .ops
            .iter()
            .filter_map(|op| match op {
                super::geom::DrawOp::Hatch { spec, .. } => Some(spec.turn),
                _ => None,
            })
            .collect()
    };

    let mut layer = make_layer(&[FRAC_PI_4, 3.0 * FRAC_PI_4]);
    layer.align_hatches(5.0 * FRAC_PI_4);
    let turns = read_turns(&layer);
    assert!((turns[0] - FRAC_PI_4).abs() < 1e-6);
    assert!((turns[1] + FRAC_PI_4).abs() < 1e-6);
    assert!(turns.iter().all(|&a| (-FRAC_PI_2..FRAC_PI_2).contains(&a)));

    let mut rotated = make_layer(&[FRAC_PI_4, 3.0 * FRAC_PI_4]);
    rotated.align_hatches(3.0 * FRAC_PI_4 + PI);
    let rot_turns = read_turns(&rotated);
    assert!((rot_turns[0] + FRAC_PI_4).abs() < 1e-6);
    assert!((rot_turns[1] - FRAC_PI_4).abs() < 1e-6);
    assert!(
        rot_turns
            .iter()
            .all(|&a| (-FRAC_PI_2..FRAC_PI_2).contains(&a))
    );

    let b0 = arc_solid::Body {
        path: "unit.b.outer".to_owned(),
        leaves: Vec::new(),
    };
    let b1 = arc_solid::Body {
        path: "unit.b.inner".to_owned(),
        leaves: Vec::new(),
    };
    let bodies = vec![b0, b1];
    let made_tones = crate::sheet::hatch::Tone::all(vec![(0, Vec::new()), (1, Vec::new())]);
    let t0 = made_tones[0].0;
    let t1 = made_tones[1].0;
    let a = super::solved_angle(&[(t0, Vec::new()), (t1, Vec::new())], &bodies, "unit.b");
    let b = super::solved_angle(&[(t1, Vec::new()), (t0, Vec::new())], &bodies, "unit.b");
    assert_eq!(a, b);
    assert_eq!(a, Some(crate::sheet::hatch::palette(1).0));
}

#[test]
fn align_hatches_keeps_distinct_owners_contrasted_per_op() {
    use std::f64::consts::FRAC_PI_4;
    use std::sync::Arc;

    let make_op = |turn: f64| super::geom::DrawOp::Hatch {
        loops: Vec::new(),
        spec: super::geom::HatchSpec {
            turn,
            gap: 2.0,
            cross: false,
            solid: false,
        },
    };
    let mut layer = super::SymbolLayer {
        ops: vec![make_op(FRAC_PI_4), make_op(FRAC_PI_4), make_op(FRAC_PI_4)],
        owners: vec![
            Some(Arc::from("part.a")),
            Some(Arc::from("part.b")),
            Some(Arc::from("part.c")),
        ],
    };
    layer.align_hatches(-FRAC_PI_4);
    let turns: Vec<f64> = layer
        .ops
        .iter()
        .filter_map(|op| match op {
            super::geom::DrawOp::Hatch { spec, .. } => Some(spec.turn),
            _ => None,
        })
        .collect();
    assert!((turns[0] + FRAC_PI_4).abs() < 1e-6);
    assert!((turns[1] - turns[0]).abs() > 0.1);
    assert!((turns[2] - turns[0]).abs() > 0.1);
    assert!((turns[2] - turns[1]).abs() > 0.1);
}
