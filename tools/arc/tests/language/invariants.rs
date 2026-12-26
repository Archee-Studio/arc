#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use acadrust::entities::EntityType;
use acadrust::{CadDocument, DwgReader, DxfReader};
use arc::{Source, format, parse};
use arc_cad::{Item, P2, Path2, Sheet, compose, dxf, reach, svg};
use arc_design::{Design, Library, Value, design as solve};
use arc_mesh::weigh;
use arc_solid::{Body, Box3, Pose, V3};
use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;
use tempfile::TempDir;

fn solve_text(text: &str, root: Option<&str>) -> Result<(Design, Vec<Body>), String> {
    let reader = |path: &str| (path == "p.arcl").then(|| text.to_owned());
    let library = Library::load("p.arcl", &reader).map_err(|errs| format!("{errs:?}"))?;
    solve(&library, root).map_err(|errs| format!("{errs:?}"))
}

fn find_number(design: &Design, name: &str) -> Option<f64> {
    design
        .root
        .facts
        .iter()
        .find(|fact| fact.name == name)
        .and_then(|fact| match &fact.value {
            Value::Number(qty) => Some(qty.base),
            _ => None,
        })
}

fn rel_close(actual: f64, expected: f64, tol: f64) -> bool {
    let scale = expected.abs().max(1.0);
    (actual - expected).abs() <= tol * scale
}

fn point_finite(p: P2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn path_finite(path: &Path2) -> bool {
    match path {
        Path2::Line(a, b) => point_finite(*a) && point_finite(*b),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => point_finite(*center) && radius.is_finite() && from.is_finite() && sweep.is_finite(),
        Path2::Ellipse {
            center,
            major,
            ratio,
            from,
            sweep,
        } => {
            point_finite(*center)
                && point_finite(*major)
                && ratio.is_finite()
                && from.is_finite()
                && sweep.is_finite()
        }
        Path2::Bend(points) => points
            .iter()
            .all(|(p, b)| point_finite(*p) && b.is_finite()),
        Path2::Poly(points) => points.iter().all(|p| point_finite(*p)),
    }
}

fn item_finite(item: &Item) -> bool {
    match item {
        Item::Fill(pts) => pts.iter().all(|p| point_finite(*p)),
        Item::Shade { points, gray } => gray.is_finite() && points.iter().all(|p| point_finite(*p)),
        Item::Sign(s) => {
            point_finite(s.at)
                && s.turn.is_finite()
                && s.parts.iter().all(item_finite)
                && s.tags.iter().all(|t| {
                    point_finite(t.words.at)
                        && t.words.height.is_finite()
                        && t.words.turn.is_finite()
                })
                && s.leads
                    .iter()
                    .all(|l| l.arrow.is_finite() && l.points.iter().all(|p| point_finite(*p)))
        }
        Item::Stroke(s) => path_finite(&s.path),
        Item::Words(w) => point_finite(w.at) && w.height.is_finite() && w.turn.is_finite(),
        Item::Dim(d) => {
            [d.a, d.b, d.line].into_iter().all(point_finite)
                && [d.turn, d.value, d.slide].into_iter().all(f64::is_finite)
                && d.spot.as_ref().is_none_or(|s| {
                    point_finite(s.starts.0)
                        && point_finite(s.starts.1)
                        && s.ends
                            .is_none_or(|(a, b)| point_finite(a) && point_finite(b))
                        && s.text.is_none_or(point_finite)
                        && s.turn.is_none_or(f64::is_finite)
                        && [s.past, s.height, s.arrow].into_iter().all(f64::is_finite)
                })
        }
        Item::Hatch(h) => h.turn.is_finite() && h.gap.is_finite(),
        Item::Angle(a) => {
            point_finite(a.center)
                && [a.from, a.sweep, a.r, a.starts.0, a.starts.1]
                    .into_iter()
                    .all(f64::is_finite)
                && a.long.is_none_or(f64::is_finite)
        }
        Item::Radius(r) => {
            [r.center, r.tip, r.text].into_iter().all(point_finite)
                && [r.turn, r.value, r.height, r.arrow]
                    .into_iter()
                    .all(f64::is_finite)
                && r.path.iter().all(|p| point_finite(*p))
                && r.heads
                    .iter()
                    .all(|(a, b)| point_finite(*a) && point_finite(*b))
        }
        Item::Arrow { tip, from } => point_finite(*tip) && point_finite(*from),
        Item::Lead(l) => l.arrow.is_finite() && l.points.iter().all(|p| point_finite(*p)),
    }
}

fn sheet_all_finite(sheet: &Sheet) -> bool {
    sheet.width.is_finite()
        && sheet.height.is_finite()
        && sheet.scale.is_finite()
        && sheet.text.is_finite()
        && sheet.arrow.is_finite()
        && sheet.items.iter().all(item_finite)
        && sheet.frame.iter().all(item_finite)
}

fn box_ext(b: Box3) -> V3 {
    V3::new(b.high.x - b.low.x, b.high.y - b.low.y, b.high.z - b.low.z)
}

fn move_body(body: &Body, shift: Pose) -> Body {
    Body {
        path: body.path.clone(),
        leaves: body
            .leaves
            .iter()
            .map(|leaf| {
                let mut moved = arc_solid::Leaf::new(
                    leaf.path.clone(),
                    leaf.shape.clone(),
                    shift.then(&leaf.pose),
                );
                moved.cut = leaf.cut;
                moved.fill = leaf.fill;
                moved
            })
            .collect(),
    }
}

fn parametric_block(w: f64, h: f64, len: f64, bore: f64) -> String {
    format!(
        "arc 0.1.0\n\
         part plate {{\n\
           w = {w} mm\n\
           h = {h} mm\n\
           len = {len} mm\n\
           bore = {bore} mm\n\
           area = w * h\n\
           net_area = area - 3.141592653589793 * (bore / 2) ^ 2\n\
           vol = net_area * len\n\
           body = block {{ width = w, height = h, length = len }}\n\
           hole = cylinder {{ d = bore, length = len, cut = true }}\n\
           join hole in body.end {{ at = w / 2, across = h / 2 }}\n\
           check w > bore\n\
           check h > bore\n\
         }}\n"
    )
}

fn run_arc(args: &[&str]) -> Result<String, String> {
    let out = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .map_err(|err| err.to_string())?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    if out.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

fn read_doc(path: &Path) -> Result<CadDocument, String> {
    if path.extension().and_then(|e| e.to_str()) == Some("dwg") {
        DwgReader::from_file(path)
            .map_err(|err| err.to_string())?
            .read()
            .map_err(|err| err.to_string())
    } else {
        DxfReader::from_file(path)
            .map_err(|err| err.to_string())?
            .read()
            .map_err(|err| err.to_string())
    }
}

fn entity_map(path: &Path) -> Result<BTreeMap<u64, EntityType>, String> {
    let doc = read_doc(path)?;
    Ok(doc
        .entities()
        .map(|entity| (entity.common().handle.value(), entity.clone()))
        .collect())
}

fn is_circle_with_diameter(entity: &EntityType, target_d: f64) -> bool {
    match entity {
        EntityType::Circle(circle) => (circle.radius * 2.0 - target_d).abs() < 1e-3,
        _ => false,
    }
}

fn is_circle_layer(entity: &EntityType) -> Option<String> {
    match entity {
        EntityType::Circle(circle) => Some(circle.common.layer.clone()),
        _ => None,
    }
}

fn frame_edit(dir: &Path, ext: &str, old_d: u32, new_d: u32, keep_d: u32) -> Result<(), String> {
    let arcl = dir.join(format!("f_{ext}.arcl"));
    let drawn = dir.join(format!("f_{ext}.{ext}"));
    let patch = dir.join(format!("f_{ext}.arql"));
    let part = format!(
        "arc 0.1.0\n\
         part p {{\n\
           cad = {{ views = [\"left\"], scale = 1, notes = [\"Material S235\"] }}\n\
           body = extrude {{ outline = [[0 mm, 0 mm], [220 mm, 0 mm], [220 mm, 120 mm], [0 mm, 120 mm]], length = 12 mm }}\n\
           main_bore = cylinder {{ d = {old_d} mm, length = 12 mm, cut = true }}\n\
           side_hole = cylinder {{ d = {keep_d} mm, length = 12 mm, cut = true }}\n\
           join main_bore in body.end {{ at = 70 mm, across = 60 mm }}\n\
           join side_hole in body.end {{ at = 170 mm, across = 60 mm }}\n\
         }}\n"
    );
    let change = format!(
        "arc 0.1.0\n\
         change r {{\n\
           for c in circle\n\
           where c.d == {old_d} mm\n\
           check count == 1\n\
           set c {{ d = {new_d} mm }}\n\
         }}\n"
    );
    fs::write(&arcl, part).map_err(|e| e.to_string())?;
    fs::write(&patch, change).map_err(|e| e.to_string())?;
    let out = dir.join(format!("f_out_{ext}.{ext}"));
    let a = arcl.to_str().ok_or("utf8")?;
    let d = drawn.to_str().ok_or("utf8")?;
    let o = out.to_str().ok_or("utf8")?;
    let p = patch.to_str().ok_or("utf8")?;
    run_arc(&["render", a, "--to", ext, "-o", d])?;
    let before = entity_map(&drawn)?;
    let hits: Vec<u64> = before
        .iter()
        .filter(|(_, e)| is_circle_with_diameter(e, f64::from(old_d)))
        .map(|(h, _)| *h)
        .collect();
    if hits.len() != 1 {
        return Err(format!("d={old_d}: {hits:?}"));
    }
    let kept: Vec<u64> = before
        .iter()
        .filter(|(_, e)| is_circle_with_diameter(e, f64::from(keep_d)))
        .map(|(h, _)| *h)
        .collect();
    if kept.len() != 1 {
        return Err(format!("d={keep_d}: {kept:?}"));
    }
    let h = *hits.first().ok_or("target")?;
    let k = *kept.first().ok_or("keep")?;
    let layer = before.get(&h).and_then(is_circle_layer).ok_or("layer")?;
    run_arc(&["render", d, "--change", p, "-o", o])?;
    let after = entity_map(&out)?;
    if after.len() != before.len() {
        return Err(format!("count {}->{}", before.len(), after.len()));
    }
    let diff: Vec<u64> = after
        .iter()
        .filter(|(id, e)| before.get(id) != Some(*e))
        .map(|(id, _)| *id)
        .collect();
    if diff != vec![h] {
        return Err(format!("{ext}: expected [{h}], got {diff:?}"));
    }
    let updated = after.get(&h).ok_or("missing")?;
    if !is_circle_with_diameter(updated, f64::from(new_d)) {
        return Err(format!("{h} not d={new_d}"));
    }
    if is_circle_layer(updated).as_deref() != Some(layer.as_str()) {
        return Err("layer changed".to_owned());
    }
    if before.get(&k) != after.get(&k) {
        return Err("unrelated hole mutated".to_owned());
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 32,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5041_5254),
        ..ProptestConfig::default()
    })]

    #[test]
    fn formatter_is_idempotent_and_preserves_solved_values(
        w in 40.0_f64..140.0,
        h in 40.0_f64..120.0,
        len in 8.0_f64..40.0,
        bore_frac in 0.15_f64..0.55,
    ) {
        let bore = w.min(h) * bore_frac;
        let raw = parametric_block(w, h, len, bore);
        let once = format(&Source::new("p.arcl", &raw));
        let twice = format(&Source::new("p.arcl", &once));
        prop_assert_eq!(&once, &twice);
        let parsed = parse(&Source::new("p.arcl", &once));
        prop_assert!(parsed.1.is_empty(), "errors: {:?}", parsed.1);
        let orig = solve_text(&raw, None);
        let fmt = solve_text(&once, None);
        prop_assert!(orig.is_ok(), "orig failed: {:?}", orig.err());
        prop_assert!(fmt.is_ok(), "fmt failed: {:?}", fmt.err());
        if let (Ok((d1, b1)), Ok((d2, b2))) = (orig, fmt) {
            prop_assert_eq!(b1.len(), b2.len());
            for name in ["area", "net_area", "vol"] {
                let v1 = find_number(&d1, name);
                let v2 = find_number(&d2, name);
                prop_assert!(v1.is_some() && v2.is_some());
                if let (Some(a), Some(b)) = (v1, v2) {
                    prop_assert!(rel_close(a, b, 1e-12), "{name}: {a} != {b}");
                }
            }
        }
    }

    #[test]
    fn scaling_conserves_area_volume_and_extents(
        w in 30.0_f64..80.0,
        h in 30.0_f64..80.0,
        len in 10.0_f64..30.0,
        bore_frac in 0.2_f64..0.45,
        scale in 0.5_f64..3.5,
    ) {
        let bore = w.min(h) * bore_frac;
        let base_src = parametric_block(w, h, len, bore);
        let scaled_src = parametric_block(w * scale, h * scale, len * scale, bore * scale);
        let (d1, b1) = match solve_text(&base_src, None) {
            Ok(pair) => pair,
            Err(err) => return Err(proptest::test_runner::TestCaseError::fail(err)),
        };
        let (d2, b2) = match solve_text(&scaled_src, None) {
            Ok(pair) => pair,
            Err(err) => return Err(proptest::test_runner::TestCaseError::fail(err)),
        };
        let a1 = find_number(&d1, "net_area");
        let a2 = find_number(&d2, "net_area");
        let v1 = find_number(&d1, "vol");
        let v2 = find_number(&d2, "vol");
        if let (Some(a1), Some(a2), Some(v1), Some(v2)) = (a1, a2, v1, v2) {
            prop_assert!(rel_close(a2, a1 * scale * scale, 1e-9), "area {a1}->{a2} s={scale}");
            prop_assert!(rel_close(v2, v1 * scale * scale * scale, 1e-9), "vol {v1}->{v2} s={scale}");
        } else {
            return Err(proptest::test_runner::TestCaseError::fail("missing derived scalars"));
        }
        let Some(body1) = b1.first() else {
            return Err(proptest::test_runner::TestCaseError::fail("missing base body"));
        };
        let Some(body2) = b2.first() else {
            return Err(proptest::test_runner::TestCaseError::fail("missing scaled body"));
        };
        let (Some(bb1), Some(bb2)) = (body1.bounds(), body2.bounds()) else {
            return Err(proptest::test_runner::TestCaseError::fail("missing bounds"));
        };
        let (e1, e2) = (box_ext(bb1), box_ext(bb2));
        prop_assert!(rel_close(e2.x, e1.x * scale, 1e-6));
        prop_assert!(rel_close(e2.y, e1.y * scale, 1e-6));
        prop_assert!(rel_close(e2.z, e1.z * scale, 1e-6));
        if let (Ok(w1), Ok(w2)) = (weigh(body1), weigh(body2)) {
            prop_assert!(rel_close(w2.area, w1.area * scale * scale, 5e-3));
            prop_assert!(rel_close(w2.volume, w1.volume * scale * scale * scale, 5e-3));
        }
    }

    #[test]
    fn rigid_translation_preserves_volume_area_and_extents(
        w in 30.0_f64..70.0,
        h in 30.0_f64..70.0,
        len in 10.0_f64..25.0,
        tx in -250.0_f64..250.0,
        ty in -250.0_f64..250.0,
        tz in -250.0_f64..250.0,
    ) {
        let src = parametric_block(w, h, len, w.min(h) * 0.3);
        let (_, bodies) = match solve_text(&src, None) {
            Ok(pair) => pair,
            Err(err) => return Err(proptest::test_runner::TestCaseError::fail(err)),
        };
        let Some(body) = bodies.first() else {
            return Err(proptest::test_runner::TestCaseError::fail("missing body"));
        };
        let moved = move_body(body, Pose::shift(V3::new(tx, ty, tz)));
        let (Some(b0), Some(b1)) = (body.bounds(), moved.bounds()) else {
            return Err(proptest::test_runner::TestCaseError::fail("missing bounds"));
        };
        let (e0, e1) = (box_ext(b0), box_ext(b1));
        prop_assert!(rel_close(e1.x, e0.x, 1e-9) && rel_close(e1.y, e0.y, 1e-9) && rel_close(e1.z, e0.z, 1e-9));
        if let (Ok(w0), Ok(w1)) = (weigh(body), weigh(&moved)) {
            prop_assert!(rel_close(w1.volume, w0.volume, 1e-4), "vol {}->{}", w0.volume, w1.volume);
            prop_assert!(rel_close(w1.area, w0.area, 1e-4), "area {}->{} vol {}->{}", w0.area, w1.area, w0.volume, w1.volume);
            prop_assert!(rel_close(w1.middle.x, w0.middle.x + tx, 1e-4));
            prop_assert!(rel_close(w1.middle.y, w0.middle.y + ty, 1e-4));
            prop_assert!(rel_close(w1.middle.z, w0.middle.z + tz, 1e-4));
        }
    }

    #[test]
    fn parameter_sweep_sheets_are_finite_and_deterministic(
        w in 50.0_f64..120.0,
        h in 40.0_f64..90.0,
        len in 8.0_f64..28.0,
        bore_frac in 0.2_f64..0.5,
    ) {
        let src = parametric_block(w, h, len, w.min(h) * bore_frac);
        let (d1, b1) = match solve_text(&src, None) {
            Ok(pair) => pair,
            Err(err) => return Err(proptest::test_runner::TestCaseError::fail(err)),
        };
        let (d2, b2) = match solve_text(&src, None) {
            Ok(pair) => pair,
            Err(err) => return Err(proptest::test_runner::TestCaseError::fail(err)),
        };
        let (s1, _) = compose(&d1, &b1, &Vec::new);
        let (s2, _) = compose(&d2, &b2, &Vec::new);
        prop_assert!(sheet_all_finite(&s1));
        prop_assert_eq!(svg(&s1), svg(&s2));
        prop_assert_eq!(dxf(&s1), dxf(&s2));
        if let Some((low, high)) = reach(&s1.items) {
            prop_assert!(low.x >= -1.0 && low.y >= -1.0, "out left/bottom: {low:?}");
            prop_assert!(
                high.x <= s1.width + 1.0 && high.y <= s1.height + 1.0,
                "out right/top: {high:?} vs ({}, {})",
                s1.width,
                s1.height
            );
        }
    }
}

#[test]
fn bundled_assemblies_are_finite_deterministic_and_inside_paper() -> Result<(), String> {
    let cases = [
        (
            "gearbox.arcl",
            include_str!("../parts/gearbox.arcl"),
            Some("gearbox"),
        ),
        ("bracket.arcl", include_str!("../parts/bracket.arcl"), None),
        (
            "collar.arcl",
            include_str!("../parts/collar.arcl"),
            Some("collar"),
        ),
    ];
    for (name, text, root) in cases {
        let (d1, b1) = solve_text(text, root).map_err(|err| format!("{name}: {err}"))?;
        let (d2, b2) = solve_text(text, root).map_err(|err| format!("{name}: {err}"))?;
        let (s1, _) = compose(&d1, &b1, &Vec::new);
        let (s2, _) = compose(&d2, &b2, &Vec::new);
        if !sheet_all_finite(&s1) {
            return Err(format!("{name}: non-finite coordinate"));
        }
        if svg(&s1) != svg(&s2) {
            return Err(format!("{name}: svg nondeterminism"));
        }
        if dxf(&s1) != dxf(&s2) {
            return Err(format!("{name}: dxf nondeterminism"));
        }
        if let Some((low, high)) = reach(&s1.items)
            && (low.x < -1.0 || low.y < -1.0 || high.x > s1.width + 1.0 || high.y > s1.height + 1.0)
        {
            return Err(format!(
                "{name}: items reach ({low:?}..{high:?}) exceed paper ({}x{})",
                s1.width, s1.height
            ));
        }
    }
    Ok(())
}

#[test]
fn dxf_and_dwg_targeted_edit_preserves_all_unrelated_entities() -> Result<(), String> {
    let dir = TempDir::new().map_err(|err| err.to_string())?;
    for ext in ["dxf", "dwg"] {
        frame_edit(dir.path(), ext, 50, 56, 22).map_err(|err| format!("{ext}: {err}"))?;
    }
    Ok(())
}

#[test]
fn translation_witness_preserves_area_and_volume() -> Result<(), String> {
    let src = parametric_block(30.0, 30.0, 13.769_258_423_008_445, 9.0);
    let (_, bodies) = solve_text(&src, None)?;
    let body = bodies.first().ok_or("missing body")?;
    let tx = 246.095_700_163_546_04;
    let moved = move_body(body, Pose::shift(V3::new(tx, 0.0, 0.0)));
    let (w0, w1) = (
        weigh(body).map_err(|e| e.to_string())?,
        weigh(&moved).map_err(|e| e.to_string())?,
    );
    if !rel_close(w1.volume, w0.volume, 1e-6) || !rel_close(w1.area, w0.area, 1e-6) {
        return Err(format!(
            "area {}->{} vol {}->{}",
            w0.area, w1.area, w0.volume, w1.volume
        ));
    }
    Ok(())
}
