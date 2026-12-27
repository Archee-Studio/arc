#[path = "tests/edge.rs"]
mod edge;

use std::f64::consts::{PI, TAU};

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use crate::{Brep, FINE, Line, Skin, brep, glb, gltf, skin_of, step, stl, weigh, whole};

fn rod(radius: f64, length: f64) -> Shape {
    Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (length, 0.0), (length, radius), (0.0, radius)]),
        sweep: TAU,
    }
}

fn body(leaves: Vec<Leaf>) -> Body {
    let path = "t".to_owned();
    Body { path, leaves }
}

fn drilled() -> Body {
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

fn stacked() -> Body {
    body(vec![
        Leaf::new("a", rod(20.0, 40.0), Pose::default()),
        Leaf::new("b", rod(15.0, 60.0), Pose::shift(V3::X * 40.0)),
    ])
}

fn check(body: &Body, volume: f64, middle: f64) {
    let found = weigh(body).unwrap();
    let off = (found.volume / volume - 1.0).abs();
    assert!(off < 2e-4, "{} is not {volume}", found.volume);
    assert!((found.middle.x - middle).abs() < 1e-3, "{found:?}");
}

#[test]
fn weight_matches_the_formula() {
    let near = Pose::default();
    let one = PI * 400.0 * 40.0;
    let two = PI * 225.0 * 60.0;
    check(
        &body(vec![Leaf::new("a", rod(20.0, 40.0), near)]),
        one,
        20.0,
    );
    let middle = one.mul_add(20.0, two * 70.0) / (one + two);
    check(&stacked(), one + two, middle);
    let tube = body(vec![
        Leaf::new("a", rod(20.0, 40.0), near),
        Leaf::new("b", rod(10.0, 40.0), near).hole(),
    ]);
    check(&tube, PI * 300.0 * 40.0, 20.0);
    check(&drilled(), PI.mul_add(-(16.0 * 20.0), 12_000.0), 15.0);
}

fn closed(skin: &Skin) -> bool {
    let mut uses = std::collections::BTreeMap::new();
    for &[a, b, c] in &skin.faces {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            if u == v || u.max(v) >= skin.points.len() {
                return false;
            }
            uses.entry((u.min(v), u.max(v)))
                .or_insert_with(edge::Uses::default)
                .add(u, v);
        }
    }
    !uses.is_empty() && uses.into_values().all(edge::Uses::paired)
}

#[test]
fn reject_missing_duplicate_and_reversed_faces() {
    for body in [drilled(), stacked()] {
        let mut skin = whole(&body, FINE).unwrap();
        assert!(closed(&skin));
        let [a, b, c] = skin.faces.pop().unwrap();
        assert!(!closed(&skin));
        skin.faces.push([b, a, c]);
        assert!(!closed(&skin));
        skin.faces.pop();
        skin.faces.extend([[a, b, c]; 2]);
        assert!(!closed(&skin));
    }
}

fn counts(made: &Brep) -> (usize, usize, usize) {
    let faces = made.shells.iter().map(|shell| shell.faces.len()).sum();
    (faces, made.edges.len(), made.corners.len())
}

#[test]
fn faces_are_whole_and_edges_are_exact() {
    let skin = whole(&drilled(), FINE).unwrap();
    assert!(closed(&skin));
    let made = brep(&skin);
    assert_eq!(counts(&made), (7, 14, 10));
    let circles = made.edges.iter().filter_map(|edge| match edge.line {
        Line::Circle { radius, .. } => Some(radius),
        _ => None,
    });
    assert!(circles.clone().all(|radius| (radius - 4.0).abs() < 1e-9));
    assert_eq!(circles.count(), 2);
    let turned = brep(&whole(&stacked(), FINE).unwrap());
    assert_eq!(counts(&turned), (5, 4, 4));
}

#[test]
fn files_hold_the_same_solid_twice_over() {
    let skin = whole(&drilled(), FINE).unwrap();
    let made = brep(&skin);
    let write =
        || String::from_utf8(step("t", &[("t".to_owned(), made.clone())]).unwrap()).unwrap();
    let text = write();
    assert_eq!(text, write());
    assert_eq!(text.matches("ADVANCED_FACE").count(), 7);
    assert_eq!(text.matches("CYLINDRICAL_SURFACE").count(), 1);
    assert!(!text.contains("B_SPLINE"));
    let size = skin.faces.len();
    let parts = [("t".to_owned(), skin)];
    let bin_stl = stl(&parts);
    assert_eq!(bin_stl.len(), 84 + 50 * size);
    assert!(!bin_stl.starts_with(b"solid"));
    assert_eq!(
        u32::from_le_bytes(bin_stl[80..84].try_into().unwrap()),
        u32::try_from(size).unwrap()
    );
    for tri in 0..size {
        let base = 84 + tri * 50;
        let nx = f32::from_le_bytes(bin_stl[base..base + 4].try_into().unwrap());
        let ny = f32::from_le_bytes(bin_stl[base + 4..base + 8].try_into().unwrap());
        let nz = f32::from_le_bytes(bin_stl[base + 8..base + 12].try_into().unwrap());
        assert!(nx.is_finite() && ny.is_finite() && nz.is_finite());
        let mag = (f64::from(nx) * f64::from(nx)
            + f64::from(ny) * f64::from(ny)
            + f64::from(nz) * f64::from(nz))
        .sqrt();
        assert!((mag - 1.0).abs() < 1e-5, "non-unit STL normal: {mag}");
    }
    let ascii_stl = crate::plain::stl_ascii(&parts);
    let ascii_proof = crate::verify_stl_bytes(&ascii_stl);
    assert!(ascii_proof.passed, "{ascii_proof:?}");
    assert_eq!(ascii_proof.format, crate::ExportFormat::StlAscii);
    assert_eq!(ascii_proof.element_count, size);
    let shown = glb(&parts);
    assert_eq!(shown.get(..4), Some(b"glTF".as_slice()));
    assert_eq!(shown.len() % 4, 0);
}

#[test]
fn rigid_translation_preserves_weight_and_area() {
    let base = drilled();
    let w0 = weigh(&base).unwrap();
    for shift in [
        V3::new(246.095_700_163_546_04, 0.0, 0.0),
        V3::new(10_000.0, -5_432.1, 987.65),
    ] {
        let pose = Pose::shift(shift);
        let moved = Body {
            path: base.path.clone(),
            leaves: base
                .leaves
                .iter()
                .map(|leaf| {
                    let mut next =
                        Leaf::new(leaf.path.clone(), leaf.shape.clone(), pose.then(&leaf.pose));
                    next.cut = leaf.cut;
                    next.fill = leaf.fill;
                    next
                })
                .collect(),
        };
        let w1 = weigh(&moved).unwrap();
        assert!((w1.volume - w0.volume).abs() < 1e-6, "{w0:?} -> {w1:?}");
        assert!((w1.area - w0.area).abs() < 1e-6, "{w0:?} -> {w1:?}");
        assert!((w1.middle - (w0.middle + shift)).size() < 1e-6);
    }
}

#[test]
fn glb_handles_empty_mesh_and_json_escapes_names() {
    let parts = [("bad\"name\\with\n\t\x01ctrl".to_owned(), Skin::default())];
    let bytes = glb(&parts);
    assert_eq!(bytes.get(..4), Some(b"glTF".as_slice()));
    assert_eq!(bytes.len() % 4, 0);
    let json_len = usize::try_from(u32::from_le_bytes(bytes[12..16].try_into().unwrap())).unwrap();
    let json_str = std::str::from_utf8(&bytes[20..20 + json_len]).unwrap();
    assert!(
        json_str.contains("\"min\":[0.0, 0.0, 0.0],\"max\":[0.0, 0.0, 0.0]"),
        "{json_str}"
    );
    assert!(
        json_str.contains("\"name\":\"bad\\\"name\\\\with\\n\\t\\u0001ctrl\""),
        "{json_str}"
    );
}

fn test_base64_decode(text: &str) -> Vec<u8> {
    let val = |byte: u8| match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("invalid base64 byte: {byte}"),
    };
    let bytes = text.as_bytes();
    assert_eq!(bytes.len() % 4, 0);
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for &[a, b, c, d] in bytes.as_chunks::<4>().0 {
        let n0 = val(a);
        let n1 = val(b);
        out.push((n0 << 2) | (n1 >> 4));
        if c != b'=' {
            let n2 = val(c);
            out.push(((n1 & 0x0f) << 4) | (n2 >> 2));
            if d != b'=' {
                let n3 = val(d);
                out.push(((n2 & 0x03) << 6) | n3);
            }
        }
    }
    out
}

fn read_u32_usize(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())).unwrap()
}

fn read_vec3_bits(bytes: &[u8], at: usize) -> [u32; 3] {
    [
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()),
        u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()),
        u32::from_le_bytes(bytes[at + 8..at + 12].try_into().unwrap()),
    ]
}

fn json_usize(json: &str, key: &str, from: usize) -> (usize, usize) {
    let needle = format!("\"{key}\":");
    let start = from + json[from..].find(&needle).unwrap() + needle.len();
    let len = json[start..].bytes().take_while(u8::is_ascii_digit).count();
    (json[start..start + len].parse().unwrap(), start + len)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "matching glTF 32-bit float conversion"
)]
fn f32_bits(v: f64) -> u32 {
    let f = v as f32;
    if !f.is_finite() || f.to_bits() == (-0.0_f32).to_bits() {
        0.0_f32.to_bits()
    } else {
        f.to_bits()
    }
}

fn parse_views(glb_json: &str, count: usize) -> Vec<(usize, usize, usize)> {
    let mut cursor = glb_json.find("\"bufferViews\":[").unwrap();
    let mut views = Vec::with_capacity(count);
    for _ in 0..count {
        let (off, next) = json_usize(glb_json, "byteOffset", cursor);
        let (len, next) = json_usize(glb_json, "byteLength", next);
        let (target, next) = json_usize(glb_json, "target", next);
        assert_eq!(off % 4, 0);
        views.push((off, len, target));
        cursor = next;
    }
    views
}

fn assert_indexed_equivalence(
    parts: &[(String, Skin)],
    views: &[(usize, usize, usize)],
    bin_data: &[u8],
) -> (usize, usize) {
    let mut total_verts = 0_usize;
    let mut total_tris = 0_usize;
    let turn = |p: V3| V3::new(p.x, p.z, -p.y) * 1e-3;
    for (part_idx, (_, skin)) in parts.iter().enumerate() {
        let (pos_off, pos_len, pos_target) = views[3 * part_idx];
        let (norm_off, norm_len, norm_target) = views[3 * part_idx + 1];
        let (idx_off, idx_len, idx_target) = views[3 * part_idx + 2];
        assert_eq!((pos_target, norm_target, idx_target), (34962, 34962, 34963));
        assert_eq!(pos_len, norm_len);
        assert_eq!(idx_len, skin.faces.len() * 6);
        total_verts += pos_len / 12;
        total_tris += skin.faces.len();

        let mut corner_i = 0_usize;
        for &[ia, ib, ic] in &skin.faces {
            let [a, b, c] = [skin.points[ia], skin.points[ib], skin.points[ic]];
            let n = turn((b - a).cross(c - a).unit()) * 1e3;
            let expected_n = [f32_bits(n.x), f32_bits(n.y), f32_bits(n.z)];
            for p in [a, b, c].map(turn) {
                let expected_p = [f32_bits(p.x), f32_bits(p.y), f32_bits(p.z)];
                let raw = bin_data[idx_off + corner_i * 2..idx_off + corner_i * 2 + 2]
                    .try_into()
                    .unwrap();
                let vi = usize::from(u16::from_le_bytes(raw));
                assert_eq!(read_vec3_bits(bin_data, pos_off + vi * 12), expected_p);
                assert_eq!(read_vec3_bits(bin_data, norm_off + vi * 12), expected_n);
                corner_i += 1;
            }
        }
    }
    (total_verts, total_tris)
}

fn assert_gltf_metadata(gltf_json: &str, glb_bytes: &[u8], gltf_bytes: &[u8]) {
    assert!(gltf_json.contains(concat!(
        "\"asset\":{\"version\":\"2.0\",\"generator\":\"arc ",
        env!("CARGO_PKG_VERSION"),
        "\"}"
    )));
    assert!(gltf_json.contains("\"name\":\"arc-default\",\"doubleSided\":false"));
    assert!(gltf_json.contains("\"name\":\"scene\",\"nodes\":[0,1],\"extras\":{\"units\":\"m\",\"sourceUnits\":\"mm\",\"partCount\":2}"));
    assert!(gltf_json.contains("\"name\":\"drilled\",\"mesh\":0,\"extras\":{\"faceCount\":"));
    assert!(gltf_json.contains("\"name\":\"stacked\",\"mesh\":1,\"extras\":{\"faceCount\":"));
    assert!(gltf_json.contains("\"surfaceCount\":"));
    assert!(gltf_json.contains("\"units\":\"m\",\"sourceUnits\":\"mm\""));
    assert_eq!(gltf_json.matches("\"indices\":").count(), 2);
    assert_eq!(gltf_json.matches("\"componentType\":5123").count(), 2);
    assert_eq!(gltf_json.matches("\"target\":34963").count(), 2);
    assert!(crate::verify_glb_bytes(glb_bytes).passed);
    let gltf_proof = crate::proof::verify_gltf_bytes(gltf_bytes);
    assert!(gltf_proof.passed, "{gltf_proof:?}");
    assert_eq!(gltf_proof.format, crate::ExportFormat::Gltf);
    assert_eq!(gltf_proof.element_count, 6);
}

#[test]
fn gltf_and_glb_share_geometry_and_structure() {
    let drilled_skin = whole(&drilled(), FINE).unwrap();
    let stacked_skin = whole(&stacked(), FINE).unwrap();
    let step_len = step(
        "sample",
        &[
            ("drilled".to_owned(), brep(&drilled_skin)),
            ("stacked".to_owned(), brep(&stacked_skin)),
        ],
    )
    .unwrap()
    .len();
    let face_count = drilled_skin.faces.len() + stacked_skin.faces.len();
    let parts = [
        ("drilled".to_owned(), drilled_skin),
        ("stacked".to_owned(), stacked_skin),
    ];

    let stl_bytes = stl(&parts);
    let glb_bytes = glb(&parts);
    let gltf_bytes = gltf(&parts);
    assert!(step_len > 0);
    assert_eq!(stl_bytes.len(), 84 + 50 * face_count);
    assert_eq!(glb_bytes.get(..4), Some(b"glTF".as_slice()));
    assert_eq!(read_u32_usize(&glb_bytes, 4), 2);
    assert_eq!(read_u32_usize(&glb_bytes, 8), glb_bytes.len());
    let json_len = read_u32_usize(&glb_bytes, 12);
    assert_eq!(&glb_bytes[16..20], b"JSON");
    assert_eq!(json_len % 4, 0);
    let bin_header = 20 + json_len;
    let bin_len = read_u32_usize(&glb_bytes, bin_header);
    assert_eq!(bin_len % 4, 0);
    assert_eq!(&glb_bytes[bin_header + 4..bin_header + 8], b"BIN\0");
    let bin_data = &glb_bytes[bin_header + 8..bin_header + 8 + bin_len];
    assert_eq!(bin_header + 8 + bin_len, glb_bytes.len());

    let glb_json = std::str::from_utf8(&glb_bytes[20..20 + json_len])
        .unwrap()
        .trim_end();
    let gltf_json = std::str::from_utf8(&gltf_bytes).unwrap();
    assert_gltf_metadata(gltf_json, &glb_bytes, &gltf_bytes);

    let views = parse_views(glb_json, 6);
    let (total_verts, total_tris) = assert_indexed_equivalence(&parts, &views, bin_data);
    assert!(total_verts < total_tris * 3);

    let prefix = format!(
        "\"buffers\":[{{\"byteLength\":{bin_len},\"uri\":\"data:application/octet-stream;base64,"
    );
    let start = gltf_json.find(&prefix).unwrap() + prefix.len();
    let end = start + gltf_json[start..].find("\"}]}").unwrap();
    assert_eq!(test_base64_decode(&gltf_json[start..end]), bin_data);
    let stripped = format!(
        "{}\"buffers\":[{{\"byteLength\":{bin_len}}}]}}",
        &gltf_json[..start - prefix.len()]
    );
    assert_eq!(stripped, glb_json);
}

#[test]
fn gltf_indices_padding_and_base64_edge_cases() {
    let (u16_bytes, u16_type) = crate::plain::pack_indices(&[0, 1, 65_534], 65_535);
    assert_eq!((u16_type, u16_bytes.len()), (5123, 6));
    let (u32_bytes, u32_type) = crate::plain::pack_indices(&[0, 1, 65_535], 65_536);
    assert_eq!((u32_type, u32_bytes.len()), (5125, 12));
    assert_eq!(
        u32::from_le_bytes(u32_bytes[8..12].try_into().unwrap()),
        65_535
    );

    let one_tri = Skin {
        points: vec![V3::new(0.0, 0.0, 0.0), V3::X, V3::Y],
        faces: vec![[0, 1, 2]],
        on: Vec::new(),
        surfaces: Vec::new(),
    };
    let padded_glb = glb(&[
        ("tri".to_owned(), one_tri.clone()),
        ("tri2".to_owned(), one_tri),
    ]);
    assert_eq!(padded_glb.len() % 4, 0);
    assert!(crate::verify_glb_bytes(&padded_glb).passed);

    let empty = gltf(&[("bad\"name".to_owned(), Skin::default())]);
    let empty_json = std::str::from_utf8(&empty).unwrap();
    assert!(
        empty_json.contains("\"byteLength\":0,\"uri\":\"data:application/octet-stream;base64,\"")
    );
    assert!(empty_json.contains("\"name\":\"bad\\\"name\""));
    for (raw, expected) in [
        (b"".as_slice(), ""),
        (b"f", "Zg=="),
        (b"fo", "Zm8="),
        (b"foo", "Zm9v"),
        (b"foob", "Zm9vYg=="),
        (b"fooba", "Zm9vYmE="),
        (b"foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(crate::plain::base64_encode(raw), expected);
    }
}

#[test]
fn step_guards_freeform_degeneracy_bad_edges_and_empty_solids() {
    use crate::StepError;
    use crate::brep::{Edge, Face, Shell};
    use crate::surface::Surface;

    let mut brep = brep(&whole(&drilled(), FINE).unwrap());
    let first = brep.edges[0].points[0];
    let second = first + V3::X * 1.0;
    let third = second + V3::Y * 1.0;
    let fourth = third - V3::X * 1.0;
    let last_idx = brep.corners.len();
    brep.corners.push(first);
    brep.corners.push(fourth);
    brep.edges.push(Edge {
        points: vec![first, first, second, second, third, fourth],
        ends: (last_idx, last_idx + 1),
        line: Line::Free,
    });
    let text = String::from_utf8(step("t", &[("t".to_owned(), brep.clone())]).unwrap()).unwrap();
    assert!(
        !text.contains("NaN") && !text.contains("inf") && !text.contains("#0"),
        "{text}"
    );

    let mut bad_edge = brep.clone();
    bad_edge.edges.push(Edge {
        points: vec![first, second],
        ends: (999, 1000),
        line: Line::Straight,
    });
    assert!(matches!(
        step("t", &[("t".to_owned(), bad_edge)]),
        Err(StepError::Edge { .. })
    ));

    let empty = Brep {
        corners: Vec::new(),
        edges: Vec::new(),
        shells: vec![Shell {
            faces: vec![Face {
                surface: Surface::Plane {
                    at: V3::default(),
                    normal: V3::Z,
                },
                outward: true,
                loops: Vec::new(),
            }],
            volume: 0.0,
            low: V3::default(),
            high: V3::default(),
        }],
    };
    assert!(matches!(
        step("empty", &[("empty".to_owned(), empty)]),
        Err(StepError::EmptySolid { .. })
    ));
}

#[test]
fn combine_mass_props_rejects_nonfinite_inertia_and_weight_ignores_unused_origin() {
    let valid = crate::MassProps {
        volume: 100.0,
        area: 100.0,
        mass: 1.0,
        com: [0.0, 0.0, 0.0],
        inertia_com: crate::InertiaTensor {
            ixx: 1.0,
            iyy: 1.0,
            izz: 1.0,
            ixy: 0.0,
            ixz: 0.0,
            iyz: 0.0,
        },
        principal: [1.0, 1.0, 1.0],
    };
    let mut bad = valid;
    bad.inertia_com.ixx = f64::NAN;
    assert_eq!(crate::combine_mass_props(&[valid, bad]), None);

    let mut overflow = valid;
    overflow.inertia_com.ixx = f64::MAX;
    assert_eq!(crate::combine_mass_props(&[overflow, overflow]), None);

    let mut skin = Skin {
        points: vec![
            V3::new(f64::NAN, f64::NAN, f64::NAN),
            V3::new(0.0, 0.0, 0.0),
            V3::new(1.0, 0.0, 0.0),
            V3::new(0.0, 1.0, 0.0),
            V3::new(0.0, 0.0, 1.0),
        ],
        faces: vec![[1, 3, 2], [1, 2, 4], [2, 3, 4], [3, 1, 4]],
        ..Skin::default()
    };
    let w = skin.weight();
    assert!(w.volume.is_finite() && (w.volume - 1.0 / 6.0).abs() < 1e-12);
    assert!(w.middle.x.is_finite() && w.middle.y.is_finite() && w.middle.z.is_finite());

    skin.faces.clear();
    assert_eq!(skin.weight().volume, 0.0);
}

#[test]
fn weigh_and_skin_of_respect_single_leaf_trims() {
    let rect = |len: f64, w: f64, h: f64| Shape::Extrude {
        outline: Outline::polygon(&[
            (-len / 2.0, -w / 2.0),
            (len / 2.0, -w / 2.0),
            (len / 2.0, w / 2.0),
            (-len / 2.0, w / 2.0),
        ]),
        length: h,
    };
    let hole = arc_solid::Trim {
        shape: rect(5.0, 5.0, 10.0),
        pose: Pose::default(),
        kind: arc_solid::FeatureKind::Plain,
    };
    let trimmed = Leaf::new("box", rect(10.0, 10.0, 10.0), Pose::default()).trimmed(&[hole]);
    let body = Body {
        path: "part".to_owned(),
        leaves: vec![trimmed],
    };
    let w = weigh(&body).unwrap();
    assert!((w.volume - 750.0).abs() < 1.0, "volume={}", w.volume);
    let s = skin_of(&body).unwrap();
    assert!(
        (s.weight().volume - 750.0).abs() < 1.0,
        "volume={}",
        s.weight().volume
    );
}
