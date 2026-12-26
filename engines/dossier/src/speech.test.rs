#![cfg(test)]

use arc_design::Library;

use super::Speech;
use crate::figure;
use crate::piece::Piece;
use crate::{Inputs, Sheets, paper};

fn build(main: &str) -> arc_design::Design {
    let library = Library::load("wrap.arcl", &|path| {
        (path == "wrap.arcl").then(|| main.to_owned())
    })
    .unwrap();
    arc_design::design(&library, None).unwrap().0
}

fn empty_inputs(design: &arc_design::Design) -> Inputs<'_> {
    static SHEETS: Sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    Inputs {
        file: "wrap.arcl",
        design,
        bodies: &[],
        sheets: &SHEETS,
        studies: &[],
        open: &[],
        faults: &[],
        views: &[],
    }
}

#[test]
fn thin_single_child_wrapper_inherits_vi_language_for_dossier_and_figures() {
    let src = r#"arc 0.1.0

use std/sizing
use std/strength

part calc_only {
  in torque: torque
  value = torque / (10 mm)
  check value > 0 N, "positive"
}

part reducer {
  cad = { language = "vi" }
  body = block { length = 60 mm, width = 40 mm, height = 30 mm }
  one = mesh_load { torque = 90 Nm, pitch_d = 200 mm, helix = 12 deg, toward = 70 deg, driven = true, clockwise = true }
  shaft = shaft_plan { inside = 160 mm, hub = 50 mm, one = one.load, torque = 90 Nm, speed = 300 rpm, hours = 8000 h }
}

part drive {
  note = calc_only { torque = 90 Nm }
  reducer = reducer {}
}
"#;
    let design = build(src);
    assert!(Speech::of(&design.root).foreign);
    let doc = paper(&empty_inputs(&design));
    assert_eq!(doc.language, "vi");
    let contents = &doc.words.iter().find(|(k, _)| *k == "contents").unwrap().1;
    let chapter = &doc.words.iter().find(|(k, _)| *k == "chapter").unwrap().1;
    assert_eq!(contents, "Mục lục");
    assert_eq!(chapter, "Chương");
    let figs = figure::figures(&design, &[], "drive.reducer.shaft");
    let load = figs
        .iter()
        .find(|f| f.kind == figure::Kind::Load)
        .expect("expected shaft load figure");
    assert!(load.title.contains("Sơ đồ lực"), "{}", load.title);
    let svg = load.drawing.svg();
    assert!(svg.contains("Lực cắt Qy, N"), "{svg}");
    assert!(svg.contains("Lực cắt Qx, N"), "{svg}");
    assert!(
        doc.pieces.iter().any(|p| matches!(p, Piece::Chapter(_, _))),
        "expected chapters in wrapped dossier"
    );
    let vi_speech = Speech::of(&design.root);
    assert_eq!(vi_speech.unit("Nm"), "N\u{b7}m");
    assert_eq!(vi_speech.unit("kNm"), "kN\u{b7}m");
    assert_eq!(vi_speech.unit("Nmm"), "N\u{b7}mm");
    assert_eq!(vi_speech.unit("rpm"), "vg/\u{2060}ph");
    let en_design =
        build(&src.replace("cad = { language = \"vi\" }", "cad = { language = \"en\" }"));
    let en_speech = Speech::of(&en_design.root);
    assert_eq!(en_speech.unit("Nm"), "N\u{b7}m");
    assert_eq!(en_speech.unit("rpm"), "rpm");
}

#[test]
fn root_language_override_and_multi_geometry_siblings_block_inheritance() {
    let override_src = r#"arc 0.1.0

part inner {
  cad = { language = "vi" }
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}

part middle {
  inner = inner {}
}

part outer_vi {
  middle = middle {}
}
"#;
    let vi = build(override_src);
    assert!(Speech::of(&vi.root).foreign);

    let en_src = override_src.replace(
        "part outer_vi {",
        "part outer_en {\n  cad = { language = \"en\" }",
    );
    let en = build(&en_src);
    assert!(!Speech::of(&en.root).foreign);

    let siblings_src = r#"arc 0.1.0

part left {
  cad = { language = "vi" }
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}

part right {
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}

part asm {
  left = left {}
  right = right {}
  join right on left.body.end
}
"#;
    let asm = build(siblings_src);
    assert!(!Speech::of(&asm.root).foreign);
}
