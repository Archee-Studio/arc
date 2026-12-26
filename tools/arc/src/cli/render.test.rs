use std::io::Cursor;

use acadrust::entities::{Circle, EntityType, Line};
use acadrust::{CadDocument, DwgReader, DxfReader, DxfWriter};
use clap::{Parser as _, ValueEnum as _};

use super::super::Cli;
use super::{drawing, json_line, kinds, parse_outputs};
use crate::lift;
use crate::show::render::{Dossier, Form};

fn sample_dxf(path: &std::path::Path) {
    let mut doc = CadDocument::new();
    let line = Line::from_coords(0.0, 0.0, 0.0, 50.0, 0.0, 0.0);
    let circle = Circle::from_coords(25.0, 15.0, 0.0, 10.0);
    doc.add_entity(EntityType::Line(line)).unwrap();
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn run_render(args: &[&str]) -> Result<(String, bool), String> {
    let cli = Cli::try_parse_from(args).unwrap();
    drawing(cli.verb.unwrap())
}

#[test]
fn each_known_ending_picks_its_kind() {
    for form in Form::value_variants() {
        let out = format!("out/part.{}", form.ending().to_uppercase());
        assert_eq!(kinds(Vec::new(), None, Some(&out)), Ok(vec![*form]));
    }
}

#[test]
fn an_ending_that_disagrees_is_refused_with_a_fix() {
    let told = kinds(vec![Form::Dxf], None, Some("x.pdf")).unwrap_err();
    assert!(
        told.contains("writes dxf") && told.contains("fix:"),
        "{told}"
    );
    let told = kinds(Vec::new(), Some(Dossier::Typ), Some("x.pdf")).unwrap_err();
    assert!(told.contains("writes typ"), "{told}");
}

#[test]
fn an_unknown_ending_is_refused_with_the_known_ones() {
    let told = kinds(Vec::new(), None, Some("x.jpg")).unwrap_err();
    assert!(told.contains("no kind arc writes"), "{told}");
    assert!(told.contains("fix:") && told.contains("png"), "{told}");
}

#[test]
fn without_a_file_ending_the_kinds_stay_as_asked() {
    assert_eq!(kinds(Vec::new(), None, None), Ok(Vec::new()));
    assert_eq!(kinds(vec![Form::Png], None, None), Ok(vec![Form::Png]));
    assert_eq!(kinds(Vec::new(), None, Some("outputs/")), Ok(Vec::new()));
    let both = vec![Form::Dxf, Form::Pdf];
    assert_eq!(kinds(both.clone(), None, Some("x.dxf")), Ok(both));
}

#[test]
fn json_line_is_single_compact_line() {
    let line = json_line(&serde_json::json!({"cmd": "render", "ok": true, "total": 2})).unwrap();
    assert!(line.ends_with('\n'));
    assert_eq!(line.lines().count(), 1, "{line}");
    let outputs =
        parse_outputs("out/a.dxf  sheet at 1:1\nnote: ok\nwarning: 1 check\nout/a.pdf  sheet\n");
    assert_eq!(outputs, vec!["out/a.dxf", "out/a.pdf"]);
    let spaced = parse_outputs("out/Bản 17/phương án 7.pdf  sheet at 1:1\n");
    assert_eq!(spaced, vec!["out/Bản 17/phương án 7.pdf"]);
}

#[test]
fn dxf_to_dwg_and_dwg_to_dxf_roundtrip_via_render() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.dxf");
    let b = dir.path().join("b.dwg");
    let c = dir.path().join("c.dxf");
    sample_dxf(&a);

    let (text, ok) = run_render(&[
        "arc",
        "render",
        a.to_str().unwrap(),
        "-o",
        b.to_str().unwrap(),
    ])
    .unwrap();
    assert!(ok, "{text}");
    assert!(text.contains("converted from dxf"), "{text}");
    let dwg_bytes = std::fs::read(&b).unwrap();
    assert!(dwg_bytes.starts_with(b"AC"));
    let dwg_doc = DwgReader::from_stream(Cursor::new(dwg_bytes))
        .read()
        .unwrap();
    assert_eq!(dwg_doc.entities().count(), 2);

    let (text, ok) = run_render(&[
        "arc",
        "render",
        b.to_str().unwrap(),
        "-o",
        c.to_str().unwrap(),
    ])
    .unwrap();
    assert!(ok, "{text}");
    assert!(text.contains("converted from dwg"), "{text}");
    let dxf_bytes = std::fs::read(&c).unwrap();
    let dxf_doc = DxfReader::from_reader(Cursor::new(dxf_bytes))
        .and_then(DxfReader::read)
        .unwrap();
    assert_eq!(dxf_doc.entities().count(), 2);
}

#[test]
fn dwg_default_mixed_and_guards_work() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.dxf");
    let b = dir.path().join("b.dwg");
    let b_dxf = dir.path().join("b.dxf");
    let mixed_dwg = dir.path().join("mixed.dwg");
    let mixed_svg = dir.path().join("mixed.svg");
    let svg = dir.path().join("preview.svg");
    let png = dir.path().join("preview.png");
    let pdf = dir.path().join("preview.pdf");
    sample_dxf(&a);

    run_render(&[
        "arc",
        "render",
        a.to_str().unwrap(),
        "-o",
        b.to_str().unwrap(),
    ])
    .unwrap();

    let (text, ok) = run_render(&["arc", "render", b.to_str().unwrap()]).unwrap();
    assert!(ok, "{text}");
    assert!(b_dxf.exists(), "{text}");

    let (text, ok) = run_render(&[
        "arc",
        "render",
        a.to_str().unwrap(),
        "--to",
        "dwg,svg",
        "-o",
        mixed_dwg.to_str().unwrap(),
    ])
    .unwrap();
    assert!(ok, "{text}");
    assert!(mixed_dwg.exists(), "{text}");
    assert!(mixed_svg.exists(), "{text}");

    for out in [&svg, &png, &pdf] {
        let (text, ok) = run_render(&[
            "arc",
            "render",
            b.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
        ])
        .unwrap();
        assert!(ok, "{text}");
        assert!(!std::fs::read(out).unwrap().is_empty(), "{out:?}");
    }

    let err = run_render(&[
        "arc",
        "render",
        a.to_str().unwrap(),
        "-o",
        a.to_str().unwrap(),
    ])
    .unwrap_err();
    assert!(err.contains("is the drawing itself"), "{err}");

    let err = run_render(&["arc", "render", b.to_str().unwrap(), "--to", "step"]).unwrap_err();
    assert!(err.contains("dxf, dwg, svg, png or pdf"), "{err}");

    let err = run_render(&[
        "arc",
        "render",
        b.to_str().unwrap(),
        "--to",
        "dxf",
        "--view",
        "Model",
    ])
    .unwrap_err();
    assert!(err.contains("--view"), "{err}");
}

#[test]
fn read_probe_and_verify_work_on_dwg_and_dxf() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.dxf");
    let b = dir.path().join("b.dwg");
    sample_dxf(&a);
    run_render(&[
        "arc",
        "render",
        a.to_str().unwrap(),
        "-o",
        b.to_str().unwrap(),
    ])
    .unwrap();

    for path in [&a, &b] {
        let s = path.to_str().unwrap();
        let (layers, ok) = lift::asks(s, &["layers".to_owned()], None, None).unwrap();
        assert!(ok, "{s}: {layers}");
        assert!(!layers.is_empty(), "{s}");
        let (review, _) = lift::review(s, lift::Way::Text).unwrap();
        assert!(review.contains("checked:"), "{s}: {review}");
    }
}

#[test]
fn step_input_renders_to_glb_and_svg_and_rejects_other_forms() {
    let dir = tempfile::tempdir().unwrap();
    let design = format!("{}/tests/parts/collar.arcl", env!("CARGO_MANIFEST_DIR"));
    let step = dir.path().join("part.step");
    let glb = dir.path().join("part.glb");
    let svg = dir.path().join("part.svg");
    let (text, ok) = run_render(&["arc", "render", &design, "-o", step.to_str().unwrap()]).unwrap();
    assert!(ok && step.exists(), "{text}");

    let (text, ok) = run_render(&[
        "arc",
        "render",
        step.to_str().unwrap(),
        "-o",
        glb.to_str().unwrap(),
    ])
    .unwrap();
    assert!(ok, "{text}");
    let glb_bytes = std::fs::read(&glb).unwrap();
    assert!(glb_bytes.starts_with(b"glTF"), "len={}", glb_bytes.len());

    let (text, ok) = run_render(&[
        "arc",
        "render",
        step.to_str().unwrap(),
        "-o",
        svg.to_str().unwrap(),
    ])
    .unwrap();
    assert!(ok, "{text}");
    let svg_text = std::fs::read_to_string(&svg).unwrap();
    assert!(
        svg_text.contains("<svg") && svg_text.contains("</svg>"),
        "{svg_text}"
    );

    let err = run_render(&["arc", "render", step.to_str().unwrap(), "--to", "stl"]).unwrap_err();
    assert!(err.contains("glb or svg"), "{err}");
}
