use std::f64::consts::{PI, TAU};

use super::{
    IcpOpts, RigidTransform, ScanAxis, ScanError, ScanKind, SymmetryKind, Triangle, lift_stl_bytes,
    merge_registered_scans, reconstruct_symmetric_mesh, register_scans,
};

fn make_tri(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Triangle {
    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let nx = e1[1] * e2[2] - e1[2] * e2[1];
    let ny = e1[2] * e2[0] - e1[0] * e2[2];
    let nz = e1[0] * e2[1] - e1[1] * e2[0];
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    let normal = if len > 1e-12 {
        [nx / len, ny / len, nz / len]
    } else {
        [0.0, 0.0, 1.0]
    };
    Triangle {
        normal,
        v: [a, b, c],
    }
}

fn add_box(tris: &mut Vec<Triangle>, cx: f64, cy: f64, cz: f64, hx: f64, hy: f64, hz: f64) {
    let x0 = cx - hx;
    let x1 = cx + hx;
    let y0 = cy - hy;
    let y1 = cy + hy;
    let z0 = cz - hz;
    let z1 = cz + hz;
    let mut quad = |a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]| {
        tris.push(make_tri(a, b, c));
        tris.push(make_tri(a, c, d));
    };
    quad([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]);
    quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]);
    quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]);
    quad([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]);
    quad([x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]);
    quad([x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]);
}

fn add_cylinder_z(
    tris: &mut Vec<Triangle>,
    cx: f64,
    cy: f64,
    z0: f64,
    z1: f64,
    r: f64,
    segs: usize,
) {
    let n_f = f64::from(u32::try_from(segs).unwrap());
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
        let p00 = [cx + r * a0.cos(), cy + r * a0.sin(), z0];
        let p01 = [cx + r * a1.cos(), cy + r * a1.sin(), z0];
        let p10 = [cx + r * a0.cos(), cy + r * a0.sin(), z1];
        let p11 = [cx + r * a1.cos(), cy + r * a1.sin(), z1];
        tris.push(make_tri(p00, p01, p11));
        tris.push(make_tri(p00, p11, p10));
        tris.push(make_tri([cx, cy, z0], p01, p00));
        tris.push(make_tri([cx, cy, z1], p10, p11));
    }
}

fn axis_angle_transform(axis: [f64; 3], angle: f64, translation: [f64; 3]) -> RigidTransform {
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let [ux, uy, uz] = [axis[0] / len, axis[1] / len, axis[2] / len];
    let c = angle.cos();
    let s = angle.sin();
    let mc = 1.0 - c;
    let rotation = [
        [
            c + ux * ux * mc,
            ux * uy * mc - uz * s,
            ux * uz * mc + uy * s,
        ],
        [
            uy * ux * mc + uz * s,
            c + uy * uy * mc,
            uy * uz * mc - ux * s,
        ],
        [
            uz * ux * mc - uy * s,
            uz * uy * mc + ux * s,
            c + uz * uz * mc,
        ],
    ];
    RigidTransform {
        rotation,
        translation,
    }
}

fn build_asymmetric_l_body() -> Vec<Triangle> {
    let mut tris = Vec::new();
    add_box(&mut tris, 0.0, 0.0, 5.0, 40.0, 15.0, 5.0);
    add_box(&mut tris, -28.0, 26.0, 5.0, 12.0, 14.0, 5.0);
    add_box(&mut tris, 22.0, 8.0, 16.0, 8.0, 6.0, 6.0);
    add_cylinder_z(&mut tris, -28.0, 26.0, 10.0, 22.0, 7.0, 16);
    tris
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PartState {
    Intact,
    Damaged,
}

fn build_four_lobe_body(state: PartState) -> Vec<Triangle> {
    let mut tris = Vec::new();
    add_cylinder_z(&mut tris, 0.0, 0.0, 0.0, 16.0, 22.0, 24);
    let lobes = [
        (30.0, 0.0, 0_usize),
        (0.0, 30.0, 1),
        (-30.0, 0.0, 2),
        (0.0, -30.0, 3),
    ];
    for (lx, ly, idx) in lobes {
        if state == PartState::Damaged && idx == 0 {
            continue;
        }
        add_box(&mut tris, lx, ly, 8.0, 10.0, 10.0, 8.0);
    }
    tris
}

fn build_chipped_mirror_plate(state: PartState) -> Vec<Triangle> {
    let mut tris = Vec::new();
    add_box(&mut tris, 0.0, 0.0, 6.0, 30.0, 20.0, 6.0);
    add_box(&mut tris, 0.0, 12.0, 14.0, 16.0, 4.0, 2.0);
    add_box(&mut tris, 0.0, -12.0, 14.0, 16.0, 4.0, 2.0);
    add_box(&mut tris, -38.0, 0.0, 6.0, 8.0, 12.0, 6.0);
    if state == PartState::Intact {
        add_box(&mut tris, 38.0, 0.0, 6.0, 8.0, 12.0, 6.0);
    }
    tris
}

fn to_binary_stl_from_tris(tris: &[Triangle]) -> Vec<u8> {
    let mut out = vec![0_u8; 80];
    let count = u32::try_from(tris.len()).unwrap();
    out.extend_from_slice(&count.to_le_bytes());
    for tri in tris {
        for &n in &tri.normal {
            let bits = (format!("{n:.6}").parse::<f32>().unwrap_or(0.0)).to_le_bytes();
            out.extend_from_slice(&bits);
        }
        for p in &tri.v {
            for &coord in p {
                let bits = (format!("{coord:.6}").parse::<f32>().unwrap_or(0.0)).to_le_bytes();
                out.extend_from_slice(&bits);
            }
        }
        out.extend_from_slice(&0_u16.to_le_bytes());
    }
    out
}

#[test]
fn icp_recovers_rigid_transform_under_0_1mm_rms() {
    let target = build_asymmetric_l_body();
    let forward = axis_angle_transform([0.2, -0.3, 1.0], 22.0 * PI / 180.0, [14.5, -9.2, 6.8]);
    let source: Vec<Triangle> = target.iter().map(|&t| forward.apply_triangle(t)).collect();
    let opts = IcpOpts {
        max_iters: 80,
        tol_mm: 1e-5,
        max_correspondence_mm: 200.0,
        sample_limit: 512,
    };
    let report = register_scans(&target, &source, &opts).unwrap();
    assert!(report.converged, "expected convergence, got {report:?}");
    assert!(report.rms_error_mm < 0.1, "rms={}", report.rms_error_mm);
    assert!(report.inlier_ratio > 0.99, "inlier={}", report.inlier_ratio);
    let max_vertex_err = target
        .iter()
        .zip(&source)
        .flat_map(|(t, s)| {
            let recovered = report.transform.apply_triangle(*s);
            (0..3).map(move |k| {
                let a = t.v[k];
                let b = recovered.v[k];
                ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
            })
        })
        .fold(0.0_f64, f64::max);
    assert!(max_vertex_err < 0.1, "max_vertex_err={max_vertex_err}");
}

#[test]
fn icp_merges_multiple_rotated_scans_and_deduplicates() {
    let scan0 = build_asymmetric_l_body();
    let tf1 = axis_angle_transform([0.0, 0.0, 1.0], 15.0 * PI / 180.0, [8.0, -5.0, 3.0]);
    let tf2 = axis_angle_transform([1.0, 0.5, 0.0], -12.0 * PI / 180.0, [-6.0, 11.0, -4.0]);
    let scan1: Vec<Triangle> = scan0.iter().map(|&t| tf1.apply_triangle(t)).collect();
    let scan2: Vec<Triangle> = scan0.iter().map(|&t| tf2.apply_triangle(t)).collect();
    let opts = IcpOpts::default();
    let (merged, reports) = merge_registered_scans(&[scan0.clone(), scan1, scan2], &opts).unwrap();
    assert_eq!(reports.len(), 2);
    for (i, r) in reports.iter().enumerate() {
        assert!(r.rms_error_mm < 0.1, "report {i}: {r:?}");
        assert!(r.converged, "report {i}: {r:?}");
    }
    assert_eq!(
        merged.len(),
        scan0.len(),
        "expected exact dedup of aligned facets"
    );
}

#[test]
fn icp_rejects_empty_inputs() {
    let opts = IcpOpts::default();
    let valid = build_asymmetric_l_body();
    assert_eq!(
        register_scans(&[], &valid, &opts).unwrap_err(),
        ScanError::EmptyMesh
    );
    assert_eq!(
        register_scans(&valid, &[], &opts).unwrap_err(),
        ScanError::EmptyMesh
    );
    assert_eq!(
        merge_registered_scans(&[], &opts).unwrap_err(),
        ScanError::EmptyMesh
    );
}

#[test]
fn symmetry_repairs_missing_lobe_on_four_fold_body() {
    let intact = build_four_lobe_body(PartState::Intact);
    let damaged = build_four_lobe_body(PartState::Damaged);
    let (repaired, report) = reconstruct_symmetric_mesh(&damaged, 0.5);
    assert!(
        report.detected.contains(&SymmetryKind::Rotational {
            axis: ScanAxis::Z,
            order: 4
        }),
        "detected={:?}",
        report.detected
    );
    assert!(
        report.symmetry_score >= 0.65,
        "score={}",
        report.symmetry_score
    );
    assert!(
        report.repaired_triangles >= 12,
        "repaired={}",
        report.repaired_triangles
    );
    assert!(!report.damage_zones.is_empty(), "expected damage zone");
    let zone = report.damage_zones[0];
    assert!(
        zone.centroid[0] > 15.0,
        "damage centroid={:?}",
        zone.centroid
    );
    assert!(zone.max_gap_mm > 5.0, "max_gap={}", zone.max_gap_mm);
    assert_eq!(
        repaired.len(),
        intact.len(),
        "repaired={} intact={}",
        repaired.len(),
        intact.len()
    );
    let (second_pass, second_report) = reconstruct_symmetric_mesh(&repaired, 0.5);
    assert_eq!(
        second_report.repaired_triangles, 0,
        "second={second_report:?}"
    );
    assert_eq!(second_pass.len(), repaired.len());
}

#[test]
fn symmetry_repairs_mirror_plate_and_lifts_to_arcl() {
    let damaged = build_chipped_mirror_plate(PartState::Damaged);
    let intact = build_chipped_mirror_plate(PartState::Intact);
    let (repaired, report) = reconstruct_symmetric_mesh(&damaged, 0.5);
    assert!(
        report.detected.contains(&SymmetryKind::MirrorX),
        "detected={:?}",
        report.detected
    );
    assert!(
        report.repaired_triangles >= 10,
        "repaired={}",
        report.repaired_triangles
    );
    assert!(!report.damage_zones.is_empty());
    assert!(report.damage_zones[0].centroid[0] > 20.0);
    assert_eq!(repaired.len(), intact.len());
    let stl_bytes = to_binary_stl_from_tris(&repaired);
    let lifted = lift_stl_bytes(&stl_bytes, Some("repaired_plate")).unwrap();
    assert_eq!(lifted.kind, ScanKind::Prismatic);
    assert!(
        lifted.arcl.contains("part repaired_plate"),
        "{}",
        lifted.arcl
    );
    let max_x = repaired
        .iter()
        .flat_map(|t| t.v.iter().map(|p| p[0]))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((max_x - 46.0).abs() < 0.2, "max_x={max_x}");
}
