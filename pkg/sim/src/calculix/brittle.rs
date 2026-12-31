use crate::calculix::von_mises_stress;
use crate::error::SimError;

const MAX_JACOBI_SWEEPS: usize = 32;
const JACOBI_EPS: f64 = 1e-15;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrittleAssessment {
    pub principal_stresses: [f64; 3],
    pub von_mises: f64,
    pub failure_index: f64,
    pub safety_factor: f64,
    pub passed: bool,
}

fn jacobi_rot_params(dp: f64, dq: f64, apq: f64) -> (f64, f64, f64) {
    let tau = (dq - dp) / (2.0 * apq);
    let denom = tau.abs() + tau.hypot(1.0);
    let t = if tau >= 0.0 { 1.0 / denom } else { -1.0 / denom };
    let c = 1.0 / 1.0_f64.hypot(t);
    let s = t * c;
    (c, s, t)
}

fn sort_desc3(mut a: f64, mut b: f64, mut c: f64) -> [f64; 3] {
    if a < b {
        std::mem::swap(&mut a, &mut b);
    }
    if b < c {
        std::mem::swap(&mut b, &mut c);
    }
    if a < b {
        std::mem::swap(&mut a, &mut b);
    }
    [a, b, c]
}

pub fn principal_stresses(
    sxx: f64,
    syy: f64,
    szz: f64,
    txy: f64,
    tyz: f64,
    txz: f64,
) -> Result<[f64; 3], SimError> {
    for (field, v) in [
        ("stress.sxx", sxx),
        ("stress.syy", syy),
        ("stress.szz", szz),
        ("stress.txy", txy),
        ("stress.tyz", tyz),
        ("stress.txz", txz),
    ] {
        if !v.is_finite() {
            return Err(SimError::NonFinite { field, value: v });
        }
    }
    let scale = sxx
        .abs()
        .max(syy.abs())
        .max(szz.abs())
        .max(txy.abs())
        .max(tyz.abs())
        .max(txz.abs());
    if scale == 0.0 {
        return Ok([0.0, 0.0, 0.0]);
    }
    let mut d0 = sxx / scale;
    let mut d1 = syy / scale;
    let mut d2 = szz / scale;
    let mut o01 = txy / scale;
    let mut o02 = txz / scale;
    let mut o12 = tyz / scale;

    for _ in 0..MAX_JACOBI_SWEEPS {
        let off = o01.abs().max(o02.abs()).max(o12.abs());
        if off <= JACOBI_EPS {
            break;
        }
        if o01.abs() > JACOBI_EPS {
            let (c, s, t) = jacobi_rot_params(d0, d1, o01);
            let a01 = o01;
            d0 -= t * a01;
            d1 += t * a01;
            o01 = 0.0;
            let (r0, r1) = (o02, o12);
            o02 = c * r0 - s * r1;
            o12 = s * r0 + c * r1;
        }
        if o02.abs() > JACOBI_EPS {
            let (c, s, t) = jacobi_rot_params(d0, d2, o02);
            let a02 = o02;
            d0 -= t * a02;
            d2 += t * a02;
            o02 = 0.0;
            let (r0, r2) = (o01, o12);
            o01 = c * r0 - s * r2;
            o12 = s * r0 + c * r2;
        }
        if o12.abs() > JACOBI_EPS {
            let (c, s, t) = jacobi_rot_params(d1, d2, o12);
            let a12 = o12;
            d1 -= t * a12;
            d2 += t * a12;
            o12 = 0.0;
            let (r1, r2) = (o01, o02);
            o01 = c * r1 - s * r2;
            o02 = s * r1 + c * r2;
        }
    }
    Ok(sort_desc3(d0 * scale, d1 * scale, d2 * scale))
}

pub fn modified_mohr_failure_index(
    s1: f64,
    s3: f64,
    s_ut: f64,
    s_uc: f64,
) -> Result<f64, SimError> {
    for (field, v) in [
        ("stress.s1", s1),
        ("stress.s3", s3),
        ("material.s_ut", s_ut),
        ("material.s_uc", s_uc),
    ] {
        if !v.is_finite() {
            return Err(SimError::NonFinite { field, value: v });
        }
    }
    if s_ut <= 0.0 {
        return Err(SimError::InvalidSpec {
            field: "material.s_ut",
            detail: format!("ultimate tensile strength must be > 0, got {s_ut}"),
        });
    }
    if s_uc <= 0.0 || s_uc < s_ut {
        return Err(SimError::InvalidSpec {
            field: "material.s_uc",
            detail: format!("ultimate compressive strength must satisfy s_uc >= s_ut > 0, got {s_uc}"),
        });
    }
    if s1 < s3 {
        return Err(SimError::InvalidSpec {
            field: "stress.principals",
            detail: format!("expected s1 >= s3, got s1={s1}, s3={s3}"),
        });
    }
    let fi = if s1 >= 0.0 && s3 >= 0.0 {
        s1 / s_ut
    } else if s1 >= 0.0 {
        let tension = s1 / s_ut;
        let mixed = ((s_uc - s_ut) / (s_uc * s_ut)) * s1 - s3 / s_uc;
        tension.max(mixed)
    } else {
        -s3 / s_uc
    };
    Ok(fi)
}

pub fn modified_mohr_safety_factor(
    s1: f64,
    s3: f64,
    s_ut: f64,
    s_uc: f64,
) -> Result<f64, SimError> {
    let fi = modified_mohr_failure_index(s1, s3, s_ut, s_uc)?;
    Ok(if fi > 0.0 { 1.0 / fi } else { f64::INFINITY })
}

pub fn assess_brittle_stress(
    stress: [f64; 6],
    s_ut: f64,
    s_uc: f64,
) -> Result<BrittleAssessment, SimError> {
    let [sxx, syy, szz, txy, tyz, txz] = stress;
    let principals = principal_stresses(sxx, syy, szz, txy, tyz, txz)?;
    let fi = modified_mohr_failure_index(principals[0], principals[2], s_ut, s_uc)?;
    let sf = if fi > 0.0 { 1.0 / fi } else { f64::INFINITY };
    let vm = von_mises_stress(sxx, syy, szz, txy, tyz, txz);
    Ok(BrittleAssessment {
        principal_stresses: principals,
        von_mises: vm,
        failure_index: fi,
        safety_factor: sf,
        passed: fi <= 1.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn principal_stresses_invariants_and_special_cases() {
        let cases = [
            [120.0, -30.0, 10.0, 40.0, -15.0, 20.0],
            [0.0, 0.0, 0.0, 100.0, 0.0, 0.0],
            [-50.0, -50.0, -50.0, 0.0, 0.0, 0.0],
            [25.99, 0.0, -95.68, 0.0, 0.0, 0.0],
            [1.0e200, -2.0e200, 0.5e200, 3.0e199, -1.0e199, 2.0e199],
        ];
        for [sxx, syy, szz, txy, tyz, txz] in cases {
            let p_res = principal_stresses(sxx, syy, szz, txy, tyz, txz);
            assert!(p_res.is_ok());
            let Ok([s1, s2, s3]) = p_res else { return };
            assert!(s1 >= s2 && s2 >= s3);
            let i1_raw = sxx + syy + szz;
            let i1_eig = s1 + s2 + s3;
            let scale = sxx
                .abs()
                .max(syy.abs())
                .max(szz.abs())
                .max(txy.abs())
                .max(tyz.abs())
                .max(txz.abs())
                .max(1.0);
            assert!((i1_raw - i1_eig).abs() / scale < 1e-12);
            let vm_raw = von_mises_stress(
                sxx / scale,
                syy / scale,
                szz / scale,
                txy / scale,
                tyz / scale,
                txz / scale,
            );
            let vm_eig = von_mises_stress(s1 / scale, s2 / scale, s3 / scale, 0.0, 0.0, 0.0);
            assert!((vm_raw - vm_eig).abs() < 1e-12);
            let frob_raw = (sxx / scale).powi(2)
                + (syy / scale).powi(2)
                + (szz / scale).powi(2)
                + 2.0 * ((txy / scale).powi(2) + (tyz / scale).powi(2) + (txz / scale).powi(2));
            let frob_eig = (s1 / scale).powi(2) + (s2 / scale).powi(2) + (s3 / scale).powi(2);
            assert!((frob_raw - frob_eig).abs() < 1e-12);
        }
    }

    #[test]
    fn gx15_32_modified_mohr_vs_von_mises_trap() {
        let s_ut = 150.0;
        let s_uc = 600.0;

        let tension_sf = modified_mohr_safety_factor(25.99, 0.0, s_ut, s_uc);
        assert!(tension_sf.is_ok());
        let Ok(sf_t) = tension_sf else { return };
        assert!((sf_t - 5.771_450_557_9).abs() < 1e-4);

        let comp_assess = assess_brittle_stress([0.0, 0.0, -95.68, 0.0, 0.0, 0.0], s_ut, s_uc);
        assert!(comp_assess.is_ok());
        let Ok(comp) = comp_assess else { return };
        let sf_vm_wrong = s_ut / comp.von_mises;
        assert!((comp.safety_factor - 600.0 / 95.68).abs() < 1e-9);
        assert!(comp.safety_factor > 3.9 * sf_vm_wrong);
        assert!(comp.passed);

        let mixed_sf = modified_mohr_safety_factor(25.99, -95.68, s_ut, s_uc);
        assert!(mixed_sf.is_ok());
        let Ok(sf_mix) = mixed_sf else { return };
        let expected_fi = ((s_uc - s_ut) / (s_uc * s_ut)) * 25.99 - (-95.68) / s_uc;
        assert!((sf_mix - 1.0 / expected_fi).abs() < 1e-9);
        assert!(sf_mix < sf_t);

        let corner = modified_mohr_failure_index(s_ut, -s_ut, s_ut, s_uc);
        assert!(corner.is_ok());
        let Ok(fi_corner) = corner else { return };
        assert!((fi_corner - 1.0).abs() < 1e-12);

        let pure_comp_limit = modified_mohr_failure_index(0.0, -s_uc, s_ut, s_uc);
        assert!(pure_comp_limit.is_ok());
        let Ok(fi_comp) = pure_comp_limit else { return };
        assert!((fi_comp - 1.0).abs() < 1e-12);

        let scaled_corner = modified_mohr_safety_factor(75.0, -75.0, s_ut, s_uc);
        assert!(scaled_corner.is_ok());
        let Ok(sf_scaled) = scaled_corner else { return };
        assert!((sf_scaled - 2.0).abs() < 1e-12);
    }

    #[test]
    fn rejects_invalid_strengths_and_order() {
        assert!(matches!(
            modified_mohr_failure_index(10.0, 20.0, 150.0, 600.0),
            Err(SimError::InvalidSpec { field: "stress.principals", .. })
        ));
        assert!(matches!(
            modified_mohr_failure_index(10.0, -10.0, 600.0, 150.0),
            Err(SimError::InvalidSpec { field: "material.s_uc", .. })
        ));
        assert!(matches!(
            modified_mohr_failure_index(10.0, -10.0, 0.0, 600.0),
            Err(SimError::InvalidSpec { field: "material.s_ut", .. })
        ));
    }
}
