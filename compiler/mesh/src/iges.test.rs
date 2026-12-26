use std::f64::consts::TAU;

use arc_solid::{Leaf, Outline, Pose, Shape, V3};

use super::{FormatCheckError, iges, occt_brep, verify_iges_80col, verify_occt_brep};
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
fn iges_single_box_strict_80col_and_entities() {
    let text = iges(
        "bracket",
        &[("body".to_owned(), box_skin(10.0, 20.0, 30.0, V3::default()))],
    );
    let stats = verify_iges_80col(&text);
    assert!(stats.is_ok(), "{stats:?}");
    let stats = stats.unwrap_or(super::IgesStats {
        start_lines: 0,
        global_lines: 0,
        dir_lines: 0,
        param_lines: 0,
        entity_count: 0,
    });
    assert_eq!(stats.start_lines, 1);
    assert!(stats.global_lines >= 2);
    assert_eq!(stats.dir_lines % 2, 0);
    assert!(stats.param_lines >= stats.entity_count);
    assert!(text.lines().all(|l| l.len() == 80));
    let dir_types: Vec<&str> = text
        .lines()
        .filter(|l| l.as_bytes().get(72) == Some(&b'D'))
        .step_by(2)
        .map(|l| l.get(0..8).unwrap_or("").trim())
        .collect();
    let count = |t: &str| dir_types.iter().filter(|x| **x == t).count();
    assert_eq!(count("116"), 8);
    assert_eq!(count("110"), 18);
    assert_eq!(count("106"), 12);
    assert_eq!(count("124"), 5);
    assert_eq!(stats.entity_count, 8 + 18 + 12 + 5);
    assert!(text.contains("2HMM"));
    assert!(text.contains("7Hbracket"));
    assert!(text.contains("3HArc"));
    assert!(text.ends_with("T      1\n"));
}

#[test]
fn iges_type_106_form_63_and_xfrm_links() {
    let text = iges(
        "cube",
        &[("c".to_owned(), box_skin(10.0, 10.0, 10.0, V3::default()))],
    );
    let d_lines: Vec<&str> = text
        .lines()
        .filter(|l| l.as_bytes().get(72) == Some(&b'D'))
        .collect();
    let mut xfrm_seqs = Vec::new();
    let mut form63_count = 0_usize;
    let mut xfrm_linked = 0_usize;
    let mut xy_direct = 0_usize;
    for pair in d_lines.as_chunks::<2>().0 {
        let l1 = pair.first().copied().unwrap_or("");
        let l2 = pair.get(1).copied().unwrap_or("");
        let kind = l1.get(0..8).unwrap_or("").trim();
        let seq1: usize = l1.get(73..80).unwrap_or("0").trim().parse().unwrap_or(0);
        if kind == "124" {
            xfrm_seqs.push(seq1);
        } else if kind == "106" {
            let form = l2.get(32..40).unwrap_or("").trim();
            assert_eq!(form, "63");
            form63_count += 1;
            let ptr: usize = l1.get(48..56).unwrap_or("0").trim().parse().unwrap_or(0);
            if ptr == 0 {
                xy_direct += 1;
            } else {
                assert!(xfrm_seqs.contains(&ptr));
                xfrm_linked += 1;
            }
        }
    }
    assert_eq!(form63_count, 12);
    assert_eq!(xy_direct, 2);
    assert_eq!(xfrm_linked, 10);
}

#[test]
fn iges_multipart_assembly_and_special_name_sanitization() {
    let text = iges("mount,plate;v2\né", &assembly());
    let stats = verify_iges_80col(&text);
    assert!(stats.is_ok(), "{stats:?}");
    assert!(stats.is_ok_and(|s| s.entity_count > 100));
    assert!(text.contains("16Hmount_plate_v2__"));
    assert!(text.contains("20Hmount_plate_v2__.igs"));
    let levels: Vec<&str> = text
        .lines()
        .filter(|l| l.as_bytes().get(72) == Some(&b'D'))
        .step_by(2)
        .map(|l| l.get(32..40).unwrap_or("").trim())
        .collect();
    assert!(levels.contains(&"1"));
    assert!(levels.contains(&"2"));
}

#[test]
fn iges_empty_and_non_finite_inputs() {
    let empty = iges("empty", &[]);
    let stats = verify_iges_80col(&empty);
    assert!(stats.is_ok(), "{stats:?}");
    if let Ok(s) = stats {
        assert_eq!(s.start_lines, 1);
        assert!(s.global_lines >= 2);
        assert_eq!(s.entity_count, 0);
        assert_eq!(s.dir_lines, 0);
        assert_eq!(s.param_lines, 0);
    }

    let bad_skin = Skin {
        points: vec![
            V3::new(-0.0, f64::NAN, f64::INFINITY),
            V3::new(10.0, 0.0, 0.0),
            V3::new(0.0, 10.0, 0.0),
            V3::new(0.0, 0.0, 0.0),
        ],
        faces: vec![[0, 1, 2], [0, 0, 1]],
        on: vec![0, 0],
        surfaces: Vec::new(),
    };
    let text = iges("bad", &[("tri".to_owned(), bad_skin)]);
    assert!(verify_iges_80col(&text).is_ok());
    assert!(!text.contains("NaN"));
    assert!(!text.contains("inf"));
    assert!(!text.contains("-0.0"));
}

#[test]
fn iges_is_deterministic_and_rejects_corrupt_files() {
    let parts = assembly();
    let a = iges("asm", &parts);
    let b = iges("asm", &parts);
    assert_eq!(a, b);

    assert_eq!(verify_iges_80col(""), Err(FormatCheckError::Empty));
    let short = a.get(1..).unwrap_or("");
    assert!(matches!(
        verify_iges_80col(short),
        Err(FormatCheckError::LineLength { line: 1, len: 79 })
    ));
    let bad_term = a.replacen("T      1", "T      2", 1);
    assert!(matches!(
        verify_iges_80col(&bad_term),
        Err(FormatCheckError::Sequence { .. })
    ));
    let mut bad_count = a.clone();
    let t_start = bad_count.len().saturating_sub(81);
    if bad_count.get(t_start + 24..t_start + 32).is_some() {
        bad_count.replace_range(t_start + 24..t_start + 32, "P      0");
    }
    assert!(matches!(
        verify_iges_80col(&bad_count),
        Err(FormatCheckError::TerminateMismatch { .. })
    ));
}

#[test]
fn occt_brep_box_exact_topology_counts() {
    let text = occt_brep(&[("box".to_owned(), box_skin(10.0, 20.0, 30.0, V3::default()))]);
    let stats = verify_occt_brep(&text);
    assert_eq!(
        stats,
        Ok(super::BrepStats {
            locations: 1,
            curve2ds: 36,
            curves: 18,
            surfaces: 12,
            tshapes: 8 + 18 + 12 + 12 + 1 + 1 + 1,
            vertices: 8,
            edges: 18,
            wires: 12,
            faces: 12,
            shells: 1,
            solids: 1,
            compounds: 1,
        })
    );
    assert!(text.starts_with("DBRep_DrawableShape\n\nCASCADE Topology V1"));
    assert!(text.ends_with("\n+1 0\n"));
}

#[test]
fn occt_brep_multipart_and_edge_pcurves() {
    let parts = assembly();
    let text = occt_brep(&parts);
    let stats = verify_occt_brep(&text);
    assert!(stats.is_ok(), "{stats:?}");
    if let Ok(s) = stats {
        assert_eq!(s.shells, 2);
        assert_eq!(s.solids, 2);
        assert_eq!(s.compounds, 1);
        assert_eq!(s.curve2ds, s.faces * 3);
        assert_eq!(s.wires, s.faces);
    }
    assert!(text.contains("Locations 1\n"));
    assert!(text.contains("Polygon3D 0\n"));
    assert!(text.contains("PolygonOnTriangulations 0\n"));
    assert!(text.contains("Triangulations 0\n"));
    assert_eq!(text, occt_brep(&parts));
}

#[test]
fn occt_brep_empty_and_validator_guards() {
    let empty = occt_brep(&[]);
    let stats = verify_occt_brep(&empty);
    assert_eq!(
        stats,
        Ok(super::BrepStats {
            locations: 1,
            curve2ds: 0,
            curves: 0,
            surfaces: 0,
            tshapes: 1,
            vertices: 0,
            edges: 0,
            wires: 0,
            faces: 0,
            shells: 0,
            solids: 0,
            compounds: 1,
        })
    );

    assert_eq!(verify_occt_brep(""), Err(FormatCheckError::Empty));
    let bad_hdr = empty.replacen("DBRep_DrawableShape", "BAD_HEADER", 1);
    assert!(matches!(
        verify_occt_brep(&bad_hdr),
        Err(FormatCheckError::BrepHeader { .. })
    ));
    let bad_cnt = empty.replacen("TShapes 1", "TShapes 99", 1);
    assert!(matches!(
        verify_occt_brep(&bad_cnt),
        Err(FormatCheckError::BrepTshapeCount {
            declared: 99,
            found: 1
        })
    ));
    let bad_ref = empty.replacen("+1 0", "+5 0", 1);
    assert!(matches!(
        verify_occt_brep(&bad_ref),
        Err(FormatCheckError::BrepRef { .. })
    ));
    let non_fin = empty.replacen("1 0", "NaN 0", 1);
    assert_eq!(verify_occt_brep(&non_fin), Err(FormatCheckError::NonFinite));
}
