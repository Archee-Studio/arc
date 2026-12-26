use std::f64::consts::TAU;
use std::fmt::Write as _;

use arc_design::{Library, design};

use super::{ScanAxis, ScanError, ScanFeature, ScanKind, lift_stl_bytes, lift_stl_file};

fn push_tri(tris: &mut Vec<[[f64; 3]; 3]>, a: [f64; 3], b: [f64; 3], c: [f64; 3]) {
    tris.push([a, b, c]);
}

fn map_axis(axis: ScanAxis, a: f64, u: f64, v: f64) -> [f64; 3] {
    match axis {
        ScanAxis::X => [a, u, v],
        ScanAxis::Y => [v, a, u],
        ScanAxis::Z => [u, v, a],
    }
}

fn add_annulus(
    tris: &mut Vec<[[f64; 3]; 3]>,
    axis: ScanAxis,
    z: f64,
    r_in: f64,
    r_out: f64,
    segs: usize,
) {
    let n_f = f64::from(u32::try_from(segs).unwrap());
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
        let o0 = map_axis(axis, z, r_out * a0.cos(), r_out * a0.sin());
        let o1 = map_axis(axis, z, r_out * a1.cos(), r_out * a1.sin());
        if r_in <= 1e-6 {
            let c = map_axis(axis, z, 0.0, 0.0);
            push_tri(tris, c, o0, o1);
        } else {
            let i0 = map_axis(axis, z, r_in * a0.cos(), r_in * a0.sin());
            let i1 = map_axis(axis, z, r_in * a1.cos(), r_in * a1.sin());
            push_tri(tris, i0, o0, o1);
            push_tri(tris, i0, o1, i1);
        }
    }
}

fn add_cyl_wall(
    tris: &mut Vec<[[f64; 3]; 3]>,
    axis: ScanAxis,
    z0: f64,
    z1: f64,
    r: f64,
    segs: usize,
) {
    let n_f = f64::from(u32::try_from(segs).unwrap());
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
        let p00 = map_axis(axis, z0, r * a0.cos(), r * a0.sin());
        let p01 = map_axis(axis, z0, r * a1.cos(), r * a1.sin());
        let p10 = map_axis(axis, z1, r * a0.cos(), r * a0.sin());
        let p11 = map_axis(axis, z1, r * a1.cos(), r * a1.sin());
        push_tri(tris, p00, p01, p11);
        push_tri(tris, p00, p11, p10);
    }
}

fn build_stepped_shaft_tris(
    axis: ScanAxis,
    steps: &[(f64, f64)],
    bore_d: Option<f64>,
) -> Vec<[[f64; 3]; 3]> {
    let mut tris = Vec::new();
    let segs = 48;
    let r_in = bore_d.map_or(0.0, |d| 0.5 * d);
    let mut z = 0.0;
    for (idx, &(d, len)) in steps.iter().enumerate() {
        let r = 0.5 * d;
        let z_next = z + len;
        add_cyl_wall(&mut tris, axis, z, z_next, r, segs);
        if r_in > 0.0 {
            add_cyl_wall(&mut tris, axis, z, z_next, r_in, segs);
        }
        if idx == 0 {
            add_annulus(&mut tris, axis, z, r_in, r, segs);
        }
        if let Some(&(next_d, _)) = steps.get(idx + 1) {
            let r_next = 0.5 * next_d;
            add_annulus(&mut tris, axis, z_next, r.min(r_next), r.max(r_next), segs);
        } else {
            add_annulus(&mut tris, axis, z_next, r_in, r, segs);
        }
        z = z_next;
    }
    tris
}

fn build_prismatic_with_holes_tris(
    width: f64,
    height: f64,
    depth: f64,
    holes: &[(f64, f64, f64)],
) -> Vec<[[f64; 3]; 3]> {
    let mut tris = Vec::new();
    let hw = 0.5 * width;
    let hh = 0.5 * height;
    let add_quad =
        |tris: &mut Vec<[[f64; 3]; 3]>, a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]| {
            push_tri(tris, a, b, c);
            push_tri(tris, a, c, d);
        };
    add_quad(
        &mut tris,
        [-hw, -hh, 0.0],
        [hw, -hh, 0.0],
        [hw, hh, 0.0],
        [-hw, hh, 0.0],
    );
    add_quad(
        &mut tris,
        [-hw, -hh, depth],
        [hw, -hh, depth],
        [hw, hh, depth],
        [-hw, hh, depth],
    );
    add_quad(
        &mut tris,
        [-hw, -hh, 0.0],
        [hw, -hh, 0.0],
        [hw, -hh, depth],
        [-hw, -hh, depth],
    );
    add_quad(
        &mut tris,
        [hw, -hh, 0.0],
        [hw, hh, 0.0],
        [hw, hh, depth],
        [hw, -hh, depth],
    );
    add_quad(
        &mut tris,
        [hw, hh, 0.0],
        [-hw, hh, 0.0],
        [-hw, hh, depth],
        [hw, hh, depth],
    );
    add_quad(
        &mut tris,
        [-hw, hh, 0.0],
        [-hw, -hh, 0.0],
        [-hw, -hh, depth],
        [-hw, hh, depth],
    );
    let segs = 36;
    let n_f = f64::from(u32::try_from(segs).unwrap());
    for &(hx, hy, d) in holes {
        let r = 0.5 * d;
        for i in 0..segs {
            let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
            let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
            let p00 = [hx + r * a0.cos(), hy + r * a0.sin(), 0.0];
            let p01 = [hx + r * a1.cos(), hy + r * a1.sin(), 0.0];
            let p10 = [hx + r * a0.cos(), hy + r * a0.sin(), depth];
            let p11 = [hx + r * a1.cos(), hy + r * a1.sin(), depth];
            push_tri(&mut tris, p00, p01, p11);
            push_tri(&mut tris, p00, p11, p10);
        }
    }
    tris
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "test STL writer packs f64 test vertices to f32 little-endian bytes"
)]
fn to_binary_stl(tris: &[[[f64; 3]; 3]]) -> Vec<u8> {
    let mut out = vec![0_u8; 80];
    let count = u32::try_from(tris.len()).unwrap();
    out.extend_from_slice(&count.to_le_bytes());
    for tri in tris {
        for _ in 0..3 {
            out.extend_from_slice(&0.0_f32.to_le_bytes());
        }
        for p in tri {
            for &coord in p {
                out.extend_from_slice(&(coord as f32).to_le_bytes());
            }
        }
        out.extend_from_slice(&0_u16.to_le_bytes());
    }
    out
}

fn to_ascii_stl(name: &str, tris: &[[[f64; 3]; 3]]) -> Vec<u8> {
    let mut out = format!("solid {name}\n");
    for tri in tris {
        let _w = writeln!(out, "  facet normal 0 0 1");
        let _w = writeln!(out, "    outer loop");
        for p in tri {
            let _w = writeln!(out, "      vertex {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
        }
        let _w = writeln!(out, "    endloop");
        let _w = writeln!(out, "  endfacet");
    }
    let _w = writeln!(out, "endsolid {name}");
    out.into_bytes()
}

fn assert_arcl_builds(arcl: &str) {
    let src = arc_syntax::Source::new("scanned.arcl", arcl);
    let (_file, errs) = arc_syntax::parse(&src);
    assert!(errs.is_empty(), "arcl failed to parse:\n{arcl}\n{errs:?}");
    let reader = |path: &str| (path == "scanned.arcl").then(|| arcl.to_owned());
    let lib = Library::load("scanned.arcl", &reader);
    assert!(lib.is_ok(), "library load failed:\n{arcl}\n{lib:?}");
    let built = design(&lib.unwrap(), None);
    assert!(
        built.is_ok(),
        "design evaluation failed:\n{arcl}\n{built:?}"
    );
}

#[test]
fn binary_stl_stepped_shaft_with_through_bore_lifts_and_builds() {
    let tris = build_stepped_shaft_tris(
        ScanAxis::X,
        &[(30.0, 25.0), (50.0, 40.0), (36.0, 20.0)],
        Some(14.0),
    );
    let bytes = to_binary_stl(&tris);
    let res = lift_stl_bytes(&bytes, Some("drive_shaft")).unwrap();
    assert_eq!(res.kind, ScanKind::Turned);
    assert_eq!(res.axis, ScanAxis::X);
    assert_eq!(res.triangle_count, tris.len());
    assert_eq!(res.feature_count, 3);
    assert!(res.rms_error_mm < 0.25, "rms={}", res.rms_error_mm);
    assert!(res.max_error_mm < 0.5, "max={}", res.max_error_mm);
    let expected = [(30.0, 25.0), (50.0, 40.0), (36.0, 20.0)];
    for (feat, (ed, el)) in res.features.iter().zip(expected) {
        let ScanFeature::TurnedStep {
            diameter_mm,
            length_mm,
            bore_diameter_mm,
            ..
        } = feat
        else {
            panic!("expected TurnedStep, got {feat:?}");
        };
        assert!(
            (diameter_mm - ed).abs() < 0.5,
            "got d={diameter_mm}, expected {ed}"
        );
        assert!(
            (length_mm - el).abs() < 0.5,
            "got l={length_mm}, expected {el}"
        );
        let bore = bore_diameter_mm.unwrap();
        assert!((bore - 14.0).abs() < 0.5, "got bore={bore}");
    }
    assert!(res.arcl.contains("in bore_d ="), "{}", res.arcl);
    assert!(
        res.arcl.contains("cad = { turn = -90 deg }"),
        "{}",
        res.arcl
    );
    assert_arcl_builds(&res.arcl);
}

#[test]
fn ascii_stl_flange_along_y_axis_lifts_and_builds() {
    let tris = build_stepped_shaft_tris(ScanAxis::Y, &[(80.0, 12.0), (42.0, 28.0)], None);
    let bytes = to_ascii_stl("flange_collar", &tris);
    let res = lift_stl_bytes(&bytes, Some("flange-collar")).unwrap();
    assert_eq!(res.kind, ScanKind::Turned);
    assert_eq!(res.axis, ScanAxis::Y);
    assert_eq!(res.feature_count, 2);
    assert!(res.rms_error_mm < 0.25, "rms={}", res.rms_error_mm);
    assert!(res.arcl.contains("part flange_collar"), "{}", res.arcl);
    assert_arcl_builds(&res.arcl);
}

#[test]
fn binary_stl_prismatic_plate_with_through_holes_lifts_and_builds() {
    let tris = build_prismatic_with_holes_tris(
        120.0,
        80.0,
        15.0,
        &[(-35.0, -20.0, 12.0), (35.0, 20.0, 12.0)],
    );
    let bytes = to_binary_stl(&tris);
    let res = lift_stl_bytes(&bytes, Some("mount_plate")).unwrap();
    assert_eq!(res.kind, ScanKind::Prismatic);
    assert_eq!(res.axis, ScanAxis::Z);
    assert_eq!(res.feature_count, 3);
    assert!(res.rms_error_mm < 0.25, "rms={}", res.rms_error_mm);
    let ScanFeature::PrismaticBlock {
        width_mm,
        height_mm,
        depth_mm,
    } = res.features[0]
    else {
        panic!("expected PrismaticBlock");
    };
    assert!((width_mm - 120.0).abs() < 0.2);
    assert!((height_mm - 80.0).abs() < 0.2);
    assert!((depth_mm - 15.0).abs() < 0.2);
    let holes: Vec<_> = res
        .features
        .iter()
        .filter_map(|f| match f {
            ScanFeature::ThroughHole {
                x_mm,
                y_mm,
                diameter_mm,
                ..
            } => Some((*x_mm, *y_mm, *diameter_mm)),
            _ => None,
        })
        .collect();
    assert_eq!(holes.len(), 2, "{holes:?}");
    assert!((holes[0].0 - (-35.0)).abs() < 0.5 && (holes[0].1 - (-20.0)).abs() < 0.5);
    assert!((holes[0].2 - 12.0).abs() < 0.5);
    assert!((holes[1].0 - 35.0).abs() < 0.5 && (holes[1].1 - 20.0).abs() < 0.5);
    assert!(res.arcl.contains("use std/hole"), "{}", res.arcl);
    assert!(res.arcl.contains("body = extrude"), "{}", res.arcl);
    assert_arcl_builds(&res.arcl);
}

#[test]
fn ascii_stl_plain_block_and_file_io_and_json_roundtrip() {
    let tris = build_prismatic_with_holes_tris(60.0, 40.0, 20.0, &[]);
    let bytes = to_ascii_stl("spacer_block", &tris);
    let dir = std::env::temp_dir().join(format!("arc_scan_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("spacer_block.stl");
    std::fs::write(&path, &bytes).unwrap();
    let res = lift_stl_file(&path).unwrap();
    assert_eq!(res.kind, ScanKind::Prismatic);
    assert_eq!(res.feature_count, 1);
    assert!(res.summary().contains("prismatic"));
    assert_arcl_builds(&res.arcl);
    let encoded = serde_json::to_string(&res).unwrap();
    let decoded: super::ScanResult = serde_json::from_str(&encoded).unwrap();
    assert_eq!(res, decoded);
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn malformed_stl_returns_typed_errors_without_panicking() {
    assert_eq!(lift_stl_bytes(&[], None).unwrap_err(), ScanError::Empty);
    assert!(matches!(
        lift_stl_bytes(&[0_u8; 40], None),
        Err(ScanError::InvalidFormat(_))
    ));
    let mut bad_count = vec![0_u8; 84];
    bad_count[80..84].copy_from_slice(&5_u32.to_le_bytes());
    assert!(matches!(
        lift_stl_bytes(&bad_count, None),
        Err(ScanError::InvalidFormat(_))
    ));
    let nan_ascii = b"solid bad\nfacet normal 0 0 1\nouter loop\nvertex NaN 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid bad\n";
    assert!(lift_stl_bytes(nan_ascii, None).is_err());
}
