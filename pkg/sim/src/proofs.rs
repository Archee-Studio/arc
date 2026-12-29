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
