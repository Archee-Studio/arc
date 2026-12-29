use arc_compiler::lint::{LintConfig, LintRuleId, lint_file, lint_named_file};

const STD_ENV_AMBIENT: &str = include_str!("../../std/env/ambient.arcl");
const STD_ENV_FLUID: &str = include_str!("../../std/env/fluid.arcl");
const STD_ENV_SHOP: &str = include_str!("../../std/env/shop.arcl");
const STD_ENV_CODE: &str = include_str!("../../std/env/code.arcl");
const STD_MATH_MECH: &str = include_str!("../../std/math/mechanics.arcl");
const STD_MATH_ELEC: &str = include_str!("../../std/math/elec.arcl");
const STD_PORTS: &str = include_str!("../../std/core/ports.arcl");
const STD_NORM: &str = include_str!("../../std/core/norm.arcl");
const STD_PKG: &str = include_str!("../../std/package.arcl");
const SAMPLE_PKG: &str = r#"package {
    name: "sample.unit"
    version: "0.1.0"
    grants: []
    deps: ["std", "pkg.iso"]
}
"#;
const SAMPLE_WS: &str = r#"workspace sample_ws {
    name: "sample_ws"
    version: "0.1.0"
    grants: []
    members: ["std", "std/norms/iso"]
}
"#;

#[test]
fn all_std_and_manifest_files_lint_clean_with_zero_structural_findings() {
    let config = LintConfig::new();
    let files = [
        ("std/env/ambient.arcl", STD_ENV_AMBIENT),
        ("std/env/fluid.arcl", STD_ENV_FLUID),
        ("std/env/shop.arcl", STD_ENV_SHOP),
        ("std/env/code.arcl", STD_ENV_CODE),
        ("std/math/mechanics.arcl", STD_MATH_MECH),
        ("std/math/elec.arcl", STD_MATH_ELEC),
        ("std/core/ports.arcl", STD_PORTS),
        ("std/core/norm.arcl", STD_NORM),
        ("std/package.arcl", STD_PKG),
        ("sample/package.arcl", SAMPLE_PKG),
        ("sample/workspace.arcl", SAMPLE_WS),
    ];

    for (name, src) in files {
        let rep = lint_named_file(name, src, &config);
        assert_eq!(rep.parse_error_count, 0, "{name} parse errors");
        assert_eq!(
            rep.count_of(LintRuleId::UnsettledAssumption),
            0,
            "{name} assumed"
        );
        assert_eq!(
            rep.count_of(LintRuleId::UndatedNormCitation),
            0,
            "{name} undated/conflict"
        );
        assert_eq!(
            rep.count_of(LintRuleId::DuplicateConnection),
            0,
            "{name} duplicate connection"
        );
        assert_eq!(
            rep.count_of(LintRuleId::UnconstrainedSolveVar),
            0,
            "{name} unconstrained solve"
        );
        assert_eq!(
            rep.count_of(LintRuleId::EmptyInvariantBlock),
            0,
            "{name} empty invariant"
        );
    }
}

#[test]
fn catches_undated_assumed_and_edition_conflicts_across_all_positions() {
    let src = r#"pub part NestedAudit(
    p_def: Pressure = 1 MPa per "ISO 286-2:2010#Table-1",
    p_ass: Pressure = 2 MPa per assumed("param estimate"),
    p_und: Pressure = 3 MPa per "TCVN 5575#7.4.1",
) {
    let a: Pressure = p_def per assumed("let estimate")
    let b: Pressure = p_ass per "ISO 286-2#Table-2"
    require a + b + p_und > 0 MPa per "ISO 286-2:2022#Table-3", "nested conflict"
    if a > 0 MPa {
        let c: Pressure = 4 MPa per assumed("then estimate")
        let d: Pressure = c per "ASME BPVC-VIII-1#UG-27"
        require d > 0 MPa per "ISO 286-2:2018#Table-4", "then conflict"
    } else {
        let e: Pressure = 5 MPa per assumed("else estimate")
        require e > 0 MPa per "TCVN 2737#10.2", "else undated"
    }
}

pub fn top_inv(x: Pressure = 1 MPa per assumed("inv param")) -> Bool per "EN 1993-1-1#6.3" {
    x > 0 MPa
}

test "top_prop" (x: Pressure in 1 MPa..2 MPa) per "ISO 286-2:2024#Table-5" {
    x > 0 MPa
}

pub part AuditSpec(x: Pressure) per "TCVN 5575:2012#7.4.1" {
    require x > 0 MPa per "IPC-2221B#6.1", "spec inv undated"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.parse_error_count, 0);
    assert_eq!(rep.count_of(LintRuleId::UnsettledAssumption), 5);
    assert_eq!(rep.count_of(LintRuleId::UndatedNormCitation), 9);

    for f in &rep.findings {
        let span = f.diagnostic.span.as_ref();
        assert!(span.is_some(), "missing span for {}", f.diagnostic.code);
        if let Some(s) = span {
            assert!(s.line >= 1 && s.col >= 1, "zero line/col for {}", f.diagnostic.code);
            assert!(s.end > s.start, "zero-width span for {}", f.diagnostic.code);
        }
    }
}

#[test]
fn l002_through_l007_emit_non_zero_spans_and_targeted_fixes() {
    let src = r#"pub part SpanCheck(x: Pressure = 1 MPa per assumed("tbd")) {
    port a: Duct(x, 1 kg/s, 300 K)
    port b: Duct(x, 1 kg/s, 300 K)
    let unused_val: Pressure = 2 MPa per "ISO 286-2#Table-1"
    free_len: Length
    join a, b
    join a, b
    require {}
}
pub fn empty_top(v: Pressure) -> Bool {}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.parse_error_count, 0);
    for rule in LintRuleId::ALL {
        if rule == LintRuleId::MagicFloatApprox {
            continue;
        }
        assert!(rep.count_of(rule) >= 1, "expected finding for {rule}");
    }
    for f in &rep.findings {
        let span = f.diagnostic.span.as_ref();
        assert!(span.is_some(), "missing span for {}", f.rule);
        if let Some(s) = span {
            assert!(s.line >= 1 && s.col >= 1, "bad line/col for {}", f.rule);
            assert!(s.end > s.start, "zero-width span for {}", f.rule);
        }
    }

    let unused_fix = rep
        .findings
        .iter()
        .find(|f| f.rule == LintRuleId::UnusedPrivateBinding)
        .and_then(|f| f.diagnostic.fix.as_ref());
    assert!(unused_fix.is_some());
    if let Some(fx) = unused_fix {
        assert_eq!(fx.replacement, "_unused_val");
        assert_eq!(fx.span.end.saturating_sub(fx.span.start), "unused_val".len());
    }

    let empty_top_fix = rep
        .findings
        .iter()
        .filter(|f| f.rule == LintRuleId::EmptyInvariantBlock)
        .find(|f| f.diagnostic.message.contains("empty"))
        .and_then(|f| f.diagnostic.fix.as_ref());
    assert!(empty_top_fix.is_some());
    if let Some(fx) = empty_top_fix {
        assert_eq!(fx.replacement, "{ true }");
        assert_eq!(fx.span.end.saturating_sub(fx.span.start), 2);
    }
}

#[test]
fn solve_var_in_then_branch_is_not_satisfied_by_else_branch() {
    let src = r#"pub part BranchSolve(flag: Bool = true) {
    if flag {
        x: Length in 0 m..1 m
    } else {
        require x == 0.5 m
    }
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.parse_error_count, 0);
    assert_eq!(rep.count_of(LintRuleId::UnconstrainedSolveVar), 1);
}

#[test]
fn binding_referenced_only_in_per_expr_is_marked_used() {
    let src = r#"pub part PerRef(ref_std: NormStandard) {
    let local_std = ref_std
    let x: Length = 10 mm per local_std.clause("7.4.1")
    require x > 0 mm, "positive"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.parse_error_count, 0);
    assert_eq!(rep.count_of(LintRuleId::UnusedPrivateBinding), 0);
}

#[test]
fn audits_multi_citation_origin_meta_new_members_and_exprs() {
    let src = r#"pub type bar = 100 kPa
pub trait HasOut {
    type Output
    fn scale(x: Length) -> Length { x }
}
pub layer DefaultOut: HasOut {
    fn scale(x: Length) -> Length { x }
}
pub part NewFeatures(a: Length = 10 mm, b: Length = 20 mm) {
    let meta_note = "verified"
    let p: Pressure = 101 kPa per ["ISO 286-2:2010#Table-1", "TCVN 5575#7.4.1", "ISO 286-2:2022#Table-2"] @ "sha256:abc"
    let p_meta: Pressure = 101 kPa per given("ISO 286-2:2010#Table-1", note: meta_note)
    let raw_s = r"hello"
    let asym: Length = 20 mm (+0.1/-0.2)
    let cast_p = p
    let anch = asym#top
    let tol = 0.05 mm
    let g0 = 5 mm
    let _unused_check = raw_s
    x: Length in 1 mm..10 mm
    require g0 > 0 mm
    require x == a && tol > 0 mm
    require asym > 0 mm && anch > 0 mm
    port p_in: Duct(p, 1 kg/s, 300 K)
    port p_out: Duct(p, 1 kg/s, 300 K)
    join p_in#top, p_out#a
    join p_in#top, p_out#a
    @bom(group: meta_note)
    join p_in, p_out on asym { clearance = tol }
    require b > 0 mm, "used"
    let m = match k_val(x) {
        { val: v } if v > 0 mm => v,
        0.0..=1.0 => 1 mm,
        _ => a,
    }
    let q = all(for i in 0..3 { i >= 0 })
    require cast_p > 0 kPa && p_meta > 0 kPa && m >= 0 mm && q, "all used"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.parse_error_count, 0, "parse errors in NewFeatures");
    assert_eq!(rep.count_of(LintRuleId::UndatedNormCitation), 2);
    assert_eq!(rep.count_of(LintRuleId::DuplicateConnection), 1);
    assert_eq!(rep.count_of(LintRuleId::UnusedPrivateBinding), 0);
    assert_eq!(rep.count_of(LintRuleId::UnconstrainedSolveVar), 0);
    for f in &rep.findings {
        if f.rule == LintRuleId::UndatedNormCitation
            && let Some(fix) = &f.diagnostic.fix
        {
            assert!(
                !fix.replacement.starts_with("per "),
                "multi-citation fix must replace only the string token: {}",
                fix.replacement
            );
        }
    }
}

#[test]
fn visits_grouped_join_entries_placed_and_factored_unit() {
    let src = r#"//! Module summary for ergonomic syntax.
pub part ErgoAssembly() {
    let base_a = 10 mm
    let base_b = 20 mm
    let host = 30 mm
    let preload_val = 5 N
    let inner_len = 2
    let placed_len = [inner_len, 1] mm
    let placed_item = mk(base_a) on host {
        preload = {
            let p_inner = preload_val per assumed("placed opt guess")
            p_inner
        }
    }
    join on host {
        base_b {
            preload = {
                let j_inner = placed_val_used per "ISO 286-2#Table-1"
                j_inner
            }
        }
    }
    let placed_val_used = 4 N
    let bad = [10, 2] mm per assumed("factored guess")
    require placed_len != bad && placed_item != bad, "ok"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.parse_error_count, 0, "parse errors: {:?}", rep.findings);
    assert_eq!(rep.count_of(LintRuleId::UnusedPrivateBinding), 0);
    assert_eq!(rep.count_of(LintRuleId::UnsettledAssumption), 2);
    assert_eq!(rep.count_of(LintRuleId::UndatedNormCitation), 1);
}

#[test]
fn l008_flags_repeating_rationals_and_pi_without_flagging_measured_constants() {
    let src = r#"pub part MagicCheck() {
    let exp_taper: Ratio = 3.3333333333333335
    let two_thirds: Ratio = 0.6666666666666666
    let one_sixth: Ratio = 0.16666666666666666
    let one_seventh: Ratio = 0.14285714285714285
    let one_ninth: Ratio = 0.1111111111111111
    let pi_approx: Ratio = 3.141592653589793
    let pi_short10: Ratio = 3.1415926535
    let g_std: Ratio = 9.80665
    let p_atm: Ratio = 101.325
    let tiny: Ratio = 0.000195
    let mass_g: Ratio = 479.02
    let eff: Ratio = 0.960294
    require exp_taper + two_thirds + one_sixth + one_seventh + one_ninth + pi_approx + pi_short10 + g_std + p_atm + tiny + mass_g + eff > 0, "ok"
}
"#;
    let rep = lint_file(src, &LintConfig::new());
    assert_eq!(rep.parse_error_count, 0, "parse errors: {:?}", rep.findings);
    assert_eq!(rep.error_count, 0);
    assert_eq!(rep.count_of(LintRuleId::MagicFloatApprox), 7);

    let replacements: Vec<&str> = rep
        .findings
        .iter()
        .filter(|f| f.rule == LintRuleId::MagicFloatApprox)
        .filter_map(|f| f.diagnostic.fix.as_ref().map(|fx| fx.replacement.as_str()))
        .collect();
    assert_eq!(
        replacements,
        vec!["10 / 3", "2 / 3", "1 / 6", "1 / 7", "1 / 9", "pi", "pi"]
    );
    for f in rep
        .findings
        .iter()
        .filter(|f| f.rule == LintRuleId::MagicFloatApprox)
    {
        assert_eq!(f.diagnostic.code, "ARC-L008");
        assert!(f.diagnostic.span.is_some());
    }
}

#[test]
fn block_and_branch_shadows_do_not_leak_and_fixes_stay_valid() {
    let block_src = r#"pub part BlockShadow() {
    let x = 10
    let y = {
        let x = 20
        x + 1
    }
    z: Length in 0 m..1 m
    require y > 0 && {
        let z = 0.5 m
        z > 0 m
    }, "ok"
}
"#;
    let block_rep = lint_file(block_src, &LintConfig::new());
    assert_eq!(block_rep.parse_error_count, 0);
    assert_eq!(block_rep.count_of(LintRuleId::UnusedPrivateBinding), 1);
    assert_eq!(block_rep.count_of(LintRuleId::UnconstrainedSolveVar), 1);

    let branch_src = r#"pub part BranchShadow(flag: Bool = true) {
    x: Length in 0 m..1 m
    if flag {
        let x: Length = 0.5 m
        require x == 0.5 m
    }
}
"#;
    let branch_rep = lint_file(branch_src, &LintConfig::new());
    assert_eq!(branch_rep.parse_error_count, 0);
    assert_eq!(branch_rep.count_of(LintRuleId::UnconstrainedSolveVar), 1);

    let solve_fix_src = r#"pub part SolveFixes() {
    a: Length in 2 mm..14 mm
    b: Length
    require b == 10 mm
}
"#;
    let solve_rep = lint_file(solve_fix_src, &LintConfig::new());
    assert_eq!(solve_rep.parse_error_count, 0);
    let fix_a = solve_rep
        .findings
        .iter()
        .find(|f| f.rule == LintRuleId::UnconstrainedSolveVar && f.diagnostic.message.contains("`a`"))
        .and_then(|f| f.diagnostic.fix.as_ref());
    assert!(fix_a.is_some_and(|fx| fx.replacement.contains("a: Length in 2 mm..14 mm")));
    let fix_b = solve_rep
        .findings
        .iter()
        .find(|f| f.rule == LintRuleId::UnconstrainedSolveVar && f.diagnostic.message.contains("`b`"))
        .and_then(|f| f.diagnostic.fix.as_ref());
    assert!(fix_b.is_some_and(|fx| fx.replacement == " in 0..1"));

    let connect_src = r#"pub part MultiConnect() {
    port a: Duct(1 MPa, 1 kg/s, 300 K)
    port b: Duct(1 MPa, 1 kg/s, 300 K)
    port c: Duct(1 MPa, 1 kg/s, 300 K)
    join a, b, c
    join a, b, c
}
"#;
    let conn_rep = lint_file(connect_src, &LintConfig::new());
    assert_eq!(conn_rep.parse_error_count, 0);
    let conn_fix = conn_rep
        .findings
        .iter()
        .find(|f| f.rule == LintRuleId::DuplicateConnection)
        .and_then(|f| f.diagnostic.fix.as_ref());
    assert!(conn_fix.is_some_and(|fx| fx.replacement.is_empty()));

    let ident_src = r#"pub part IdentFix(s: Pair) {
    let proof = 1
    let { x: y, z: x } = s
    require y > 0, "ok"
}
"#;
    let ident_rep = lint_file(ident_src, &LintConfig::new());
    assert_eq!(ident_rep.parse_error_count, 0);
    let proof_fix = ident_rep
        .findings
        .iter()
        .find(|f| {
            f.rule == LintRuleId::UnusedPrivateBinding
                && f.diagnostic.message.contains("`proof`")
        })
        .and_then(|f| f.diagnostic.fix.as_ref());
    assert!(proof_fix.is_some_and(|fx| ident_src.rfind("proof") == Some(fx.span.start)));
    let x_fix = ident_rep
        .findings
        .iter()
        .find(|f| {
            f.rule == LintRuleId::UnusedPrivateBinding && f.diagnostic.message.contains("`x`")
        })
        .and_then(|f| f.diagnostic.fix.as_ref());
    assert!(x_fix.is_some_and(|fx| ident_src.find("z: x").map(|p| p + 3) == Some(fx.span.start)));

    let prec_src = r#"pub part MagicPrec() {
    let a = 1 / 0.3333333333333333
    let b = 2 ^ 0.6666666666666666
    let c = 0.6666666666666666 ^ 2
    require a + b + c > 0, "ok"
}
"#;
    let prec_rep = lint_file(prec_src, &LintConfig::new());
    assert_eq!(prec_rep.parse_error_count, 0);
    let precs: Vec<&str> = prec_rep
        .findings
        .iter()
        .filter(|f| f.rule == LintRuleId::MagicFloatApprox)
        .filter_map(|f| f.diagnostic.fix.as_ref().map(|fx| fx.replacement.as_str()))
        .collect();
    assert_eq!(precs, vec!["(1 / 3)", "(2 / 3)", "(2 / 3)"]);

    let attr_src = r#"@note(val: 0.3333333333333333)
pub part TopAttr() {
    require true, "ok"
}
"#;
    let attr_rep = lint_file(attr_src, &LintConfig::new());
    assert_eq!(attr_rep.parse_error_count, 0);
    assert_eq!(attr_rep.count_of(LintRuleId::MagicFloatApprox), 1);
}
