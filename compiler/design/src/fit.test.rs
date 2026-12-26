use super::{FitClass, FitLimits, StackTerm, fit_limits, limits_um, mate_fit, stack_1d};
use crate::Quantity;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "actual={actual} expected={expected}"
    );
}

#[test]
fn iso286_bounds_match_standard_values() {
    let k6 = fit_limits(40.0, "k6").unwrap();
    close(k6.lower_mm, 0.002);
    close(k6.upper_mm, 0.018);
    close(k6.min_mm(40.0), 40.002);
    close(k6.max_mm(40.0), 40.018);
    close(k6.span_mm(), 0.016);

    let h7 = fit_limits(85.0, "H7").unwrap();
    close(h7.lower_mm, 0.0);
    close(h7.upper_mm, 0.035);
    close(h7.min_mm(85.0), 85.0);
    close(h7.max_mm(85.0), 85.035);
    close(h7.span_mm(), 0.035);

    assert_eq!(limits_um(300.0, "M6"), Some((-9.0, -41.0)));
    assert_eq!(fit_limits(501.0, "H7"), None);
    assert_eq!(fit_limits(0.0, "H7"), None);
    assert_eq!(fit_limits(f64::NAN, "H7"), None);
    assert_eq!(fit_limits(40.0, "x6"), None);
    assert_eq!(fit_limits(120.0, "H7/h6"), None);
}

#[test]
fn quantity_fit_limits_reads_only_fitted_lengths() {
    let fitted = Quantity {
        fit: Some("k6".to_owned()),
        ..Quantity::length(40.0)
    };
    let limits = fitted.fit_limits().unwrap();
    close(limits.lower_mm, 0.002);
    close(limits.upper_mm, 0.018);
    close(fitted.base, 40.0);

    let bare = Quantity::length(40.0);
    assert_eq!(bare.fit_limits(), None);

    let dimensionless = Quantity {
        fit: Some("k6".to_owned()),
        ..Quantity::plain(40.0)
    };
    assert_eq!(dimensionless.fit_limits(), None);
}

#[test]
fn mate_fit_classifies_clearance_transition_and_interference() {
    let slide = mate_fit(120.0, "H7", 120.0, "h6").unwrap();
    close(slide.min_clearance_mm, 0.0);
    close(slide.max_clearance_mm, 0.057);
    assert_eq!(slide.kind, FitClass::Clearance);

    let clearance = mate_fit(50.0, "H7", 50.0, "g6").unwrap();
    close(clearance.min_clearance_mm, 0.009);
    close(clearance.max_clearance_mm, 0.050);
    assert_eq!(clearance.kind, FitClass::Clearance);

    let interference = mate_fit(50.0, "H7", 50.0, "p6").unwrap();
    close(interference.min_clearance_mm, -0.042);
    close(interference.max_clearance_mm, -0.001);
    assert_eq!(interference.kind, FitClass::Interference);

    let transition = mate_fit(50.0, "H7", 50.0, "k6").unwrap();
    close(transition.min_clearance_mm, -0.018);
    close(transition.max_clearance_mm, 0.023);
    assert_eq!(transition.kind, FitClass::Transition);

    assert_eq!(mate_fit(f64::INFINITY, "H7", 50.0, "g6"), None);
    assert_eq!(mate_fit(50.0, "H7/g6", 50.0, "g6"), None);
}

#[test]
fn stack_1d_computes_worst_case_and_rss_3_sigma() {
    let pocket = FitLimits {
        lower_mm: -0.05,
        upper_mm: 0.05,
    };
    let spacer_a = FitLimits {
        lower_mm: -0.04,
        upper_mm: 0.04,
    };
    let spacer_b = FitLimits {
        lower_mm: -0.03,
        upper_mm: 0.03,
    };
    let result = stack_1d(&[
        StackTerm::add(100.0, pocket),
        StackTerm::sub(60.0, spacer_a),
        StackTerm::sub(40.0, spacer_b),
    ]);
    close(result.nominal_mm, 0.0);
    close(result.mean_mm, 0.0);
    close(result.min_mm, -0.12);
    close(result.max_mm, 0.12);
    let expected_rss = (0.05_f64.powi(2) + 0.04_f64.powi(2) + 0.03_f64.powi(2)).sqrt();
    close(result.rss_min_mm, -expected_rss);
    close(result.rss_max_mm, expected_rss);
    assert!(result.min_mm < 0.0);
    assert!(result.rss_min_mm > result.min_mm);
}
