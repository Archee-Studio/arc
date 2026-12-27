use arc_design::Check;

use super::extract_value;
use super::identical_constant_check;
use super::margin_of;
use super::parse_measure;
use super::split_cmp;

enum Outcome {
    Pass,
    Fail,
}

fn make_check(path: &str, test: &str, detail: &str, outcome: Outcome) -> Check {
    Check {
        path: path.to_owned(),
        label: None,
        test: test.to_owned(),
        detail: detail.to_owned(),
        say: None,
        pass: matches!(outcome, Outcome::Pass),
        file: "sample.arcl".to_owned(),
        line: 1,
        rests: Vec::new(),
        tried: None,
    }
}

#[test]
fn parses_margins_and_ignores_non_inequalities() {
    let c1 = make_check("a", "x >= 100 mm", "x (102 mm) >= 100 mm", Outcome::Pass);
    let m1 = margin_of(&c1);
    assert!(m1.is_some());
    if let Some(m) = m1 {
        assert!((m.pct - 2.0).abs() < 1e-6);
    }
    let c2 = make_check("b", "x <= 100 mm", "x (80 mm) <= 100 mm", Outcome::Pass);
    let m2 = margin_of(&c2);
    assert!(m2.is_some());
    if let Some(m) = m2 {
        assert!((m.pct - 20.0).abs() < 1e-6);
    }
    let c3 = make_check("c", "x == 100 mm", "x (100 mm) == 100 mm", Outcome::Pass);
    assert!(margin_of(&c3).is_none());
    let c4 = make_check("d", "x >= 100 mm", "x (90 mm) >= 100 mm", Outcome::Fail);
    assert!(margin_of(&c4).is_none());
}

#[test]
fn detects_identical_constant_checks_only() {
    assert!(identical_constant_check(&make_check(
        "a",
        "5 >= 5",
        "5 >= 5",
        Outcome::Pass
    )));
    assert!(identical_constant_check(&make_check(
        "a",
        "10 mm == 10 mm",
        "10 mm == 10 mm",
        Outcome::Pass
    )));
    assert!(!identical_constant_check(&make_check(
        "a",
        "x >= y",
        "x (5) >= y (5)",
        Outcome::Pass
    )));
    assert_eq!(
        split_cmp("gap(a, b) (0.01 mm) < 0.02 mm"),
        Some(("gap(a, b) (0.01 mm)", "<", "0.02 mm"))
    );
    assert_eq!(extract_value("gap(a, b) (0.01 mm)"), ("0.01 mm", false));
    assert_eq!(parse_measure("5 + 3"), None);
    assert_eq!(parse_measure("38.2 MPa"), Some((38.2, "MPa")));
}

#[test]
fn ranks_margins_and_agreements_ascending() {
    let mut design = arc_design::Design {
        arc: "0.1.0".to_owned(),
        file: "m.arcl".to_owned(),
        root: arc_design::Node::told("part", "m".to_owned(), Vec::new()),
        checks: Vec::new(),
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    };
    design.checks = vec![
        make_check("wide", "x >= 100 mm", "x (180 mm) >= 100 mm", Outcome::Pass),
        make_check("tight", "sf >= 1.500", "sf (1.527) >= 1.500", Outcome::Pass),
        make_check("mid", "y <= 100 mm", "y (80 mm) <= 100 mm", Outcome::Pass),
    ];
    let mut trial = make_check("trial", "n <= 4", "n (4) <= 4", Outcome::Pass);
    trial.file = "std/choice.arcl".to_owned();
    design.checks.push(trial);
    let agreement = arc_rules::Agreement {
        left_name: "a.t".to_owned(),
        right_name: "b.t".to_owned(),
        left_value: 101.5,
        right_value: 100.0,
        unit: "Nm".to_owned(),
        abs_diff: 1.5,
        rel_diff_pct: 1.5,
        tol_pct: 2.0,
        pass: true,
        detail: "agrees(a.t, b.t, 2.00%): 101.5 Nm vs 100 Nm (diff 1.50% <= 2.00%)".to_owned(),
    };
    let verdict = arc_rules::Verdict {
        rule: "torque_check".to_owned(),
        on: vec!["pair".to_owned()],
        pass: true,
        detail: agreement.detail.clone(),
        say: None,
        file: "r.arql".to_owned(),
        line: 3,
        rests: Vec::new(),
        reads: Vec::new(),
        margin: Some(0.5),
        gap: None,
        discrepancy: Some(agreement),
    };
    let ranked = super::rank(&design, &[verdict], 10);
    assert_eq!(ranked.len(), 4);
    assert_eq!(ranked[0].source, "agrees");
    assert_eq!(ranked[0].rank, 1);
    assert!((ranked[0].margin_pct - 0.5).abs() < 1e-6);
    assert_eq!(ranked[1].path, "tight");
    assert_eq!(ranked[1].delta_text, "+0.027");
    assert_eq!(ranked[2].path, "mid");
    assert_eq!(ranked[3].path, "wide");
    let mut text = String::new();
    super::show_ranked(&design, &[], &mut text);
    assert!(
        text.contains("1.  +1.8%  tight: 1.527 >= 1.5 (+0.027)"),
        "{text}"
    );
}
