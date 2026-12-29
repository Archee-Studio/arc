use std::collections::BTreeSet;

use arc_kernel::geom::brdf_sdf::{
    estimate_volume_and_centroid, eval_sdf, optimize_shape_params, FaceId, ParamBound, SdfNode,
};
use arc_kernel::geom::GeomError;

fn ensure(cond: bool, msg: &str) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg.to_owned())
    }
}

fn vec_norm(v: [f64; 3]) -> f64 {
    let [x, y, z] = v;
    (x * x + y * y + z * z).sqrt()
}

fn vec_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    ax * bx + ay * by + az * bz
}

fn vec_dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    let dx = ax - bx;
    let dy = ay - by;
    let dz = az - bz;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn approx(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn box_sdf_exact_distances_normals_and_six_faces() -> Result<(), String> {
    let b = SdfNode::Box {
        center: [0.0, 0.0, 0.0],
        half_extents: [0.05, 0.04, 0.025],
        face_base: 100,
    };

    let probes: [([f64; 3], f64, FaceId, [f64; 3]); 6] = [
        ([0.07, 0.0, 0.0], 0.02, FaceId(100), [1.0, 0.0, 0.0]),
        ([-0.065, 0.0, 0.0], 0.015, FaceId(101), [-1.0, 0.0, 0.0]),
        ([0.0, 0.05, 0.0], 0.01, FaceId(102), [0.0, 1.0, 0.0]),
        ([0.0, -0.06, 0.0], 0.02, FaceId(103), [0.0, -1.0, 0.0]),
        ([0.0, 0.0, 0.035], 0.01, FaceId(104), [0.0, 0.0, 1.0]),
        ([0.0, 0.0, -0.04], 0.015, FaceId(105), [0.0, 0.0, -1.0]),
    ];

    let mut seen = BTreeSet::new();
    for (pt, exp_d, exp_face, exp_n) in probes {
        let ev = eval_sdf(&b, pt);
        ensure(approx(ev.dist, exp_d, 1e-12), "box outside dist mismatch")?;
        ensure(ev.closest_face == exp_face, "box face id mismatch")?;
        ensure(approx(vec_norm(ev.grad_xyz), 1.0, 1e-12), "box grad not unit")?;
        ensure(vec_dist(ev.grad_xyz, exp_n) < 1e-12, "box normal mismatch")?;
        let _ = seen.insert(ev.closest_face);
    }
    ensure(seen.len() == 6, "expected 6 distinct box faces")?;

    let inside_z = eval_sdf(&b, [0.0, 0.0, 0.02]);
    ensure(approx(inside_z.dist, -0.005, 1e-12), "box inside dist mismatch")?;
    ensure(inside_z.closest_face == FaceId(104), "box inside face mismatch")?;
    ensure(vec_dist(inside_z.grad_xyz, [0.0, 0.0, 1.0]) < 1e-12, "box inside normal mismatch")?;

    let corner = eval_sdf(&b, [0.08, 0.08, 0.025]);
    let exp_corner = (0.03_f64 * 0.03 + 0.04 * 0.04).sqrt();
    ensure(approx(corner.dist, exp_corner, 1e-12), "box corner dist mismatch")?;
    ensure(approx(vec_norm(corner.grad_xyz), 1.0, 1e-12), "box corner grad not unit")?;

    Ok(())
}

#[test]
fn cylinder_sdf_exact_distances_normals_and_three_faces() -> Result<(), String> {
    let c = SdfNode::CylinderZ {
        center: [0.01, -0.02, 0.03],
        radius: 0.025,
        half_height: 0.04,
        face_base: 200,
    };

    let barrel = eval_sdf(&c, [0.045, -0.02, 0.03]);
    ensure(approx(barrel.dist, 0.01, 1e-12), "cylinder barrel dist mismatch")?;
    ensure(barrel.closest_face == FaceId(200), "cylinder barrel face mismatch")?;
    ensure(vec_dist(barrel.grad_xyz, [1.0, 0.0, 0.0]) < 1e-12, "cylinder barrel normal mismatch")?;

    let top = eval_sdf(&c, [0.01, -0.02, 0.085]);
    ensure(approx(top.dist, 0.015, 1e-12), "cylinder top dist mismatch")?;
    ensure(top.closest_face == FaceId(201), "cylinder top face mismatch")?;
    ensure(vec_dist(top.grad_xyz, [0.0, 0.0, 1.0]) < 1e-12, "cylinder top normal mismatch")?;

    let bottom = eval_sdf(&c, [0.01, -0.02, -0.025]);
    ensure(approx(bottom.dist, 0.015, 1e-12), "cylinder bottom dist mismatch")?;
    ensure(bottom.closest_face == FaceId(202), "cylinder bottom face mismatch")?;
    ensure(vec_dist(bottom.grad_xyz, [0.0, 0.0, -1.0]) < 1e-12, "cylinder bottom normal mismatch")?;

    let inside_wall = eval_sdf(&c, [0.032, -0.02, 0.03]);
    ensure(approx(inside_wall.dist, -0.003, 1e-12), "cylinder inside dist mismatch")?;
    ensure(inside_wall.closest_face == FaceId(200), "cylinder inside face mismatch")?;
    ensure(approx(vec_norm(inside_wall.grad_xyz), 1.0, 1e-12), "cylinder inside grad not unit")?;

    let sphere = SdfNode::Sphere {
        center: [0.0, 0.0, 0.0],
        radius: 0.02,
        face_id: 300,
    };
    let sp = eval_sdf(&sphere, [0.0, 0.05, 0.0]);
    ensure(approx(sp.dist, 0.03, 1e-12), "sphere dist mismatch")?;
    ensure(sp.closest_face == FaceId(300), "sphere face mismatch")?;
    ensure(vec_dist(sp.grad_xyz, [0.0, 1.0, 0.0]) < 1e-12, "sphere normal mismatch")?;

    Ok(())
}

#[test]
fn smooth_fillet_union_between_orthogonal_plates_is_c1_continuous() -> Result<(), String> {
    let plate_h = SdfNode::Box {
        center: [0.05, 0.0, 0.0],
        half_extents: [0.05, 0.005, 0.02],
        face_base: 10,
    };
    let plate_v = SdfNode::Box {
        center: [0.0, 0.05, 0.0],
        half_extents: [0.005, 0.05, 0.02],
        face_base: 20,
    };
    let k = 0.005;
    let sharp = SdfNode::Union {
        a: Box::new(plate_h.clone()),
        b: Box::new(plate_v.clone()),
        smooth_k: 0.0,
    };
    let smooth = SdfNode::Union {
        a: Box::new(plate_h),
        b: Box::new(plate_v),
        smooth_k: k,
    };

    let corner_sharp = eval_sdf(&sharp, [0.005, 0.005, 0.0]);
    let corner_smooth = eval_sdf(&smooth, [0.005, 0.005, 0.0]);
    ensure(
        corner_smooth.dist < corner_sharp.dist - 0.2 * k,
        "smooth union must round concave corner inward",
    )?;
    ensure(
        approx(corner_smooth.dist, -0.25 * k, 1e-12),
        "smooth union exact value at equidistant seam",
    )?;

    let samples = 200_usize;
    let mut prev: Option<(f64, [f64; 3])> = None;
    for i in 0..=samples {
        let Ok(iu) = u32::try_from(i) else {
            return Err("sample index overflow".to_owned());
        };
        let Ok(su) = u32::try_from(samples) else {
            return Err("sample count overflow".to_owned());
        };
        let t = f64::from(iu) / f64::from(su);
        let x = 0.005 + (1.0 - t) * 0.012;
        let y = 0.005 + t * 0.012;
        let ev = eval_sdf(&smooth, [x, y, 0.0]);
        let [gx, gy, gz] = ev.grad_xyz;
        ensure(
            ev.dist.is_finite() && gx.is_finite() && gy.is_finite() && gz.is_finite(),
            "smooth fillet produced non-finite value",
        )?;
        ensure(
            approx(vec_norm(ev.grad_xyz), 1.0, 1e-12),
            "smooth fillet grad must be unit length",
        )?;
        if let Some((pd, pg)) = prev {
            ensure((ev.dist - pd).abs() < 5e-4, "distance discontinuity across fillet")?;
            ensure(vec_dot(ev.grad_xyz, pg) > 0.985, "normal jump across fillet seam")?;
        }
        prev = Some((ev.dist, ev.grad_xyz));
    }

    let coplanar = SdfNode::Union {
        a: Box::new(SdfNode::Box {
            center: [0.0, 0.0, 0.0],
            half_extents: [0.02, 0.02, 0.02],
            face_base: 40,
        }),
        b: Box::new(SdfNode::Box {
            center: [0.04, 0.0, 0.0],
            half_extents: [0.02, 0.02, 0.02],
            face_base: 50,
        }),
        smooth_k: 0.005,
    };
    let seam = eval_sdf(&coplanar, [0.02, 0.0, 0.02]);
    ensure(seam.dist.is_finite() && seam.dist < 0.0, "coplanar seam must stay finite")?;
    ensure(approx(vec_norm(seam.grad_xyz), 1.0, 1e-12), "coplanar seam grad not unit")?;

    Ok(())
}

#[test]
fn smooth_volume_matches_box_and_decreases_monotonically_with_bore() -> Result<(), String> {
    let bx = SdfNode::Box {
        center: [0.0, 0.0, 0.0],
        half_extents: [0.05, 0.04, 0.025],
        face_base: 0,
    };
    let bounds = ([-0.07, -0.06, -0.045], [0.07, 0.06, 0.045]);
    let (vol, centroid) = estimate_volume_and_centroid(&bx, bounds, 36);
    let exact = 0.10 * 0.08 * 0.05;
    let rel_err = (vol - exact).abs() / exact;
    ensure(rel_err < 0.02, "box smooth volume exceeded 2% error")?;
    ensure(vec_dist(centroid, [0.0, 0.0, 0.0]) < 1e-3, "box centroid drifted from origin")?;

    let mut prev_vol = vol;
    for radius in [0.008, 0.014, 0.020, 0.026] {
        let with_bore = SdfNode::Subtract {
            base: Box::new(bx.clone()),
            cut: Box::new(SdfNode::CylinderZ {
                center: [0.0, 0.0, 0.0],
                radius,
                half_height: 0.04,
                face_base: 10,
            }),
            smooth_k: 0.001,
        };
        let (v, _) = estimate_volume_and_centroid(&with_bore, bounds, 32);
        ensure(v < prev_vol, "volume did not decrease monotonically as bore grew")?;
        prev_vol = v;
    }

    let intersect = SdfNode::Intersect {
        a: Box::new(bx),
        b: Box::new(SdfNode::Sphere {
            center: [0.0, 0.0, 0.0],
            radius: 0.03,
            face_id: 99,
        }),
        smooth_k: 0.0,
    };
    let (vi, _) = estimate_volume_and_centroid(&intersect, bounds, 28);
    let sphere_vol = (4.0 / 3.0) * std::f64::consts::PI * 0.03_f64.powi(3);
    ensure(vi < sphere_vol && vi > 0.5 * sphere_vol, "intersect volume out of expected range")?;

    Ok(())
}

#[test]
fn shape_optimizer_cuts_mass_and_hits_active_stress_constraint() -> Result<(), String> {
    let rho_steel = 7850.0;
    let length = 0.25;
    let moment_nm = 250.0;
    let sigma_allow_mpa = 150.0;
    let min_wall_m = 0.006;

    let mass_fn = |p: &[f64]| -> f64 {
        let (Some(&h), Some(&w)) = (p.first(), p.get(1)) else {
            return 0.0;
        };
        rho_steel * length * h * w
    };

    let stress_mpa_fn = |h: f64, w: f64| -> f64 {
        let z_mod = w * h * h / 6.0;
        (moment_nm / z_mod) * 1e-6
    };

    let cons_fn = |p: &[f64]| -> Vec<f64> {
        let (Some(&h), Some(&w)) = (p.first(), p.get(1)) else {
            return vec![1.0, 1.0];
        };
        vec![stress_mpa_fn(h, w) - sigma_allow_mpa, min_wall_m - w]
    };

    let params = [
        ParamBound {
            name: "h_m".to_owned(),
            value: 0.045,
            min: 0.015,
            max: 0.080,
        },
        ParamBound {
            name: "w_m".to_owned(),
            value: 0.016,
            min: 0.004,
            max: 0.040,
        },
    ];

    let report = optimize_shape_params(&params, mass_fn, cons_fn, 0.2, 240)
        .map_err(|e| format!("optimizer failed: {e}"))?;

    ensure(report.constraints_satisfied, "constraints not satisfied at optimum")?;
    ensure(
        report.final_obj < 0.80 * report.initial_obj,
        "optimizer did not cut mass by more than 20%",
    )?;

    let (Some(&h_opt), Some(&w_opt)) = (report.final_params.first(), report.final_params.get(1))
    else {
        return Err("missing final params".to_owned());
    };
    let final_stress = stress_mpa_fn(h_opt, w_opt);
    ensure(final_stress <= sigma_allow_mpa + 1e-3, "stress constraint violated")?;
    ensure(
        (final_stress - sigma_allow_mpa).abs() < 2.0,
        "optimizer did not land near active stress constraint",
    )?;
    ensure(w_opt >= min_wall_m - 1e-4, "min wall constraint violated")?;
    ensure(report.iterations > 0, "expected at least one iteration")?;

    Ok(())
}

#[test]
fn shape_optimizer_rejects_invalid_inputs() -> Result<(), String> {
    let empty: [ParamBound; 0] = [];
    let r_empty = optimize_shape_params(&empty, |_| 0.0, |_| vec![], 0.1, 10);
    ensure(matches!(r_empty, Err(GeomError::EmptyPointSet)), "expected EmptyPointSet")?;

    let valid = [ParamBound {
        name: "x".to_owned(),
        value: 0.5,
        min: 0.0,
        max: 1.0,
    }];
    let r_step = optimize_shape_params(&valid, |_| 0.0, |_| vec![], 0.0, 10);
    ensure(
        matches!(r_step, Err(GeomError::NonPositiveDimension { .. })),
        "expected NonPositiveDimension",
    )?;

    let inverted = [ParamBound {
        name: "x".to_owned(),
        value: 0.5,
        min: 1.0,
        max: 0.0,
    }];
    let r_inv = optimize_shape_params(&inverted, |_| 0.0, |_| vec![], 0.1, 10);
    ensure(matches!(r_inv, Err(GeomError::InvertedBounds)), "expected InvertedBounds")?;

    Ok(())
}

#[test]
fn shape_optimizer_does_not_hide_nan_constraint() -> Result<(), String> {
    let params = [ParamBound {
        name: "x".to_owned(),
        value: 0.5,
        min: 0.0,
        max: 1.0,
    }];
    let report = optimize_shape_params(
        &params,
        |p| p.first().copied().unwrap_or(0.0),
        |_| vec![f64::NAN],
        0.2,
        20,
    )
    .map_err(|e| format!("optimizer failed: {e}"))?;
    ensure(!report.constraints_satisfied, "NaN constraint must never satisfy feasibility")?;
    ensure(report.final_obj.is_finite(), "final objective must remain finite")?;
    Ok(())
}
