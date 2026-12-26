use super::Form;
use super::encode_many;
use super::model;
use super::sheet_svg;
use crate::folder::find;

#[test]
fn sheet_svg_renders_dxf_and_rejects_missing_sheet() {
    let dir = std::env::temp_dir().join(format!("arc_sheet_svg_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tmp dir");
    let file = dir.join("box.dxf");
    let design_path = format!("{}/tests/parts/gearbox.arcl", env!("CARGO_MANIFEST_DIR"));
    let (design, bodies) = find::sheet_with(&design_path, None, None).expect("gearbox");
    let drawn = super::draw((&design, &bodies), Form::Dxf, None, &|| {
        find::moves(&design)
    })
    .expect("dxf");
    std::fs::write(&file, &drawn.bytes).expect("write dxf");
    let rendered = sheet_svg(&file, None).expect("svg");
    assert!(rendered.starts_with("<svg ") && rendered.contains("</svg>"));
    let missing = sheet_svg(&file, Some("no such sheet")).expect_err("missing sheet");
    assert!(missing.contains("no sheet named no such sheet"));
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn parallel_model_and_encode_many_match_sequential_order_and_bytes() {
    let design_path = format!("{}/tests/parts/gearbox.arcl", env!("CARGO_MANIFEST_DIR"));
    let (design, bodies) = find::sheet_with(&design_path, None, None).expect("gearbox");
    let forms = [
        Form::Stl,
        Form::Glb,
        Form::Gltf,
        Form::Step,
        Form::Urdf,
        Form::Mjcf,
    ];
    let (parallel_files, parallel_notes) =
        model(&design, &bodies, &forms, super::StepMode::Plain).expect("parallel model");
    assert_eq!(parallel_files.len(), forms.len());
    let mut seq_files = Vec::with_capacity(forms.len());
    let mut seq_notes = Vec::new();
    for form in forms {
        let (mut files, notes) =
            model(&design, &bodies, &[form], super::StepMode::Plain).expect("single model");
        seq_files.push(files.pop().expect("one file"));
        seq_notes = notes;
    }
    assert_eq!(parallel_files, seq_files);
    assert_eq!(parallel_notes, seq_notes);

    let err = encode_many(&[Form::Stl, Form::Glb, Form::Step], |form| match form {
        Form::Glb => Err("glb boom".to_owned()),
        other => Ok(other.ending().as_bytes().to_vec()),
    });
    assert_eq!(err, Err("glb boom".to_owned()));
}

#[test]
fn keep_creates_missing_parent_directories() {
    let dir = std::env::temp_dir().join(format!("arc_keep_nested_{}", std::process::id()));
    let nested = dir.join("a/b/sheet.dxf");
    let nested_str = nested.to_string_lossy().into_owned();
    super::keep(&nested_str, b"data").expect("keep creates parent");
    assert_eq!(std::fs::read(&nested).expect("read"), b"data");
    let _removed = std::fs::remove_dir_all(&dir);
}
