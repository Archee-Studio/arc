use std::f64::consts::TAU;

use super::{
    MatingRelation, PreprocessOptions, Triangle, check_mesh_health, preprocess_scan_mesh,
    segment_assembly_scan,
};

fn assert_arcl_parses(arcl: &str) {
    let src = arc_syntax::Source::new("scan_asm.arcl", arcl);
    let (_file, errs) = arc_syntax::parse(&src);
    assert!(errs.is_empty(), "arcl failed to parse:\n{arcl}\n{errs:?}");
}

fn tri(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Triangle {
    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let cx = e1[1] * e2[2] - e1[2] * e2[1];
    let cy = e1[2] * e2[0] - e1[0] * e2[2];
    let cz = e1[0] * e2[1] - e1[1] * e2[0];
    let len = (cx * cx + cy * cy + cz * cz).sqrt();
    let normal = if len > 1e-12 {
        [cx / len, cy / len, cz / len]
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

fn make_box_walls(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Vec<Triangle> {
    let mut t = Vec::with_capacity(12);
    push_quad(
        &mut t,
        [x0, y0, z0],
        [x0, y1, z0],
        [x1, y1, z0],
        [x1, y0, z0],
    );
    push_quad(
        &mut t,
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y0, z1],
        [x0, y0, z1],
    );
    push_quad(
        &mut t,
        [x1, y0, z0],
        [x1, y1, z0],
        [x1, y1, z1],
        [x1, y0, z1],
    );
    push_quad(
        &mut t,
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y1, z1],
        [x1, y1, z1],
    );
    push_quad(
        &mut t,
        [x0, y1, z0],
        [x0, y0, z0],
        [x0, y0, z1],
        [x0, y1, z1],
    );
    t
}

fn make_closed_box(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Vec<Triangle> {
    let mut t = make_box_walls(x0, x1, y0, y1, z0, z1);
    push_quad(
        &mut t,
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
    );
    t
}

fn make_subdivided_plane(nx: usize, ny: usize, step: f64, z_amp: f64) -> Vec<Triangle> {
    let mut t = Vec::with_capacity(nx * ny * 2);
    let z_at = |ix: usize, iy: usize| {
        if (ix + iy).is_multiple_of(2) {
            z_amp
        } else {
            -z_amp
        }
    };
    for ix in 0..nx {
        for iy in 0..ny {
            let x0 = f64::from(u32::try_from(ix).unwrap()) * step;
            let x1 = f64::from(u32::try_from(ix + 1).unwrap()) * step;
            let y0 = f64::from(u32::try_from(iy).unwrap()) * step;
            let y1 = f64::from(u32::try_from(iy + 1).unwrap()) * step;
            let a = [x0, y0, z_at(ix, iy)];
            let b = [x1, y0, z_at(ix + 1, iy)];
            let c = [x1, y1, z_at(ix + 1, iy + 1)];
            let d = [x0, y1, z_at(ix, iy + 1)];
            push_quad(&mut t, a, b, c, d);
        }
    }
    t
}

fn make_tube(r_out: f64, r_in: Option<f64>, z0: f64, z1: f64, segs: usize) -> Vec<Triangle> {
    let mut t = Vec::new();
    let nf = f64::from(u32::try_from(segs).unwrap());
    for i in 0..segs {
        let a0 = TAU * f64::from(u32::try_from(i).unwrap()) / nf;
        let a1 = TAU * f64::from(u32::try_from((i + 1) % segs).unwrap()) / nf;
        let o00 = [r_out * a0.cos(), r_out * a0.sin(), z0];
        let o01 = [r_out * a1.cos(), r_out * a1.sin(), z0];
        let o10 = [r_out * a0.cos(), r_out * a0.sin(), z1];
        let o11 = [r_out * a1.cos(), r_out * a1.sin(), z1];
        push_quad(&mut t, o00, o01, o11, o10);
        if let Some(ri) = r_in {
            let i00 = [ri * a0.cos(), ri * a0.sin(), z0];
            let i01 = [ri * a1.cos(), ri * a1.sin(), z0];
            let i10 = [ri * a0.cos(), ri * a0.sin(), z1];
            let i11 = [ri * a1.cos(), ri * a1.sin(), z1];
            push_quad(&mut t, i01, i00, i10, i11);
            push_quad(&mut t, i00, i01, o01, o00);
            push_quad(&mut t, o10, o11, i11, i10);
        } else {
            t.push(tri([0.0, 0.0, z0], o01, o00));
            t.push(tri([0.0, 0.0, z1], o10, o11));
        }
    }
    t
}

#[test]
fn open_box_hole_filling_restores_watertightness() {
    let open_box = make_box_walls(0.0, 20.0, 0.0, 15.0, 0.0, 10.0);
    assert_eq!(open_box.len(), 10);
    assert!(!check_mesh_health(&open_box).watertight);

    let (repaired, report) = preprocess_scan_mesh(
        &open_box,
        &PreprocessOptions {
            voxel_mm: 0.0,
            smooth_iters: 0,
            fill_holes: true,
            min_component_tris: 4,
        },
    );
    assert_eq!(report.input_tris, 10);
    assert_eq!(report.holes_filled, 1);
    assert_eq!(report.removed_noise_components, 0);
    assert_eq!(report.output_tris, 14);
    assert!(report.watertight_after);
    assert!(check_mesh_health(&repaired).watertight);
}

#[test]
fn preprocess_decimates_prunes_noise_and_removes_degenerates() {
    let mut mesh = make_closed_box(0.0, 30.0, 0.0, 20.0, 0.0, 10.0);
    mesh.push(tri([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]));
    mesh.push(tri(
        [100.0, 100.0, 100.0],
        [110.0, 100.0, 100.0],
        [100.0, 110.0, 100.0],
    ));
    mesh.push(tri(
        [100.0, 100.0, 100.0],
        [100.0, 110.0, 100.0],
        [100.0, 100.0, 110.0],
    ));
    let mut dense = make_subdivided_plane(8, 8, 1.0, 0.2);
    mesh.append(&mut dense);

    let (out, report) = preprocess_scan_mesh(
        &mesh,
        &PreprocessOptions {
            voxel_mm: 2.5,
            smooth_iters: 2,
            fill_holes: false,
            min_component_tris: 4,
        },
    );
    assert!(report.removed_degenerate >= 1);
    assert_eq!(report.removed_noise_components, 1);
    assert!(report.output_tris < report.input_tris);
    assert!(!out.is_empty());
}

#[test]
fn taubin_smoothing_reduces_surface_ripple_without_collapsing_box() {
    let bumpy = make_subdivided_plane(6, 6, 2.0, 0.8);
    let max_z_before = bumpy
        .iter()
        .flat_map(|t| t.v)
        .map(|p| p[2].abs())
        .fold(0.0_f64, f64::max);

    let (smoothed, report) = preprocess_scan_mesh(
        &bumpy,
        &PreprocessOptions {
            voxel_mm: 0.0,
            smooth_iters: 4,
            fill_holes: false,
            min_component_tris: 0,
        },
    );
    let max_z_after = smoothed
        .iter()
        .flat_map(|t| t.v)
        .filter(|p| p[0] > 1.0 && p[0] < 11.0 && p[1] > 1.0 && p[1] < 11.0)
        .map(|p| p[2].abs())
        .fold(0.0_f64, f64::max);

    assert_eq!(report.output_tris, report.input_tris);
    assert!(
        max_z_after < max_z_before,
        "expected smoothing to damp interior ripple: before={max_z_before} after={max_z_after}"
    );
}

#[test]
fn segment_stacked_boxes_detects_planar_contact_and_valid_arcl() {
    let mut asm = make_closed_box(0.0, 24.0, 0.0, 20.0, 0.0, 10.0);
    asm.extend(make_closed_box(0.0, 24.0, 0.0, 20.0, 10.02, 18.02));

    let res = segment_assembly_scan(&asm, 0.5);
    assert_eq!(res.parts.len(), 2);
    assert_eq!(res.mates.len(), 1);
    let mate = res.mates[0];
    assert_eq!(mate.relation, MatingRelation::PlanarContact);
    assert!((mate.gap_mm - 0.02).abs() < 0.05, "gap={}", mate.gap_mm);
    assert!(mate.contact_normal[2].abs() > 0.99);
    for part in &res.parts {
        assert_arcl_parses(&part.arcl_snippet);
    }
    assert_arcl_parses(&res.assembly_arcl);
    assert!(res.assembly_arcl.contains("part scanned_assembly"));
    assert!(res.assembly_arcl.contains("join "));
}

#[test]
fn segment_coaxial_collar_and_pin_detects_coaxial_bore() {
    let mut asm = make_tube(20.0, Some(10.0), 0.0, 16.0, 32);
    asm.extend(make_tube(9.8, None, 0.0, 28.0, 32));

    let res = segment_assembly_scan(&asm, 0.5);
    assert_eq!(res.parts.len(), 2);
    assert_eq!(res.mates.len(), 1);
    let mate = res.mates[0];
    assert_eq!(mate.relation, MatingRelation::CoaxialBore);
    assert!((mate.gap_mm - 0.2).abs() < 0.25, "gap={}", mate.gap_mm);
    for part in &res.parts {
        assert_arcl_parses(&part.arcl_snippet);
    }
    assert_arcl_parses(&res.assembly_arcl);
}

#[test]
fn segment_detects_clearance_and_interference_fits() {
    let mut clear_asm = make_closed_box(0.0, 20.0, 0.0, 20.0, 0.0, 10.0);
    clear_asm.extend(make_closed_box(0.0, 20.0, 0.0, 20.0, 10.8, 20.8));
    let clear_res = segment_assembly_scan(&clear_asm, 0.5);
    assert_eq!(clear_res.mates.len(), 1);
    assert_eq!(clear_res.mates[0].relation, MatingRelation::ClearanceFit);

    let mut clash_asm = make_closed_box(0.0, 20.0, 0.0, 20.0, 0.0, 10.0);
    clash_asm.extend(make_closed_box(0.0, 20.0, 0.0, 20.0, 9.2, 19.2));
    let clash_res = segment_assembly_scan(&clash_asm, 0.5);
    assert_eq!(clash_res.mates.len(), 1);
    assert_eq!(clash_res.mates[0].relation, MatingRelation::InterferenceFit);
}

#[test]
fn preprocess_empty_mesh_is_safe() {
    let (out, report) = preprocess_scan_mesh(&[], &PreprocessOptions::default());
    assert!(out.is_empty());
    assert_eq!(report.input_tris, 0);
    assert_eq!(report.output_tris, 0);
    assert!(!report.watertight_after);
}
