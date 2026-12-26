use arc_design::{Library, design};
use arc_syntax::Source;

use crate::{
    CompiledRules, MatchMode, agrees, agrees_by_name, dead_rule_checks, enforce_must_match,
    judge_compiled,
};

fn build_design(src: &str) -> arc_design::Design {
    let lib = Library::load("sample.arcl", &|name| {
        (name == "sample.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let (built, _) = design(&lib, None).unwrap();
    built
}

#[test]
fn must_match_fails_closed_with_kind_and_field_fixits() {
    let built = build_design(
        r#"arc 0.1.0
part box_demo {
  shaft = cylinder { d = 20 mm, length = 50 mm }
  body = block { length = 40 mm, width = 30 mm, height = 20 mm }
  join shaft on body.top
}
"#,
    );

    let bad_kind = CompiledRules::parse(&Source::new(
        "r.arql",
        r#"arc 0.1.0
rule needs_tube {
  for t in tube
  check t.d > 10 mm
  say "must match: every tube needs od > 10 mm"
}
"#,
    ));
    let judged = judge_compiled(&bad_kind, &built).unwrap();
    assert_eq!(judged.idle.len(), 1);
    let reports = enforce_must_match(&bad_kind, &built, &judged, MatchMode::Declared);
    assert_eq!(reports.len(), 1);
    assert!(reports[0].message.contains("must match"));
    assert!(reports[0].fix.contains("cylinder"));

    let bad_field = CompiledRules::parse(&Source::new(
        "f.arql",
        r#"arc 0.1.0
rule bad_where {
  for c in cylinder
  where c.lengt > 10 mm
  check c.length > 5 mm
  say "must match: check cylinder length"
}
"#,
    ));
    let err_field = judge_compiled(&bad_field, &built).unwrap_err();
    assert!(err_field[0].message.contains("c.lengt"), "{err_field:?}");
    let diag = crate::diagnose_idle(&bad_field.file().rules[0], &built, bad_field.source());
    assert!(diag.message.contains("no field `lengt`"), "{diag:?}");
    assert!(diag.fix.contains("c.length"), "{diag:?}");

    let filtered_out = CompiledRules::parse(&Source::new(
        "w.arql",
        r#"arc 0.1.0
rule all_filtered {
  for c in cylinder
  where c.d > 999 mm
  check c.length > 5 mm
  say "must match: check large cylinders"
}
"#,
    ));
    let judged_filtered = judge_compiled(&filtered_out, &built).unwrap();
    let filtered_reports =
        enforce_must_match(&filtered_out, &built, &judged_filtered, MatchMode::Declared);
    assert_eq!(filtered_reports.len(), 1);
    assert!(filtered_reports[0].fix.contains("filtered out by `where`"));

    let plain_idle = CompiledRules::parse(&Source::new(
        "p.arql",
        r#"arc 0.1.0
rule optional_tube {
  for t in tube
  check t.d > 10 mm
  say "tube diameter rule"
}
"#,
    ));
    let judged_plain = judge_compiled(&plain_idle, &built).unwrap();
    assert!(enforce_must_match(&plain_idle, &built, &judged_plain, MatchMode::Declared).is_empty());
    assert_eq!(
        enforce_must_match(&plain_idle, &built, &judged_plain, MatchMode::All).len(),
        1
    );
}

#[test]
fn detects_tautological_and_constant_rule_checks() {
    let rules = CompiledRules::parse(&Source::new(
        "taut.arql",
        r#"arc 0.1.0
rule r_const {
  for c in cylinder
  check 5 mm > 0 mm
  check c.d == c.d
  check true
  check c.d > 5 mm
}
"#,
    ));
    let reports = dead_rule_checks(&rules);
    assert_eq!(reports.len(), 3, "{reports:?}");
    assert!(reports.iter().any(|r| r.message.contains("constant")));
    assert!(reports.iter().any(|r| r.message.contains("itself")));
    assert!(reports.iter().any(|r| r.message.contains("always true")));
}

#[test]
fn agrees_verifies_relative_discrepancy_and_units() {
    let built = build_design(
        r#"arc 0.1.0
part pair {
  a = block { length = 101.5 mm, width = 20 mm, height = 10 mm }
  b = block { length = 100 mm, width = 20 mm, height = 10 mm }
  join b on a.top
  t_a = 101.5 Nm
  t_b = 100 Nm
  m_len = 1 m
  mm_len = 1005 mm
}
"#,
    );
    let ok = agrees_by_name(&built, "t_a", "t_b", 2.0).unwrap();
    assert!(ok.pass);
    assert!((ok.rel_diff_pct - 1.5).abs() < 1e-6);
    assert!(ok.detail.contains("1.50%"));

    let fail = agrees_by_name(&built, "t_a", "t_b", 1.0).unwrap();
    assert!(!fail.pass);
    assert!((fail.rel_diff_pct - 1.5).abs() < 1e-6);

    let unit_conv = agrees_by_name(&built, "mm_len", "m_len", 1.0).unwrap();
    assert!(unit_conv.pass);
    assert!((unit_conv.rel_diff_pct - 0.5).abs() < 1e-6);

    let mismatch = agrees_by_name(&built, "t_a", "m_len", 5.0);
    assert!(mismatch.is_err());

    let rule = CompiledRules::parse(&Source::new(
        "agrees.arql",
        r#"arc 0.1.0
rule check_pair {
  for p in part
  where p.name == "pair"
  check agrees(p.t_a, p.t_b, 2)
  say "torque models must agree within 2%"
}
"#,
    ));
    let judged = judge_compiled(&rule, &built).unwrap();
    assert_eq!(judged.verdicts.len(), 1);
    assert!(judged.verdicts[0].pass);
    assert!(judged.verdicts[0].discrepancy.is_some());
    let disc = judged.verdicts[0].discrepancy.as_ref().unwrap();
    assert!((disc.rel_diff_pct - 1.5).abs() < 1e-6);

    let q_zero = arc_design::Quantity::length(0.0);
    let zero_ok = agrees("z1", &q_zero, "z2", &q_zero, 0.0).unwrap();
    assert!(zero_ok.pass);
    assert!((zero_ok.rel_diff_pct - 0.0).abs() < 1e-9);
}

#[test]
fn field_refs_reach_every_filter_form() {
    let built = build_design(
        r#"arc 0.1.0
part box_demo {
  shaft = cylinder { d = 20 mm, length = 50 mm }
  body = block { length = 40 mm, width = 30 mm, height = 20 mm }
  join shaft on body.top
}
"#,
    );
    let cases: [(&str, &str); 13] = [
        ("spread", "{ ..c, probe = c.lengt } == { probe = 1 mm }"),
        ("tolerance_sym", "c.lengt +- 1 mm > 0 mm"),
        ("tolerance_asym", "c.lengt +0.03/-0.01 mm > 0 mm"),
        ("convert", "c.lengt as mm > 0 mm"),
        ("comp_body", "[c.lengt for x in 0..2] == [1 mm, 2 mm]"),
        (
            "comp_guard",
            "[x for x in 0..2 if c.lengt > 1 mm] == [1, 2]",
        ),
        ("range", "c.d in c.lengt..10 mm"),
        ("in", "c.lengt in [10 mm, 20 mm]"),
        (
            "match_value",
            "match c.lengt {\n    0..10 mm => true\n    _ => false\n  }",
        ),
        (
            "match_pattern",
            "match c.d {\n    c.lengt..10 mm => true\n    _ => false\n  }",
        ),
        ("coalesce", "c.lengt ?? 0 mm > 1 mm"),
        ("hole_pick", "? in [c.lengt, 20 mm] == 10 mm"),
        ("approx", "c.lengt ~= 10 mm within 1 mm"),
    ];
    for (name, filter) in cases {
        let text = format!(
            "arc 0.1.0\nrule probe_{name} {{\n  for c in cylinder\n  where {filter}\n  check c.length > 5 mm\n  say \"must match: probe\"\n}}\n"
        );
        let rules = CompiledRules::parse(&Source::new("r.arql", &text));
        assert!(rules.reports().is_empty(), "{name}: {:?}", rules.reports());
        let diag = crate::diagnose_idle(&rules.file().rules[0], &built, rules.source());
        assert!(
            diag.message.contains("no field `lengt`"),
            "{name}: {diag:?}"
        );
    }
}

#[test]
fn check_needs_resolves_root_name_prefix() {
    let built = build_design(
        r#"arc 0.1.0
part housing {
  plate = block { length = 40 mm, width = 30 mm, height = 10 mm }
}
"#,
    );
    let spec = Source::new(
        "spec.arql",
        r#"arc 0.1.0
need N1 {
  must = "plate length exceeds 20 mm"
  given_by = "person"
  verified_by = "analysis"
  check = "housing.plate.length > 20 mm"
}
"#,
    );
    let report = crate::check_needs(&built, &spec).unwrap();
    assert_eq!(report.needs.len(), 1);
    assert_eq!(report.needs[0].status, crate::NeedStatus::Satisfied);
}
