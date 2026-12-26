use std::f64::consts::TAU;

use super::{
    CalibratedContourInput, LidarPlaneRole, ScanAxis, ScanError, Triangle, calibrate_px_per_mm,
    export_slice, lift_calibrated_contour, lift_point_cloud_envelope, simplify_loop,
    voxel_downsample,
};

fn assert_arcl_parses(arcl: &str) {
    let src = arc_syntax::Source::new("lifted.arcl", arcl);
    let (_file, errs) = arc_syntax::parse(&src);
    assert!(errs.is_empty(), "arcl failed to parse:\n{arcl}\n{errs:?}");
}

fn circle_points(cx: f64, cy: f64, r: f64, n: usize) -> Vec<[f64; 2]> {
    let nf = f64::from(u32::try_from(n).unwrap());
    (0..n)
        .map(|i| {
            let ang = TAU * f64::from(u32::try_from(i).unwrap()) / nf;
            [cx + r * ang.cos(), cy + r * ang.sin()]
        })
        .collect()
}

fn push_tri(tris: &mut Vec<Triangle>, a: [f64; 3], b: [f64; 3], c: [f64; 3]) {
    tris.push(Triangle {
        normal: [0.0, 0.0, 1.0],
        v: [a, b, c],
    });
}

fn add_box_tris(tris: &mut Vec<Triangle>, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) {
    let quad = |tris: &mut Vec<Triangle>, a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]| {
        push_tri(tris, a, b, c);
        push_tri(tris, a, c, d);
    };
    quad(tris, [x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]);
    quad(tris, [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]);
    quad(tris, [x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]);
    quad(tris, [x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]);
}

fn add_cyl_tris(tris: &mut Vec<Triangle>, cx: f64, cy: f64, r: f64, z0: f64, z1: f64, segs: usize) {
    let nf = f64::from(u32::try_from(segs).unwrap());
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / nf;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / nf;
        let p00 = [cx + r * a0.cos(), cy + r * a0.sin(), z0];
        let p01 = [cx + r * a1.cos(), cy + r * a1.sin(), z0];
        let p10 = [cx + r * a0.cos(), cy + r * a0.sin(), z1];
        let p11 = [cx + r * a1.cos(), cy + r * a1.sin(), z1];
        push_tri(tris, p00, p01, p11);
        push_tri(tris, p00, p11, p10);
    }
}

#[test]
fn ruler_calibration_and_gasket_contour_lift_to_valid_arcl() {
    let px_per_mm = calibrate_px_per_mm([100.0, 200.0], [600.0, 200.0], 50.0).unwrap();
    assert!((px_per_mm - 10.0).abs() < 1e-9);
    assert!(calibrate_px_per_mm([10.0, 10.0], [10.0, 10.0], 25.0).is_err());
    assert!(calibrate_px_per_mm([0.0, 0.0], [10.0, 0.0], 0.0).is_err());
    assert_eq!(
        calibrate_px_per_mm([f64::NAN, 0.0], [10.0, 0.0], 10.0).unwrap_err(),
        ScanError::NonFiniteCoordinate
    );

    let outer_px = vec![
        [100.0, 100.0],
        [600.0, 100.5],
        [1100.0, 100.0],
        [1100.0, 700.0],
        [600.0, 699.5],
        [100.0, 700.0],
        [100.0, 100.0],
    ];
    let hole_px = circle_points(300.0, 400.0, 60.0, 24);
    let slot_px = vec![
        [720.0, 320.0],
        [960.0, 320.0],
        [960.0, 480.0],
        [720.0, 480.0],
    ];

    let simplified = simplify_loop(&outer_px, 1.0);
    assert_eq!(simplified.len(), 4, "{simplified:?}");

    let res = lift_calibrated_contour(&CalibratedContourInput {
        outer_px,
        inner_loops_px: vec![hole_px, slot_px],
        px_per_mm,
        thickness_mm: 4.5,
        name: "Flat Gasket-01".to_owned(),
    })
    .unwrap();

    assert_eq!(res.name, "flat_gasket_01");
    assert!((res.width_mm - 100.0).abs() < 0.05);
    assert!((res.height_mm - 60.0).abs() < 0.05);
    assert!((res.thickness_mm - 4.5).abs() < 0.05);
    assert_eq!(res.outer_mm.len(), 4);
    assert_eq!(res.holes.len(), 1);
    assert!((res.holes[0].center_mm[0] - (-30.0)).abs() < 0.1);
    assert!((res.holes[0].center_mm[1] - 0.0).abs() < 0.1);
    assert!((res.holes[0].diameter_mm - 12.0).abs() < 0.1);
    assert_eq!(res.cutouts.len(), 1);
    assert_eq!(res.cutouts[0].points_mm.len(), 4);
    assert!(res.arcl.contains("use std/hole"));
    assert!(res.arcl.contains("in width = 100 mm"));
    assert!(res.arcl.contains("in height = 60 mm"));
    assert!(res.arcl.contains("in thickness = 4.5 mm"));
    assert!(res.arcl.contains("hole1 = hole"));
    assert!(res.arcl.contains("cutout1 = extrude"));
    assert_arcl_parses(&res.arcl);

    let encoded = serde_json::to_string(&res).unwrap();
    let decoded: super::CalibratedContourResult = serde_json::from_str(&encoded).unwrap();
    assert_eq!(res, decoded);
}

#[test]
fn slice_export_chains_plate_and_circular_cutout_to_dxf_and_svg() {
    let mut tris = Vec::new();
    add_box_tris(&mut tris, -60.0, 60.0, -40.0, 40.0, 0.0, 20.0);
    add_cyl_tris(&mut tris, 15.0, -5.0, 10.0, 0.0, 20.0, 36);

    let slice = export_slice(&tris, ScanAxis::Z, 10.0).unwrap();
    assert_eq!(slice.axis, ScanAxis::Z);
    assert!((slice.coord_mm - 10.0).abs() < 1e-6);
    assert_eq!(slice.contours.len(), 2, "{:?}", slice.contours);

    let outer = &slice.contours[0];
    assert!(outer.closed);
    assert!(outer.is_circle.is_none());

    let inner = &slice.contours[1];
    assert!(inner.closed);
    let (center, radius) = inner.is_circle.expect("inner loop should be circle");
    assert!((center[0] - 15.0).abs() < 0.1);
    assert!((center[1] - (-5.0)).abs() < 0.1);
    assert!((radius - 10.0).abs() < 0.1);

    assert!(slice.dxf.contains("$INSUNITS"));
    assert!(slice.dxf.contains("\nLWPOLYLINE\n"));
    assert!(slice.dxf.contains("\nCIRCLE\n"));
    assert!(slice.dxf.contains(&format!("40\n{radius:.4}\n")));
    assert!(slice.dxf.contains("\nEOF\n"));

    assert!(
        slice
            .svg
            .contains("<svg xmlns=\"http://www.w3.org/2000/svg\"")
    );
    assert!(slice.svg.contains("<polygon "));
    assert!(slice.svg.contains("<circle "));
    assert!(slice.svg.contains("</svg>"));

    assert_eq!(
        export_slice(&[], ScanAxis::Z, 0.0).unwrap_err(),
        ScanError::EmptyMesh
    );
}

#[test]
fn slice_export_handles_open_contour_with_polyline() {
    let mut tris = Vec::new();
    push_tri(
        &mut tris,
        [0.0, 0.0, 0.0],
        [20.0, 0.0, 0.0],
        [20.0, 0.0, 10.0],
    );
    push_tri(
        &mut tris,
        [0.0, 0.0, 0.0],
        [20.0, 0.0, 10.0],
        [0.0, 0.0, 10.0],
    );
    push_tri(
        &mut tris,
        [20.0, 0.0, 0.0],
        [20.0, 15.0, 0.0],
        [20.0, 15.0, 10.0],
    );
    push_tri(
        &mut tris,
        [20.0, 0.0, 0.0],
        [20.0, 15.0, 10.0],
        [20.0, 0.0, 10.0],
    );

    let slice = export_slice(&tris, ScanAxis::Z, 5.0).unwrap();
    assert_eq!(slice.contours.len(), 1);
    assert!(!slice.contours[0].closed);
    assert!(slice.contours[0].is_circle.is_none());
    assert!(slice.dxf.contains("\nLWPOLYLINE\n"));
    assert!(slice.dxf.contains("\n70\n0\n"));
    assert!(slice.svg.contains("<polyline "));
}

fn build_room_cloud_mm() -> Vec<[f64; 3]> {
    let mut pts = Vec::new();
    for ix in 0..=10 {
        for iy in 0..=8 {
            let x = f64::from(ix) * 400.0;
            let y = f64::from(iy) * 400.0;
            pts.push([x, y, 0.0]);
            pts.push([x, y, 0.0]);
            pts.push([x, y, 3000.0]);
        }
    }
    for ix in 0..=10 {
        for iz in 1..6 {
            let x = f64::from(ix) * 400.0;
            let z = f64::from(iz) * 500.0;
            pts.push([x, 0.0, z]);
            pts.push([x, 3200.0, z]);
        }
    }
    for iy in 1..8 {
        for iz in 1..6 {
            let y = f64::from(iy) * 400.0;
            let z = f64::from(iz) * 500.0;
            pts.push([0.0, y, z]);
            pts.push([4000.0, y, z]);
        }
    }
    for ix in 0..3 {
        for iy in 0..3 {
            for iz in 0..12 {
                let x = 1800.0 + f64::from(ix) * 100.0;
                let y = 1400.0 + f64::from(iy) * 100.0;
                let z = 600.0 + f64::from(iz) * 150.0;
                pts.push([x, y, z]);
            }
        }
    }
    pts
}

#[test]
fn a_point_cloud_of_a_room_lifts_to_valid_arcl() {
    let pts = build_room_cloud_mm();
    let ds = voxel_downsample(&pts, 100.0).unwrap();
    assert!(ds.len() < pts.len());

    let res = lift_point_cloud_envelope(&pts, 100.0, "Cell Frame-A").unwrap();
    assert_eq!(res.name, "cell_frame_a");
    assert_eq!(res.input_points, pts.len());
    assert_eq!(res.downsampled_points, ds.len());
    assert_eq!(res.planes.len(), 6, "{:?}", res.planes);
    assert!(
        res.planes
            .iter()
            .any(|p| p.role == LidarPlaneRole::Floor && p.coord_mm.abs() < 100.0)
    );
    assert!(
        res.planes
            .iter()
            .any(|p| p.role == LidarPlaneRole::Ceiling && (p.coord_mm - 3000.0).abs() < 100.0)
    );
    assert_eq!(res.members.len(), 1, "{:?}", res.members);
    let col = &res.members[0];
    assert!(col.min_mm[0] >= 1700.0 && col.max_mm[0] <= 2100.0);
    assert!(res.arcl.contains("in span_x = 4000 mm"));
    assert!(res.arcl.contains("in span_y = 3200 mm"));
    assert!(res.arcl.contains("in span_z = 3000 mm"));
    assert!(res.arcl.contains("cavity = extrude"));
    assert!(res.arcl.contains("member1 = extrude"));
    assert_arcl_parses(&res.arcl);
}
