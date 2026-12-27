use super::checks;
use arc_design::{Library, design};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

fn load(text: &str) -> arc_design::Node {
    let lib = Library::load("test", &|_| Some(text.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&lib, None)
        .unwrap_or_else(|errs| panic!("design failed: {errs:?}"))
        .0
        .root
}

fn rect_shape(length: f64, width: f64, height: f64) -> Shape {
    let hw = width / 2.0;
    let hh = height / 2.0;
    Shape::Extrude {
        outline: Outline::polygon(&[(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]),
        length,
    }
}

fn box_body(path: &str, length: f64, width: f64, height: f64) -> Body {
    let pose = Pose::new(V3::new(-length / 2.0, 0.0, 0.0), V3::X, V3::Y);
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            path.to_owned(),
            rect_shape(length, width, height),
            pose,
        )],
    }
}

fn hollow_body(path: &str, length: f64, width: f64, height: f64) -> Body {
    let mut body = box_body(path, length, width, height);
    let inner_l = length * 0.7;
    let inner_pose = Pose::new(V3::new(-inner_l / 2.0, 0.0, 0.0), V3::X, V3::Y);
    let mut cut_leaf = Leaf::new(
        format!("{path}.room"),
        rect_shape(inner_l, width * 0.7, height * 0.7),
        inner_pose,
    );
    cut_leaf.cut = true;
    body.leaves.push(cut_leaf);
    body
}

fn enclosed_scene() -> Vec<Body> {
    let mut bodies = vec![hollow_body("asm.outer", 200.0, 200.0, 200.0)];
    for idx in 0..5 {
        bodies.push(box_body(&format!("asm.part{idx}"), 20.0, 20.0, 20.0));
    }
    bodies
}

#[test]
fn flags_opaque_enclosed_assembly_without_section_or_open() {
    let bodies = enclosed_scene();
    let opaque = load(
        "arc 0.1.0\npart asm {\n  cad = { views = [\"front\", \"left\"] }\n  a = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    );
    let gaps = checks(&opaque, &bodies);
    assert!(gaps.iter().any(|g| g.what.contains("opaque assembly")));

    let sectioned = load(
        "arc 0.1.0\npart asm {\n  cad = { views = [\"section\", \"left\"] }\n  a = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    );
    assert!(checks(&sectioned, &bodies).is_empty());

    let opened = load(
        "arc 0.1.0\npart asm {\n  cad = { views = [\"front\", \"left\"], open = [{ of = \"a\", view = \"front\" }] }\n  a = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    );
    assert!(checks(&opened, &bodies).is_empty());

    let auto_views = load(
        "arc 0.1.0\npart asm {\n  cad = {}\n  a = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    );
    assert!(checks(&auto_views, &bodies).is_empty());
}

#[test]
fn flags_helical_part_missing_slant_and_passes_with_slant() {
    let bad = load(
        "arc 0.1.0\npart wheel {\n  in helix = 16.2 deg\n  body = cylinder { d = 80 mm, length = 30 mm }\n}\n",
    );
    let gaps = checks(&bad, &[]);
    assert!(gaps.iter().any(|g| g.fix.contains("slant = 16.2 deg")));

    let good = load(
        "arc 0.1.0\npart wheel {\n  in helix = 16.2 deg\n  body = cylinder { d = 80 mm, length = 30 mm, cad = { slant = helix } }\n}\n",
    );
    assert!(checks(&good, &[]).is_empty());
}

#[test]
fn flags_fitted_detail_missing_datum_and_surface_marks() {
    let bodies = vec![box_body("hub", 40.0, 40.0, 40.0)];
    let bad = load(
        "arc 0.1.0\npart hub {\n  in d = 40 mm\n  cad = { roughness = \"Ra 6.3\" }\n  body = cylinder { d = fit(d, \"H7\"), length = 30 mm }\n}\n",
    );
    let gaps = checks(&bad, &bodies);
    assert!(gaps.iter().any(|g| g.fix.contains("bore Ra/datum")));

    let good = load(
        "arc 0.1.0\npart hub {\n  in d = 40 mm\n  cad = { roughness = \"Ra 6.3\", marks = [{ datum = \"A\", face = \"body.side\" }] }\n  body = cylinder { d = fit(d, \"H7\"), length = 30 mm }\n}\n",
    );
    assert!(checks(&good, &bodies).is_empty());
}

#[test]
fn single_tiny_open_does_not_silence_hidden_bearing_or_medium() {
    let mut bodies = enclosed_scene();
    bodies.push(box_body("asm.input_shaft", 120.0, 20.0, 20.0));
    bodies.push(box_body("asm.bearing_a", 20.0, 40.0, 40.0));
    let partial_open = load(
        "arc 0.1.0\npart asm {\n  cad = {\n    views = [\"front\", \"left\"],\n    open = [{ of = \"base.bore_one\", view = \"front\" }],\n    medium = [{ of = \"base.room\", kind = \"oil\", mode = \"bath\", high = -20 mm, low = -40 mm }]\n  }\n  base = block { length = 200 mm, width = 200 mm, height = 200 mm }\n}\n",
    );
    let gaps = checks(&partial_open, &bodies);
    assert!(
        gaps.iter()
            .any(|g| g.what.contains("enclosed subassemblies hidden")),
        "expected hidden bearing/shaft gap, got {gaps:?}"
    );
    assert!(
        gaps.iter()
            .any(|g| g.what.contains("cad.medium cavity `base.room` is hidden")),
        "expected hidden medium gap, got {gaps:?}"
    );
    let exposed = load(
        "arc 0.1.0\npart asm {\n  cad = {\n    views = [\"front\", \"left\"],\n    open = [\n      { of = \"input_shaft\", view = \"front\" },\n      { of = \"bearing_a\", view = \"front\" },\n      { of = \"base.room\", view = \"front\" }\n    ],\n    medium = [{ of = \"base.room\", kind = \"oil\", mode = \"bath\", high = -20 mm, low = -40 mm }]\n  }\n  base = block { length = 200 mm, width = 200 mm, height = 200 mm }\n}\n",
    );
    assert!(
        checks(&exposed, &bodies).is_empty(),
        "{:?}",
        checks(&exposed, &bodies)
    );
}

#[test]
fn dims_suppressed_gap_truth_table() {
    let asm_bodies = vec![
        box_body("asm.a", 40.0, 20.0, 20.0),
        box_body("asm.b", 40.0, 20.0, 20.0),
    ];
    let part_bodies = vec![box_body("hub", 40.0, 20.0, 20.0)];

    for (is_asm, bodies) in [(true, &asm_bodies), (false, &part_bodies)] {
        for (dims_cfg, expect_gap) in [
            ("dims = false", true),
            ("dims = [{ hide = \"across\" }]", false),
            ("", false),
        ] {
            let src = if is_asm {
                format!(
                    "arc 0.1.0\npart asm {{\n  cad = {{ {dims_cfg} }}\n  a = block {{ length = 10 mm, width = 10 mm, height = 10 mm }}\n  b = block {{ length = 10 mm, width = 10 mm, height = 10 mm }}\n  join b on a\n}}\n"
                )
            } else {
                format!(
                    "arc 0.1.0\npart hub {{\n  cad = {{ {dims_cfg} }}\n  body = cylinder {{ d = 40 mm, length = 30 mm }}\n}}\n"
                )
            };
            let root = load(&src);
            let gaps = checks(&root, bodies);
            let found = gaps
                .iter()
                .find(|g| g.what.contains("dims = false suppresses"));
            assert_eq!(
                found.is_some(),
                expect_gap,
                "is_asm={is_asm} dims_cfg={dims_cfg:?} gaps={gaps:?}"
            );
            if let Some(gap) = found {
                assert_eq!(gap.lack, super::super::owed::Lack::Wrong);
                assert!(gap.fix.contains("dims = [{ hide = \"across\" }]"));
            }
        }
    }
}

#[test]
fn flags_a_cut_that_lies_outside_its_material() {
    let mut body = box_body("part.body", 100.0, 40.0, 40.0);
    let far = Pose::new(V3::new(500.0, 0.0, 0.0), V3::X, V3::Y);
    let mut cut = Leaf::new("part.cavity".to_owned(), rect_shape(20.0, 10.0, 10.0), far);
    cut.cut = true;
    body.leaves.push(cut);
    let gap = super::idle_cut_gap(&[body]).expect("an idle cut");
    assert!(
        gap.what.contains("part.cavity cuts nothing"),
        "{}",
        gap.what
    );
    assert!(super::idle_cut_gap(&[hollow_body("part.hull", 100.0, 40.0, 40.0)]).is_none());
}
