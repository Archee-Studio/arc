use std::f64::consts::PI;

use super::{
    Distribution, StackContributor, StackSpec, ToleranceError, erfc, monte_carlo_stack, normal_cdf,
    prove_tolerance_stack, prove_tolerance_stack_correlated,
};

fn close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: expected {expected}, got {actual} (diff {})",
        (actual - expected).abs()
    );
}

#[test]
fn erfc_and_normal_cdf_match_textbook_values_including_6sigma() {
    close(erfc(0.0), 1.0, 1e-15, "erfc(0)");
    close(erfc(1.0), 0.157_299_207_050_285_13, 1e-14, "erfc(1)");
    close(erfc(2.0), 0.004_677_734_981_047_266, 1e-14, "erfc(2)");
    close(erfc(-1.0), 2.0 - erfc(1.0), 1e-14, "erfc(-1)");

    let cases = [
        (0.0, 0.5, 1e-14),
        (1.0, 0.158_655_253_931_457_07, 1e-14),
        (2.0, 0.022_750_131_948_179_21, 1e-14),
        (3.0, 0.001_349_898_031_630_093, 1e-14),
        (4.0, 3.167_124_183_311_986e-5, 1e-14),
        (4.5, 3.397_673_124_730_053_5e-6, 1e-14),
        (6.0, 9.865_876_450_376_98e-10, 1e-13),
    ];
    for (z, expected_tail, tol) in cases {
        let tail = normal_cdf(-z);
        close(tail, expected_tail, tol, "normal_cdf(-z)");
        let rel = (tail - expected_tail).abs() / expected_tail;
        assert!(rel < 1e-11, "relative error too high at z={z}: {rel}");
    }
    assert_eq!(erfc(30.0), 0.0);
    assert_eq!(erfc(-30.0), 2.0);
    assert_eq!(erfc(f64::INFINITY), 0.0);
    assert_eq!(erfc(f64::NEG_INFINITY), 2.0);
}

#[test]
fn centered_cp_cpk_and_shifted_mean_match_textbook() {
    let centered = [StackContributor::normal("gap", 0.0, 0.075, 1.0)];
    let spec = StackSpec {
        lsl: Some(-0.1),
        usl: Some(0.1),
        overall_sigma: Some(0.030),
        target_cpk: Some(1.33),
    };
    let report = prove_tolerance_stack(&centered, &spec).expect("centered stack");
    assert!(report.passed);
    close(report.sigma, 0.025, 1e-15, "sigma");
    close(report.rss_3sigma, 0.075, 1e-15, "rss_3sigma");
    close(report.rss_6sigma, 0.150, 1e-15, "rss_6sigma");
    close(report.cp.unwrap_or(0.0), 4.0 / 3.0, 1e-12, "cp");
    close(report.cpk.unwrap_or(0.0), 4.0 / 3.0, 1e-12, "cpk");
    close(report.pp.unwrap_or(0.0), 0.2 / 0.18, 1e-12, "pp");
    close(report.ppk.unwrap_or(0.0), 0.2 / 0.18, 1e-12, "ppk");
    close(report.reject_ppm, 2.0 * normal_cdf(-4.0) * 1e6, 1e-6, "ppm");

    let mut shifted = centered;
    if let Some(first) = shifted.first_mut() {
        first.mean_shift = 0.025;
    }
    let shifted_report = prove_tolerance_stack(&shifted, &spec).expect("shifted stack");
    assert!(!shifted_report.passed);
    close(
        shifted_report.cp.unwrap_or(0.0),
        4.0 / 3.0,
        1e-12,
        "shifted cp",
    );
    close(shifted_report.cpk.unwrap_or(0.0), 1.0, 1e-12, "shifted cpk");
    close(
        shifted_report.pp.unwrap_or(0.0),
        0.2 / 0.18,
        1e-12,
        "shifted pp",
    );
    close(
        shifted_report.ppk.unwrap_or(0.0),
        0.075 / 0.090,
        1e-12,
        "shifted ppk",
    );
    let expected_ppm = (normal_cdf(-3.0) + normal_cdf(-5.0)) * 1e6;
    close(shifted_report.reject_ppm, expected_ppm, 1e-6, "shifted ppm");
}

#[test]
fn distribution_variance_propagation_and_pareto_ranking() {
    let half = 0.06;
    let contributors = [
        StackContributor {
            label: "uniform".to_owned(),
            nominal: 10.0,
            half_tol: half,
            sensitivity: 1.0,
            mean_shift: 0.0,
            distribution: Distribution::Uniform,
        },
        StackContributor {
            label: "triangular".to_owned(),
            nominal: 20.0,
            half_tol: half,
            sensitivity: -1.0,
            mean_shift: 0.0,
            distribution: Distribution::Triangular,
        },
        StackContributor {
            label: "normal".to_owned(),
            nominal: 15.0,
            half_tol: half,
            sensitivity: 1.0,
            mean_shift: 0.0,
            distribution: Distribution::Normal { sigma_level: 3.0 },
        },
    ];
    let spec = StackSpec::default();
    let report = prove_tolerance_stack(&contributors, &spec).expect("mixed stack");
    let var_u = (half * half) / 3.0;
    let var_t = (half * half) / 6.0;
    let var_n = (half * half) / 9.0;
    let expected_sigma = (var_u + var_t + var_n).sqrt();
    close(report.nominal, 5.0, 1e-15, "nominal");
    close(report.worst_case_low, 5.0 - 0.18, 1e-15, "wc low");
    close(report.worst_case_high, 5.0 + 0.18, 1e-15, "wc high");
    close(report.sigma, expected_sigma, 1e-15, "mixed sigma");
    let labels: Vec<&str> = report
        .contributors
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(labels, vec!["uniform", "triangular", "normal"]);
    close(
        report.contributors.iter().map(|c| c.variance_share).sum(),
        1.0,
        1e-14,
        "share sum",
    );

    let trunc = [StackContributor {
        label: "trunc".to_owned(),
        nominal: 0.0,
        half_tol: 0.075,
        sensitivity: 1.0,
        mean_shift: 0.0,
        distribution: Distribution::TruncatedNormal { sigma_level: 3.0 },
    }];
    let trunc_report = prove_tolerance_stack(&trunc, &spec).expect("trunc");
    assert!(trunc_report.sigma < 0.025 && trunc_report.sigma > 0.024);

    let ray = [StackContributor {
        label: "runout".to_owned(),
        nominal: 0.0,
        half_tol: 0.05,
        sensitivity: 1.0,
        mean_shift: 0.0,
        distribution: Distribution::Rayleigh { scale: 0.02 },
    }];
    let ray_report = prove_tolerance_stack(&ray, &spec).expect("rayleigh");
    close(
        ray_report.mean,
        0.02 * (PI * 0.5).sqrt(),
        1e-15,
        "rayleigh mean",
    );
    close(
        ray_report.sigma,
        0.02 * ((4.0 - PI) * 0.5).sqrt(),
        1e-15,
        "rayleigh sigma",
    );
}

#[test]
fn correlation_one_sided_limits_and_validation_errors() {
    let pair = [
        StackContributor::normal("a", 0.0, 0.06, 1.0),
        StackContributor::normal("b", 0.0, 0.03, 1.0),
    ];
    let spec = StackSpec {
        lsl: None,
        usl: Some(0.1),
        overall_sigma: None,
        target_cpk: None,
    };
    let pos = prove_tolerance_stack_correlated(&pair, &spec, &[vec![1.0, 1.0], vec![1.0, 1.0]])
        .expect("pos corr");
    close(pos.sigma, 0.03, 1e-15, "rho=+1");
    assert!(pos.cp.is_none());
    close(
        pos.cpk.unwrap_or(0.0),
        0.1 / (3.0 * 0.03),
        1e-12,
        "one-sided cpk",
    );

    let zero = prove_tolerance_stack_correlated(&pair, &spec, &[vec![1.0, 0.0], vec![0.0, 1.0]])
        .expect("zero corr");
    close(
        zero.sigma,
        (0.02_f64.powi(2) + 0.01_f64.powi(2)).sqrt(),
        1e-15,
        "rho=0",
    );

    let neg = prove_tolerance_stack_correlated(&pair, &spec, &[vec![1.0, -1.0], vec![-1.0, 1.0]])
        .expect("neg corr");
    close(neg.sigma, 0.01, 1e-15, "rho=-1");

    assert_eq!(
        prove_tolerance_stack_correlated(&pair, &spec, &[vec![1.0]]),
        Err(ToleranceError::CorrelationShape { expected: 2 })
    );
    assert_eq!(
        prove_tolerance_stack_correlated(&pair, &spec, &[vec![1.0, 0.5], vec![0.2, 1.0]]),
        Err(ToleranceError::CorrelationInvalid)
    );
    assert_eq!(
        prove_tolerance_stack(
            &pair,
            &StackSpec {
                lsl: Some(1.0),
                usl: Some(0.5),
                ..StackSpec::default()
            }
        ),
        Err(ToleranceError::InvalidSpecLimits)
    );
}

#[test]
fn deterministic_monte_carlo_agrees_with_analytical_normal_stack() {
    let stack = [
        StackContributor::normal("a", 10.0, 0.06, 1.0),
        StackContributor::normal("b", -10.0, 0.08, 1.0),
    ];
    let spec = StackSpec {
        lsl: Some(-0.1),
        usl: Some(0.1),
        overall_sigma: None,
        target_cpk: None,
    };
    let analytical = prove_tolerance_stack(&stack, &spec).expect("analytical");
    let mc1 = monte_carlo_stack(&stack, &spec, 40_000, 0xA11C_E5ED).expect("mc1");
    let mc2 = monte_carlo_stack(&stack, &spec, 40_000, 0xA11C_E5ED).expect("mc2");
    assert_eq!(mc1, mc2);
    close(mc1.p50, 0.0, 2e-3, "mc median");
    close(mc1.p99_865, analytical.rss_3sigma, 6e-3, "mc p99.865");
    close(mc1.p0_135, -analytical.rss_3sigma, 6e-3, "mc p0.135");
    close(mc1.reject_ppm, analytical.reject_ppm, 1500.0, "mc ppm");
}
