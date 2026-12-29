use arc_compiler::lint::{
    LintConfig, LintRuleId, RatchetBudget, RatchetVerdict, RuleLevel, compare_ratchet, lint_file,
    lint_named_file,
};
use arc_sys::io::Severity;

const PUMP_SNIPPET: &str = r#"arcl 0.1.0
pub part PumpStage(
    stage_rise: Pressure = 12.95 MPa assumed "preliminary head",
    delta_p: Pressure = 14 MPa assumed "seal differential",
) {
    port suction: Duct(0.45 MPa, 42 kg/s, 90.19 K)
    port discharge: Duct(13.4 MPa, 42 kg/s, 91 K)
    connect suction -> discharge
    let wall: Length = 6 mm per "NASA-STD-5012B:2019#4.2"
    invariant stage_rise > 0 MPa && delta_p > 0 MPa && wall >= 2 mm, "bounds"
}
"#;
const ARM_SNIPPET: &str = r#"arcl 0.1.0
pub part ArmJoint(
    torque: Torque = 65 N*m/rad assumed "actuator sizing",
) {
    let bore: Length = 20 mm per "ISO 286-2:2010#Table-1"
    invariant torque > 0 N*m/rad && bore > 0 mm, "bounds"
}
"#;
const PCB_SNIPPET: &str = r#"arcl 0.1.0
pub part PowerRail(
    v_in: Voltage = 28 V given "bus spec",
    i_load: Current = 1.2 A assumed "MCU load",
    r_hi: Resistance = 40.2 kOhm +- 1% assumed "divider top",
    r_lo: Resistance = 10 kOhm +- 1% assumed "divider bot",
    r_pu: Resistance = 4.7 kOhm assumed "I2C pullup",
    c_filt: Capacitance = 10 uF assumed "bulk cap",
) {
    let clr: Length = 0.65 mm per "IPC-2221B:2012#Table-6-1"
    invariant v_in > 0 V && i_load > 0 A && r_hi > 0 kOhm && r_lo > 0 kOhm && r_pu > 0 kOhm && c_filt > 0 uF && clr >= 0.1 mm, "bounds"
}
"#;
const TOWER_SNIPPET: &str = r#"arcl 0.1.0
pub part TowerBay(
    self_weight: Force = 120 kN assumed "preliminary dead load",
) {
    let lam: f64 = 43.3 per "TCVN 5575:2012#7.4.1"
    invariant self_weight > 0 kN && lam > 0, "bounds"
}
"#;

#[test]
fn real_machines_parse_and_lint_cleanly_on_structural_rules() {
    let config = LintConfig::new();
    let cases = [
        ("pump.arcl", PUMP_SNIPPET, 2usize, 0usize),
        ("arm.arcl", ARM_SNIPPET, 1usize, 0usize),
        ("pcb.arcl", PCB_SNIPPET, 5usize, 0usize),
        ("tower.arcl", TOWER_SNIPPET, 1usize, 0usize),
    ];

    for (name, src, expected_assumed, expected_undated) in cases {
        let report = lint_named_file(name, src, &config);
        assert_eq!(report.parse_error_count, 0, "{name} parse errors");
        assert_eq!(report.count_of(LintRuleId::MissingHeader), 0, "{name} header");
        assert_eq!(
            report.count_of(LintRuleId::UnsettledAssumption),
            expected_assumed,
            "{name} assumed"
        );
        assert_eq!(
            report.count_of(LintRuleId::UndatedNormCitation),
            expected_undated,
            "{name} undated"
        );
        assert_eq!(
            report.count_of(LintRuleId::DuplicateConnection),
            0,
            "{name} duplicate connection"
        );
        assert_eq!(
            report.count_of(LintRuleId::UnconstrainedSolveVar),
            0,
            "{name} unconstrained solve"
        );
        assert_eq!(
            report.count_of(LintRuleId::EmptyInvariantBlock),
            0,
            "{name} empty invariant"
        );
        assert_eq!(report.error_count, 0, "{name} default mode has no errors");
        for finding in &report.findings {
            let span = finding.diagnostic.span.as_ref();
            assert!(span.is_some(), "{name} finding missing span");
            if finding.rule == LintRuleId::UnsettledAssumption {
                assert!(
                    finding.diagnostic.fix.is_none(),
                    "{name} unsettled assumption must not emit autofix"
                );
            } else {
                assert!(finding.diagnostic.fix.is_some(), "{name} finding missing fix");
            }
        }
    }
}

#[test]
fn strict_release_promotes_assumptions_and_undated_citations_to_errors() {
    let strict = LintConfig::strict_release();

    let pump_report = lint_named_file("pump.arcl", PUMP_SNIPPET, &strict);
    assert_eq!(pump_report.error_count, 2);
    assert!(pump_report.has_errors());
    assert!(pump_report.findings.iter().all(|f| {
        if f.rule == LintRuleId::UnsettledAssumption {
            f.diagnostic.severity == Severity::Error
        } else {
            f.diagnostic.severity == Severity::Warning
        }
    }));

    let pcb_report = lint_named_file("pcb.arcl", PCB_SNIPPET, &strict);
    assert_eq!(pcb_report.error_count, 5);
    assert!(pcb_report.has_errors());

    let src = r#"arcl 0.1.0
pub part Volute(
    p_drop: Pressure = 0.5 MPa assumed "preliminary inlet loss",
) {
    let wall: Length = 6 mm per "ASME BPVC-VIII-1#UG-27"
    invariant wall >= 2 mm, "shell thickness floor"
}
"#;
    let rep = lint_file(src, &strict);
    assert_eq!(rep.count_of(LintRuleId::UnsettledAssumption), 1);
    assert_eq!(rep.count_of(LintRuleId::UndatedNormCitation), 1);
    assert_eq!(rep.error_count, 2);
    assert!(
        rep.findings
            .iter()
            .filter(|f| matches!(
                f.rule,
                LintRuleId::UnsettledAssumption | LintRuleId::UndatedNormCitation
            ))
            .all(|f| f.diagnostic.severity == Severity::Error)
    );
}

#[test]
fn rule_l001_missing_header() {
    let src = r#"pub part ShaftSeal(d: Length = 40 mm) {
    invariant d >= 20 mm, "bore floor"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.count_of(LintRuleId::MissingHeader), 1);
    let diag = rep
        .findings
        .iter()
        .find(|f| f.rule == LintRuleId::MissingHeader)
        .map(|f| &f.diagnostic);
    assert!(diag.is_some());
    if let Some(d) = diag {
        assert_eq!(d.code, "ARC-L001");
        assert_eq!(d.span.as_ref().map(|s| (s.line, s.col)), Some((1, 1)));
        assert!(d.fix.as_ref().is_some_and(|fx| fx.replacement.contains("arcl 0.1.0")));
    }
}

#[test]
fn rule_l002_unsettled_assumption_and_allow_override() {
    let src = r#"arcl 0.1.0
pub part InducerStage(loss: Pressure = 0.25 MPa assumed "CFD pending") {
    invariant loss >= 0 MPa, "non-negative drop"
}
"#;
    let warn_rep = lint_file(src, &LintConfig::new());
    assert_eq!(warn_rep.count_of(LintRuleId::UnsettledAssumption), 1);
    assert_eq!(warn_rep.warning_count, 1);
    assert_eq!(warn_rep.error_count, 0);
    assert!(
        warn_rep
            .findings
            .iter()
            .all(|f| f.diagnostic.fix.is_none())
    );

    let deny_cfg = LintConfig::new().with_rule(LintRuleId::UnsettledAssumption, RuleLevel::Deny);
    let deny_rep = lint_file(src, &deny_cfg);
    assert_eq!(deny_rep.error_count, 1);
    assert_eq!(deny_rep.warning_count, 0);

    let allow_cfg = LintConfig::new().with_rule(LintRuleId::UnsettledAssumption, RuleLevel::Allow);
    let allow_rep = lint_file(src, &allow_cfg);
    assert_eq!(allow_rep.total_findings(), 0);
}

#[test]
fn rule_l003_undated_and_malformed_norm_citations() {
    let src = r#"arcl 0.1.0
pub part BearingSeat(d: Length = 40 mm @ H7/k6 per "ISO 286-2#Table-1") {
    let cap: Stress = 310 MPa per "NOTASTANDARD"
    invariant d >= 20 mm && cap > 0 MPa, "dated citations required"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.count_of(LintRuleId::UndatedNormCitation), 2);
    assert!(rep.findings.iter().all(|f| f.diagnostic.code == "ARC-L003"));
    assert!(rep.findings.iter().all(|f| f.diagnostic.fix.is_some()));
}

#[test]
fn rule_l004_unused_private_binding_and_underscore_opt_out() {
    let src = r#"arcl 0.1.0
pub part ValveBody(flow: MassFlow = 42 kg/s) {
    let unused_margin: Pressure = 2 MPa
    let _reserved_margin: Pressure = 1 MPa
    let used_flow: MassFlow = flow
    invariant used_flow >= 10 kg/s, "flow floor"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.count_of(LintRuleId::UnusedPrivateBinding), 1);
    if let Some(f) = rep.findings.first() {
        assert_eq!(f.diagnostic.code, "ARC-L004");
        assert!(f.diagnostic.message.contains("unused_margin"));
    }
}

#[test]
fn rule_l005_duplicate_connection() {
    let src = r#"arcl 0.1.0
pub part CryoLoop(flow: MassFlow = 42 kg/s) {
    port suction: Duct(0.45 MPa, flow, 90.19 K)
    port discharge: Duct(2.1 MPa, flow, 90.6 K)
    connect suction -> discharge
    connect suction -> discharge
    invariant flow > 0 kg/s, "positive flow"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.count_of(LintRuleId::DuplicateConnection), 1);
    if let Some(f) = rep.findings.first() {
        assert_eq!(f.diagnostic.code, "ARC-L005");
        assert!(f.diagnostic.message.contains("suction -> discharge"));
    }
}

#[test]
fn rule_l006_unconstrained_solve_var() {
    let src = r#"arcl 0.1.0
pub part VoluteShell(p: Pressure = 28 MPa, inner_r: Length = 80 mm) {
    solve wall_unbounded: Length
    solve wall_free: Length in 2 mm..14 mm
    solve wall_ok: Length in 2 mm..14 mm
    eq p * inner_r / wall_ok == 690 MPa
    eq p * inner_r / wall_unbounded == 690 MPa
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.count_of(LintRuleId::UnconstrainedSolveVar), 2);
    assert!(
        rep.findings
            .iter()
            .any(|f| f.diagnostic.message.contains("wall_unbounded"))
    );
    assert!(
        rep.findings
            .iter()
            .any(|f| f.diagnostic.message.contains("wall_free"))
    );
}

#[test]
fn declarative_forward_reference_marks_private_binding_used() {
    let src = r#"arcl 0.1.0
pub part ForwardRefStage(base: Pressure = 10 MPa) {
    let total_p: Pressure = base + delta_p
    let delta_p: Pressure = 2 MPa
    invariant total_p >= 12 MPa, "forward reference resolves"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.count_of(LintRuleId::UnusedPrivateBinding), 0);
}

#[test]
fn rule_l007_empty_invariant_block() {
    let src = r#"arcl 0.1.0
pub spec EmptyTurbopumpSpec per "NASA-STD-5012B:2019#4.2" {
}

pub invariant empty_guard(x: Pressure) {
}

pub prop empty_prop(x: Pressure in 1 MPa..10 MPa) {
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.count_of(LintRuleId::EmptyInvariantBlock), 3);
    assert!(rep.findings.iter().all(|f| f.diagnostic.code == "ARC-L007"));
}

#[test]
fn ratchet_allows_improvements_and_refuses_any_per_rule_regression() {
    let config = LintConfig::new();
    let pcb_budget = RatchetBudget::from_report(&lint_named_file("pcb.arcl", PCB_SNIPPET, &config));
    let tower_budget = RatchetBudget::from_report(&lint_named_file("tower.arcl", TOWER_SNIPPET, &config));

    let same = compare_ratchet(&pcb_budget, &pcb_budget);
    assert!(same.is_pass());
    assert!(same.improved().is_empty());

    let improved_budget = pcb_budget
        .clone()
        .with_rule_count(LintRuleId::UnsettledAssumption, 3)
        .with_totals(pcb_budget.total_errors, pcb_budget.total_warnings.saturating_sub(2));
    let improved = compare_ratchet(&pcb_budget, &improved_budget);
    assert!(improved.is_pass());
    assert_eq!(improved.improved().len(), 1);

    let shifted = pcb_budget
        .clone()
        .with_rule_count(LintRuleId::UnsettledAssumption, 1)
        .with_rule_count(LintRuleId::UndatedNormCitation, 1)
        .with_totals(0, pcb_budget.total_warnings.saturating_sub(3));
    let regressed = compare_ratchet(&pcb_budget, &shifted);
    assert!(!regressed.is_pass());
    match regressed {
        RatchetVerdict::Regressed {
            regressions,
            improved,
            total_delta,
            ..
        } => {
            assert_eq!(regressions.len(), 1);
            assert_eq!(regressions.first().map(|r| r.rule), Some(LintRuleId::UndatedNormCitation));
            assert_eq!(improved.len(), 1);
            assert!(total_delta < 0);
        }
        RatchetVerdict::Pass { .. } => {
            assert!(tower_budget.total() == usize::MAX);
        }
    }

    let strict_err = pcb_budget.clone().with_totals(1, pcb_budget.total_warnings);
    assert!(!compare_ratchet(&pcb_budget, &strict_err).is_pass());
}

#[test]
fn first_class_norm_bodies_lint_cleanly_and_flag_undated_or_conflicting_editions() {
    let clean_src = r#"arcl 0.1.0
pub part FiveNormAssembly() {
    let bore: Length = 40 mm @ H7/k6 per "ISO 286-2:2010#Table-1"
    let tol: Length = 0.05 mm per "TCVN 2261:1977#4"
    let datum: Length = 12 mm per "ASME Y14.5:2018#3"
    let duty: Ratio = 1.0 per "IEC 60034-1:2022#4"
    let clr: Length = 0.65 mm per "IPC 2221B:2012#6.3"
    invariant bore > 0 mm && tol > 0 mm && datum > 0 mm && duty > 0 && clr > 0 mm, "ok"
}
"#;
    let strict = LintConfig::strict_release();
    let clean = lint_named_file("five_norms.arcl", clean_src, &strict);
    assert_eq!(clean.parse_error_count, 0);
    assert_eq!(clean.error_count, 0);
    assert_eq!(clean.count_of(LintRuleId::UndatedNormCitation), 0);
    assert_eq!(clean.count_of(LintRuleId::UnsettledAssumption), 0);

    let bad_src = r#"arcl 0.1.0
pub part FiveNormAudit() {
    let a1: Length = 12 mm per "ASME Y14.5#3"
    let a2: Length = 12 mm per "ASME Y14.5:2018#3"
    let a3: Length = 12 mm per "ASME Y14.5:2009#3"
    let e1: Ratio = 1.0 per "IEC 60034-1#4"
    let e2: Ratio = 1.0 per "IEC 60034-1:2022#4"
    let e3: Ratio = 1.0 per "IEC 60034-1:2017#4"
    let p1: Length = 0.65 mm per "IPC 2221B#6.3"
    let p2: Length = 0.65 mm per "IPC 2221B:2012#6.3"
    let p3: Length = 0.65 mm per "IPC 2221B:2020#6.3"
    invariant a1 + a2 + a3 + p1 + p2 + p3 > 0 mm && e1 + e2 + e3 > 0, "ok"
}
"#;
    let bad = lint_named_file("five_norms_audit.arcl", bad_src, &strict);
    assert_eq!(bad.parse_error_count, 0);
    assert_eq!(bad.count_of(LintRuleId::UndatedNormCitation), 6);
    assert_eq!(bad.error_count, 6);
    assert!(
        bad.findings
            .iter()
            .filter(|f| f.rule == LintRuleId::UndatedNormCitation)
            .all(|f| f.diagnostic.severity == Severity::Error && f.diagnostic.fix.is_some())
    );
}
