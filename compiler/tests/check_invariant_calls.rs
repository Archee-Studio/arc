use arc_compiler::air::SemVer;
use arc_compiler::check::{CheckError, compile_unit};
use arc_kernel::units::Dims;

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
fn local_invariant_callable_in_part_test_and_other_invariant() {
    let src = r#"arcl 0.1.0

pub invariant chatter_slenderness_ok(overhang: Length, dia: Length, max_ld: f64) {
    overhang / dia <= max_ld
}

pub invariant nyquist_ok(f_sig: Frequency, f_sample: Frequency) {
    f_sample >= 2 * f_sig
}

pub invariant combined_ok(overhang: Length, dia: Length, f_sig: Frequency, f_sample: Frequency) {
    chatter_slenderness_ok(overhang, dia, 4) && nyquist_ok(f_sig, f_sample)
}

pub part spindle_setup(overhang: Length, dia: Length, f_sig: Frequency, f_sample: Frequency) {
    let ok: Bool = chatter_slenderness_ok(overhang, dia, 4)
    let pred = nyquist_ok
    let pred_ok: Bool = pred(f_sig, f_sample)
    let piped_ok: Bool = f_sig |> nyquist_ok(f_sample)
    invariant ok && pred_ok && piped_ok
    invariant chatter_slenderness_ok(30 mm, 10 mm, 4)
    invariant nyquist_ok(f_sample: 1000 Hz, f_sig: 20 Hz)
    invariant combined_ok(overhang, dia, f_sig, f_sample)
}

test "composable invariant predicates" {
    invariant chatter_slenderness_ok(30 mm, 10 mm, 4)
    invariant !chatter_slenderness_ok(50 mm, 10 mm, 4)
    invariant nyquist_ok(20 Hz, 1000 Hz)
}
"#;
    check_ok("inv_local", &[("main.arcl", src)]);
}

#[test]
fn imported_invariant_callable_and_aliased_across_modules() {
    let rules = r#"arcl 0.1.0

pub invariant nyquist_ok(f_sig: Frequency, f_sample: Frequency) {
    f_sample >= 2 * f_sig
}

pub invariant chatter_slenderness_ok(overhang: Length, dia: Length, max_ld: f64 = 4.0) {
    overhang / dia <= max_ld
}
"#;
    let main = r#"arcl 0.1.0
use rules.{nyquist_ok, chatter_slenderness_ok as slenderness_ok}

pub part rig() {
    let s: Bool = slenderness_ok(30 mm, 10 mm)
    let n: Bool = nyquist_ok(20 Hz, 1000 Hz)
    invariant s && n
}

test "imported predicates" {
    invariant slenderness_ok(30 mm, 10 mm, 4)
    invariant nyquist_ok(20 Hz, 1000 Hz)
}
"#;
    check_ok(
        "inv_imported",
        &[("rules.arcl", rules), ("main.arcl", main)],
    );

    let bad_alias = r#"arcl 0.1.0
use rules.{chatter_slenderness_ok as slenderness_ok}

pub part bad_rig() {
    invariant slenderness_ok(30 Hz, 10 mm, 4)
}
"#;
    assert!(matches!(
        check_err(
            "inv_alias_bad_unit",
            &[("rules.arcl", rules), ("main.arcl", bad_alias)]
        ),
        CheckError::DimensionMismatch {
            op: "call",
            lhs: Dims::LENGTH,
            rhs: Dims::FREQUENCY,
            ..
        }
    ));
}

#[test]
fn rejects_wrong_units_return_type_and_arity_on_invariant_calls() {
    let header = r#"arcl 0.1.0

pub invariant nyquist_ok(f_sig: Frequency, f_sample: Frequency) {
    f_sample >= 2 * f_sig
}
"#;

    let bad_unit = format!(
        "{header}\npub part p() {{\n    invariant nyquist_ok(20 mm, 1000 Hz)\n}}\n"
    );
    assert!(matches!(
        check_err("inv_bad_unit", &[("main.arcl", &bad_unit)]),
        CheckError::DimensionMismatch {
            op: "call",
            lhs: Dims::FREQUENCY,
            rhs: Dims::LENGTH,
            ..
        }
    ));

    let bad_pipe_unit = format!(
        "{header}\npub part p() {{\n    invariant (20 mm) |> nyquist_ok(1000 Hz)\n}}\n"
    );
    assert!(matches!(
        check_err("inv_bad_pipe_unit", &[("main.arcl", &bad_pipe_unit)]),
        CheckError::DimensionMismatch {
            op: "|>",
            lhs: Dims::FREQUENCY,
            rhs: Dims::LENGTH,
            ..
        }
    ));

    let bad_fn_val_unit = format!(
        "{header}\npub part p() {{\n    let pred = nyquist_ok\n    invariant pred(20 mm, 1000 Hz)\n}}\n"
    );
    assert!(matches!(
        check_err("inv_bad_val_unit", &[("main.arcl", &bad_fn_val_unit)]),
        CheckError::DimensionMismatch {
            op: "call",
            lhs: Dims::FREQUENCY,
            rhs: Dims::LENGTH,
            ..
        }
    ));

    let bad_ret = format!(
        "{header}\npub part p() {{\n    let x: Length = nyquist_ok(20 Hz, 1000 Hz)\n}}\n"
    );
    assert!(matches!(
        check_err("inv_bad_ret", &[("main.arcl", &bad_ret)]),
        CheckError::TypeMismatch { .. }
    ));

    let too_few = format!(
        "{header}\npub part p() {{\n    invariant nyquist_ok(20 Hz)\n}}\n"
    );
    assert!(matches!(
        check_err("inv_too_few", &[("main.arcl", &too_few)]),
        CheckError::TypeMismatch { .. }
    ));

    let too_many = format!(
        "{header}\npub part p() {{\n    invariant nyquist_ok(20 Hz, 1000 Hz, 50 Hz)\n}}\n"
    );
    assert!(matches!(
        check_err("inv_too_many", &[("main.arcl", &too_many)]),
        CheckError::TypeMismatch { .. }
    ));

    let unknown_named = format!(
        "{header}\npub part p() {{\n    invariant nyquist_ok(freq: 20 Hz, f_sample: 1000 Hz)\n}}\n"
    );
    assert!(matches!(
        check_err("inv_unknown_named", &[("main.arcl", &unknown_named)]),
        CheckError::TypeMismatch { .. }
    ));

    let repeated_named = format!(
        "{header}\npub part p() {{\n    invariant nyquist_ok(20 Hz, f_sig: 30 Hz)\n}}\n"
    );
    assert!(matches!(
        check_err("inv_repeated_named", &[("main.arcl", &repeated_named)]),
        CheckError::TypeMismatch { .. }
    ));
}
