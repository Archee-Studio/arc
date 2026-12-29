use arc_compiler::air::SemVer;
use arc_compiler::check::{CheckError, compile_unit};

fn check_ok(pkg: &str, sources: &[(&str, &str)]) {
    if let Err(err) = compile_unit(pkg, SemVer::new(0, 1, 0), sources) {
        unreachable!("{pkg} should pass compile_unit, got: {err}");
    }
}

fn check_err(pkg: &str, sources: &[(&str, &str)]) -> CheckError {
    match compile_unit(pkg, SemVer::new(0, 1, 0), sources) {
        Ok(_) => unreachable!("{pkg} should fail compile_unit"),
        Err(err) => err,
    }
}

#[test]
fn affine_temperature_add_fails() {
    let src = r#"arcl 0.1.0

pub part p() {
    let bad = 20 degC + 20 degC
}
"#;
    let err = check_err("affine_add", &[("main.arcl", src)]);
    assert!(matches!(err, CheckError::TypeMismatch { .. }));

    let annot_src = r#"arcl 0.1.0

pub part p() {
    let a: Temperature = 20 degC
    let b: Temperature = 25 degC
    let bad = a + b
}
"#;
    let annot_err = check_err("affine_add_annot", &[("main.arcl", annot_src)]);
    assert!(matches!(annot_err, CheckError::TypeMismatch { .. }));
}

#[test]
fn affine_temperature_mul_div_pow_neg_fail() {
    let mul_src = r#"arcl 0.1.0

pub part p() {
    let bad = 20 degC * 2
}
"#;
    assert!(matches!(
        check_err("affine_mul", &[("main.arcl", mul_src)]),
        CheckError::TypeMismatch { .. }
    ));

    let lmul_src = r#"arcl 0.1.0

pub part p() {
    let bad = 2 * 20 degC
}
"#;
    assert!(matches!(
        check_err("affine_lmul", &[("main.arcl", lmul_src)]),
        CheckError::TypeMismatch { .. }
    ));

    let div_src = r#"arcl 0.1.0

pub part p() {
    let bad = 20 degC / 2
}
"#;
    assert!(matches!(
        check_err("affine_div", &[("main.arcl", div_src)]),
        CheckError::TypeMismatch { .. }
    ));

    let pow_unit_src = r#"arcl 0.1.0

pub part p() {
    let bad = 20 degC ^ 2
}
"#;
    assert!(matches!(
        check_err("affine_pow_unit", &[("main.arcl", pow_unit_src)]),
        CheckError::UnknownUnit { .. }
    ));

    let pow_src = r#"arcl 0.1.0

pub part p() {
    let t = 20 degC
    let bad = t ^ 2
}
"#;
    assert!(matches!(
        check_err("affine_pow", &[("main.arcl", pow_src)]),
        CheckError::TypeMismatch { .. }
    ));

    let neg_src = r#"arcl 0.1.0

pub part p() {
    let t = 20 degC
    let bad = -t
}
"#;
    assert!(matches!(
        check_err("affine_neg", &[("main.arcl", neg_src)]),
        CheckError::TypeMismatch { .. }
    ));

    let sub_from_linear_src = r#"arcl 0.1.0

pub part p() {
    let bad = 5 K - 20 degC
}
"#;
    assert!(matches!(
        check_err("affine_sub_linear", &[("main.arcl", sub_from_linear_src)]),
        CheckError::TypeMismatch { .. }
    ));
}

#[test]
fn affine_temperature_diff_shift_and_compare_succeed() {
    let src = r#"arcl 0.1.0

pub part p() {
    let delta = 20 degC - 10 degC
    let doubled_delta = delta * 2
    let shifted = 20 degC + 5 K
    let shifted_rev = 5 K + 20 degC
    let cooled = shifted - 2 K
    let neg_lit = -30 degC
    let t_ann: Temperature = cooled
    invariant doubled_delta > 0 K
    invariant shifted_rev > neg_lit
    invariant t_ann >= 20 degC
    invariant 20 degC > 10 degC
}
"#;
    check_ok("affine_ok", &[("main.arcl", src)]);
}

#[test]
fn affine_temperature_shift_stays_affine() {
    let src = r#"arcl 0.1.0

pub part p() {
    let shifted = 20 degC + 5 K
    let bad = shifted * 2
}
"#;
    assert!(matches!(
        check_err("affine_shifted_mul", &[("main.arcl", src)]),
        CheckError::TypeMismatch { .. }
    ));
}
