use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dual {
    pub val: f64,
    pub deriv: f64,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum AdError {
    #[error("empty Jacobian input vector")]
    EmptyInput,
    #[error("non-finite input at index {index}: {value}")]
    NonFiniteInput { index: usize, value: f64 },
    #[error("inconsistent output length: expected {expected}, got {got} at column {column}")]
    InconsistentOutput {
        expected: usize,
        got: usize,
        column: usize,
    },
    #[error("non-finite output at row {row}, column {column}")]
    NonFiniteOutput { row: usize, column: usize },
}

impl Dual {
    pub const fn new(val: f64, deriv: f64) -> Self {
        Self { val, deriv }
    }

    pub const fn constant(val: f64) -> Self {
        Self { val, deriv: 0.0 }
    }

    pub const fn variable(val: f64) -> Self {
        Self { val, deriv: 1.0 }
    }

    pub fn pow(self, exp: Self) -> Self {
        let val = self.val.powf(exp.val);
        if exp.deriv.abs() <= 0.0 {
            let deriv = if exp.val.abs() <= 0.0 || self.deriv.abs() <= 0.0 {
                0.0
            } else {
                exp.val * self.val.powf(exp.val - 1.0) * self.deriv
            };
            return Self { val, deriv };
        }
        if self.val <= 0.0 {
            return Self {
                val,
                deriv: f64::NAN,
            };
        }
        let deriv = val * (exp.deriv * self.val.ln() + exp.val * self.deriv / self.val);
        Self { val, deriv }
    }

    pub fn powf(self, exp: f64) -> Self {
        self.pow(Self::constant(exp))
    }

    pub fn powi(self, exp: i32) -> Self {
        let val = self.val.powi(exp);
        let deriv = if exp == 0 || self.deriv.abs() <= 0.0 {
            0.0
        } else {
            f64::from(exp) * self.val.powi(exp - 1) * self.deriv
        };
        Self { val, deriv }
    }

    pub fn sqrt(self) -> Self {
        let val = self.val.sqrt();
        let deriv = if self.deriv.abs() <= 0.0 && self.val >= 0.0 {
            0.0
        } else {
            self.deriv / (2.0 * val)
        };
        Self { val, deriv }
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

    pub fn tan(self) -> Self {
        let c = self.val.cos();
        Self {
            val: self.val.tan(),
            deriv: self.deriv / (c * c),
        }
    }

    pub fn ln(self) -> Self {
        Self {
            val: self.val.ln(),
            deriv: self.deriv / self.val,
        }
    }

    pub fn exp(self) -> Self {
        let val = self.val.exp();
        Self {
            val,
            deriv: self.deriv * val,
        }
    }

    pub fn abs(self) -> Self {
        let deriv = if self.val > 0.0 {
            self.deriv
        } else if self.val < 0.0 {
            -self.deriv
        } else {
            0.0
        };
        Self {
            val: self.val.abs(),
            deriv,
        }
    }

    pub fn min(self, other: Self) -> Self {
        if self.val.is_nan() {
            other
        } else if other.val.is_nan() || self.val <= other.val {
            self
        } else {
            other
        }
    }

    pub fn max(self, other: Self) -> Self {
        if self.val.is_nan() {
            other
        } else if other.val.is_nan() || self.val >= other.val {
            self
        } else {
            other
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
        Self {
            val: self.val / rhs.val,
            deriv: (self.deriv * rhs.val - self.val * rhs.deriv) / (rhs.val * rhs.val),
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

fn validate_input(x: &[f64]) -> Result<(), AdError> {
    if x.is_empty() {
        return Err(AdError::EmptyInput);
    }
    for (index, &value) in x.iter().enumerate() {
        if !value.is_finite() {
            return Err(AdError::NonFiniteInput { index, value });
        }
    }
    Ok(())
}

pub fn jacobian<F>(mut f: F, x: &[f64]) -> Result<Vec<Vec<f64>>, AdError>
where
    F: FnMut(&[Dual]) -> Vec<Dual>,
{
    validate_input(x)?;
    let n = x.len();
    let mut seed = Vec::with_capacity(n);
    let mut jac: Option<Vec<Vec<f64>>> = None;

    for col in 0..n {
        seed.clear();
        for (idx, &val) in x.iter().enumerate() {
            seed.push(if idx == col {
                Dual::variable(val)
            } else {
                Dual::constant(val)
            });
        }
        let out = f(&seed);
        let rows = jac.get_or_insert_with(|| vec![Vec::with_capacity(n); out.len()]);
        if out.len() != rows.len() {
            return Err(AdError::InconsistentOutput {
                expected: rows.len(),
                got: out.len(),
                column: col,
            });
        }
        for (row_idx, (row, dual)) in rows.iter_mut().zip(out.iter()).enumerate() {
            if !dual.val.is_finite() || !dual.deriv.is_finite() {
                return Err(AdError::NonFiniteOutput {
                    row: row_idx,
                    column: col,
                });
            }
            row.push(dual.deriv);
        }
    }

    Ok(jac.unwrap_or_default())
}

pub fn gradient<F>(mut f: F, x: &[f64]) -> Result<Vec<f64>, AdError>
where
    F: FnMut(&[Dual]) -> Dual,
{
    let jac = jacobian(|v| vec![f(v)], x)?;
    Ok(jac.into_iter().next().unwrap_or_default())
}
