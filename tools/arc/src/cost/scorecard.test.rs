use super::{
    DesignScorecard, PartCategory, PartMetric, RegressionPolicy, RegressionViolationKind,
    build_scorecard, compare_scorecards, render_regression_report, render_scorecard,
};

fn part(
    name: &str,
    category: PartCategory,
    mass_kg: f64,
    cost_usd: f64,
    qty: usize,
    fastener_spec: Option<&str>,
) -> PartMetric {
    PartMetric {
        name: name.to_owned(),
        category,
        mass_kg,
        cost_usd,
        qty,
        fastener_spec: fastener_spec.map(str::to_owned),
    }
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn sample_parts() -> Vec<PartMetric> {
    vec![
        part("housing", PartCategory::Made, 2.5, 120.0, 1, None),
        part("shaft", PartCategory::Made, 0.8, 45.0, 2, None),
        part("gear", PartCategory::Made, 1.2, 80.0, 1, None),
        part("cover", PartCategory::Made, 0.9, 30.0, 1, None),
        part("bearing", PartCategory::Bought, 0.15, 12.0, 4, None),
        part("seal", PartCategory::Bought, 0.05, 5.0, 2, None),
        part(
            "bolt_a",
            PartCategory::Fastener,
            0.01,
            0.5,
            8,
            Some("M6x20"),
        ),
        part(
            "bolt_b",
            PartCategory::Fastener,
            0.01,
            0.5,
            4,
            Some(" m6 x 20 "),
        ),
        part(
            "bolt_c",
            PartCategory::Fastener,
            0.015,
            0.75,
            4,
            Some("M8×25"),
        ),
        part("nut_d", PartCategory::Fastener, 0.005, 0.25, 4, None),
    ]
}

fn baseline_scorecard() -> DesignScorecard {
    build_scorecard(&sample_parts(), 12, 12, Some(2.4), 0)
}

#[test]
fn empty_scorecard_is_zeroed() {
    let sc = build_scorecard(&[], 0, 0, None, 0);
    assert!(approx(sc.total_mass_kg, 0.0));
    assert!(approx(sc.total_cost_usd, 0.0));
    assert_eq!(sc.total_part_instances, 0);
    assert_eq!(sc.unique_part_types, 0);
    assert_eq!(sc.unique_fastener_sizes, 0);
    assert!(approx(sc.bought_cost_share_pct, 0.0));
    assert!(approx(sc.made_cost_share_pct, 0.0));
    assert!(approx(sc.fastener_cost_share_pct, 0.0));
    assert!(approx(sc.top_20_pct_cost_share, 0.0));
    assert!(sc.pareto_cost_drivers.is_empty());
    assert!(sc.pareto_mass_drivers.is_empty());
    assert_eq!(sc.min_safety_factor, None);
    let rendered = render_scorecard(&sc);
    assert!(rendered.contains("scorecard: mass 0.000 kg, cost $0.00"));
    assert!(rendered.contains("min SF none"));
}

#[test]
fn scorecard_totals_shares_and_fastener_dedup() {
    let sc = baseline_scorecard();
    assert!(approx(sc.total_mass_kg, 7.1));
    assert!(approx(sc.total_cost_usd, 388.0));
    assert_eq!(sc.total_part_instances, 31);
    assert_eq!(sc.unique_part_types, 10);
    assert_eq!(sc.unique_fastener_sizes, 3);
    assert!(approx(sc.made_cost_usd, 320.0));
    assert!(approx(sc.bought_cost_usd, 58.0));
    assert!(approx(sc.fastener_cost_usd, 10.0));
    assert!(approx(
        sc.made_cost_share_pct + sc.bought_cost_share_pct + sc.fastener_cost_share_pct,
        100.0
    ));
    assert!(approx(sc.top_20_pct_cost_share, (210.0 / 388.0) * 100.0));
}

#[test]
fn pareto_drivers_are_sorted_top_five_and_aggregated() {
    let mut parts = sample_parts();
    parts.push(part("shaft", PartCategory::Made, 0.2, 25.0, 2, None));
    parts.push(part("shim", PartCategory::Bought, 0.0, 0.0, 5, None));
    parts.push(part("ghost", PartCategory::Made, 9.0, 999.0, 0, None));
    let sc = build_scorecard(&parts, 10, 10, Some(1.8), 0);

    assert_eq!(sc.unique_part_types, 11);
    assert_eq!(sc.pareto_cost_drivers.len(), 5);
    let cost_names: Vec<&str> = sc
        .pareto_cost_drivers
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(
        cost_names,
        vec!["shaft", "housing", "gear", "bearing", "cover"]
    );
    if let Some(top_cost) = sc.pareto_cost_drivers.first() {
        assert!(approx(top_cost.value, 140.0));
        assert!(approx(top_cost.share_pct, (140.0 / 438.0) * 100.0));
    }

    assert_eq!(sc.pareto_mass_drivers.len(), 5);
    let mass_names: Vec<&str> = sc
        .pareto_mass_drivers
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(
        mass_names,
        vec!["housing", "shaft", "gear", "cover", "bearing"]
    );
    if let Some(top_mass) = sc.pareto_mass_drivers.first() {
        assert!(approx(top_mass.value, 2.5));
        assert!(approx(top_mass.share_pct, (2.5 / 7.5) * 100.0));
    }
}

fn assert_drivers_close(left: &[super::ParetoDriver], right: &[super::ParetoDriver]) {
    assert_eq!(left.len(), right.len());
    for (a, b) in left.iter().zip(right.iter()) {
        assert_eq!(a.name, b.name);
        assert!((a.value - b.value).abs() < 1e-12);
        assert!((a.share_pct - b.share_pct).abs() < 1e-12);
    }
}

fn assert_scorecards_close(left: &DesignScorecard, right: &DesignScorecard) {
    assert!((left.total_mass_kg - right.total_mass_kg).abs() < 1e-12);
    assert!((left.total_cost_usd - right.total_cost_usd).abs() < 1e-12);
    assert_eq!(left.total_part_instances, right.total_part_instances);
    assert_eq!(left.unique_part_types, right.unique_part_types);
    assert_eq!(left.unique_fastener_sizes, right.unique_fastener_sizes);
    assert!((left.bought_cost_usd - right.bought_cost_usd).abs() < 1e-12);
    assert!((left.made_cost_usd - right.made_cost_usd).abs() < 1e-12);
    assert!((left.fastener_cost_usd - right.fastener_cost_usd).abs() < 1e-12);
    assert!((left.bought_cost_share_pct - right.bought_cost_share_pct).abs() < 1e-12);
    assert!((left.made_cost_share_pct - right.made_cost_share_pct).abs() < 1e-12);
    assert!((left.fastener_cost_share_pct - right.fastener_cost_share_pct).abs() < 1e-12);
    assert!((left.top_20_pct_cost_share - right.top_20_pct_cost_share).abs() < 1e-12);
    assert_drivers_close(&left.pareto_cost_drivers, &right.pareto_cost_drivers);
    assert_drivers_close(&left.pareto_mass_drivers, &right.pareto_mass_drivers);
    assert_eq!(left.checks_passed, right.checks_passed);
    assert_eq!(left.checks_total, right.checks_total);
    assert_eq!(left.min_safety_factor, right.min_safety_factor);
    assert_eq!(left.m6_collisions, right.m6_collisions);
}

#[test]
fn scorecard_json_round_trip_and_render() {
    let sc = baseline_scorecard();
    let encoded = serde_json::to_string(&sc);
    assert!(encoded.is_ok());
    if let Ok(json) = encoded {
        let decoded: Result<DesignScorecard, _> = serde_json::from_str(&json);
        assert!(decoded.is_ok());
        if let Ok(back) = decoded {
            assert_scorecards_close(&back, &sc);
        }
    }
    let rendered = render_scorecard(&sc);
    assert!(rendered.contains("housing"));
    assert!(rendered.contains("fasteners 3 unique"));
    assert!(rendered.contains("top cost drivers:"));
    assert!(rendered.contains("top mass drivers:"));
    assert!(rendered.contains("top-20% concentration"));
}

#[test]
fn sanitizes_negative_and_non_finite_inputs() {
    let parts = vec![
        part("bad_neg", PartCategory::Made, -5.0, -10.0, 2, None),
        part(
            "bad_nan",
            PartCategory::Bought,
            f64::NAN,
            f64::INFINITY,
            1,
            None,
        ),
        part("good", PartCategory::Made, 1.5, 20.0, 1, None),
    ];
    let sc = build_scorecard(&parts, 1, 1, Some(f64::NAN), 0);
    assert!(approx(sc.total_mass_kg, 1.5));
    assert!(approx(sc.total_cost_usd, 20.0));
    assert_eq!(sc.min_safety_factor, None);
}

#[test]
fn regression_passes_when_within_policy() {
    let was = baseline_scorecard();
    let mut now = was.clone();
    now.total_mass_kg = was.total_mass_kg * 1.03;
    now.total_cost_usd = was.total_cost_usd * 1.04;
    now.min_safety_factor = Some(2.5);
    now.m6_collisions = 0;
    now.unique_fastener_sizes = was.unique_fastener_sizes;
    now.checks_passed = 13;
    now.checks_total = 13;

    let report = compare_scorecards(&was, &now, &RegressionPolicy::default());
    assert!(report.passed);
    assert!(report.violations.is_empty());
    assert_eq!(report.m6_delta, 0);
    assert_eq!(report.fastener_delta, 0);
    assert_eq!(report.checks_passed_delta, 1);
    assert!(report.sf_delta.is_some_and(|sf| approx(sf, 0.1)));
    let rendered = render_regression_report(&report);
    assert!(rendered.contains("regression: PASS"));
}

#[test]
fn regression_flags_mass_and_cost_creep() {
    let was = baseline_scorecard();
    let mut now = was.clone();
    now.total_mass_kg = was.total_mass_kg * 1.12;
    now.total_cost_usd = was.total_cost_usd * 1.08;
    let policy = RegressionPolicy {
        max_mass_increase_pct: 5.0,
        max_cost_increase_pct: 5.0,
        ..RegressionPolicy::default()
    };

    let report = compare_scorecards(&was, &now, &policy);
    assert!(!report.passed);
    let kinds: Vec<RegressionViolationKind> = report.violations.iter().map(|v| v.kind).collect();
    assert!(kinds.contains(&RegressionViolationKind::MassCreep));
    assert!(kinds.contains(&RegressionViolationKind::CostCreep));
    assert_eq!(kinds.len(), 2);
}

#[test]
fn regression_flags_mass_and_cost_creep_from_zero_baseline() {
    let was = build_scorecard(&[], 1, 1, None, 0);
    let now = build_scorecard(
        &[part("frame", PartCategory::Made, 1.0, 50.0, 1, None)],
        1,
        1,
        None,
        0,
    );
    let report = compare_scorecards(&was, &now, &RegressionPolicy::default());
    assert!(!report.passed);
    assert_eq!(report.mass_delta_pct, None);
    assert_eq!(report.cost_delta_pct, None);
    let kinds: Vec<RegressionViolationKind> = report.violations.iter().map(|v| v.kind).collect();
    assert!(kinds.contains(&RegressionViolationKind::MassCreep));
    assert!(kinds.contains(&RegressionViolationKind::CostCreep));
    let rendered = render_regression_report(&report);
    assert!(rendered.contains("regression: FAIL"));
    assert!(rendered.contains("new from 0"));
}

#[test]
fn regression_flags_sf_drop_and_respects_allow_flag() {
    let was = baseline_scorecard();
    let mut now = was.clone();
    now.min_safety_factor = Some(2.1);

    let strict = compare_scorecards(&was, &now, &RegressionPolicy::default());
    assert!(!strict.passed);
    assert_eq!(strict.violations.len(), 1);
    assert_eq!(
        strict.violations.first().map(|v| v.kind),
        Some(RegressionViolationKind::SafetyFactorDrop)
    );

    let relaxed = compare_scorecards(
        &was,
        &now,
        &RegressionPolicy {
            allow_sf_drop: true,
            ..RegressionPolicy::default()
        },
    );
    assert!(relaxed.passed);

    let mut missing_sf = was.clone();
    missing_sf.min_safety_factor = None;
    let missing_report = compare_scorecards(&was, &missing_sf, &RegressionPolicy::default());
    assert!(!missing_report.passed);
    assert_eq!(
        missing_report.violations.first().map(|v| v.kind),
        Some(RegressionViolationKind::SafetyFactorDrop)
    );
}

#[test]
fn regression_flags_new_m6_fastener_proliferation_and_check_drop() {
    let was = baseline_scorecard();
    let mut now = was.clone();
    now.m6_collisions = 2;
    now.unique_fastener_sizes = 5;
    now.checks_passed = 10;

    let report = compare_scorecards(&was, &now, &RegressionPolicy::default());
    assert!(!report.passed);
    assert_eq!(report.m6_delta, 2);
    assert_eq!(report.fastener_delta, 2);
    assert_eq!(report.checks_passed_delta, -2);
    let kinds: Vec<RegressionViolationKind> = report.violations.iter().map(|v| v.kind).collect();
    assert_eq!(
        kinds,
        vec![
            RegressionViolationKind::NewM6Collisions,
            RegressionViolationKind::FastenerProliferation,
            RegressionViolationKind::CheckCountDropped,
        ]
    );

    let lenient = compare_scorecards(
        &was,
        &now,
        &RegressionPolicy {
            allow_new_m6: true,
            max_new_fastener_sizes: 2,
            ..RegressionPolicy::default()
        },
    );
    assert!(!lenient.passed);
    let lenient_kinds: Vec<RegressionViolationKind> =
        lenient.violations.iter().map(|v| v.kind).collect();
    assert_eq!(
        lenient_kinds,
        vec![RegressionViolationKind::CheckCountDropped]
    );
}

#[test]
fn regression_report_json_round_trip() {
    let was = baseline_scorecard();
    let mut now = was.clone();
    now.total_cost_usd *= 1.25;
    now.m6_collisions = 1;
    let report = compare_scorecards(&was, &now, &RegressionPolicy::default());
    let encoded = serde_json::to_string(&report);
    assert!(encoded.is_ok());
    if let Ok(json) = encoded {
        let decoded: Result<super::RegressionReport, _> = serde_json::from_str(&json);
        assert!(decoded.is_ok());
        if let Ok(back) = decoded {
            assert_eq!(back.passed, report.passed);
            assert!((back.mass_delta_kg - report.mass_delta_kg).abs() < 1e-12);
            assert_eq!(back.mass_delta_pct, report.mass_delta_pct);
            assert!((back.cost_delta_usd - report.cost_delta_usd).abs() < 1e-12);
            assert_eq!(back.cost_delta_pct, report.cost_delta_pct);
            assert_eq!(back.sf_delta, report.sf_delta);
            assert_eq!(back.m6_delta, report.m6_delta);
            assert_eq!(back.fastener_delta, report.fastener_delta);
            assert_eq!(back.checks_passed_delta, report.checks_passed_delta);
            assert_eq!(back.violations, report.violations);
        }
    }
}
