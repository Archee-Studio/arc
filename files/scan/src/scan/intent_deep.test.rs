use std::f64::consts::{FRAC_PI_2, PI, TAU};

use arc_design::{Library, design};

use super::fillet::detect_edge_fillets;
use super::periodic::{detect_axial_thread, detect_radial_periodic};
use super::sheet_scan::lift_sheet_metal_scan;
use super::{ScanAxis, Triangle};

fn tri(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Triangle {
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

fn push_quad(out: &mut Vec<Triangle>, a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) {
    out.push(tri(a, b, c));
    out.push(tri(a, c, d));
}

fn assert_arcl_parses_and_builds(arcl: &str) {
    let src = arc_syntax::Source::new("sheet_scan.arcl", arcl);
    let (_file, errs) = arc_syntax::parse(&src);
    assert!(errs.is_empty(), "arcl failed to parse:\n{arcl}\n{errs:?}");
    let reader = |path: &str| (path == "sheet_scan.arcl").then(|| arcl.to_owned());
    let lib = Library::load("sheet_scan.arcl", &reader);
    assert!(lib.is_ok(), "library load failed:\n{arcl}\n{lib:?}");
    let built = design(&lib.unwrap(), None);
    assert!(built.is_ok(), "design build failed:\n{arcl}\n{built:?}");
}

fn build_filleted_edge_mesh(radius: f64, length: f64, segs: usize) -> Vec<Triangle> {
    let mut tris = Vec::new();
    let face_w = 40.0;
    push_quad(
        &mut tris,
        [radius, 0.0, 0.0],
        [radius + face_w, 0.0, 0.0],
        [radius + face_w, 0.0, length],
        [radius, 0.0, length],
    );
    push_quad(
        &mut tris,
        [radius + face_w, 0.0, 0.0],
        [radius + face_w, -10.0, 0.0],
        [radius + face_w, -10.0, length],
        [radius + face_w, 0.0, length],
    );
    push_quad(
        &mut tris,
        [0.0, radius, 0.0],
        [0.0, radius + face_w, 0.0],
        [0.0, radius + face_w, length],
        [0.0, radius, length],
    );
    push_quad(
        &mut tris,
        [0.0, radius + face_w, 0.0],
        [-10.0, radius + face_w, 0.0],
        [-10.0, radius + face_w, length],
        [0.0, radius + face_w, length],
    );
    let n_f = f64::from(u32::try_from(segs).unwrap());
    for i in 0..segs {
        let a0 = PI + FRAC_PI_2 * f64::from(u32::try_from(i).unwrap()) / n_f;
        let a1 = PI + FRAC_PI_2 * f64::from(u32::try_from(i + 1).unwrap()) / n_f;
        let p00 = [radius + radius * a0.cos(), radius + radius * a0.sin(), 0.0];
        let p01 = [radius + radius * a1.cos(), radius + radius * a1.sin(), 0.0];
        let p10 = [
            radius + radius * a0.cos(),
            radius + radius * a0.sin(),
            length,
        ];
        let p11 = [
            radius + radius * a1.cos(),
            radius + radius * a1.sin(),
            length,
        ];
        push_quad(&mut tris, p00, p01, p11, p10);
    }
    tris
}

fn build_chamfered_edge_mesh(chamfer: f64, length: f64) -> Vec<Triangle> {
    let mut tris = Vec::new();
    let face_w = 40.0;
    push_quad(
        &mut tris,
        [chamfer, 0.0, 0.0],
        [chamfer + face_w, 0.0, 0.0],
        [chamfer + face_w, 0.0, length],
        [chamfer, 0.0, length],
    );
    push_quad(
        &mut tris,
        [chamfer + face_w, 0.0, 0.0],
        [chamfer + face_w, -10.0, 0.0],
        [chamfer + face_w, -10.0, length],
        [chamfer + face_w, 0.0, length],
    );
    push_quad(
        &mut tris,
        [0.0, chamfer, 0.0],
        [0.0, chamfer + face_w, 0.0],
        [0.0, chamfer + face_w, length],
        [0.0, chamfer, length],
    );
    push_quad(
        &mut tris,
        [0.0, chamfer + face_w, 0.0],
        [-10.0, chamfer + face_w, 0.0],
        [-10.0, chamfer + face_w, length],
        [0.0, chamfer + face_w, length],
    );
    push_quad(
        &mut tris,
        [chamfer, 0.0, 0.0],
        [0.0, chamfer, 0.0],
        [0.0, chamfer, length],
        [chamfer, 0.0, length],
    );
    tris
}

fn build_toothed_ring_mesh(tooth_count: u32, module: f64, width: f64) -> Vec<Triangle> {
    let z_f = f64::from(tooth_count);
    let r_out = 0.5 * module * (z_f + 2.0);
    let r_root = 0.5 * module * (z_f - 2.5);
    let r_mid = 0.5 * (r_out + r_root);
    let amp = 0.5 * (r_out - r_root);
    let segs = usize::try_from(tooth_count).unwrap() * 12;
    let n_f = f64::from(u32::try_from(segs).unwrap());
    let mut tris = Vec::new();
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
        let r0 = r_mid + amp * (z_f * a0).cos();
        let r1 = r_mid + amp * (z_f * a1).cos();
        let p00 = [r0 * a0.cos(), r0 * a0.sin(), 0.0];
        let p01 = [r1 * a1.cos(), r1 * a1.sin(), 0.0];
        let p10 = [r0 * a0.cos(), r0 * a0.sin(), width];
        let p11 = [r1 * a1.cos(), r1 * a1.sin(), width];
        push_quad(&mut tris, p00, p01, p11, p10);
    }
    tris
}

fn build_helical_thread_mesh(
    major_d: f64,
    minor_d: f64,
    pitch: f64,
    length: f64,
    ang_segs: usize,
    z_segs: usize,
) -> Vec<Triangle> {
    let r_mid = 0.25 * (major_d + minor_d);
    let amp = 0.25 * (major_d - minor_d);
    let ang_f = f64::from(u32::try_from(ang_segs).unwrap());
    let z_f = f64::from(u32::try_from(z_segs).unwrap());
    let mut tris = Vec::new();
    let sample = |ai: usize, zi: usize| -> [f64; 3] {
        let theta = TAU * f64::from(u32::try_from(ai % ang_segs).unwrap()) / ang_f;
        let z = length * f64::from(u32::try_from(zi).unwrap()) / z_f;
        let phase = TAU * (z / pitch) - theta;
        let r = r_mid + amp * phase.cos();
        [r * theta.cos(), r * theta.sin(), z]
    };
    for zi in 0..z_segs {
        for ai in 0..ang_segs {
            let p00 = sample(ai, zi);
            let p01 = sample(ai + 1, zi);
            let p10 = sample(ai, zi + 1);
            let p11 = sample(ai + 1, zi + 1);
            push_quad(&mut tris, p00, p01, p11, p10);
        }
    }
    tris
}

fn build_smooth_cylinder(d: f64, length: f64, segs: usize) -> Vec<Triangle> {
    let r = 0.5 * d;
    let n_f = f64::from(u32::try_from(segs).unwrap());
    let mut tris = Vec::new();
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / n_f;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / n_f;
        let p00 = [r * a0.cos(), r * a0.sin(), 0.0];
        let p01 = [r * a1.cos(), r * a1.sin(), 0.0];
        let p10 = [r * a0.cos(), r * a0.sin(), length];
        let p11 = [r * a1.cos(), r * a1.sin(), length];
        push_quad(&mut tris, p00, p01, p11, p10);
    }
    tris
}

fn build_l_bend_sheet_metal(
    thickness: f64,
    inner_r: f64,
    leg1_straight: f64,
    leg2_straight: f64,
    width: f64,
    arc_segs: usize,
) -> Vec<Triangle> {
    let outer_r = inner_r + thickness;
    let cx = outer_r;
    let cy = outer_r;
    let n_f = f64::from(u32::try_from(arc_segs).unwrap());
    let mut profile: Vec<[f64; 2]> = Vec::new();
    profile.push([cx + leg1_straight, 0.0]);
    for i in 0..=arc_segs {
        let a = -FRAC_PI_2 - FRAC_PI_2 * f64::from(u32::try_from(i).unwrap()) / n_f;
        profile.push([cx + outer_r * a.cos(), cy + outer_r * a.sin()]);
    }
    profile.push([0.0, cy + leg2_straight]);
    profile.push([thickness, cy + leg2_straight]);
    for i in 0..=arc_segs {
        let a = PI + FRAC_PI_2 * f64::from(u32::try_from(i).unwrap()) / n_f;
        profile.push([cx + inner_r * a.cos(), cy + inner_r * a.sin()]);
    }
    profile.push([cx + leg1_straight, thickness]);
    let mut tris = Vec::new();
    let len = profile.len();
    for i in 0..len {
        let p0 = profile[i];
        let p1 = profile[(i + 1) % len];
        let a = [p0[0], p0[1], 0.0];
        let b = [p1[0], p1[1], 0.0];
        let c = [p1[0], p1[1], width];
        let d = [p0[0], p0[1], width];
        push_quad(&mut tris, a, b, c, d);
    }
    tris
}

#[test]
fn detects_circular_edge_fillet_radius_and_axis() {
    let tris = build_filleted_edge_mesh(5.0, 50.0, 16);
    let found = detect_edge_fillets(&tris);
    assert!(!found.is_empty(), "expected at least one fillet");
    let top = &found[0];
    assert!(!top.is_chamfer, "expected circular fillet, got {top:?}");
    assert!((top.radius_mm - 5.0).abs() < 0.15, "got {top:?}");
    assert!((top.arc_deg - 90.0).abs() < 3.0, "got {top:?}");
    assert!(top.residual_mm < 0.05, "got {top:?}");
    assert!(top.axis[2].abs() > 0.99, "got {top:?}");
    assert!((top.center[0] - 5.0).abs() < 0.15, "got {top:?}");
    assert!((top.center[1] - 5.0).abs() < 0.15, "got {top:?}");
}

#[test]
fn distinguishes_planar_chamfer_from_circular_fillet() {
    let tris = build_chamfered_edge_mesh(3.0, 50.0);
    let found = detect_edge_fillets(&tris);
    assert!(!found.is_empty(), "expected chamfer detection");
    let top = &found[0];
    assert!(top.is_chamfer, "expected chamfer, got {top:?}");
    assert!(top.residual_mm < 0.05, "got {top:?}");
    assert!(top.axis[2].abs() > 0.99, "got {top:?}");
}

#[test]
fn detects_24_tooth_m2_radial_periodic_ring() {
    let tris = build_toothed_ring_mesh(24, 2.0, 18.0);
    let fit = detect_radial_periodic(&tris, ScanAxis::Z).expect("expected radial fit");
    assert_eq!(fit.tooth_count, 24, "got {fit:?}");
    assert!((fit.module_mm - 2.0).abs() < 1e-6, "got {fit:?}");
    assert!((fit.pitch_d_mm - 48.0).abs() < 0.1, "got {fit:?}");
    assert!((fit.outer_d_mm - 52.0).abs() < 0.5, "got {fit:?}");
    assert!((fit.root_d_mm - 43.0).abs() < 0.5, "got {fit:?}");
    assert!(fit.confidence > 0.7, "got {fit:?}");
}

#[test]
fn smooth_cylinder_returns_none_for_periodic_detectors() {
    let tris = build_smooth_cylinder(20.0, 40.0, 48);
    assert!(detect_radial_periodic(&tris, ScanAxis::Z).is_none());
    assert!(detect_axial_thread(&tris, ScanAxis::Z).is_none());
}

#[test]
fn detects_m12x1_75_helical_thread_pitch_and_designation() {
    let tris = build_helical_thread_mesh(12.0, 10.1, 1.75, 28.0, 24, 280);
    let fit = detect_axial_thread(&tris, ScanAxis::Z).expect("expected thread fit");
    assert!((fit.pitch_mm - 1.75).abs() < 1e-6, "got {fit:?}");
    assert_eq!(fit.iso_designation, "M12x1.75", "got {fit:?}");
    assert!((fit.major_d_mm - 12.0).abs() < 0.4, "got {fit:?}");
    assert!((fit.minor_d_mm - 10.1).abs() < 0.4, "got {fit:?}");
    assert!(fit.confidence > 0.6, "got {fit:?}");
}

#[test]
fn lifts_90_deg_2mm_l_bend_sheet_metal_and_emits_valid_arcl() {
    let tris = build_l_bend_sheet_metal(2.0, 2.0, 36.0, 26.0, 40.0, 16);
    let scan = lift_sheet_metal_scan(&tris, Some("l_bracket")).expect("expected sheet scan");
    assert!((scan.thickness_mm - 2.0).abs() < 0.15, "got {scan:?}");
    assert_eq!(scan.bends.len(), 1, "got {scan:?}");
    assert_eq!(scan.legs.len(), 2, "got {scan:?}");
    let bend = &scan.bends[0];
    assert!((bend.angle_deg - 90.0).abs() < 2.0, "got {bend:?}");
    assert!((bend.inner_radius_mm - 2.0).abs() < 0.25, "got {bend:?}");
    assert!((0.33..=0.45).contains(&bend.k_factor), "got {bend:?}");
    let expected_ba = FRAC_PI_2 * (bend.inner_radius_mm + bend.k_factor * scan.thickness_mm);
    let expected_flat = scan.legs[0][0] + scan.legs[1][0] + expected_ba;
    assert!(
        (scan.flat_length_mm - expected_flat).abs() < 0.1,
        "flat={}, expected={expected_flat}",
        scan.flat_length_mm
    );
    assert!(scan.arcl.contains("part l_bracket"), "{}", scan.arcl);
    assert!(scan.arcl.contains("in bend_r ="), "{}", scan.arcl);
    assert!(scan.arcl.contains("in k_factor ="), "{}", scan.arcl);
    assert_arcl_parses_and_builds(&scan.arcl);
    let encoded = serde_json::to_string(&scan).unwrap();
    let decoded: super::SheetMetalScan = serde_json::from_str(&encoded).unwrap();
    assert_eq!(scan, decoded);
}
