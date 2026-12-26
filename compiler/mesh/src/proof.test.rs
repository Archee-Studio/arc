use std::f64::consts::{PI, TAU};

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use crate::{
    ExportFormat, ExportIssue, FINE, MeshIssue, Skin, brep, glb, prove_mesh_watertight, step, stl,
    verify_glb_bytes, verify_step_bytes, verify_stl_bytes, whole,
};

fn rod(radius: f64, length: f64) -> Shape {
    Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (length, 0.0), (length, radius), (0.0, radius)]),
        sweep: TAU,
    }
}

fn body(leaves: Vec<Leaf>) -> Body {
    Body {
        path: "p".to_owned(),
        leaves,
    }
}

fn box_body() -> Body {
    let square = [(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)];
    let block = Shape::Extrude {
        outline: Outline::polygon(&square),
        length: 30.0,
    };
    body(vec![Leaf::new("b", block, Pose::default())])
}

fn drilled_body() -> Body {
    let square = [(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)];
    let block = Shape::Extrude {
        outline: Outline::polygon(&square),
        length: 30.0,
    };
    let drill = Pose::new(V3::new(15.0, 0.0, -20.0), V3::Z, V3::X);
    body(vec![
        Leaf::new("a", block, Pose::default()),
        Leaf::new("b", rod(4.0, 40.0), drill).hole(),
    ])
}

fn unit_cube_skin() -> Skin {
    Skin {
        points: vec![
            V3::new(0.0, 0.0, 0.0),
            V3::new(1.0, 0.0, 0.0),
            V3::new(1.0, 1.0, 0.0),
            V3::new(0.0, 1.0, 0.0),
            V3::new(0.0, 0.0, 1.0),
            V3::new(1.0, 0.0, 1.0),
            V3::new(1.0, 1.0, 1.0),
            V3::new(0.0, 1.0, 1.0),
        ],
        faces: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ],
        on: Vec::new(),
        surfaces: Vec::new(),
    }
}

#[test]
fn real_box_drilled_and_rod_meshes_pass_watertight_proof() {
    let box_skin = whole(&box_body(), FINE).unwrap();
    let p_box = prove_mesh_watertight(&box_skin);
    assert!(p_box.passed, "{p_box:?}");
    assert_eq!(p_box.boundary_edges, 0);
    assert_eq!(p_box.non_manifold_edges, 0);
    assert_eq!(p_box.flipped_winding_edges, 0);
    assert_eq!(p_box.euler_characteristic, 2);
    assert_eq!(p_box.connected_components, 1);
    assert!((p_box.signed_volume - 12_000.0).abs() < 1e-6);
    assert!((p_box.surface_area - 3_200.0).abs() < 1e-6);

    let drilled_skin = whole(&drilled_body(), FINE).unwrap();
    let p_drilled = prove_mesh_watertight(&drilled_skin);
    assert!(p_drilled.passed, "{p_drilled:?}");
    assert_eq!(p_drilled.euler_characteristic, 0);
    assert_eq!(p_drilled.connected_components, 1);
    let w_drilled = drilled_skin.weight();
    assert!((p_drilled.signed_volume - w_drilled.volume).abs() < 1e-6);
    assert!((p_drilled.surface_area - w_drilled.area).abs() < 1e-6);
    let expected_vol = PI.mul_add(-(16.0 * 20.0), 12_000.0);
    assert!(
        (p_drilled.signed_volume / expected_vol - 1.0).abs() < 5e-3,
        "got {}, expected {expected_vol}",
        p_drilled.signed_volume
    );

    let rod_skin = whole(
        &body(vec![Leaf::new("r", rod(15.0, 40.0), Pose::default())]),
        FINE,
    )
    .unwrap();
    let p_rod = prove_mesh_watertight(&rod_skin);
    assert!(p_rod.passed, "{p_rod:?}");
    assert_eq!(p_rod.euler_characteristic, 2);
    assert_eq!(p_rod.connected_components, 1);
}

#[test]
fn weld_merges_unindexed_duplicate_vertices_within_eps() {
    let cube = unit_cube_skin();
    let mut soup = Skin::default();
    for (idx, &[a, b, c]) in cube.faces.iter().enumerate() {
        let shift = f64::from(u32::try_from(idx % 3).unwrap()) - 1.0;
        let jitter = V3::new(1e-7 * shift, 0.0, 0.0);
        let base = soup.points.len();
        soup.points.push(cube.points[a] + jitter);
        soup.points.push(cube.points[b] + jitter);
        soup.points.push(cube.points[c] + jitter);
        soup.faces.push([base, base + 1, base + 2]);
    }
    let proof = prove_mesh_watertight(&soup);
    assert!(proof.passed, "{proof:?}");
    assert_eq!(proof.vertex_count, 8);
    assert_eq!(proof.edge_count, 18);
    assert_eq!(proof.face_count, 12);
    assert_eq!(proof.euler_characteristic, 2);
    assert!((proof.signed_volume - 1.0).abs() < 1e-5);
}

#[test]
fn mesh_proof_rejects_corrupted_topologies() {
    let empty = prove_mesh_watertight(&Skin::default());
    assert!(!empty.passed);
    assert!(empty.issues.contains(&MeshIssue::EmptyMesh));

    let mut open = unit_cube_skin();
    open.faces.pop();
    let p_open = prove_mesh_watertight(&open);
    assert!(!p_open.passed);
    assert_eq!(p_open.boundary_edges, 3);
    assert!(p_open.issues.contains(&MeshIssue::BoundaryEdge));

    let mut flipped = unit_cube_skin();
    flipped.faces[0] = [
        flipped.faces[0][0],
        flipped.faces[0][2],
        flipped.faces[0][1],
    ];
    let p_flip = prove_mesh_watertight(&flipped);
    assert!(!p_flip.passed);
    assert_eq!(p_flip.flipped_winding_edges, 3);
    assert!(p_flip.issues.contains(&MeshIssue::FlippedWindingEdge));

    let mut inverted = unit_cube_skin();
    for face in &mut inverted.faces {
        face.swap(1, 2);
    }
    let p_inv = prove_mesh_watertight(&inverted);
    assert!(!p_inv.passed);
    assert!(p_inv.signed_volume < 0.0);
    assert!(p_inv.issues.contains(&MeshIssue::NonPositiveVolume));

    let mut non_manifold = unit_cube_skin();
    let extra = non_manifold.faces[0];
    non_manifold.faces.push(extra);
    let p_nm = prove_mesh_watertight(&non_manifold);
    assert!(!p_nm.passed);
    assert_eq!(p_nm.non_manifold_edges, 3);
    assert!(p_nm.issues.contains(&MeshIssue::NonManifoldEdge));

    let mut nan_skin = unit_cube_skin();
    nan_skin.points[0] = V3::new(f64::NAN, 0.0, 0.0);
    let p_nan = prove_mesh_watertight(&nan_skin);
    assert!(!p_nan.passed);
    assert!(p_nan.non_finite_vertices >= 1);
    assert!(p_nan.issues.contains(&MeshIssue::NonFiniteVertex));

    let mut oob = unit_cube_skin();
    oob.faces.push([0, 1, 99]);
    let p_oob = prove_mesh_watertight(&oob);
    assert!(!p_oob.passed);
    assert_eq!(p_oob.out_of_bounds_indices, 1);
    assert!(p_oob.issues.contains(&MeshIssue::OutOfBoundsIndex));

    let mut degen = unit_cube_skin();
    degen.points.push(V3::new(0.5, 0.0, 0.0));
    degen.faces.push([0, 1, 8]);
    let p_degen = prove_mesh_watertight(&degen);
    assert!(!p_degen.passed);
    assert!(p_degen.degenerate_triangles >= 1);
    assert!(p_degen.issues.contains(&MeshIssue::DegenerateTriangle));
}

#[test]
fn real_step_glb_and_stl_exports_pass_verification() {
    let skin = whole(&drilled_body(), FINE).unwrap();
    let made = brep(&skin);
    let step_bytes = step("drilled", &[("drilled".to_owned(), made)]).unwrap();
    let sp = verify_step_bytes(&step_bytes);
    assert!(sp.passed, "{sp:?}");
    assert_eq!(sp.format, ExportFormat::Step);
    assert!(sp.element_count > 10);

    let parts = [("drilled".to_owned(), skin.clone())];
    let glb_bytes = glb(&parts);
    let gp = verify_glb_bytes(&glb_bytes);
    assert!(gp.passed, "{gp:?}");
    assert_eq!(gp.format, ExportFormat::Glb);
    assert_eq!(gp.element_count, 3);

    let stl_bytes = stl(&parts);
    let tp = verify_stl_bytes(&stl_bytes);
    assert!(tp.passed, "{tp:?}");
    assert_eq!(tp.format, ExportFormat::StlBinary);
    assert_eq!(tp.element_count, skin.faces.len());
}

#[test]
fn step_verifier_rejects_malformed_inputs() {
    assert!(!verify_step_bytes(b"").passed);
    assert!(
        verify_step_bytes(b"\xff\xfe")
            .issues
            .contains(&ExportIssue::InvalidUtf8)
    );

    let valid = String::from_utf8(
        step(
            "box",
            &[("box".to_owned(), brep(&whole(&box_body(), FINE).unwrap()))],
        )
        .unwrap(),
    )
    .unwrap();

    let no_header = valid.replace("ISO-10303-21;\n", "");
    assert!(
        verify_step_bytes(no_header.as_bytes())
            .issues
            .contains(&ExportIssue::InvalidHeader)
    );

    let no_trailer = valid.replace("END-ISO-10303-21;\n", "");
    assert!(
        verify_step_bytes(no_trailer.as_bytes())
            .issues
            .contains(&ExportIssue::InvalidTrailer)
    );

    let dangling = valid.replace("#1=", "#999999=");
    let dp = verify_step_bytes(dangling.as_bytes());
    assert!(!dp.passed);
    assert!(dp.issues.contains(&ExportIssue::DanglingEntityRef));

    let duplicate = valid.replace(
        "ENDSEC;\nEND-ISO-10303-21;",
        "#1=DIRECTION('',(1.,0.,0.));\nENDSEC;\nEND-ISO-10303-21;",
    );
    assert!(
        verify_step_bytes(duplicate.as_bytes())
            .issues
            .contains(&ExportIssue::DuplicateEntityId)
    );

    let nan_step = valid.replace("DIRECTION('',(0.,0.,1.))", "DIRECTION('',(NaN,0.,1.))");
    assert!(
        verify_step_bytes(nan_step.as_bytes())
            .issues
            .contains(&ExportIssue::NonFiniteNumber)
    );

    let empty_data = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
    assert!(
        verify_step_bytes(empty_data.as_bytes())
            .issues
            .contains(&ExportIssue::ZeroEntities)
    );
}

#[test]
fn glb_verifier_rejects_corrupted_inputs() {
    let skin = whole(&box_body(), FINE).unwrap();
    let valid = glb(&[("box".to_owned(), skin)]);

    assert!(!verify_glb_bytes(b"").passed);
    assert!(
        verify_glb_bytes(&valid[..10])
            .issues
            .contains(&ExportIssue::InvalidHeader)
    );

    let mut bad_magic = valid.clone();
    bad_magic[0] = b'X';
    assert!(
        verify_glb_bytes(&bad_magic)
            .issues
            .contains(&ExportIssue::InvalidHeader)
    );

    let mut bad_version = valid.clone();
    bad_version[4..8].copy_from_slice(&1_u32.to_le_bytes());
    assert!(
        verify_glb_bytes(&bad_version)
            .issues
            .contains(&ExportIssue::InvalidHeader)
    );

    let truncated = &valid[..valid.len() - 4];
    assert!(
        verify_glb_bytes(truncated)
            .issues
            .contains(&ExportIssue::InvalidLength)
    );

    let mut bad_chunk = valid.clone();
    bad_chunk[16..20].copy_from_slice(b"NOPE");
    assert!(
        verify_glb_bytes(&bad_chunk)
            .issues
            .contains(&ExportIssue::MissingJsonChunk)
    );

    let json_len = usize::try_from(u32::from_le_bytes(valid[12..16].try_into().unwrap())).unwrap();
    let mut bad_json = valid.clone();
    bad_json[20] = b'X';
    assert!(
        verify_glb_bytes(&bad_json)
            .issues
            .contains(&ExportIssue::InvalidJson)
    );

    let mut missing_field = valid[..20].to_vec();
    let mut body = br#"{"asset":{"version":"2.0"},"scenes":[]}"#.to_vec();
    while !body.len().is_multiple_of(4) {
        body.push(b' ');
    }
    let body_len = u32::try_from(body.len()).unwrap();
    missing_field[12..16].copy_from_slice(&body_len.to_le_bytes());
    let total = u32::try_from(20 + body.len()).unwrap();
    missing_field[8..12].copy_from_slice(&total.to_le_bytes());
    missing_field.extend(body);
    assert!(
        verify_glb_bytes(&missing_field)
            .issues
            .contains(&ExportIssue::MissingGltfField)
    );

    let mut truncated_bin = valid.clone();
    let shrunk = u32::try_from(valid.len() - (20 + json_len + 8) - 12).unwrap();
    let bin_len_offset = 20 + json_len;
    truncated_bin[bin_len_offset..bin_len_offset + 4].copy_from_slice(&shrunk.to_le_bytes());
    assert!(
        verify_glb_bytes(&truncated_bin)
            .issues
            .contains(&ExportIssue::InvalidLength)
    );
}

#[test]
fn stl_verifier_handles_ascii_and_rejects_corrupted_inputs() {
    let ascii = b"solid unit\n\
  facet normal 0 0 1\n\
    outer loop\n\
      vertex 0 0 0\n\
      vertex 1 0 0\n\
      vertex 0 1 0\n\
    endloop\n\
  endfacet\n\
endsolid unit\n";
    let ap = verify_stl_bytes(ascii);
    assert!(ap.passed, "{ap:?}");
    assert_eq!(ap.format, ExportFormat::StlAscii);
    assert_eq!(ap.element_count, 1);

    assert!(!verify_stl_bytes(b"").passed);
    let empty_bin = vec![0_u8; 84];
    assert!(
        verify_stl_bytes(&empty_bin)
            .issues
            .contains(&ExportIssue::InvalidTriangleCount)
    );

    let skin = whole(&box_body(), FINE).unwrap();
    let valid_bin = stl(&[("box".to_owned(), skin)]);
    assert!(
        verify_stl_bytes(&valid_bin[..valid_bin.len() - 5])
            .issues
            .contains(&ExportIssue::InvalidLength)
    );

    let mut nan_bin = valid_bin;
    nan_bin[96..100].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(
        verify_stl_bytes(&nan_bin)
            .issues
            .contains(&ExportIssue::NonFiniteNumber)
    );

    let bad_ascii = b"solid broken\n  facet normal 0 0 1\n    outer loop\n      vertex 0 0 0\nendsolid broken\n";
    assert!(
        verify_stl_bytes(bad_ascii)
            .issues
            .contains(&ExportIssue::InvalidTriangleCount)
    );
}

#[test]
fn gltf_verifier_passes_valid_and_rejects_corrupted_inputs() {
    use crate::gltf;
    use crate::proof::verify_gltf_bytes;

    let skin = whole(&drilled_body(), FINE).unwrap();
    let parts = [("drilled".to_owned(), skin)];
    let valid_bytes = gltf(&parts);
    let valid_proof = verify_gltf_bytes(&valid_bytes);
    assert!(valid_proof.passed, "{valid_proof:?}");
    assert_eq!(valid_proof.format, ExportFormat::Gltf);
    assert_eq!(valid_proof.element_count, 3);

    let empty_mesh_gltf = gltf(&[("empty".to_owned(), Skin::default())]);
    let empty_proof = verify_gltf_bytes(&empty_mesh_gltf);
    assert!(empty_proof.passed, "{empty_proof:?}");

    assert!(
        verify_gltf_bytes(b"")
            .issues
            .contains(&ExportIssue::EmptyInput)
    );
    assert!(
        verify_gltf_bytes(b"\xff\xfe")
            .issues
            .contains(&ExportIssue::InvalidUtf8)
    );
    assert!(
        verify_gltf_bytes(b"{not json")
            .issues
            .contains(&ExportIssue::InvalidJson)
    );

    let valid_str = std::str::from_utf8(&valid_bytes).unwrap();
    let bad_version = valid_str.replace("\"version\":\"2.0\"", "\"version\":\"1.0\"");
    assert!(
        verify_gltf_bytes(bad_version.as_bytes())
            .issues
            .contains(&ExportIssue::MissingGltfField)
    );

    let bad_b64 = valid_str.replace("base64,", "base64,!!!INVALID");
    assert!(
        verify_gltf_bytes(bad_b64.as_bytes())
            .issues
            .contains(&ExportIssue::InvalidBase64)
    );

    let marker = "\"buffers\":[{\"byteLength\":";
    let start = valid_str.find(marker).unwrap() + marker.len();
    let end = start + valid_str[start..].find(',').unwrap();
    let bad_len = format!("{}999999{}", &valid_str[..start], &valid_str[end..]);
    assert!(
        verify_gltf_bytes(bad_len.as_bytes())
            .issues
            .contains(&ExportIssue::InvalidBinChunk)
    );

    let bad_view = valid_str.replace("\"byteOffset\":0,", "\"byteOffset\":999999,");
    assert!(
        verify_gltf_bytes(bad_view.as_bytes())
            .issues
            .contains(&ExportIssue::InvalidBufferView)
    );

    let unaligned_view = valid_str.replace("\"byteOffset\":0,", "\"byteOffset\":2,");
    assert!(
        verify_gltf_bytes(unaligned_view.as_bytes())
            .issues
            .contains(&ExportIssue::InvalidAlignment)
    );

    let bad_acc = valid_str.replace(
        "\"componentType\":5126,\"count\":",
        "\"componentType\":5126,\"count\":999999,\"old\":",
    );
    assert!(
        verify_gltf_bytes(bad_acc.as_bytes())
            .issues
            .contains(&ExportIssue::InvalidAccessor)
    );

    let good_min_max = br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0,0,0]},{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36,"target":34962},{"buffer":0,"byteOffset":36,"byteLength":8,"target":34963}],"buffers":[{"byteLength":44,"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABAAIAAAA="}]}"#;
    let good_mm_proof = verify_gltf_bytes(good_min_max);
    assert!(good_mm_proof.passed, "{good_mm_proof:?}");

    let bad_min_max = br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[1,0,0],"max":[0,1,1]},{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36,"target":34962},{"buffer":0,"byteOffset":36,"byteLength":8,"target":34963}],"buffers":[{"byteLength":44,"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABAAIAAAA="}]}"#;
    let mm_proof = verify_gltf_bytes(bad_min_max);
    assert!(!mm_proof.passed);
    assert!(mm_proof.issues.contains(&ExportIssue::InvalidAccessor));
}

#[test]
fn glb_verifier_rejects_out_of_range_index_and_bad_aabb_and_nan() {
    let one_tri = Skin {
        points: vec![V3::new(0.0, 0.0, 0.0), V3::X, V3::Y],
        faces: vec![[0, 1, 2]],
        on: Vec::new(),
        surfaces: Vec::new(),
    };
    let valid = glb(&[("tri".to_owned(), one_tri)]);
    assert!(verify_glb_bytes(&valid).passed);

    let json_len = usize::try_from(u32::from_le_bytes(valid[12..16].try_into().unwrap())).unwrap();
    let bin_start = 20 + json_len + 8;

    let mut bad_idx = valid.clone();
    let idx_offset = bin_start + 72;
    bad_idx[idx_offset..idx_offset + 2].copy_from_slice(&99_u16.to_le_bytes());
    let idx_proof = verify_glb_bytes(&bad_idx);
    assert!(!idx_proof.passed);
    assert!(idx_proof.issues.contains(&ExportIssue::IndexOutOfRange));

    let mut nan_pos = valid.clone();
    nan_pos[bin_start..bin_start + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    let nan_proof = verify_glb_bytes(&nan_pos);
    assert!(!nan_proof.passed);
    assert!(nan_proof.issues.contains(&ExportIssue::NonFiniteNumber));

    let mut bad_aabb = valid;
    let x_out = 5.0_f32;
    bad_aabb[bin_start..bin_start + 4].copy_from_slice(&x_out.to_le_bytes());
    let aabb_proof = verify_glb_bytes(&bad_aabb);
    assert!(!aabb_proof.passed);
    assert!(aabb_proof.issues.contains(&ExportIssue::InvalidAccessor));
}
