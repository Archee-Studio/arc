use std::collections::BTreeMap;

use arc_syntax::{Expr, Member, Source};

use super::bnb::{MAX_BOXES, ProofVerdict, ProveConfig, prove_expr, prove_expr_with_config};
use super::cert::{
    CertificateInput, ClashEntry, M6Summary, MarginEntry, ProofSummary, SCHEMA_VERSION,
    build_certificate, verify_certificate_hash,
};
use super::corners::{
    MAX_CORNER_VARS, StackTerm, eval_corners, eval_corners_with_config, fit_interval,
    tolerance_stack,
};
use super::interval::{Interval, IntervalError};
use super::sat::sat_check;

fn parse_first_check(src: &str) -> Expr {
    let source = Source::new("test.arcl", src.to_owned());
    let (file, reports) = arc_syntax::parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    for part in file.parts {
        for member in part.members {
            if let Member::Check { test, .. } = member {
                return test;
            }
        }
    }
    panic!("no check found in source");
}

fn parse_all_checks(src: &str) -> Vec<Expr> {
    let source = Source::new("test.arcl", src.to_owned());
    let (file, reports) = arc_syntax::parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    let mut out = Vec::new();
    for part in file.parts {
        for member in part.members {
            if let Member::Check { test, .. } = member {
                out.push(test);
            }
        }
    }
    out
}

#[test]
fn interval_arithmetic_sound_outward_rounding() {
    let a = Interval::new(1.0, 2.0).unwrap();
    let b = Interval::new(-3.0, 4.0).unwrap();

    let sum = a.add(b).unwrap();
    assert!(sum.lo < -2.0 && sum.hi > 6.0);

    let diff = a.sub(b).unwrap();
    assert!(diff.lo < -3.0 && diff.hi > 5.0);

    let prod = a.mul(b).unwrap();
    assert!(prod.lo < -6.0 && prod.hi > 8.0);

    assert_eq!(a.div(b), Err(IntervalError::DivisionByZero));
    assert_eq!(
        Interval::new(-1.0, 2.0).unwrap().sqrt(),
        Err(IntervalError::Domain("sqrt of negative interval"))
    );

    let p = Interval::new(-2.0, 3.0).unwrap();
    let sq = p.pow_int(2).unwrap();
    assert_eq!(sq.lo, 0.0);
    assert!(sq.hi > 9.0);

    let s = Interval::new(0.0, std::f64::consts::PI)
        .unwrap()
        .sin()
        .unwrap();
    assert!(s.lo <= 0.0 && (s.hi - 1.0).abs() < 1e-15);

    let c = Interval::new(0.0, std::f64::consts::PI)
        .unwrap()
        .cos()
        .unwrap();
    assert!((c.lo + 1.0).abs() < 1e-15 && (c.hi - 1.0).abs() < 1e-15);

    let h = Interval::new(3.0, 3.0)
        .unwrap()
        .hypot(Interval::new(4.0, 4.0).unwrap())
        .unwrap();
    assert!(h.lo <= 5.0 && h.hi >= 5.0);
}

#[test]
fn bnb_proves_valid_inequality_and_finds_counterexample() {
    let expr = parse_first_check("arc 0.1.0\npart p {\n  check x * x - 4 * x + 5 >= 0.5\n}\n");
    let bounds = vec![("x".to_owned(), Interval::new(-2.0, 6.0).unwrap())];
    let verdict = prove_expr(&expr, &bounds, MAX_BOXES);
    assert!(
        matches!(verdict, ProofVerdict::Proved { .. }),
        "expected Proved, got {verdict:?}"
    );

    let tangent = parse_first_check("arc 0.1.0\npart p {\n  check x * x - 4 * x + 5 >= 1\n}\n");
    let tangent_verdict = prove_expr(&tangent, &bounds, 64);
    assert!(
        !matches!(tangent_verdict, ProofVerdict::Counterexample { .. }),
        "tangent point must not produce false Counterexample, got {tangent_verdict:?}"
    );

    let bad_expr = parse_first_check("arc 0.1.0\npart p {\n  check x * x - 4 * x + 3 >= 0\n}\n");
    let bad_verdict = prove_expr(&bad_expr, &bounds, MAX_BOXES);
    assert!(
        matches!(bad_verdict, ProofVerdict::Counterexample { .. }),
        "expected Counterexample, got {bad_verdict:?}"
    );
}

#[test]
fn bnb_fails_closed_on_singularity_and_budget() {
    let sing_expr = parse_first_check("arc 0.1.0\npart p {\n  check 1 / (x * x) > 0\n}\n");
    let bounds = vec![("x".to_owned(), Interval::new(-1.0, 1.0).unwrap())];
    let verdict = prove_expr(&sing_expr, &bounds, 16);
    assert!(
        matches!(verdict, ProofVerdict::Undecided { .. }),
        "expected Undecided on zero-straddling division, got {verdict:?}"
    );

    let div_expr = parse_first_check("arc 0.1.0\npart p {\n  check 1 / x > 0\n}\n");
    let div_verdict = prove_expr(&div_expr, &bounds, 16);
    assert!(
        matches!(div_verdict, ProofVerdict::Counterexample { .. }),
        "expected Counterexample on negative side of 1/x > 0, got {div_verdict:?}"
    );
}

#[test]
fn sat_check_detects_contradictory_bounds() {
    let checks = parse_all_checks(
        "arc 0.1.0\npart p {\n  check d >= 50 mm\n  check d <= 40 mm\n  check w >= 10 mm\n  check w <= 20 mm\n}\n",
    );
    let refs: Vec<&Expr> = checks.iter().collect();
    let conflicts = sat_check(&refs, &BTreeMap::new());
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].variable, "d");
    assert_eq!(conflicts[0].lower, 50.0);
    assert_eq!(conflicts[0].upper, 40.0);
}

#[test]
fn corners_and_tolerance_stack_and_iso_fit() {
    let iv = fit_interval(40.0, "H7/g6").unwrap();
    assert!(
        iv.lo > 0.0 && iv.hi > iv.lo,
        "expected clearance fit: {iv:?}"
    );

    let expr = parse_first_check("arc 0.1.0\npart p {\n  check a + b + c >= 29.0\n}\n");
    let bounds = vec![
        ("a".to_owned(), Interval::new(9.8, 10.2).unwrap()),
        ("b".to_owned(), Interval::new(9.8, 10.2).unwrap()),
        ("c".to_owned(), Interval::new(9.8, 10.2).unwrap()),
    ];
    let report = eval_corners(&expr, &bounds);
    assert!(report.passed);
    assert_eq!(report.method, "exhaustive_corners");
    assert_eq!(report.corners_checked, 8);
    assert!((report.min_margin.unwrap() - 0.4).abs() < 1e-6);

    let many_bounds: Vec<(String, Interval)> = (0..=MAX_CORNER_VARS)
        .map(|i| (format!("x{i}"), Interval::new(0.0, 1.0).unwrap()))
        .collect();
    let fallback = eval_corners(&expr, &many_bounds);
    assert_eq!(fallback.method, "interval_bnb");

    let tight_cfg = ProveConfig::default()
        .with_max_boxes(2048)
        .with_max_corner_vars(4);
    let five_bounds: Vec<(String, Interval)> = (0..5)
        .map(|i| (format!("x{i}"), Interval::new(0.0, 1.0).unwrap()))
        .collect();
    let configured = eval_corners_with_config(&expr, &five_bounds, tight_cfg);
    assert_eq!(configured.method, "interval_bnb");

    let stack = tolerance_stack(&[
        StackTerm {
            name: "a".to_owned(),
            sign: 1.0,
            nominal: 10.0,
            lower_tol: -0.1,
            upper_tol: 0.1,
        },
        StackTerm {
            name: "b".to_owned(),
            sign: 1.0,
            nominal: 20.0,
            lower_tol: -0.2,
            upper_tol: 0.2,
        },
    ])
    .unwrap();
    assert!((stack.nominal - 30.0).abs() < 1e-12);
    assert!(stack.worst_lo < 29.7 && stack.worst_hi > 30.3);
    assert!(stack.rss_lo > stack.worst_lo && stack.rss_hi < stack.worst_hi);
}

#[test]
fn certificate_hash_verifies_and_detects_tampering() {
    let mut cert = build_certificate(CertificateInput {
        model_sha256: "abc123".to_owned(),
        passed: true,
        checks_total: 2,
        checks_passed: 2,
        clashes: vec![ClashEntry {
            a: "part_a".to_owned(),
            b: "part_b".to_owned(),
            at: [0.0, 0.0, 0.0],
            depth_mm: Some(3.0),
            escape: Some("move part_a by +3.5 mm along +Z (depth 3.0 mm)".to_owned()),
        }],
        interval_proofs: vec![ProofSummary {
            path: "p".to_owned(),
            check: "x >= 0".to_owned(),
            method: "interval_bnb".to_owned(),
            status: "proved".to_owned(),
            boxes_checked: 1,
            min_margin: Some(1.0),
            detail: "proved".to_owned(),
        }],
        m6_audit: Some(M6Summary {
            clean: true,
            total: 0,
            balloon_overlaps: 0,
            text_overlaps: 0,
            frame_touches: 0,
            duplicate_overprints: 0,
        }),
        headroom_top: vec![MarginEntry {
            rank: 1,
            path: "p".to_owned(),
            detail: "x >= 0".to_owned(),
            margin_pct: 10.0,
            delta: 1.0,
        }],
    });
    assert_eq!(cert.schema_version, SCHEMA_VERSION);
    assert!(verify_certificate_hash(&cert));
    cert.passed = false;
    assert!(!verify_certificate_hash(&cert));
}

#[test]
fn tolerance_variables_feed_fit_interval_and_stack_bounds() {
    let sym = fit_interval(315.0, "+-0.05 mm").unwrap();
    assert!((sym.lo - 314.95).abs() < 1e-9 && (sym.hi - 315.05).abs() < 1e-9);
    let asym = fit_interval(100.0, "+0.03/-0.01 mm").unwrap();
    assert!((asym.lo - 99.99).abs() < 1e-9 && (asym.hi - 100.03).abs() < 1e-9);

    let stack = tolerance_stack(&[
        StackTerm {
            name: "a_w".to_owned(),
            sign: 1.0,
            nominal: 315.0,
            lower_tol: sym.lo - 315.0,
            upper_tol: sym.hi - 315.0,
        },
        StackTerm {
            name: "b".to_owned(),
            sign: 1.0,
            nominal: 100.0,
            lower_tol: asym.lo - 100.0,
            upper_tol: asym.hi - 100.0,
        },
    ])
    .unwrap();
    assert!((stack.nominal - 415.0).abs() < 1e-9);
    assert!(stack.worst_lo <= 414.94 + 1e-9 && stack.worst_hi >= 415.08 - 1e-9);
    assert!(stack.rss_lo > stack.worst_lo && stack.rss_hi < stack.worst_hi);
}

#[test]
fn elementary_interval_enclosures_never_escape_sampled_points() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next_unit = || -> f64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let bits = f64::from(u32::try_from(seed >> 32).unwrap_or(0));
        bits / f64::from(u32::MAX)
    };
    let sample = |iv: Interval, next: &mut dyn FnMut() -> f64| iv.lo + (iv.hi - iv.lo) * next();

    let x_iv = Interval::new(0.35, 3.25).unwrap();
    let y_iv = Interval::new(-1.1, 1.1).unwrap();
    let e_iv = Interval::new(0.25, 2.75).unwrap();
    let p_exp = Interval::point(1.667).unwrap();
    let angle_iv = Interval::new(-1.2, 1.2).unwrap();

    let exp_out = x_iv.exp().unwrap();
    let ln_out = x_iv.ln().unwrap();
    let pow_pt_out = x_iv.pow_real(p_exp).unwrap();
    let pow_iv_out = x_iv.pow_real(e_iv).unwrap();
    let tan_out = angle_iv.tan().unwrap();
    let atan_out = y_iv.atan().unwrap();
    let atan2_out = y_iv.atan2(x_iv).unwrap();
    let atan2_upper = x_iv.atan2(y_iv).unwrap();
    let nonlinear_out = x_iv
        .pow_real(Interval::point(0.333).unwrap())
        .unwrap()
        .mul(angle_iv.tan().unwrap().atan().unwrap())
        .unwrap()
        .add(y_iv.exp().unwrap().ln().unwrap())
        .unwrap();

    for _ in 0..4000 {
        let x = sample(x_iv, &mut next_unit);
        let y = sample(y_iv, &mut next_unit);
        let e = sample(e_iv, &mut next_unit);
        let a = sample(angle_iv, &mut next_unit);
        assert!(exp_out.contains(x.exp()));
        assert!(ln_out.contains(x.ln()));
        assert!(pow_pt_out.contains(x.powf(1.667)));
        assert!(pow_iv_out.contains(x.powf(e)));
        assert!(tan_out.contains(a.tan()));
        assert!(atan_out.contains(y.atan()));
        assert!(atan2_out.contains(y.atan2(x)));
        assert!(atan2_upper.contains(x.atan2(y)));
        let nl = x.powf(0.333) * a.tan().atan() + y.exp().ln();
        assert!(nonlinear_out.contains(nl));
    }

    assert!(Interval::new(-0.5, 0.5).unwrap().ln().is_err());
    assert!(Interval::new(1.0, 2.0).unwrap().tan().is_err());
    assert!(Interval::new(-0.5, 1.5).unwrap().pow_real(p_exp).is_err());
    let zero_base = Interval::new(0.0, 4.0)
        .unwrap()
        .pow_real(Interval::point(0.5).unwrap())
        .unwrap();
    assert!(zero_base.contains(0.0) && zero_base.contains(2.0));
}

#[test]
fn bnb_proves_real_power_tan_atan_and_exp_checks() {
    let expr = parse_first_check(
        "arc 0.1.0\npart p {\n  check x ^ 0.5 + atan(tan(a)) + exp(ln(x) - 1) >= 0.4\n}\n",
    );
    let bounds = vec![
        ("x".to_owned(), Interval::new(1.0, 4.0).unwrap()),
        ("a".to_owned(), Interval::new(0.1, 0.8).unwrap()),
    ];
    let verdict = prove_expr_with_config(&expr, &bounds, ProveConfig::default());
    assert!(
        matches!(verdict, ProofVerdict::Proved { .. }),
        "expected Proved for nonlinear real-power/trig/exp expression, got {verdict:?}"
    );
    let bad = parse_first_check("arc 0.1.0\npart p {\n  check x ^ 1.667 + exp(a) <= 1.0\n}\n");
    let refuted = prove_expr_with_config(&bad, &bounds, ProveConfig::default());
    assert!(
        matches!(refuted, ProofVerdict::Counterexample { .. }),
        "expected Counterexample, got {refuted:?}"
    );
}
