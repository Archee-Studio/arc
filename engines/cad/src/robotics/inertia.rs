use crate::robotics::error::RoboticsError;
use crate::robotics::model::{InertiaTensor, Inertial};

const SYMMETRY_EPS: f64 = 1e-9;
const TRIANGLE_EPS: f64 = 1e-9;
const JACOBI_TOL: f64 = 1e-15;
const JACOBI_MAX_SWEEPS: usize = 64;

fn jacobi_pair(app: f64, aqq: f64, apq: f64) -> (f64, f64) {
    let diff = aqq - app;
    let t = if apq.abs() <= JACOBI_TOL * (app.abs() + aqq.abs()).max(1.0) {
        0.0
    } else if diff.abs() < 1e-18 {
        if apq >= 0.0 { 1.0 } else { -1.0 }
    } else {
        let phi = diff / (2.0 * apq);
        let mag = phi.abs() + (phi * phi + 1.0).sqrt();
        if phi >= 0.0 { 1.0 / mag } else { -1.0 / mag }
    };
    let c = 1.0 / (t * t + 1.0).sqrt();
    let s = t * c;
    (c, s)
}

pub(crate) fn sym_eigen_desc<const N: usize>(mut a: [[f64; N]; N]) -> [f64; N] {
    for _ in 0..JACOBI_MAX_SWEEPS {
        let mut p_best = 0_usize;
        let mut q_best = 1_usize;
        let mut max_off = 0.0_f64;
        let mut diag_sum = 0.0_f64;
        for (i, row) in a.iter().enumerate() {
            diag_sum += row.get(i).copied().unwrap_or(0.0).abs();
            for (j, val) in row.iter().enumerate().skip(i + 1) {
                let mag = val.abs();
                if mag > max_off {
                    max_off = mag;
                    p_best = i;
                    q_best = j;
                }
            }
        }
        if N < 2 || max_off <= JACOBI_TOL * diag_sum.max(1.0) {
            break;
        }
        let app = a.get(p_best).and_then(|r| r.get(p_best)).copied().unwrap_or(0.0);
        let aqq = a.get(q_best).and_then(|r| r.get(q_best)).copied().unwrap_or(0.0);
        let apq = a.get(p_best).and_then(|r| r.get(q_best)).copied().unwrap_or(0.0);
        let (c, s) = jacobi_pair(app, aqq, apq);
        let t = if c.abs() > 0.0 { s / c } else { 0.0 };
        let new_app = app - t * apq;
        let new_aqq = aqq + t * apq;

        for k in 0..N {
            if k == p_best || k == q_best {
                continue;
            }
            let akp = a.get(k).and_then(|r| r.get(p_best)).copied().unwrap_or(0.0);
            let akq = a.get(k).and_then(|r| r.get(q_best)).copied().unwrap_or(0.0);
            let nkp = c * akp - s * akq;
            let nkq = s * akp + c * akq;
            if let Some(rk) = a.get_mut(k) {
                if let Some(cell) = rk.get_mut(p_best) {
                    *cell = nkp;
                }
                if let Some(cell) = rk.get_mut(q_best) {
                    *cell = nkq;
                }
            }
            if let Some(rp) = a.get_mut(p_best)
                && let Some(cell) = rp.get_mut(k)
            {
                *cell = nkp;
            }
            if let Some(rq) = a.get_mut(q_best)
                && let Some(cell) = rq.get_mut(k)
            {
                *cell = nkq;
            }
        }
        if let Some(rp) = a.get_mut(p_best) {
            if let Some(cell) = rp.get_mut(p_best) {
                *cell = new_app;
            }
            if let Some(cell) = rp.get_mut(q_best) {
                *cell = 0.0;
            }
        }
        if let Some(rq) = a.get_mut(q_best) {
            if let Some(cell) = rq.get_mut(q_best) {
                *cell = new_aqq;
            }
            if let Some(cell) = rq.get_mut(p_best) {
                *cell = 0.0;
            }
        }
    }

    let mut vals = [0.0_f64; N];
    for (i, slot) in vals.iter_mut().enumerate() {
        *slot = a.get(i).and_then(|r| r.get(i)).copied().unwrap_or(0.0);
    }
    vals.sort_by(|x, y| y.total_cmp(x));
    vals
}

#[must_use]
pub fn principal_moments(tensor: &InertiaTensor) -> [f64; 3] {
    let (sxy, sxz, syz) = tensor.symmetrized_off_diag();
    let mat = [
        [tensor.ixx, sxy, sxz],
        [sxy, tensor.iyy, syz],
        [sxz, syz, tensor.izz],
    ];
    let [hi, mid, lo] = sym_eigen_desc(mat);
    [lo, mid, hi]
}

pub fn validate_inertia(link_name: &str, inertial: &Inertial) -> Result<(), RoboticsError> {
    if !inertial.mass_kg.is_finite() || inertial.mass_kg <= 0.0 {
        return Err(RoboticsError::NonPositiveMass {
            link: link_name.to_owned(),
            mass_kg: inertial.mass_kg,
        });
    }
    if !inertial.com.is_finite() || !inertial.inertia_tensor.is_finite() {
        return Err(RoboticsError::NonFiniteInertia {
            link: link_name.to_owned(),
        });
    }
    let delta = inertial.inertia_tensor.max_asymmetry();
    if delta > SYMMETRY_EPS {
        return Err(RoboticsError::AsymmetricInertia {
            link: link_name.to_owned(),
            delta,
        });
    }
    let t = &inertial.inertia_tensor;
    let (sxy, sxz, syz) = t.symmetrized_off_diag();
    if t.ixx <= 0.0 {
        return Err(RoboticsError::NonPositiveDefiniteInertia {
            link: link_name.to_owned(),
            minor: 1,
            value: t.ixx,
        });
    }
    let m2 = t.ixx * t.iyy - sxy * sxy;
    if m2 <= 0.0 {
        return Err(RoboticsError::NonPositiveDefiniteInertia {
            link: link_name.to_owned(),
            minor: 2,
            value: m2,
        });
    }
    let m3 = t.ixx * (t.iyy * t.izz - syz * syz)
        - sxy * (sxy * t.izz - syz * sxz)
        + sxz * (sxy * syz - t.iyy * sxz);
    if m3 <= 0.0 {
        return Err(RoboticsError::NonPositiveDefiniteInertia {
            link: link_name.to_owned(),
            minor: 3,
            value: m3,
        });
    }
    let [i0, i1, i2] = principal_moments(t);
    if i0 <= 0.0 {
        return Err(RoboticsError::NonPositiveDefiniteInertia {
            link: link_name.to_owned(),
            minor: 3,
            value: i0,
        });
    }
    if i0 + i1 + TRIANGLE_EPS < i2 {
        return Err(RoboticsError::InertiaTriangleViolation {
            link: link_name.to_owned(),
            detail: "principal moments fail I1 + I2 >= I3",
        });
    }
    if t.ixx + t.iyy + TRIANGLE_EPS < t.izz
        || t.iyy + t.izz + TRIANGLE_EPS < t.ixx
        || t.izz + t.ixx + TRIANGLE_EPS < t.iyy
    {
        return Err(RoboticsError::InertiaTriangleViolation {
            link: link_name.to_owned(),
            detail: "diagonal moments fail triangle inequality",
        });
    }
    Ok(())
}
