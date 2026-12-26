use std::f64::consts::TAU;

use super::{
    DatumFrame, LoftLiftReport, ScanMesh, Triangle, extract_datum_frame, lift_freeform_loft,
};

fn assert_arcl_parses(arcl: &str) {
    let src = arc_syntax::Source::new("lifted.arcl", arcl);
    let (_file, errs) = arc_syntax::parse(&src);
    assert!(errs.is_empty(), "arcl failed to parse:\n{arcl}\n{errs:?}");
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn tri_with_normal(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Triangle {
    let cr = cross3(sub3(b, a), sub3(c, a));
    let len = dot3(cr, cr).sqrt();
    let normal = if len > 1e-12 {
        [cr[0] / len, cr[1] / len, cr[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    };
    Triangle {
        normal,
        v: [a, b, c],
    }
}

fn build_curved_tapered_duct(length: f64, slices: usize, segs: usize) -> ScanMesh {
    let mut tris = Vec::new();
    let mut rings: Vec<Vec<[f64; 3]>> = Vec::with_capacity(slices + 1);
    let sf = f64::from(u32::try_from(slices).unwrap());
    let nf = f64::from(u32::try_from(segs).unwrap());
    for i in 0..=slices {
        let t = f64::from(u32::try_from(i).unwrap()) / sf;
        let z = t * length;
        let cx = 14.0 * (std::f64::consts::PI * t).sin();
        let cy = 6.0 * (t - 0.5);
        let rx = 20.0 * (1.0 - 0.45 * t);
        let ry = 13.0 * (1.0 - 0.35 * t);
        let mut ring = Vec::with_capacity(segs);
        for j in 0..segs {
            let ang = TAU * f64::from(u32::try_from(j).unwrap()) / nf;
            ring.push([cx + rx * ang.cos(), cy + ry * ang.sin(), z]);
        }
        rings.push(ring);
    }
    for i in 0..slices {
        let r0 = &rings[i];
        let r1 = &rings[i + 1];
        for j in 0..segs {
            let jn = (j + 1) % segs;
            tris.push(tri_with_normal(r0[j], r0[jn], r1[jn]));
            tris.push(tri_with_normal(r0[j], r1[jn], r1[j]));
        }
    }
    let start_center = [0.0, -3.0, 0.0];
    let end_center = [0.0, 3.0, length];
    let first_ring = &rings[0];
    let last_ring = &rings[slices];
    for j in 0..segs {
        let jn = (j + 1) % segs;
        tris.push(tri_with_normal(start_center, first_ring[jn], first_ring[j]));
        tris.push(tri_with_normal(end_center, last_ring[j], last_ring[jn]));
    }
    ScanMesh::new(tris)
}

fn add_quad(tris: &mut Vec<Triangle>, a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) {
    tris.push(tri_with_normal(a, b, c));
    tris.push(tri_with_normal(a, c, d));
}

fn build_prismatic_block(sx: f64, sy: f64, sz: f64, offset: [f64; 3]) -> ScanMesh {
    let [ox, oy, oz] = offset;
    let (x0, x1) = (ox, ox + sx);
    let (y0, y1) = (oy, oy + sy);
    let (z0, z1) = (oz, oz + sz);
    let mut tris = Vec::with_capacity(12);
    add_quad(
        &mut tris,
        [x0, y0, z0],
        [x0, y1, z0],
        [x1, y1, z0],
        [x1, y0, z0],
    );
    add_quad(
        &mut tris,
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
    );
    add_quad(
        &mut tris,
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y0, z1],
        [x0, y0, z1],
    );
    add_quad(
        &mut tris,
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y1, z1],
        [x1, y1, z1],
    );
    add_quad(
        &mut tris,
        [x0, y1, z0],
        [x0, y0, z0],
        [x0, y0, z1],
        [x0, y1, z1],
    );
    add_quad(
        &mut tris,
        [x1, y0, z0],
        [x1, y1, z0],
        [x1, y1, z1],
        [x1, y0, z1],
    );
    ScanMesh::new(tris)
}

fn apply_4x4(m: &[[f64; 4]; 4], p: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
    ]
}

fn rotate_mesh(mesh: &ScanMesh, angle_z: f64, angle_x: f64) -> ScanMesh {
    let (sz, cz) = angle_z.sin_cos();
    let (sx, cx) = angle_x.sin_cos();
    let rot = |p: [f64; 3]| -> [f64; 3] {
        let p1 = [cz * p[0] - sz * p[1], sz * p[0] + cz * p[1], p[2]];
        [p1[0], cx * p1[1] - sx * p1[2], sx * p1[1] + cx * p1[2]]
    };
    let tris = mesh
        .triangles
        .iter()
        .map(|t| tri_with_normal(rot(t.v[0]), rot(t.v[1]), rot(t.v[2])))
        .collect();
    ScanMesh::new(tris)
}

#[test]
fn freeform_loft_lifts_curved_tapered_duct_and_emits_valid_arcl() {
    let duct = build_curved_tapered_duct(120.0, 24, 32);
    let report = lift_freeform_loft(&duct, 8, 0.25);
    assert_eq!(report.axis, 2);
    assert_eq!(report.stations.len(), 8);

    let first = &report.stations[0];
    let last = &report.stations[report.stations.len() - 1];
    assert!(
        first.area_mm2 > last.area_mm2 * 1.8,
        "expected taper: first={} last={}",
        first.area_mm2,
        last.area_mm2
    );
    assert!(first.perimeter_mm > last.perimeter_mm);
    assert!(first.polygon.len() >= 6 && first.polygon.len() < 32);
    assert!(report.rms_error_mm <= report.max_error_mm + 1e-6);
    assert!(
        report.max_error_mm <= 0.35,
        "max err={}",
        report.max_error_mm
    );

    let mid = &report.stations[report.stations.len() / 2];
    assert!(
        (mid.centroid_2d[0] - first.centroid_2d[0]).abs() > 8.0,
        "expected curve offset: first={:?} mid={:?}",
        first.centroid_2d,
        mid.centroid_2d
    );

    assert!(report.arcl.contains("part freeform_loft"));
    assert!(report.arcl.contains("seg1 = loft"));
    assert!(report.arcl.contains("seg7 = loft"));
    assert!(report.arcl.contains("outline_end"));
    assert_arcl_parses(&report.arcl);

    let clamped_low = lift_freeform_loft(&duct, 1, 0.5);
    assert_eq!(clamped_low.stations.len(), 4);
    let clamped_high = lift_freeform_loft(&duct, 99, 0.5);
    assert_eq!(clamped_high.stations.len(), 32);

    let json = serde_json::to_string(&report).unwrap();
    let decoded: LoftLiftReport = serde_json::from_str(&json).unwrap();
    assert_eq!(report, decoded);

    let empty = lift_freeform_loft(&ScanMesh::default(), 6, 0.2);
    assert!(empty.stations.is_empty());
    assert_arcl_parses(&empty.arcl);
}

#[test]
fn datum_frame_extracts_orthogonal_321_planes_from_prismatic_block() {
    let raw_block = build_prismatic_block(100.0, 60.0, 20.0, [15.0, -10.0, 5.0]);
    let rotated = rotate_mesh(&raw_block, 0.55, 0.32);
    let frame = extract_datum_frame(&rotated);

    assert_eq!(frame.primary_a.label, 'A');
    assert_eq!(frame.secondary_b.label, 'B');
    assert_eq!(frame.tertiary_c.label, 'C');

    assert!((frame.primary_a.area_mm2 - 6000.0).abs() < 1.0);
    assert!((frame.secondary_b.area_mm2 - 2000.0).abs() < 1.0);
    assert!((frame.tertiary_c.area_mm2 - 1200.0).abs() < 1.0);

    assert!(frame.primary_a.flatness_mm < 1e-3);
    assert!(frame.secondary_b.flatness_mm < 1e-3);
    assert!(frame.tertiary_c.flatness_mm < 1e-3);

    let na = frame.primary_a.normal;
    let nb = frame.secondary_b.normal;
    let nc = frame.tertiary_c.normal;
    assert!(dot3(na, nb).abs() < 1e-9);
    assert!(dot3(nb, nc).abs() < 1e-9);
    assert!(dot3(na, nc).abs() < 1e-9);
    let det = dot3(nc, cross3(nb, na));
    assert!((det - 1.0).abs() < 1e-9, "det={det}");

    let p_a = apply_4x4(&frame.transform_4x4, frame.primary_a.origin);
    let p_b = apply_4x4(&frame.transform_4x4, frame.secondary_b.origin);
    let p_c = apply_4x4(&frame.transform_4x4, frame.tertiary_c.origin);
    assert!(p_a[2].abs() < 0.05, "p_a={p_a:?}");
    assert!(p_b[1].abs() < 0.05, "p_b={p_b:?}");
    assert!(p_c[0].abs() < 0.05, "p_c={p_c:?}");

    assert!(frame.pmi_arcl.contains("pmi = {"));
    assert!(frame.pmi_arcl.contains("datum = \"A\""));
    assert!(frame.pmi_arcl.contains("datum = \"B\""));
    assert!(frame.pmi_arcl.contains("datum = \"C\""));
    assert!(frame.pmi_arcl.contains("flatness"));
    assert!(frame.pmi_arcl.contains("perpendicularity"));
    assert_arcl_parses(&frame.pmi_arcl);
}

#[test]
fn datum_frame_roundtrips_json_and_handles_empty_mesh() {
    let raw_block = build_prismatic_block(80.0, 40.0, 20.0, [0.0, 0.0, 0.0]);
    let frame = extract_datum_frame(&raw_block);
    let json = serde_json::to_string(&frame).unwrap();
    let decoded: DatumFrame = serde_json::from_str(&json).unwrap();
    assert_eq!(frame.primary_a.label, decoded.primary_a.label);
    assert_eq!(frame.secondary_b.label, decoded.secondary_b.label);
    assert_eq!(frame.tertiary_c.label, decoded.tertiary_c.label);
    assert!((frame.primary_a.area_mm2 - decoded.primary_a.area_mm2).abs() < 1e-9);
    assert!((frame.primary_a.normal[2] - decoded.primary_a.normal[2]).abs() < 1e-12);
    assert_eq!(frame.pmi_arcl, decoded.pmi_arcl);

    let empty_frame = extract_datum_frame(&ScanMesh::default());
    assert_eq!(empty_frame.transform_4x4[0][0], 1.0);
    assert_arcl_parses(&empty_frame.pmi_arcl);
}
