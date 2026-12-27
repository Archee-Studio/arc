use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn written(name: &str, body: &str) -> String {
    let path: PathBuf = crate::place::own(module_path!()).join(name);
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    path.to_str().unwrap().to_owned()
}

fn value(file: &str, name: &str) -> f64 {
    let (pass, text) = run(&["read", file, "--json", "--deep"]);
    assert!(pass, "{text}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let row = rows.iter().find(|row| row["name"] == name).unwrap();
    row["value"].as_f64().unwrap()
}

fn near(found: f64, wanted: f64) {
    assert!((found / wanted - 1.0).abs() < 1e-3, "{found} {wanted}");
}

#[test]
fn rounded_and_chamfered_ends_take_the_right_amount() {
    let cases = [
        (
            "width = 30 mm, height = 20 mm, start_chamfer = 2 mm, end_round = 3 mm",
            23.627_88,
        ),
        (
            "width = 30 mm, height = 20 mm, round = 5 mm, start_chamfer = 2 mm, end_round = 3 mm",
            22.798_71,
        ),
    ];
    for (index, (sizes, wanted)) in cases.iter().enumerate() {
        let body = format!("part box {{\n  body = block {{ length = 40 mm, {sizes} }}\n}}\n");
        let file = written(&format!("ends{index}.arcl"), &body);
        near(value(&file, "volume"), *wanted);
    }
    let sharp = written(
        "inner.arcl",
        "part ell {\n  body = extrude { length = 9 mm, end_round = 1 mm, outline = [[0 mm, 0 mm], [60 mm, 0 mm], [60 mm, 15 mm], [20 mm, 15 mm], [20 mm, 50 mm], [0 mm, 50 mm]] }\n}\n",
    );
    let (pass, text) = run(&["verify", &sharp]);
    assert!(
        !pass && text.contains("give that corner a radius"),
        "{text}"
    );
}

#[test]
fn rules_can_weigh() {
    let file = written(
        "bar.arcl",
        "part bar {\n  material = \"C45\"\n  body = cylinder { d = 100 mm, length = 100 mm }\n}\n",
    );
    near(value(&file, "mass"), 6.165);
    let rule = written(
        "light.arql",
        "rule is_light {\n  for p in bar\n  check p.mass < 5 kg\n  say \"too heavy to lift with one hand\"\n}\n",
    );
    let (pass, text) = run(&["verify", &file, &rule]);
    assert!(!pass && text.contains("too heavy"), "{text}");
}

#[test]
fn true_teeth_have_the_true_thickness() {
    let file = written(
        "wheel.arcl",
        "use std/gear\n\npart wheel {\n  body = toothed { module = 2 mm, teeth = 24, width = 10 mm, bore = 10 mm }\n}\n",
    );
    let (pass, text) = run(&["verify", &file]);
    assert!(pass, "{text}");
    near(value(&file, "volume"), 17.025);
}

#[test]
fn a_design_becomes_solid_files() {
    for (kind, head) in [
        ("step", "ISO-10303-21"),
        ("stl", concat!("arc ", env!("CARGO_PKG_VERSION"))),
        ("glb", "glTF"),
    ] {
        let out = written(&format!("bracket.{kind}"), "");
        let (pass, text) = run(&[
            "render",
            "tests/parts/bracket.arcl",
            "--to",
            kind,
            "-o",
            &out,
        ]);
        assert!(pass, "{text}");
        assert!(fs::read(&out).unwrap().starts_with(head.as_bytes()));
    }
}

#[test]
fn an_outline_finds_its_own_touching_points() {
    let head = "part plate {\n  body = extrude { length = 10 mm, outline = ";
    let belt = written(
        "belt.arcl",
        &format!(
            "{head}[{{ at = [0 mm, 0 mm], r = 20 mm }}, {{ at = [100 mm, 0 mm], r = 20 mm }}] }}\n}}\n"
        ),
    );
    near(value(&belt, "volume"), 52.566);
    let slot = written(
        "arc.arcl",
        &format!(
            "{head}[{{ at = [60 mm, 0 mm], r = 6 mm, round = 66 mm }}, {{ at = polar(60 mm, 40 deg), r = 6 mm, fillet = 54 mm }}] }}\n}}\n"
        ),
    );
    near(value(&slot, "volume"), 6.1575);
    let wheel = written(
        "spoked.arcl",
        &format!(
            "{head}around(6, [{{ at = [0 mm, 0 mm], r = 75 mm, round = 0 mm }}, {{ from = [75 mm, -10 mm], to = [45 mm, -10 mm] }}, {{ at = [45 mm, 0 mm], r = 10 mm, hollow = true }}, {{ from = [45 mm, 10 mm], to = [75 mm, 10 mm], round = 0 mm }}]) }}\n}}\n"
        ),
    );
    near(value(&wheel, "volume"), 131.557);
    let disc = written(
        "disc.arcl",
        &format!("{head}[{{ at = [5 mm, 0 mm], r = 10 mm }}] }}\n}}\n"),
    );
    near(value(&disc, "volume"), std::f64::consts::PI);
    let lost = written(
        "lost.arcl",
        &format!(
            "{head}[{{ at = [0 mm, 0 mm], r = 20 mm }}, {{ at = [10 mm, 0 mm], r = 2 mm }}] }}\n}}\n"
        ),
    );
    let (pass, text) = run(&["verify", &lost]);
    assert!(!pass && text.contains("one is inside"), "{text}");
}

#[test]
fn a_hole_sits_on_the_straight_side_of_a_curved_outline() {
    let drilled = |side: usize| {
        written(
            &format!("lug{side}.arcl"),
            &format!(
                "part lug {{\n  body = extrude {{ length = 20 mm, outline = [{{ at = [0 mm, 0 mm], r = 20 mm }}, {{ at = [60 mm, 0 mm], r = 20 mm, round = 0 mm }}, {{ from = [60 mm, 10 mm], to = [0 mm, 10 mm], round = 0 mm }}] }}\n  hole = cylinder {{ cut = true, d = 6 mm, length = 5 mm }}\n  join hole in body.side{side} {{ at = 10 mm, across = 30 mm }}\n}}\n"
            ),
        )
    };
    let (pass, text) = run(&["verify", &drilled(1)]);
    assert!(pass, "{text}");
    let (pass, text) = run(&["verify", &drilled(2)]);
    assert!(!pass && text.contains("side2"), "{text}");
}

#[test]
fn a_joined_feature_stays_on_its_named_outline_face() {
    let at_of = |name: &str, body: &str| {
        let file = written(&format!("{name}.arcl"), body);
        let (pass, text) = run(&["verify", &file, "--json"]);
        assert!(pass, "{name}: {text}");
        let seen: serde_json::Value = serde_json::from_str(&text).unwrap();
        let at = &seen["design"]["root"]["nodes"][1]["poses"][0]["at"];
        [
            at["x"].as_f64().unwrap(),
            at["y"].as_f64().unwrap(),
            at["z"].as_f64().unwrap(),
        ]
    };
    let plate = |outline: &str| {
        format!(
            "part plate {{\n  body = extrude {{ length = 20 mm, outline = {outline} }}\n  bolt = cylinder {{ cut = true, d = 6 mm, length = 10 mm }}\n  join bolt in body.flank {{ at = 10 mm, across = 12 mm }}\n}}\n"
        )
    };
    let base = at_of(
        "named_base",
        &plate(
            "[[0 mm, 0 mm], { at = [40 mm, 0 mm], name = \"flank\" }, [40 mm, 30 mm], [0 mm, 30 mm]]",
        ),
    );
    let extra = at_of(
        "named_extra_corner",
        &plate(
            "[[0 mm, 0 mm], [20 mm, -5 mm], { at = [40 mm, 0 mm], name = \"flank\" }, [40 mm, 30 mm], [0 mm, 30 mm]]",
        ),
    );
    for (a, b) in base.into_iter().zip(extra) {
        assert!((a - b).abs() < 1e-6, "{base:?} vs {extra:?}");
    }
    let hood = |outline: &str| {
        format!(
            "part hood {{\n  body = extrude {{ length = 30 mm, outline = {outline} }}\n  rib = block {{ length = 10 mm, width = 8 mm, height = 6 mm }}\n  join rib on body.roof {{ at = 10 mm, across = 15 mm }}\n}}\n"
        )
    };
    let plain = at_of(
        "roof_plain",
        &hood(
            "[{ at = [0 mm, 0 mm], r = 10 mm }, { at = [60 mm, 0 mm], r = 10 mm, round = 0 mm }, { from = [60 mm, 10 mm], to = [0 mm, 10 mm], round = 0 mm, name = \"roof\" }]",
        ),
    );
    let filleted = at_of(
        "roof_fillet",
        &hood(
            "[{ at = [0 mm, 0 mm], r = 10 mm }, { at = [30 mm, 0 mm], r = 10 mm, fillet = 40 mm }, { at = [60 mm, 0 mm], r = 10 mm, round = 0 mm }, { from = [60 mm, 10 mm], to = [0 mm, 10 mm], round = 0 mm, name = \"roof\" }]",
        ),
    );
    for (a, b) in plain.into_iter().zip(filleted) {
        assert!((a - b).abs() < 1e-6, "{plain:?} vs {filleted:?}");
    }
    let ear = |face: &str| {
        format!(
            "part lug {{\n  body = extrude {{ length = 20 mm, outline = [{{ at = [0 mm, 0 mm], r = 20 mm, name = \"ear\" }}, {{ at = [60 mm, 0 mm], r = 20 mm, round = 0 mm }}, {{ from = [60 mm, 10 mm], to = [0 mm, 10 mm], round = 0 mm }}] }}\n  hole = cylinder {{ cut = true, d = 6 mm, length = 5 mm }}\n  join hole in body.{face} {{ at = 10 mm, across = 30 mm }}\n}}\n"
        )
    };
    assert_eq!(
        at_of("ear_by_name", &ear("ear")),
        at_of("ear_by_side", &ear("side1"))
    );
    let cw = |face: &str| {
        format!(
            "part cw {{\n  body = extrude {{ length = 20 mm, outline = [[0 mm, 0 mm], {{ at = [0 mm, 30 mm], name = \"roof\" }}, [40 mm, 30 mm], [40 mm, 0 mm]] }}\n  bolt = cylinder {{ cut = true, d = 6 mm, length = 10 mm }}\n  join bolt in body.{face} {{ at = 10 mm, across = -15 mm }}\n}}\n"
        )
    };
    let cw_named = at_of("cw_by_name", &cw("roof"));
    let cw_side = at_of("cw_by_side", &cw("side2"));
    assert_eq!(cw_named, cw_side);
    assert!((cw_named[1] - 15.0).abs() < 1e-6 && (cw_named[2] - 30.0).abs() < 1e-6);
}

#[test]
fn a_picture_of_a_sheet_carries_its_words() {
    let out = written("stamped.png", "");
    let (pass, text) = run(&[
        "render",
        "tests/parts/bracket.arcl",
        "--to",
        "png",
        "-o",
        &out,
    ]);
    assert!(pass, "{text}");
    let bytes = fs::read(&out).unwrap();
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).into_owned();
    assert!(head.contains("iTXtarc\0"), "{head}");
    assert!(head.contains("\nprinted "), "{head}");
}

#[test]
fn a_drawing_names_the_design_text_it_was_made_from() {
    let text = fs::read_to_string("tests/parts/bracket.arcl").unwrap();
    let design = written("named one.arcl", text.trim_start_matches("arc 0.1.0"));
    let stamp = |kind: &str| {
        let out = written(&format!("named.{kind}"), "");
        let (pass, text) = run(&["render", &design, "--to", kind, "-o", &out]);
        assert!(pass, "{text}");
        let (pass, text) = run(&["verify", &design, "--drawing", &out]);
        assert!(pass || !text.contains("is not what"), "{text}");
        let bytes: Vec<u8> = fs::read(&out)
            .unwrap()
            .into_iter()
            .filter(|b| *b != 0)
            .collect();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let start = text.find("arc-source:").unwrap_or_else(|| panic!("{kind}"));
        text[start..].split(';').next().unwrap().to_owned()
    };
    let first = stamp("dxf");
    assert!(first.contains(":named%20one.arcl:"), "{first}");
    for kind in ["dwg", "pdf", "png"] {
        assert_eq!(stamp(kind), first, "{kind}");
    }
    let out = written("titled.pdf", "");
    assert!(run(&["render", &design, "-o", &out]).0);
    let pdf = fs::read(&out).unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    assert!(pdf.contains("/Title (Bracket)"), "title");
    assert!(pdf.contains("/Keywords (arc-source:"), "keywords");
}
