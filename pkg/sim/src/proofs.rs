use crate::calculix::brittle::{modified_mohr_failure_index, principal_stresses};
use crate::calculix::cert::{EQUILIBRIUM_TOL, ResidualCert};
use crate::von_mises_stress;

#[kani::proof]
fn verify_von_mises_non_negative_and_finite() {
    let sxx: f64 = kani::any();
    let syy: f64 = kani::any();
    let szz: f64 = kani::any();
    let sxy: f64 = kani::any();
    let syz: f64 = kani::any();
    let sxz: f64 = kani::any();
    kani::assume((-1.0e12..=1.0e12).contains(&sxx));
    kani::assume((-1.0e12..=1.0e12).contains(&syy));
    kani::assume((-1.0e12..=1.0e12).contains(&szz));
    kani::assume((-1.0e12..=1.0e12).contains(&sxy));
    kani::assume((-1.0e12..=1.0e12).contains(&syz));
    kani::assume((-1.0e12..=1.0e12).contains(&sxz));
    let vm = von_mises_stress(sxx, syy, szz, sxy, syz, sxz);
    assert!(vm.is_finite());
    assert!(vm >= 0.0);
}

#[kani::proof]
fn verify_von_mises_hydrostatic_zero() {
    let p: f64 = kani::any();
    kani::assume((-1.0e12..=1.0e12).contains(&p));
    let vm = von_mises_stress(p, p, p, 0.0, 0.0, 0.0);
    assert!(vm == 0.0);
}

#[kani::proof]
fn verify_modified_mohr_non_negative_and_ordered() {
    let s1: f64 = kani::any();
    let s3: f64 = kani::any();
    let s_ut: f64 = kani::any();
    let s_uc: f64 = kani::any();
    kani::assume((-1.0e9..=1.0e9).contains(&s1));
    kani::assume((-1.0e9..=1.0e9).contains(&s3));
    kani::assume(s1 >= s3);
    kani::assume((1.0..=1.0e9).contains(&s_ut));
    kani::assume((1.0..=1.0e9).contains(&s_uc));
    kani::assume(s_uc >= s_ut);
    if let Ok(fi) = modified_mohr_failure_index(s1, s3, s_ut, s_uc) {
        assert!(fi.is_finite());
        assert!(fi >= 0.0);
    }
}

#[kani::proof]
fn verify_residual_cert_enforces_tolerance() {
    let q_in: f64 = kani::any();
    let q_out: f64 = kani::any();
    kani::assume((0.0..=1.0e9).contains(&q_in));
    kani::assume((0.0..=1.0e9).contains(&q_out));
    if let Ok(cert) = ResidualCert::certify_thermal(q_in, q_out) {
        assert!(cert.sealed_ok);
        if let Some(res) = cert.thermal_residual {
            assert!(res.is_finite() && res >= 0.0 && res <= EQUILIBRIUM_TOL);
        }
    }
}

#[kani::proof]
fn verify_principal_stresses_ordered_and_finite() {
    let sxx: f64 = kani::any();
    let syy: f64 = kani::any();
    let szz: f64 = kani::any();
    kani::assume((-1.0e9..=1.0e9).contains(&sxx));
    kani::assume((-1.0e9..=1.0e9).contains(&syy));
    kani::assume((-1.0e9..=1.0e9).contains(&szz));
    if let Ok([s1, s2, s3]) = principal_stresses(sxx, syy, szz, 0.0, 0.0, 0.0) {
        assert!(s1.is_finite() && s2.is_finite() && s3.is_finite());
        assert!(s1 >= s2 && s2 >= s3);
    }
}
