use std::ops::{Add, Div, Mul, Neg, Sub};

const R5_SERIES: [f64; 6] = [1.0, 1.6, 2.5, 4.0, 6.3, 10.0];
const R10_SERIES: [f64; 11] = [1.0, 1.25, 1.6, 2.0, 2.5, 3.15, 4.0, 5.0, 6.3, 8.0, 10.0];
const R20_SERIES: [f64; 21] = [
    1.0, 1.12, 1.25, 1.4, 1.6, 1.8, 2.0, 2.24, 2.5, 2.8, 3.15, 3.55, 4.0, 4.5, 5.0, 5.6, 6.3, 7.1,
    8.0, 9.0, 10.0,
];
const R40_SERIES: [f64; 41] = [
    1.0, 1.06, 1.12, 1.18, 1.25, 1.32, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.0, 2.12, 2.24, 2.36, 2.5,
    2.65, 2.8, 3.0, 3.15, 3.35, 3.55, 3.75, 4.0, 4.25, 4.5, 4.75, 5.0, 5.3, 5.6, 6.0, 6.3, 6.7,
    7.1, 7.5, 8.0, 8.5, 9.0, 9.5, 10.0,
];

fn dominates(a: &[f64], b: &[f64]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let mut strictly_better = false;
    for (&av, &bv) in a.iter().zip(b.iter()) {
        if av.is_nan() || bv.is_nan() || av > bv {
            return false;
        }
        if av < bv {
            strictly_better = true;
        }
    }
    strictly_better
}

pub fn pareto_front(points: &[Vec<f64>]) -> Vec<usize> {
    let mut front = Vec::new();
    for (i, cand) in points.iter().enumerate() {
        if cand.iter().any(|v| v.is_nan()) {
            continue;
        }
        let dominated = points
            .iter()
            .enumerate()
            .any(|(j, other)| i != j && dominates(other, cand));
        if !dominated {
            front.push(i);
        }
    }
    front
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dual {
    pub val: f64,
    pub deriv: f64,
}

impl Dual {
    pub const fn new(val: f64, deriv: f64) -> Self {
        Self { val, deriv }
    }

    pub const fn var(val: f64) -> Self {
        Self { val, deriv: 1.0 }
    }

    pub const fn constant(val: f64) -> Self {
        Self { val, deriv: 0.0 }
    }

    pub fn sqrt(self) -> Self {
        let s = self.val.sqrt();
        Self {
            val: s,
            deriv: self.deriv / (2.0 * s),
        }
    }

    pub fn sin(self) -> Self {
        Self {
            val: self.val.sin(),
            deriv: self.deriv * self.val.cos(),
        }
    }

    pub fn cos(self) -> Self {
        Self {
            val: self.val.cos(),
            deriv: -self.deriv * self.val.sin(),
        }
    }

    pub fn powi(self, n: i32) -> Self {
        if n == 0 {
            return Self::constant(1.0);
        }
        if n == 1 {
            return self;
        }
        Self {
            val: self.val.powi(n),
            deriv: f64::from(n) * self.val.powi(n.saturating_sub(1)) * self.deriv,
        }
    }
}

impl Add for Dual {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            val: self.val + rhs.val,
            deriv: self.deriv + rhs.deriv,
        }
    }
}

impl Sub for Dual {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self {
            val: self.val - rhs.val,
            deriv: self.deriv - rhs.deriv,
        }
    }
}

impl Mul for Dual {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self {
            val: self.val * rhs.val,
            deriv: self.deriv * rhs.val + self.val * rhs.deriv,
        }
    }
}

impl Div for Dual {
    type Output = Self;

    fn div(self, rhs: Self) -> Self {
        let denom = rhs.val * rhs.val;
        Self {
            val: self.val / rhs.val,
            deriv: (self.deriv * rhs.val - self.val * rhs.deriv) / denom,
        }
    }
}

impl Neg for Dual {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            val: -self.val,
            deriv: -self.deriv,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsoSeries {
    R5,
    R10,
    R20,
    R40,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapMode {
    Nearest,
    Up,
    Down,
}

fn series_table(series: IsoSeries) -> &'static [f64] {
    match series {
        IsoSeries::R5 => &R5_SERIES,
        IsoSeries::R10 => &R10_SERIES,
        IsoSeries::R20 => &R20_SERIES,
        IsoSeries::R40 => &R40_SERIES,
    }
}

pub fn snap_iso_preferred(value: f64, series: IsoSeries, mode: SnapMode) -> f64 {
    if !value.is_finite() || value <= 0.0 {
        return value;
    }
    let table = series_table(series);
    let mut scale = 1.0_f64;
    let mut norm = value;
    while norm >= 10.0 {
        norm /= 10.0;
        scale *= 10.0;
    }
    while norm < 1.0 {
        norm *= 10.0;
        scale /= 10.0;
    }

    let mut lo = *table.first().unwrap_or(&1.0);
    let mut hi = *table.last().unwrap_or(&10.0);
    for &step in table {
        if step <= norm {
            lo = step;
        }
        if step >= norm {
            hi = step;
            break;
        }
    }

    let chosen = match mode {
        SnapMode::Down => lo,
        SnapMode::Up => hi,
        SnapMode::Nearest => {
            if (norm.ln() - lo.ln()).abs() <= (hi.ln() - norm.ln()).abs() {
                lo
            } else {
                hi
            }
        }
    };
    chosen * scale
}

#[cfg(test)]
mod tests {
    use super::{Dual, IsoSeries, SnapMode, pareto_front, snap_iso_preferred};

    #[test]
    fn extracts_non_dominated_pareto_front() {
        let pts = vec![
            vec![1.0, 5.0],
            vec![2.0, 3.0],
            vec![3.0, 4.0],
            vec![4.0, 1.0],
            vec![2.0, 3.0],
            vec![5.0, 5.0],
        ];
        assert_eq!(pareto_front(&pts), vec![0, 1, 3, 4]);
    }

    #[test]
    fn pareto_front_handles_empty_and_nan() {
        let empty: Vec<Vec<f64>> = Vec::new();
        assert!(pareto_front(&empty).is_empty());
        let with_nan = vec![vec![f64::NAN, 1.0], vec![2.0, 2.0]];
        assert_eq!(pareto_front(&with_nan), vec![1]);
    }

    #[test]
    fn dual_computes_exact_derivative_of_poly_plus_sin() {
        let x0 = 1.7_f64;
        let x = Dual::var(x0);
        let y = x.powi(3) + x.sin();
        assert!((y.val - (x0.powi(3) + x0.sin())).abs() < 1e-12);
        assert!((y.deriv - (3.0 * x0 * x0 + x0.cos())).abs() < 1e-12);
    }

    #[test]
    fn dual_chain_rule_with_div_sqrt_cos() {
        let x0 = 2.0_f64;
        let x = Dual::var(x0);
        let f = (x.cos() + Dual::constant(3.0)) / x.sqrt();
        let expected_val = (x0.cos() + 3.0) / x0.sqrt();
        let expected_deriv = (-x0.sin() * x0.sqrt() - (x0.cos() + 3.0) * (0.5 / x0.sqrt())) / x0;
        assert!((f.val - expected_val).abs() < 1e-12);
        assert!((f.deriv - expected_deriv).abs() < 1e-12);
    }

    #[test]
    fn snaps_iso_preferred_r10_and_modes() {
        let n = snap_iso_preferred(19.2, IsoSeries::R10, SnapMode::Nearest);
        let u = snap_iso_preferred(19.2, IsoSeries::R10, SnapMode::Up);
        let d = snap_iso_preferred(19.2, IsoSeries::R10, SnapMode::Down);
        assert!((n - 20.0).abs() < 1e-12);
        assert!((u - 20.0).abs() < 1e-12);
        assert!((d - 16.0).abs() < 1e-12);
        assert!((snap_iso_preferred(0.192, IsoSeries::R10, SnapMode::Nearest) - 0.2).abs() < 1e-12);
        assert!((snap_iso_preferred(250.0, IsoSeries::R5, SnapMode::Nearest) - 250.0).abs() < 1e-12);
        assert!((snap_iso_preferred(1.06, IsoSeries::R40, SnapMode::Nearest) - 1.06).abs() < 1e-12);
    }
}
