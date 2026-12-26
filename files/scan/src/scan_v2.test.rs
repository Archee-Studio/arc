use std::f64::consts::TAU;
use std::fmt::Write as _;

use arc_design::{Library, design};

use super::{
    CaliperSpec, ChamferEnd, PatternSpec, ScanAxis, ScanCloud, ScanFormat, ScanKind, ScanOpts,
    Triangle, check_mesh_health, compute_deviation, lift_scan_bytes, parse_scan_bytes, probe_holes,
    probe_planes, probe_ray, probe_slice, split_shells,
};

fn build_box_tris(cx: f64, cy: f64, cz: f64, wx: f64, wy: f64, wz: f64) -> Vec<Triangle> {
    let x0 = cx - 0.5 * wx;
    let x1 = cx + 0.5 * wx;
    let y0 = cy - 0.5 * wy;
    let y1 = cy + 0.5 * wy;
    let z0 = cz - 0.5 * wz;
    let z1 = cz + 0.5 * wz;
    let quads: [([[f64; 3]; 4], [f64; 3]); 6] = [
        (
            [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
            [0.0, 0.0, -1.0],
        ),
        (
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [0.0, 0.0, 1.0],
        ),
        (
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [0.0, -1.0, 0.0],
        ),
        (
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            [1.0, 0.0, 0.0],
        ),
        (
            [[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]],
            [0.0, 1.0, 0.0],
        ),
        (
            [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
            [-1.0, 0.0, 0.0],
        ),
    ];
    let mut tris = Vec::with_capacity(12);
    for (q, n) in quads {
        tris.push(Triangle {
            normal: n,
            v: [q[0], q[1], q[2]],
        });
        tris.push(Triangle {
            normal: n,
            v: [q[0], q[2], q[3]],
        });
    }
    tris
}

fn build_chamfered_cylinder_tris(
    d: f64,
    len: f64,
    chamfer: f64,
    bore_d: Option<f64>,
) -> Vec<Triangle> {
    let segs = 48_usize;
    let n_f = f64::from(u32::try_from(segs).unwrap());
    let r = 0.5 * d;
    let r_c = r - chamfer;
    let r_in = bore_d.map_or(0.0, |b| 0.5 * b);
    let mut tris = Vec::new();
    let mut push = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let nx = e1[1] * e2[2] - e1[2] * e2[1];
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        let nz = e1[0] * e2[1] - e1[1] * e2[0];
        let l = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-12);
        tris.push(Triangle {
            normal: [nx / l, ny / l, nz / l],
            v: [a, b, c],
        });
    };
    let profile = if chamfer > 0.0 {
        vec![(0.0, r_c), (chamfer, r), (len - chamfer, r), (len, r_c)]
    } else {
        vec![(0.0, r), (len, r)]
    };
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
        for w in profile.windows(2) {
            let (z0, r0) = w[0];
            let (z1, r1) = w[1];
            let p00 = [z0, r0 * a0.cos(), r0 * a0.sin()];
            let p01 = [z0, r0 * a1.cos(), r0 * a1.sin()];
            let p10 = [z1, r1 * a0.cos(), r1 * a0.sin()];
            let p11 = [z1, r1 * a1.cos(), r1 * a1.sin()];
            push(p00, p01, p11);
            push(p00, p11, p10);
        }
        if r_in > 0.0 {
            let i00 = [0.0, r_in * a0.cos(), r_in * a0.sin()];
            let i01 = [0.0, r_in * a1.cos(), r_in * a1.sin()];
            let i10 = [len, r_in * a0.cos(), r_in * a0.sin()];
            let i11 = [len, r_in * a1.cos(), r_in * a1.sin()];
            push(i00, i11, i01);
            push(i00, i10, i11);
        }
        let end_r = profile[0].1;
        let e0 = [0.0, end_r * a0.cos(), end_r * a0.sin()];
        let e1 = [0.0, end_r * a1.cos(), end_r * a1.sin()];
        let f0 = [len, end_r * a0.cos(), end_r * a0.sin()];
        let f1 = [len, end_r * a1.cos(), end_r * a1.sin()];
        if r_in > 0.0 {
            let i0 = [0.0, r_in * a0.cos(), r_in * a0.sin()];
            let i1 = [0.0, r_in * a1.cos(), r_in * a1.sin()];
            let j0 = [len, r_in * a0.cos(), r_in * a0.sin()];
            let j1 = [len, r_in * a1.cos(), r_in * a1.sin()];
            push(i0, e1, e0);
            push(i0, i1, e1);
            push(j0, f0, f1);
            push(j0, f1, j1);
        } else {
            push([0.0, 0.0, 0.0], e1, e0);
            push([len, 0.0, 0.0], f0, f1);
        }
    }
    tris
}

type TestHoleSpec = (f64, f64, f64, Option<(f64, f64)>);

fn build_plate_with_holes_and_cbore(
    w: f64,
    h: f64,
    depth: f64,
    holes: &[TestHoleSpec],
) -> Vec<Triangle> {
    let mut tris = build_box_tris(0.0, 0.0, 0.5 * depth, w, h, depth);
    let segs = 36_usize;
    let n_f = f64::from(u32::try_from(segs).unwrap());
    for &(hx, hy, d, cbore) in holes {
        let r = 0.5 * d;
        for i in 0..segs {
            let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
            let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
            let p00 = [hx + r * a0.cos(), hy + r * a0.sin(), 0.0];
            let p01 = [hx + r * a1.cos(), hy + r * a1.sin(), 0.0];
            let p10 = [hx + r * a0.cos(), hy + r * a0.sin(), depth];
            let p11 = [hx + r * a1.cos(), hy + r * a1.sin(), depth];
            tris.push(Triangle {
                normal: [0.0, 0.0, 0.0],
                v: [p00, p01, p11],
            });
            tris.push(Triangle {
                normal: [0.0, 0.0, 0.0],
                v: [p00, p11, p10],
            });
            if let Some((head_d, head_depth)) = cbore {
                let rh = 0.5 * head_d;
                let z0 = depth - head_depth;
                let q00 = [hx + rh * a0.cos(), hy + rh * a0.sin(), z0];
                let q01 = [hx + rh * a1.cos(), hy + rh * a1.sin(), z0];
                let q10 = [hx + rh * a0.cos(), hy + rh * a0.sin(), depth];
                let q11 = [hx + rh * a1.cos(), hy + rh * a1.sin(), depth];
                tris.push(Triangle {
                    normal: [0.0, 0.0, 0.0],
                    v: [q00, q01, q11],
                });
                tris.push(Triangle {
                    normal: [0.0, 0.0, 0.0],
                    v: [q00, q11, q10],
                });
            }
        }
    }
    tris
}

fn to_obj_bytes(tris: &[Triangle]) -> Vec<u8> {
    let mut out = String::new();
    let mut idx = 1_usize;
    for t in tris {
        for p in t.v {
            let _w = writeln!(out, "v {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
        }
        let _w = writeln!(out, "f {} {} {}", idx, idx + 1, idx + 2);
        idx += 3;
    }
    out.into_bytes()
}

fn to_ply_ascii_bytes(tris: &[Triangle]) -> Vec<u8> {
    let mut out = String::new();
    let vc = tris.len() * 3;
    let _w = writeln!(out, "ply");
    let _w = writeln!(out, "format ascii 1.0");
    let _w = writeln!(out, "element vertex {vc}");
    let _w = writeln!(out, "property float x");
    let _w = writeln!(out, "property float y");
    let _w = writeln!(out, "property float z");
    let _w = writeln!(out, "element face {}", tris.len());
    let _w = writeln!(out, "property list uchar int vertex_indices");
    let _w = writeln!(out, "end_header");
    for t in tris {
        for p in t.v {
            let _w = writeln!(out, "{:.6} {:.6} {:.6}", p[0], p[1], p[2]);
        }
    }
    for i in 0..tris.len() {
        let b = i * 3;
        let _w = writeln!(out, "3 {} {} {}", b, b + 1, b + 2);
    }
    out.into_bytes()
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "test PLY writer encodes f64 test vertices as binary f32"
)]
fn to_ply_binary_le_bytes(tris: &[Triangle]) -> Vec<u8> {
    let vc = tris.len() * 3;
    let header = format!(
        "ply\nformat binary_little_endian 1.0\nelement vertex {vc}\nproperty float x\nproperty float y\nproperty float z\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n",
        tris.len()
    );
    let mut out = header.into_bytes();
    for t in tris {
        for p in t.v {
            out.extend_from_slice(&(p[0] as f32).to_le_bytes());
            out.extend_from_slice(&(p[1] as f32).to_le_bytes());
            out.extend_from_slice(&(p[2] as f32).to_le_bytes());
        }
    }
    for i in 0..tris.len() {
        let b = i32::try_from(i * 3).unwrap();
        out.push(3_u8);
        out.extend_from_slice(&b.to_le_bytes());
        out.extend_from_slice(&(b + 1).to_le_bytes());
        out.extend_from_slice(&(b + 2).to_le_bytes());
    }
    out
}

fn rotate_tris_z_y(tris: &[Triangle], rz_deg: f64, ry_deg: f64) -> Vec<Triangle> {
    let (sz, cz) = rz_deg.to_radians().sin_cos();
    let (sy, cy) = ry_deg.to_radians().sin_cos();
    let rot = |p: [f64; 3]| -> [f64; 3] {
        let x1 = cz * p[0] - sz * p[1];
        let y1 = sz * p[0] + cz * p[1];
        let z1 = p[2];
        [cy * x1 + sy * z1, y1, -sy * x1 + cy * z1]
    };
    tris.iter()
        .map(|t| Triangle {
            normal: rot(t.normal),
            v: t.v.map(rot),
        })
        .collect()
}

fn assert_arcl_compiles(arcl: &str) {
    let src = arc_syntax::Source::new("v2.arcl", arcl);
    let (_file, errs) = arc_syntax::parse(&src);
    assert!(errs.is_empty(), "parse failed:\n{arcl}\n{errs:?}");
    let reader = |path: &str| (path == "v2.arcl").then(|| arcl.to_owned());
    let lib = Library::load("v2.arcl", &reader).expect("library load");
    let built = design(&lib, None);
    assert!(built.is_ok(), "design failed:\n{arcl}\n{built:?}");
}

#[test]
fn obj_quad_and_negative_indices_parse_and_lift() {
    let obj = b"# unit box with quads and negative indices\n\
v 0 0 0\nv 60 0 0\nv 60 40 0\nv 0 40 0\n\
v 0 0 20\nv 60 0 20\nv 60 40 20\nv 0 40 20\n\
f 1/1/1 2/2/1 3/3/1 4/4/1\n\
f -4 -3 -2 -1\n\
f 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";
    let cloud = parse_scan_bytes(obj, ScanFormat::Obj).unwrap();
    let ScanCloud::Mesh(tris) = cloud else {
        panic!("expected mesh");
    };
    assert_eq!(tris.len(), 12);
    let res = lift_scan_bytes(obj, ScanFormat::Obj, &ScanOpts::default()).unwrap();
    assert_eq!(res.format, ScanFormat::Obj);
    assert_eq!(res.kind, ScanKind::Prismatic);
    assert_arcl_compiles(&res.arcl);
}

#[test]
fn ply_ascii_binary_and_vertex_only_point_cloud() {
    let cyl = build_chamfered_cylinder_tris(40.0, 80.0, 0.0, Some(16.0));
    let ascii = to_ply_ascii_bytes(&cyl);
    let bin = to_ply_binary_le_bytes(&cyl);
    let r1 = lift_scan_bytes(&ascii, ScanFormat::Ply, &ScanOpts::default()).unwrap();
    let r2 = lift_scan_bytes(&bin, ScanFormat::Ply, &ScanOpts::default()).unwrap();
    assert_eq!(r1.kind, ScanKind::Turned);
    assert_eq!(r2.kind, ScanKind::Turned);
    assert_arcl_compiles(&r1.arcl);
    assert_arcl_compiles(&r2.arcl);

    let mut cloud_ply = String::from(
        "ply\nformat ascii 1.0\nelement vertex 720\nproperty float x\nproperty float y\nproperty float z\nend_header\n",
    );
    for k in 0..20_usize {
        let z = 4.0 * f64::from(u32::try_from(k).unwrap());
        for i in 0..36_usize {
            let a = TAU * f64::from(u32::try_from(i).unwrap()) / 36.0;
            let _w = writeln!(
                cloud_ply,
                "{:.4} {:.4} {:.4}",
                z,
                15.0 * a.cos(),
                15.0 * a.sin()
            );
        }
    }
    let parsed = parse_scan_bytes(cloud_ply.as_bytes(), ScanFormat::Ply).unwrap();
    assert!(matches!(parsed, ScanCloud::Points(ref pts) if pts.len() == 720));
    let r3 = lift_scan_bytes(cloud_ply.as_bytes(), ScanFormat::Ply, &ScanOpts::default()).unwrap();
    assert_eq!(r3.kind, ScanKind::Turned);
    assert_arcl_compiles(&r3.arcl);
}

#[test]
fn xyz_point_cloud_lifts_turned_cylinder() {
    let mut xyz = String::from("x,y,z,nx,ny,nz\n");
    for k in 0..25_usize {
        let z = 2.0 * f64::from(u32::try_from(k).unwrap());
        for i in 0..36_usize {
            let a = TAU * f64::from(u32::try_from(i).unwrap()) / 36.0;
            let _w = writeln!(
                xyz,
                "{:.4}, {:.4}, {:.4}, 0, {:.4}, {:.4}",
                z,
                20.0 * a.cos(),
                20.0 * a.sin(),
                a.cos(),
                a.sin()
            );
        }
    }
    let res = lift_scan_bytes(xyz.as_bytes(), ScanFormat::Xyz, &ScanOpts::default()).unwrap();
    assert_eq!(res.format, ScanFormat::Xyz);
    assert_eq!(res.kind, ScanKind::Turned);
    assert_eq!(res.axis, ScanAxis::X);
    assert_arcl_compiles(&res.arcl);
}

#[test]
fn tilted_pca_alignment_outlier_denoise_and_caliper_calibration() {
    let base = build_chamfered_cylinder_tris(40.0, 120.0, 0.0, None);
    let mut tilted = rotate_tris_z_y(&base, 28.0, 14.0);
    tilted.push(Triangle {
        normal: [0.0, 0.0, 1.0],
        v: [
            [800.0, 800.0, 800.0],
            [805.0, 800.0, 800.0],
            [800.0, 805.0, 800.0],
        ],
    });
    let obj = to_obj_bytes(&tilted);
    let opts = ScanOpts {
        part_name: Some("tilted_pin".to_owned()),
        auto_align: true,
        denoise: true,
        caliper_scale: Some(CaliperSpec {
            axis: None,
            measured_mm: 150.0,
        }),
        snap_tol_mm: 0.25,
    };
    let res = lift_scan_bytes(&obj, ScanFormat::Obj, &opts).unwrap();
    assert_eq!(res.kind, ScanKind::Turned);
    assert!(
        res.outliers_removed >= 1,
        "outliers={}",
        res.outliers_removed
    );
    let al = res.alignment.unwrap();
    assert!(al.applied);
    assert!(al.tilt_deg > 15.0, "tilt={}", al.tilt_deg);
    assert!(
        (res.scale_factor - 1.25).abs() < 0.05,
        "scale={}",
        res.scale_factor
    );
    let sz = res.bounds.size();
    let max_span = sz[0].max(sz[1]).max(sz[2]);
    assert!((max_span - 150.0).abs() < 0.2, "max_span={max_span}");
    assert_arcl_compiles(&res.arcl);
}

#[test]
fn design_intent_iso_snap_pcd_pattern_grid_counterbore_and_chamfer() {
    let mut pcd_holes = Vec::new();
    for i in 0..6_usize {
        let a = TAU * f64::from(u32::try_from(i).unwrap()) / 6.0;
        pcd_holes.push((30.0 * a.cos(), 30.0 * a.sin(), 6.58, None));
    }
    let pcd_tris = build_plate_with_holes_and_cbore(120.06, 100.04, 15.02, &pcd_holes);
    let pcd_obj = to_obj_bytes(&pcd_tris);
    let res = lift_scan_bytes(&pcd_obj, ScanFormat::Obj, &ScanOpts::default()).unwrap();
    assert_eq!(res.kind, ScanKind::Prismatic);
    assert!(
        res.snaps.iter().any(|s| (s.snapped_to - 6.6).abs() < 1e-4),
        "expected ISO 273 6.6mm snap, got {:?}",
        res.snaps
    );
    assert!(
        res.patterns.iter().any(|p| matches!(
            p,
            PatternSpec::Circular {
                count: 6,
                pcd_mm,
                hole_d_mm,
                ..
            } if (*pcd_mm - 60.0).abs() < 0.5 && (*hole_d_mm - 6.6).abs() < 0.1
        )),
        "expected 6-hole PCD 60, got {:?}",
        res.patterns
    );
    assert!(res.arcl.contains("count = 6"), "{}", res.arcl);
    assert_arcl_compiles(&res.arcl);

    let grid_holes = [
        (-25.0, -15.0, 9.02, None),
        (25.0, -15.0, 9.02, None),
        (-25.0, 15.0, 9.02, None),
        (25.0, 15.0, 9.02, None),
    ];
    let grid_tris = build_plate_with_holes_and_cbore(100.0, 70.0, 12.0, &grid_holes);
    let grid_res = lift_scan_bytes(
        &to_obj_bytes(&grid_tris),
        ScanFormat::Obj,
        &ScanOpts::default(),
    )
    .unwrap();
    assert!(
        grid_res.patterns.iter().any(|p| matches!(
            p,
            PatternSpec::Grid {
                nx: 2,
                ny: 2,
                dx_mm,
                dy_mm,
                ..
            } if (*dx_mm - 50.0).abs() < 0.5 && (*dy_mm - 30.0).abs() < 0.5
        )),
        "expected 2x2 grid, got {:?}",
        grid_res.patterns
    );
    assert_arcl_compiles(&grid_res.arcl);

    let cb_tris =
        build_plate_with_holes_and_cbore(80.0, 60.0, 20.0, &[(0.0, 0.0, 6.6, Some((11.0, 6.0)))]);
    let cb_res = lift_scan_bytes(
        &to_obj_bytes(&cb_tris),
        ScanFormat::Obj,
        &ScanOpts::default(),
    )
    .unwrap();
    assert_eq!(cb_res.counterbores.len(), 1, "{:?}", cb_res.counterbores);
    assert!((cb_res.counterbores[0].head_d_mm - 11.0).abs() < 0.5);
    assert!(cb_res.arcl.contains("counterbore"), "{}", cb_res.arcl);
    assert_arcl_compiles(&cb_res.arcl);

    let ch_tris = build_chamfered_cylinder_tris(40.0, 60.0, 2.0, None);
    let ch_res = lift_scan_bytes(
        &to_obj_bytes(&ch_tris),
        ScanFormat::Obj,
        &ScanOpts::default(),
    )
    .unwrap();
    assert!(
        ch_res.chamfers.iter().any(|c| c.end == ChamferEnd::Start),
        "{:?}",
        ch_res.chamfers
    );
    assert!(
        ch_res.chamfers.iter().any(|c| c.end == ChamferEnd::End),
        "{:?}",
        ch_res.chamfers
    );
    assert!(ch_res.arcl.contains("start_chamfer"), "{}", ch_res.arcl);
    assert_arcl_compiles(&ch_res.arcl);
}

#[test]
fn scan_ruler_slice_ray_planes_and_holes() {
    let cyl = build_chamfered_cylinder_tris(50.0, 60.0, 0.0, Some(20.0));
    let slice = probe_slice(&cyl, ScanAxis::X, 30.0);
    assert_eq!(slice.loop_count, 2);
    let outer = slice.outer_circle.unwrap();
    let inner = slice.inner_circle.unwrap();
    assert!((outer.diameter_mm - 50.0).abs() < 0.5, "{outer:?}");
    assert!((inner.diameter_mm - 20.0).abs() < 0.5, "{inner:?}");
    assert!(outer.circularity > 0.95);
    let expected_area = std::f64::consts::PI * (25.0 * 25.0 - 10.0 * 10.0);
    assert!(
        (slice.area_mm2 - expected_area).abs() < 40.0,
        "area={} expected={expected_area}",
        slice.area_mm2
    );

    let box_tris = build_box_tris(0.0, 0.0, 10.0, 80.0, 50.0, 20.0);
    let hits = probe_ray(&box_tris, [0.0, 0.0, -10.0], [0.0, 0.0, 1.0]);
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert!((hits[0].distance_mm - 10.0).abs() < 0.05);
    assert!((hits[1].distance_mm - 30.0).abs() < 0.05);

    let planes = probe_planes(&box_tris);
    assert_eq!(planes.len(), 6, "{planes:?}");
    assert!(
        planes[0]
            .dihedral_deg
            .iter()
            .any(|&(_, deg)| (deg - 90.0).abs() < 0.5),
        "{:?}",
        planes[0].dihedral_deg
    );

    let mut pcd_holes = Vec::new();
    for i in 0..4_usize {
        let a = TAU * f64::from(u32::try_from(i).unwrap()) / 4.0;
        pcd_holes.push((20.0 * a.cos(), 20.0 * a.sin(), 8.0, None));
    }
    let plate = build_plate_with_holes_and_cbore(100.0, 100.0, 14.0, &pcd_holes);
    let report = probe_holes(&plate);
    assert_eq!(report.holes.len(), 4);
    assert_eq!(report.pairwise_distances.len(), 6);
    assert_eq!(report.patterns.len(), 1);
}

#[test]
fn deviation_field_and_svg_heatmap_pass_and_fail() {
    let cyl = build_chamfered_cylinder_tris(40.0, 60.0, 0.0, None);
    let lifted =
        lift_scan_bytes(&to_obj_bytes(&cyl), ScanFormat::Obj, &ScanOpts::default()).unwrap();
    let ok = compute_deviation(&cyl, &lifted.arcl, 0.35).unwrap();
    assert!(ok.passed, "expected pass: {ok:?}");
    assert!(ok.rms_mm < 0.25, "rms={}", ok.rms_mm);
    assert!(ok.within_tol_pct >= 95.0, "pct={}", ok.within_tol_pct);
    assert!(ok.deviation_svg.starts_with("<svg"));
    assert!(ok.deviation_svg.contains("#22c55e"));
    assert!(ok.deviation_svg.contains("mm</text>"));

    let wrong_arcl = "arc 0.1.0\npart bad {\n  body = cylinder { d = 24 mm, length = 60 mm }\n}\n";
    let fail = compute_deviation(&cyl, wrong_arcl, 0.25).unwrap();
    assert!(!fail.passed, "expected fail: {fail:?}");
    assert!(fail.max_mm > 5.0, "max={}", fail.max_mm);
    assert!(fail.deviation_svg.contains("#ef4444"));
}

#[test]
fn mesh_health_watertight_open_non_manifold_and_multi_shell() {
    let box_a = build_box_tris(0.0, 0.0, 0.0, 20.0, 20.0, 20.0);
    let h_ok = check_mesh_health(&box_a);
    assert!(h_ok.watertight, "{h_ok:?}");
    assert_eq!(h_ok.open_boundary_edges, 0);
    assert_eq!(h_ok.non_manifold_edges, 0);
    assert_eq!(h_ok.connected_shells, 1);

    let mut open = box_a.clone();
    open.pop();
    let h_open = check_mesh_health(&open);
    assert!(!h_open.watertight);
    assert!(h_open.open_boundary_edges >= 3);

    let box_b = build_box_tris(100.0, 0.0, 0.0, 10.0, 10.0, 10.0);
    let mut multi = box_a;
    multi.extend(box_b);
    let h_multi = check_mesh_health(&multi);
    assert!(h_multi.watertight);
    assert_eq!(h_multi.connected_shells, 2);
    assert_eq!(h_multi.shell_bounds.len(), 2);
    let shells = split_shells(&multi);
    assert_eq!(shells.len(), 2);
    assert_eq!(shells[0].len(), 12);
    assert_eq!(shells[1].len(), 12);
}
