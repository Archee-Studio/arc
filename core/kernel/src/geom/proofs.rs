use std::f64::consts::PI;

use crate::geom::prim::fillet3d::{EdgeBlendKind, max_fitting_fillet_radius};
use crate::geom::profile::edge_setback_scale;

#[kani::proof]
fn verify_max_fitting_fillet_plane_plane_right_or_acute() {
    let wall: f64 = kani::any();
    let length: f64 = kani::any();
    let dihedral: f64 = kani::any();
    kani::assume((1.0..=2.0).contains(&wall));
    kani::assume((1.0..=2.0).contains(&length));
    kani::assume((0.1..=(0.5 * PI)).contains(&dihedral));
    let kind = EdgeBlendKind::PlanePlane { dihedral_rad: dihedral, length_m: length };
    if let Ok(r) = max_fitting_fillet_radius(kind, wall) {
        assert!(r.is_finite());
        assert!(r > 0.0);
        assert!(r <= wall);
    }
}

#[kani::proof]
fn verify_max_fitting_fillet_plane_cylinder_inner() {
    let wall: f64 = kani::any();
    let cyl_r: f64 = kani::any();
    kani::assume((1.0e-4..=10.0).contains(&wall));
    kani::assume((1.0e-4..=10.0).contains(&cyl_r));
    let kind = EdgeBlendKind::PlaneCylinder { cyl_radius_m: cyl_r, is_outer: false };
    let res = max_fitting_fillet_radius(kind, wall);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert!(r.is_finite());
        assert!(r > 0.0);
        assert!(r <= wall);
        assert!(r <= cyl_r);
    }
}

#[kani::proof]
fn verify_max_fitting_fillet_plane_cylinder_outer() {
    let wall: f64 = kani::any();
    let cyl_r: f64 = kani::any();
    kani::assume((1.0e-4..=10.0).contains(&wall));
    kani::assume((1.0e-4..=10.0).contains(&cyl_r));
    let kind = EdgeBlendKind::PlaneCylinder { cyl_radius_m: cyl_r, is_outer: true };
    let res = max_fitting_fillet_radius(kind, wall);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert!(r.is_finite());
        assert!(r > 0.0);
        assert!(r <= wall);
    }
}

#[kani::proof]
fn verify_max_fitting_fillet_cylinder_cylinder() {
    let wall: f64 = kani::any();
    let r_main: f64 = kani::any();
    let r_branch: f64 = kani::any();
    let angle: f64 = kani::any();
    kani::assume((1.0..=2.0).contains(&wall));
    kani::assume((1.0..=2.0).contains(&r_main));
    kani::assume((1.0..=2.0).contains(&r_branch));
    kani::assume(r_branch <= r_main);
    kani::assume((0.1..=(0.5 * PI)).contains(&angle));
    let kind = EdgeBlendKind::CylinderCylinder {
        r_main_m: r_main,
        r_branch_m: r_branch,
        angle_rad: angle,
    };
    if let Ok(r) = max_fitting_fillet_radius(kind, wall) {
        assert!(r.is_finite());
        assert!(r > 0.0);
        assert!(r <= wall);
        assert!(r <= r_main);
        assert!(r <= r_branch);
    }
}

#[kani::proof]
fn verify_fillet_pullback_symmetric_unscaled_bound() {
    let t: f64 = kani::any();
    let l_idx: u8 = kani::any();
    kani::assume(l_idx < 4);
    let l_min = match l_idx {
        0 => 0.05_f64,
        1 => 0.1_f64,
        2 => 1.0_f64,
        _ => 2.0_f64,
    };
    let bound = 0.49 * l_min;
    kani::assume(t >= 0.0 && t <= bound);
    let sc = edge_setback_scale(t, t, l_min);
    let t_eff = t * sc;
    assert!(sc == 1.0);
    assert!(t_eff.is_finite());
    assert!(t_eff >= 0.0);
    assert!(t_eff <= bound);
}

#[kani::proof]
fn verify_fillet_pullback_symmetric_clamped_bound() {
    let case_idx: u8 = kani::any();
    kani::assume(case_idx < 5);
    let ratio = match case_idx {
        0 => 1.0_f64,
        1 => 1.05_f64,
        2 => 1.5_f64,
        3 => 4.0_f64,
        _ => 20.0_f64,
    };
    let l1 = 0.1_f64;
    let l2 = 0.2_f64;
    let l_min = l1.min(l2);
    let t = ratio * 0.49 * l_min;
    let s1 = edge_setback_scale(t, t, l1);
    let s2 = edge_setback_scale(t, t, l2);
    let sc = s1.min(s2);
    let t_eff = t * sc;
    assert!(sc > 0.0 && sc <= 1.0);
    assert!(t_eff.is_finite());
    assert!(t_eff <= 0.49 * l_min * (1.0 + 1.0e-12));
}
