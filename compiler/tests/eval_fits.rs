use arc_compiler::eval::{EvalConfig, EvalError, EvaluatedPart, eval_program};

fn run(members: &str) -> Result<EvaluatedPart, EvalError> {
    let source = format!("part Pin(d: Length = 40 mm @ g6) {{\n{members}\n}}\n");
    let read = |path: &str| (path == "pin.arcl").then(|| source.clone());
    eval_program("pin.arcl", "Pin", &[], &read, &EvalConfig::default())
}

fn holds(members: &str) {
    let part = run(members);
    let rules = part.as_ref().map(|part| part.invariants.iter().map(|rule| rule.passed).collect::<Vec<_>>());
    assert!(
        matches!(&rules, Ok(all) if !all.is_empty() && all.iter().all(|passed| *passed)),
        "{members}\n{rules:?}"
    );
}

#[test]
fn a_clearance_fit_has_the_limits_of_iso_286() {
    holds("bore = 40 mm @ H7\nrequire bore.min == 40 mm\nrequire bore.max == 40.025 mm\nrequire bore.nominal == 40 mm");
    holds("require d.min == 39.975 mm\nrequire d.max == 39.991 mm\nrequire d.nominal == 40 mm");
    holds("bore = 40 mm @ H7\nrequire abs(bore.min - d.max - 9 um) < 1 nm\nrequire abs(bore.max - d.min - 50 um) < 1 nm");
}

#[test]
fn an_interference_fit_has_the_limits_of_iso_286() {
    holds("pin = 40 mm @ p6\nrequire pin.min == 40.026 mm\nrequire pin.max == 40.042 mm");
    holds("bore = 40 mm @ H7\npin = 40 mm @ p6\nrequire pin.min > bore.max\nrequire abs(pin.max - bore.min - 42 um) < 1 nm");
}

#[test]
fn a_transition_fit_has_the_limits_of_iso_286() {
    holds("pin = 40 mm @ k6\nrequire pin.min == 40.002 mm\nrequire pin.max == 40.018 mm");
    holds("bore = 40 mm @ H7\npin = 40 mm @ k6\nrequire pin.max > bore.min && pin.min < bore.max");
    holds("bore = 40 mm @ K7\nrequire bore.min == 39.982 mm\nrequire bore.max == 40.007 mm");
}

#[test]
fn a_size_with_a_tolerance_keeps_its_nominal_and_its_unit() {
    holds("a = 80 mm (+0.025 mm / -0.005 mm)\nrequire a.nominal == 80 mm\nrequire a.max == 80.025 mm\nrequire a.min == 79.995 mm");
    holds("a = 40 mm +- 0.1 mm\nb = 2 * a + 5 mm\nrequire b.nominal == 85 mm\nrequire b.max == 85.2 mm\nrequire b.min == 84.8 mm");
}

#[test]
fn a_rule_on_a_size_with_a_tolerance_holds_for_the_whole_range() {
    holds("a = 40 mm +- 0.1 mm\nrequire a <= 40.1 mm\nrequire a < 40.2 mm\nrequire !(a < 40.05 mm)\nrequire !(a > 40.05 mm)\nrequire a in 39 mm..41 mm");
}

#[test]
fn a_size_without_limits_says_what_is_missing() {
    let told = |members: &str, wanted: &str| {
        let got = run(members).map(|_| ()).map_err(|err| err.to_string());
        assert!(matches!(&got, Err(text) if text.contains(wanted)), "{members}\n{got:?}");
    };
    told("a = 40 mm\nb = a.min", "`.min` needs a size with a tolerance or a fit");
    told("a = 40 mm @ H7/k6\nb = a.min", "give the hole `40 mm @ H7` and the shaft `40 mm @ k6`");
    told("a = 600 mm @ H7\nb = a.min", "ends at 500 mm");
    told("a = 40 mm +- 0.1 mm\nb = a + 1 kg", "");
}
