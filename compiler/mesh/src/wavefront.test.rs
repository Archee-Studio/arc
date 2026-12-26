use std::f64::consts::TAU;

use arc_solid::{Leaf, Outline, Pose, Shape, V3};

use super::{
    WavefrontIssue, mtl, obj, threemf_content_types_xml, threemf_model_xml, threemf_rels_xml,
    verify_obj_str, verify_threemf_model_xml,
};
use crate::skin::{Detail, Skin, skin};

fn box_skin(lx: f64, ly: f64, lz: f64, shift: V3) -> Skin {
    let shape = Shape::Extrude {
        outline: Outline::polygon(&[(0.0, 0.0), (ly, 0.0), (ly, lz), (0.0, lz)]),
        length: lx,
    };
    let leaf = Leaf::new("box", shape, Pose::shift(shift));
    skin(
        &leaf,
        ly.max(lz),
        Detail {
            sag: 0.05,
            fair: false,
        },
    )
}

fn rod_skin(radius: f64, length: f64, shift: V3) -> Skin {
    let shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (length, 0.0), (length, radius), (0.0, radius)]),
        sweep: TAU,
    };
    let leaf = Leaf::new("rod", shape, Pose::shift(shift));
    skin(
        &leaf,
        radius,
        Detail {
            sag: 0.1,
            fair: false,
        },
    )
}

fn assembly() -> Vec<(String, Skin)> {
    vec![
        (
            "base plate".to_owned(),
            box_skin(40.0, 20.0, 10.0, V3::default()),
        ),
        (
            "pin".to_owned(),
            rod_skin(5.0, 25.0, V3::new(10.0, 10.0, 10.0)),
        ),
    ]
}

#[test]
fn obj_exports_and_validates_multipart_assembly() {
    let parts = assembly();
    let expected_v: usize = parts.iter().map(|(_, s)| s.points.len()).sum();
    let expected_f: usize = parts.iter().map(|(_, s)| s.faces.len()).sum();
    let text = obj(&parts);
    assert!(text.starts_with("mtllib arc.mtl\n"));
    assert!(text.contains("o base_plate\n"));
    assert!(text.contains("g base_plate\n"));
    assert!(text.contains("usemtl base_plate\n"));
    assert!(text.contains("o pin\n"));
    assert!(text.contains("usemtl pin\n"));
    let proof = verify_obj_str(&text);
    assert!(proof.passed, "{proof:?}");
    assert_eq!(proof.vertex_count, expected_v);
    assert_eq!(proof.face_count, expected_f);
    assert_eq!(proof.object_count, 2);
    assert!(proof.normal_count > 0);
    assert!(proof.normal_count <= expected_f);
}

#[test]
fn obj_deduplicates_normals_and_uses_exact_global_offsets() {
    let b1 = box_skin(10.0, 10.0, 10.0, V3::default());
    let b2 = box_skin(10.0, 10.0, 10.0, V3::new(20.0, 0.0, 0.0));
    let first_v = b1.points.len();
    let total_v = first_v + b2.points.len();
    let text = obj(&[("a".to_owned(), b1), ("b".to_owned(), b2)]);
    let proof = verify_obj_str(&text);
    assert!(proof.passed, "{proof:?}");
    assert_eq!(proof.normal_count, 6);
    assert_eq!(proof.vertex_count, total_v);
    assert!(text.contains(&format!(" {total_v}//")));
}

#[test]
fn obj_and_mtl_handle_duplicate_and_special_part_names() {
    let b = box_skin(5.0, 5.0, 5.0, V3::default());
    let parts = vec![
        ("bracket A".to_owned(), b.clone()),
        ("bracket A".to_owned(), b.clone()),
        ("///".to_owned(), b),
    ];
    let text = obj(&parts);
    let mat = mtl(&parts);
    assert!(text.contains("usemtl bracket_A\n"));
    assert!(text.contains("usemtl bracket_A_2\n"));
    assert!(text.contains("usemtl part_3\n"));
    assert!(mat.contains("newmtl bracket_A\n"));
    assert!(mat.contains("newmtl bracket_A_2\n"));
    assert!(mat.contains("newmtl part_3\n"));
    assert!(mat.contains("Pr 0.5\nPm 0.3\n"));
    assert!(verify_obj_str(&text).passed);
}

#[test]
fn obj_canonicalizes_negative_zero_and_non_finite() {
    let skin = Skin {
        points: vec![
            V3::new(-0.0, f64::NAN, f64::INFINITY),
            V3::new(10.0, 0.0, 0.0),
            V3::new(0.0, 10.0, 0.0),
        ],
        faces: vec![[0, 1, 2]],
        on: vec![0],
        surfaces: Vec::new(),
    };
    let text = obj(&[("tri".to_owned(), skin)]);
    assert!(!text.contains("-0"));
    assert!(!text.contains("NaN"));
    assert!(!text.contains("inf"));
    assert!(verify_obj_str(&text).passed);
}

#[test]
fn obj_is_deterministic_across_runs() {
    let parts = assembly();
    assert_eq!(obj(&parts), obj(&parts));
    assert_eq!(mtl(&parts), mtl(&parts));
}

#[test]
fn obj_validator_accepts_relative_negative_indices_and_quads() {
    let quad = "\
o plate
v 0 0 0
v 10 0 0
v 10 10 0
v 0 10 0
vn 0 0 1
f -4//-1 -3//-1 -2//-1 -1//-1
";
    let proof = verify_obj_str(quad);
    assert!(proof.passed, "{proof:?}");
    assert_eq!(proof.vertex_count, 4);
    assert_eq!(proof.face_count, 1);
    assert_eq!(proof.object_count, 1);
}

#[test]
fn obj_validator_rejects_malformed_inputs() {
    let empty = verify_obj_str("   \n");
    assert!(!empty.passed);
    assert!(empty.issues.contains(&WavefrontIssue::EmptyInput));

    let oob = verify_obj_str("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\n");
    assert!(!oob.passed);
    assert!(oob.issues.contains(&WavefrontIssue::InvalidIndex));

    let zero_idx = verify_obj_str("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 1 2\n");
    assert!(!zero_idx.passed);
    assert!(zero_idx.issues.contains(&WavefrontIssue::InvalidIndex));

    let nan_v = verify_obj_str("v NaN 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    assert!(!nan_v.passed);
    assert!(nan_v.issues.contains(&WavefrontIssue::NonFiniteNumber));

    let degen = verify_obj_str("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 1 2\n");
    assert!(!degen.passed);
    assert!(degen.issues.contains(&WavefrontIssue::DegenerateFace));

    let bad_cmd = verify_obj_str("v 0 0 0\nv 1 0 0\nv 0 1 0\nbogus 1\nf 1 2 3\n");
    assert!(!bad_cmd.passed);
    assert!(bad_cmd.issues.contains(&WavefrontIssue::InvalidSyntax));

    let no_face = verify_obj_str("v 0 0 0\n");
    assert!(!no_face.passed);
    assert!(no_face.issues.contains(&WavefrontIssue::ZeroGeometry));
}

#[test]
fn threemf_exports_and_validates_multipart_assembly() {
    let parts = assembly();
    let expected_v: usize = parts.iter().map(|(_, s)| s.points.len()).sum();
    let expected_f: usize = parts.iter().map(|(_, s)| s.faces.len()).sum();
    let xml = threemf_model_xml(&parts);
    assert!(xml.contains("unit=\"millimeter\""));
    assert!(xml.contains("xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\""));
    assert!(xml.contains("<object id=\"1\" type=\"model\" name=\"base plate\">"));
    assert!(xml.contains("<object id=\"2\" type=\"model\" name=\"pin\">"));
    assert!(xml.contains("<item objectid=\"1\"/>"));
    assert!(xml.contains("<item objectid=\"2\"/>"));
    let proof = verify_threemf_model_xml(&xml);
    assert!(proof.passed, "{proof:?}");
    assert_eq!(proof.object_count, 2);
    assert_eq!(proof.vertex_count, expected_v);
    assert_eq!(proof.face_count, expected_f);
}

#[test]
fn threemf_escapes_xml_names_and_skips_empty_parts() {
    let b = box_skin(8.0, 8.0, 8.0, V3::default());
    let parts = vec![
        ("empty".to_owned(), Skin::default()),
        ("A & <B> \"C\"".to_owned(), b),
    ];
    let xml = threemf_model_xml(&parts);
    assert!(xml.contains("name=\"A &amp; &lt;B&gt; &quot;C&quot;\""));
    assert!(!xml.contains("name=\"empty\""));
    assert!(xml.contains("<object id=\"1\""));
    assert!(xml.contains("<item objectid=\"1\"/>"));
    assert!(!xml.contains("<item objectid=\"2\"/>"));
    let proof = verify_threemf_model_xml(&xml);
    assert!(proof.passed, "{proof:?}");
    assert_eq!(proof.object_count, 1);
}

#[test]
fn threemf_opc_boilerplate_is_well_formed() {
    let ct = threemf_content_types_xml();
    assert!(ct.contains("application/vnd.openxmlformats-package.relationships+xml"));
    assert!(ct.contains("application/vnd.ms-package.3dmanufacturing-3dmodel+xml"));
    let rels = threemf_rels_xml();
    assert!(rels.contains("Target=\"/3D/3dmodel.model\""));
    assert!(rels.contains("3dmanufacturing/2013/01/3dmodel"));
}

#[test]
fn threemf_validator_rejects_malformed_models() {
    let empty = verify_threemf_model_xml("");
    assert!(!empty.passed);
    assert!(empty.issues.contains(&WavefrontIssue::EmptyInput));

    let bad_ns = "\
<model unit=\"millimeter\" xmlns=\"http://example.invalid/3mf\">
  <resources><object id=\"1\"><mesh>
    <vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/></vertices>
    <triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles>
  </mesh></object></resources>
  <build><item objectid=\"1\"/></build>
</model>";
    let p_ns = verify_threemf_model_xml(bad_ns);
    assert!(!p_ns.passed);
    assert!(p_ns.issues.contains(&WavefrontIssue::InvalidNamespace));

    let bad_unit = bad_ns
        .replace(
            "http://example.invalid/3mf",
            "http://schemas.microsoft.com/3dmanufacturing/core/2015/02",
        )
        .replace("millimeter", "parsec");
    let p_unit = verify_threemf_model_xml(&bad_unit);
    assert!(!p_unit.passed);
    assert!(p_unit.issues.contains(&WavefrontIssue::InvalidUnit));

    let dangling = bad_ns
        .replace(
            "http://example.invalid/3mf",
            "http://schemas.microsoft.com/3dmanufacturing/core/2015/02",
        )
        .replace("objectid=\"1\"", "objectid=\"9\"");
    let p_dang = verify_threemf_model_xml(&dangling);
    assert!(!p_dang.passed);
    assert!(p_dang.issues.contains(&WavefrontIssue::DanglingObjectRef));

    let oob_tri = bad_ns
        .replace(
            "http://example.invalid/3mf",
            "http://schemas.microsoft.com/3dmanufacturing/core/2015/02",
        )
        .replace("v3=\"2\"", "v3=\"9\"");
    let p_oob = verify_threemf_model_xml(&oob_tri);
    assert!(!p_oob.passed);
    assert!(p_oob.issues.contains(&WavefrontIssue::InvalidIndex));

    let dup_id = "\
<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">
  <resources>
    <object id=\"1\"><mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles></mesh></object>
    <object id=\"1\"><mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles></mesh></object>
  </resources>
  <build><item objectid=\"1\"/></build>
</model>";
    let p_dup = verify_threemf_model_xml(dup_id);
    assert!(!p_dup.passed);
    assert!(p_dup.issues.contains(&WavefrontIssue::DuplicateObjectId));

    let unbal = "<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources></model>";
    let p_unbal = verify_threemf_model_xml(unbal);
    assert!(!p_unbal.passed);
    assert!(p_unbal.issues.contains(&WavefrontIssue::UnbalancedTag));
}

#[test]
fn threemf_is_deterministic_across_runs() {
    let parts = assembly();
    assert_eq!(threemf_model_xml(&parts), threemf_model_xml(&parts));
}
