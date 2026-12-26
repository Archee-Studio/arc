use std::f64::consts::PI;

use super::dual::{AdError, Dual, gradient, jacobian};
use super::iso_series::{IsoError, IsoSeries, ceil_std, nearest, series_values};
use super::math::{MathError, clamp, integrate_simpson, interp1d, interp2d, lerp};
use super::pareto::{ParetoError, dominates, pareto_front};
use super::{
    DEFAULT_TOL, MAX_ITERS, OptError, minimize_bounded, minimize_nelder_mead_bounded, root_brent,
};

fn assert_close(actual: f64, expected: f64, tol: f64) {
    assert!(
        (actual - expected).abs() <= tol,
        "expected {expected}, got {actual} (diff = {})",
        (actual - expected).abs()
    );
}

#[test]
fn dual_elementary_ops_match_analytical_derivatives() {
    let x = Dual::variable(1.7);
    let y = Dual::constant(2.3);

    let sum = x + y;
    assert_close(sum.val, 4.0, 1e-15);
    assert_close(sum.deriv, 1.0, 1e-15);

    let diff = x - y;
    assert_close(diff.val, -0.6, 1e-15);
    assert_close(diff.deriv, 1.0, 1e-15);

    let prod = x * x * y;
    assert_close(prod.val, 1.7 * 1.7 * 2.3, 1e-14);
    assert_close(prod.deriv, 2.0 * 1.7 * 2.3, 1e-14);

    let quot = (x * x + Dual::constant(1.0)) / (x + Dual::constant(2.0));
    let expected_quot_d = (2.0 * 1.7 * (1.7 + 2.0) - (1.7 * 1.7 + 1.0)) / (3.7 * 3.7);
    assert_close(quot.deriv, expected_quot_d, 1e-13);

    let neg = -x;
    assert_close(neg.val, -1.7, 1e-15);
    assert_close(neg.deriv, -1.0, 1e-15);

    let p_const = x.powf(3.5);
    assert_close(p_const.val, 1.7_f64.powf(3.5), 1e-13);
    assert_close(p_const.deriv, 3.5 * 1.7_f64.powf(2.5), 1e-13);

    let p_int = Dual::variable(-2.0).powi(3);
    assert_close(p_int.val, -8.0, 1e-15);
    assert_close(p_int.deriv, 12.0, 1e-15);

    let p_var = x.pow(Dual::variable(0.8));
    let expected_pv_d = 1.7_f64.powf(0.8) * (1.7_f64.ln() + 0.8 / 1.7);
    assert_close(p_var.deriv, expected_pv_d, 1e-13);

    let p_neg_int = Dual::variable(-3.0).pow(Dual::constant(2.0));
    assert_close(p_neg_int.val, 9.0, 1e-15);
    assert_close(p_neg_int.deriv, -6.0, 1e-15);

    let sq = x.sqrt();
    assert_close(sq.val, 1.7_f64.sqrt(), 1e-15);
    assert_close(sq.deriv, 0.5 / 1.7_f64.sqrt(), 1e-14);

    assert_close(x.sin().deriv, 1.7_f64.cos(), 1e-14);
    assert_close(x.cos().deriv, -1.7_f64.sin(), 1e-14);
    let t = Dual::variable(0.6).tan();
    assert_close(t.deriv, 1.0 / (0.6_f64.cos().powi(2)), 1e-14);

    assert_close(x.ln().deriv, 1.0 / 1.7, 1e-14);
    assert_close(x.exp().deriv, 1.7_f64.exp(), 1e-13);

    assert_close(Dual::variable(-2.5).abs().deriv, -1.0, 1e-15);
    assert_close(Dual::variable(2.5).abs().deriv, 1.0, 1e-15);
    assert_close(Dual::variable(0.0).abs().deriv, 0.0, 1e-15);

    let mn = x.min(Dual::new(2.0, 0.0));
    assert_close(mn.val, 1.7, 1e-15);
    assert_close(mn.deriv, 1.0, 1e-15);
    let mx = x.max(Dual::new(2.0, 0.5));
    assert_close(mx.val, 2.0, 1e-15);
    assert_close(mx.deriv, 0.5, 1e-15);
}

#[test]
fn dual_jacobian_and_gradient_exact_to_1e12() {
    let x = [1.2, 0.7, -0.4];
    let jac = jacobian(
        |v| match v {
            &[a, b, c] => vec![a.sin() * b.exp() + c.powi(2), a * b.ln() - c.cos()],
            _ => Vec::new(),
        },
        &x,
    );
    let Ok(jac) = jac else {
        assert!(jac.is_ok(), "jacobian failed: {jac:?}");
        return;
    };

    assert_eq!(jac.len(), 2);
    if let [row0, row1] = jac.as_slice() {
        if let &[j00, j01, j02] = row0.as_slice() {
            assert_close(j00, x[0].cos() * x[1].exp(), 1e-12);
            assert_close(j01, x[0].sin() * x[1].exp(), 1e-12);
            assert_close(j02, 2.0 * x[2], 1e-12);
        } else {
            assert_eq!(row0.len(), 3);
        }
        if let &[j10, j11, j12] = row1.as_slice() {
            assert_close(j10, x[1].ln(), 1e-12);
            assert_close(j11, x[0] / x[1], 1e-12);
            assert_close(j12, x[2].sin(), 1e-12);
        } else {
            assert_eq!(row1.len(), 3);
        }
    }

    let grad = gradient(
        |v| match v {
            &[a, b] => (a * a + b * b).sqrt(),
            _ => Dual::constant(f64::NAN),
        },
        &[3.0, 4.0],
    );
    let Ok(grad) = grad else {
        assert!(grad.is_ok(), "gradient failed: {grad:?}");
        return;
    };
    if let &[g0, g1] = grad.as_slice() {
        assert_close(g0, 0.6, 1e-14);
        assert_close(g1, 0.8, 1e-14);
    } else {
        assert_eq!(grad.len(), 2);
    }

    assert_eq!(jacobian(|v| v.to_vec(), &[]), Err(AdError::EmptyInput));
    assert!(matches!(
        jacobian(|v| v.to_vec(), &[f64::NAN]),
        Err(AdError::NonFiniteInput { index: 0, .. })
    ));
}

fn assert_iso_close(res: Result<f64, IsoError>, expected: f64, tol: f64) {
    assert!(res.is_ok(), "unexpected IsoError: {res:?}");
    if let Ok(val) = res {
        assert_close(val, expected, tol);
    }
}

#[test]
fn iso_series_renard_tables_and_snapping() {
    assert_eq!(series_values(IsoSeries::R5).len(), 5);
    assert_eq!(series_values(IsoSeries::R10).len(), 10);
    assert_eq!(series_values(IsoSeries::R20).len(), 20);
    assert_eq!(series_values(IsoSeries::R40).len(), 40);

    for series in [
        IsoSeries::R5,
        IsoSeries::R10,
        IsoSeries::R20,
        IsoSeries::R40,
        IsoSeries::Module,
        IsoSeries::Spindle,
        IsoSeries::MetricFastener,
    ] {
        for pair in series_values(series).windows(2) {
            if let &[a, b] = pair {
                assert!(a < b, "{series:?} not strictly increasing");
            }
        }
    }

    assert_iso_close(nearest(2.3, IsoSeries::R5), 2.5, 1e-12);
    assert_iso_close(nearest(25.1, IsoSeries::R10), 25.0, 1e-12);
    assert_iso_close(nearest(0.95, IsoSeries::R5), 1.0, 1e-12);
    assert_iso_close(nearest(9.9, IsoSeries::R5), 10.0, 1e-12);
    assert_iso_close(nearest(1000.0, IsoSeries::R20), 1000.0, 1e-9);
    assert_iso_close(nearest(0.032, IsoSeries::R40), 0.0315, 1e-12);

    assert_iso_close(ceil_std(2.5, IsoSeries::R5), 2.5, 1e-12);
    assert_iso_close(ceil_std(2.51, IsoSeries::R5), 4.0, 1e-12);
    assert_iso_close(ceil_std(10.0, IsoSeries::R10), 10.0, 1e-12);
    assert_iso_close(ceil_std(6.4, IsoSeries::R5), 10.0, 1e-12);

    assert_iso_close(nearest(2.2, IsoSeries::Module), 2.0, 1e-12);
    assert_iso_close(ceil_std(2.2, IsoSeries::Module), 2.5, 1e-12);
    assert_iso_close(ceil_std(23.1, IsoSeries::Spindle), 25.0, 1e-12);
    assert_iso_close(nearest(11.1, IsoSeries::MetricFastener), 12.0, 1e-12);
    assert_iso_close(ceil_std(10.0, IsoSeries::MetricFastener), 10.0, 1e-12);

    assert!(matches!(
        ceil_std(65.0, IsoSeries::MetricFastener),
        Err(IsoError::OutOfRange {
            series: IsoSeries::MetricFastener,
            ..
        })
    ));
    assert!(matches!(
        nearest(0.0, IsoSeries::R10),
        Err(IsoError::NonPositive { .. })
    ));
    assert!(matches!(
        nearest(f64::INFINITY, IsoSeries::R10),
        Err(IsoError::NonFinite { .. })
    ));
}

#[test]
fn root_brent_achieves_1e12_accuracy() {
    let r1 = root_brent(|x| x * x - 2.0, 1.0, 2.0, DEFAULT_TOL, MAX_ITERS);
    assert!(r1.is_ok(), "sqrt2 failed: {r1:?}");
    if let Ok(r) = r1 {
        assert_close(r, 2.0_f64.sqrt(), 1e-12);
    }
    let r2 = root_brent(|x| x.cos() - x, 0.0, 1.0, DEFAULT_TOL, MAX_ITERS);
    assert!(r2.is_ok(), "cos root failed: {r2:?}");
    if let Ok(r) = r2 {
        assert_close(r.cos() - r, 0.0, 1e-12);
    }
    let r3 = root_brent(|x| x - 3.0, 3.0, 5.0, DEFAULT_TOL, MAX_ITERS);
    assert!(r3.is_ok(), "exact root failed: {r3:?}");
    if let Ok(r) = r3 {
        assert_close(r, 3.0, 1e-15);
    }

    assert!(matches!(
        root_brent(|x| x * x + 1.0, -2.0, 2.0, DEFAULT_TOL, MAX_ITERS),
        Err(OptError::NotBracketed { .. })
    ));
    assert!(matches!(
        root_brent(|x| x.cos() - x, 0.0, 1.0, 1e-15, 2),
        Err(OptError::NoConvergence { iters: 2, .. })
    ));
}

#[test]
fn constrained_min_mass_shaft_optimization() {
    let torque = 250.0_f64;
    let tau_allow = 55.0e6_f64;
    let rho = 7850.0_f64;
    let length = 0.6_f64;
    let d_req = (16.0 * torque / (PI * tau_allow)).cbrt();

    let shaft_mass = |d: f64| {
        let tau = 16.0 * torque / (PI * d * d * d);
        let penalty = if tau > tau_allow {
            1.0e6 * (tau / tau_allow - 1.0).powi(2)
        } else {
            0.0
        };
        rho * PI * 0.25 * d * d * length + penalty
    };

    let res_opt = minimize_bounded(shaft_mass, 0.01, 0.08, 1e-10, MAX_ITERS);
    assert!(
        res_opt.is_ok(),
        "shaft minimize_bounded failed: {res_opt:?}"
    );
    let Ok(res) = res_opt else {
        return;
    };
    assert_close(res.x, d_req, 1e-6);
    assert!(res.fx < rho * PI * 0.25 * 0.08 * 0.08 * length);

    let d_mm_res = ceil_std(res.x * 1000.0, IsoSeries::Spindle);
    assert!(d_mm_res.is_ok(), "ceil_std shaft failed: {d_mm_res:?}");
    let Ok(d_mm) = d_mm_res else {
        return;
    };
    assert!(d_mm >= d_req * 1000.0);

    let hollow_res = minimize_nelder_mead_bounded(
        |v| {
            let (od, id) = match v {
                &[od, id] => (od, id),
                _ => return f64::NAN,
            };
            let valid = if id < od * 0.75 {
                let polar = PI * (od.powi(4) - id.powi(4)) / 32.0;
                let tau = torque * (0.5 * od) / polar;
                if tau <= tau_allow {
                    0.0
                } else {
                    1.0e5 * (tau / tau_allow - 1.0).powi(2)
                }
            } else {
                1.0e6 * (1.0 + id - od * 0.75)
            };
            rho * PI * 0.25 * (od * od - id * id) * length + valid
        },
        &[0.04, 0.015],
        &[(0.015, 0.08), (0.0, 0.06)],
        1e-7,
        MAX_ITERS,
    );
    assert!(hollow_res.is_ok(), "hollow shaft failed: {hollow_res:?}");
    let Ok(hollow) = hollow_res else {
        return;
    };
    assert!(hollow.fx < res.fx);
    if let &[od, id] = hollow.x.as_slice() {
        assert!(id <= od * 0.75 + 1e-6);
    } else {
        assert_eq!(hollow.x.len(), 2);
    }

    let bnd_res = minimize_bounded(|x| 2.0 * x + 1.0, 1.0, 5.0, 1e-10, MAX_ITERS);
    assert!(bnd_res.is_ok(), "boundary minimum failed: {bnd_res:?}");
    if let Ok(bnd) = bnd_res {
        assert_close(bnd.x, 1.0, 1e-15);
    }
    assert!(matches!(
        minimize_bounded(|x| (x - 0.5).powi(2), 0.0, 1.0, 1e-12, 3),
        Err(OptError::NoConvergence { iters: 3, .. })
    ));
}

#[test]
fn pareto_frontier_dominance_invariance() {
    #[derive(Debug, PartialEq)]
    struct DesignOption {
        id: &'static str,
        mass: f64,
        cost: f64,
    }

    let designs = [
        DesignOption {
            id: "a",
            mass: 2.0,
            cost: 100.0,
        },
        DesignOption {
            id: "b",
            mass: 3.0,
            cost: 60.0,
        },
        DesignOption {
            id: "c",
            mass: 4.0,
            cost: 120.0,
        },
        DesignOption {
            id: "d",
            mass: 5.0,
            cost: 40.0,
        },
        DesignOption {
            id: "e",
            mass: 2.5,
            cost: 90.0,
        },
        DesignOption {
            id: "f",
            mass: 2.0,
            cost: 100.0,
        },
    ];

    let front_res = pareto_front(&designs, |d| vec![d.mass, d.cost]);
    assert!(front_res.is_ok(), "pareto_front failed: {front_res:?}");
    let Ok(front) = front_res else {
        return;
    };
    let ids: Vec<&str> = front.iter().map(|d| d.id).collect();
    assert_eq!(ids, vec!["a", "b", "d", "e", "f"]);

    for p in &front {
        for q in &designs {
            assert!(!dominates(&[q.mass, q.cost], &[p.mass, p.cost]));
        }
    }

    let reversed: Vec<&DesignOption> = designs.iter().rev().collect();
    let rev_res = pareto_front(&reversed, |d| vec![d.mass, d.cost]);
    assert!(rev_res.is_ok(), "reversed pareto_front failed: {rev_res:?}");
    let Ok(rev_front) = rev_res else {
        return;
    };
    let mut rev_ids: Vec<&str> = rev_front.iter().map(|d| d.id).collect();
    rev_ids.sort_unstable();
    assert_eq!(rev_ids, vec!["a", "b", "d", "e", "f"]);

    let empty: [DesignOption; 0] = [];
    assert!(pareto_front(&empty, |d| vec![d.mass]).is_ok_and(|f| f.is_empty()));
    let one = designs.get(..1).unwrap_or(&[]);
    assert!(matches!(
        pareto_front(one, |_| Vec::new()),
        Err(ParetoError::EmptyObjectives { index: 0 })
    ));
    assert!(matches!(
        pareto_front(&designs, |d| if d.id == "b" {
            vec![d.mass]
        } else {
            vec![d.mass, d.cost]
        }),
        Err(ParetoError::InconsistentObjectives {
            expected: 2,
            got: 1,
            index: 1
        })
    ));
}

fn assert_math_close(res: Result<f64, MathError>, expected: f64, tol: f64) {
    assert!(res.is_ok(), "unexpected MathError: {res:?}");
    if let Ok(val) = res {
        assert_close(val, expected, tol);
    }
}

#[test]
fn engineering_math_primitives_and_table_lookup() {
    assert_math_close(clamp(5.0, 0.0, 3.0), 3.0, 1e-15);
    assert_math_close(clamp(-2.0, 0.0, 3.0), 0.0, 1e-15);
    assert_math_close(clamp(1.5, 0.0, 3.0), 1.5, 1e-15);
    assert!(matches!(
        clamp(1.0, 3.0, 2.0),
        Err(MathError::InvalidBounds { .. })
    ));

    assert_math_close(lerp(10.0, 20.0, 0.25), 12.5, 1e-15);
    assert_math_close(lerp(7.0, 7.0, 0.4), 7.0, 1e-15);
    assert!(matches!(
        lerp(f64::NAN, 1.0, 0.5),
        Err(MathError::NonFinite)
    ));

    let xs = [0.0, 10.0, 25.0, 50.0];
    let ys = [1.0, 1.4, 2.0, 3.0];
    assert_math_close(interp1d(&xs, &ys, 0.0), 1.0, 1e-15);
    assert_math_close(interp1d(&xs, &ys, 17.5), 1.7, 1e-14);
    assert_math_close(interp1d(&xs, &ys, 50.0), 3.0, 1e-15);
    assert!(matches!(
        interp1d(&xs, &ys, 51.0),
        Err(MathError::OutOfDomain { .. })
    ));
    assert!(matches!(
        interp1d(&[0.0, 2.0, 2.0], &[1.0, 2.0, 3.0], 1.0),
        Err(MathError::NotStrictlyIncreasing { index: 2 })
    ));

    let gx = [1.0, 2.0, 4.0];
    let gy = [10.0, 20.0, 40.0];
    let table: Vec<Vec<f64>> = gx
        .iter()
        .map(|&x| gy.iter().map(|&y| 2.0 * x + 0.5 * y + 3.0).collect())
        .collect();
    assert_math_close(
        interp2d(&gx, &gy, &table, 2.5, 25.0),
        2.0 * 2.5 + 0.5 * 25.0 + 3.0,
        1e-13,
    );

    let bad_table = vec![vec![1.0, 2.0], vec![3.0, 4.0, 5.0], vec![6.0, 7.0, 8.0]];
    assert!(matches!(
        interp2d(&gx, &gy, &bad_table, 1.5, 15.0),
        Err(MathError::TableShapeMismatch { row: 0, got: 2, .. })
    ));

    assert_math_close(
        integrate_simpson(|x| x * x * x - 2.0 * x + 1.0, 0.0, 2.0, 4),
        2.0,
        1e-13,
    );
    assert_math_close(integrate_simpson(f64::sin, 0.0, PI, 200), 2.0, 1e-9);
    assert!(matches!(
        integrate_simpson(|x| x, 0.0, 1.0, 3),
        Err(MathError::InvalidIntervals { n: 3 })
    ));
}

#[test]
fn ceil_std_rejects_subnormal_underflow_without_spinning() {
    assert!(matches!(
        ceil_std(f64::MIN_POSITIVE * f64::EPSILON, IsoSeries::R10),
        Err(IsoError::ExponentOverflow { .. })
    ));
}
