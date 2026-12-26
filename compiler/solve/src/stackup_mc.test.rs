use super::{StackContributor, StackSpec, StackupError, run_stackup_mc};

fn nominal_stack(seed: u64, samples: usize) -> StackSpec {
    StackSpec {
        name: "axial-endplay".to_owned(),
        contributors: vec![
            StackContributor {
                name: "cavity_width".to_owned(),
                sign: 1.0,
                nominal_mm: 50.6,
                plus_tol_mm: 0.10,
                minus_tol_mm: 0.10,
                cpk_assumed: 1.33,
            },
            StackContributor {
                name: "core_length".to_owned(),
                sign: -1.0,
                nominal_mm: 50.0,
                plus_tol_mm: 0.25,
                minus_tol_mm: 0.25,
                cpk_assumed: 1.33,
            },
            StackContributor {
                name: "spacer_thickness".to_owned(),
                sign: -1.0,
                nominal_mm: 0.20,
                plus_tol_mm: 0.03,
                minus_tol_mm: 0.03,
                cpk_assumed: 1.33,
            },
        ],
        min_clearance_mm: 0.05,
        max_clearance_mm: Some(0.80),
        samples,
        seed,
    }
}

#[test]
fn monte_carlo_is_deterministic_and_matches_rss() {
    let spec = nominal_stack(2026, 40_000);
    let r1 = run_stackup_mc(&spec).unwrap();
    let r2 = run_stackup_mc(&spec).unwrap();
    assert_eq!(r1, r2);

    assert!((r1.nominal_gap_mm - 0.40).abs() < 1e-9);
    assert!((r1.worst_case_min_mm - 0.02).abs() < 1e-9);
    assert!((r1.worst_case_max_mm - 0.78).abs() < 1e-9);
    assert!((r1.mc_mean_mm - 0.40).abs() < 0.005);
    assert!((r1.mc_sigma_mm - r1.rss_sigma_mm).abs() < 0.003);
    assert!(r1.mc_p01_mm < r1.mc_mean_mm);
    assert!(r1.mc_p99_mm > r1.mc_mean_mm);
    assert_eq!(r1.top_driver, "core_length");
    assert!(r1.sensitivities[0].variance_share_pct > 80.0);
    assert!(r1.yield_pct >= 99.73);
    assert!(r1.cpk >= 1.33);
    assert!(r1.passed);
}

#[test]
fn asymmetric_tolerance_shifts_mean_and_worst_case_bounds() {
    let spec = StackSpec {
        name: "asym-slot".to_owned(),
        contributors: vec![
            StackContributor {
                name: "slot".to_owned(),
                sign: 1.0,
                nominal_mm: 10.0,
                plus_tol_mm: 0.40,
                minus_tol_mm: 0.0,
                cpk_assumed: 1.0,
            },
            StackContributor {
                name: "tab".to_owned(),
                sign: -1.0,
                nominal_mm: 9.8,
                plus_tol_mm: 0.0,
                minus_tol_mm: 0.20,
                cpk_assumed: 1.0,
            },
        ],
        min_clearance_mm: 0.05,
        max_clearance_mm: None,
        samples: 20_000,
        seed: 7,
    };
    let rep = run_stackup_mc(&spec).unwrap();
    assert!((rep.nominal_gap_mm - 0.20).abs() < 1e-9);
    assert!((rep.worst_case_min_mm - 0.20).abs() < 1e-9);
    assert!((rep.worst_case_max_mm - 0.80).abs() < 1e-9);
    assert!((rep.mc_mean_mm - 0.50).abs() < 0.01);
    assert!(rep.passed);
}

#[test]
fn tight_limit_fails_gate_and_validation_rejects_bad_specs() {
    let mut failing = nominal_stack(99, 10_000);
    failing.min_clearance_mm = 0.35;
    let rep = run_stackup_mc(&failing).unwrap();
    assert!(!rep.passed);
    assert!(rep.yield_pct < 99.73);
    assert!(rep.cpk < 1.33);

    let mut empty = nominal_stack(1, 100);
    empty.contributors.clear();
    assert_eq!(run_stackup_mc(&empty), Err(StackupError::EmptyContributors));

    let mut zero = nominal_stack(1, 0);
    zero.contributors[0].plus_tol_mm = 0.1;
    assert_eq!(run_stackup_mc(&zero), Err(StackupError::ZeroSamples));

    let mut neg = nominal_stack(1, 100);
    neg.contributors[0].minus_tol_mm = -0.05;
    assert_eq!(
        run_stackup_mc(&neg),
        Err(StackupError::NegativeTolerance {
            name: "cavity_width".to_owned(),
            field: "minus_tol_mm",
            value: -0.05
        })
    );
}

#[test]
fn zero_tolerance_stack_returns_finite_cpk() {
    let spec = StackSpec {
        name: "exact".to_owned(),
        contributors: vec![StackContributor {
            name: "datum".to_owned(),
            sign: 1.0,
            nominal_mm: 1.0,
            plus_tol_mm: 0.0,
            minus_tol_mm: 0.0,
            cpk_assumed: 1.33,
        }],
        min_clearance_mm: 0.5,
        max_clearance_mm: Some(1.5),
        samples: 500,
        seed: 0,
    };
    let rep = run_stackup_mc(&spec).unwrap();
    assert!(rep.cpk.is_finite());
    assert!(rep.passed);
}
