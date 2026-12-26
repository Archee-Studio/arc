use serde::{Deserialize, Serialize};

use super::ControlError;
use super::mat::{DenseMat, symmetric_min_eigenvalue};

const MAX_STATE: usize = 8;
const SYM_TOL: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kalman1d {
    pub state: f64,
    pub variance: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kalman1dUpdate {
    pub state: f64,
    pub prior_variance: f64,
    pub posterior_variance: f64,
    pub gain: f64,
    pub variance_reduced: bool,
}

impl Kalman1d {
    pub fn new(initial_state: f64, initial_variance: f64) -> Result<Self, ControlError> {
        if !initial_state.is_finite() || !initial_variance.is_finite() || initial_variance <= 0.0 {
            return Err(ControlError::InvalidParameter(
                "initial state must be finite and variance positive",
            ));
        }
        Ok(Self {
            state: initial_state,
            variance: initial_variance,
        })
    }

    pub fn predict(&mut self, a: f64, b_u: f64, process_var_q: f64) -> Result<(), ControlError> {
        if !a.is_finite() || !b_u.is_finite() || !process_var_q.is_finite() || process_var_q < 0.0 {
            return Err(ControlError::InvalidParameter(
                "predict parameters must be finite with non-negative process variance",
            ));
        }
        self.state = a * self.state + b_u;
        self.variance = a * a * self.variance + process_var_q;
        Ok(())
    }

    pub fn update(
        &mut self,
        measurement: f64,
        c: f64,
        meas_var_r: f64,
    ) -> Result<Kalman1dUpdate, ControlError> {
        if !measurement.is_finite()
            || !c.is_finite()
            || c == 0.0
            || !meas_var_r.is_finite()
            || meas_var_r <= 0.0
        {
            return Err(ControlError::InvalidParameter(
                "update requires finite measurement, nonzero c, and positive r",
            ));
        }
        let prior_variance = self.variance;
        let innovation_var = c * c * prior_variance + meas_var_r;
        let gain = prior_variance * c / innovation_var;
        self.state += gain * (measurement - c * self.state);
        let one_minus = 1.0 - gain * c;
        let posterior_variance = one_minus * one_minus * prior_variance + gain * gain * meas_var_r;
        self.variance = posterior_variance;
        Ok(Kalman1dUpdate {
            state: self.state,
            prior_variance,
            posterior_variance,
            gain,
            variance_reduced: posterior_variance < prior_variance,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kalman {
    pub n: usize,
    pub state: Vec<f64>,
    pub covariance: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KalmanUpdate {
    pub state: Vec<f64>,
    pub prior_trace: f64,
    pub posterior_trace: f64,
    pub is_symmetric: bool,
    pub is_positive_definite: bool,
    pub variance_reduced: bool,
}

impl Kalman {
    pub fn new(n: usize, state: Vec<f64>, covariance: Vec<f64>) -> Result<Self, ControlError> {
        if n == 0 || n > MAX_STATE {
            return Err(ControlError::InvalidParameter(
                "Kalman state dimension must be in 1..=8",
            ));
        }
        if state.len() != n || state.iter().any(|v| !v.is_finite()) {
            return Err(ControlError::DimensionMismatch {
                expected: n,
                actual: state.len(),
            });
        }
        let cov = DenseMat::from_slice(n, n, &covariance)?;
        if !cov.is_symmetric(SYM_TOL) {
            return Err(ControlError::NotSymmetric);
        }
        if symmetric_min_eigenvalue(&cov)? <= 0.0 {
            return Err(ControlError::NotPositiveDefinite);
        }
        Ok(Self {
            n,
            state,
            covariance: cov.data,
        })
    }

    pub fn predict(
        &mut self,
        a: &[f64],
        b: &[f64],
        u: &[f64],
        q: &[f64],
    ) -> Result<(), ControlError> {
        let a_mat = DenseMat::from_slice(self.n, self.n, a)?;
        let m = u.len();
        let b_mat = if m == 0 {
            DenseMat::zeros(self.n, 0)
        } else {
            DenseMat::from_slice(self.n, m, b)?
        };
        let mut q_mat = DenseMat::from_slice(self.n, self.n, q)?;
        if !q_mat.is_symmetric(SYM_TOL) {
            return Err(ControlError::NotSymmetric);
        }
        q_mat.symmetrize();
        let ax = a_mat.mul_vec(&self.state);
        let bu = if m == 0 {
            vec![0.0; self.n]
        } else {
            b_mat.mul_vec(u)
        };
        self.state = ax.iter().zip(bu.iter()).map(|(x, y)| x + y).collect();
        let p_mat = DenseMat::from_slice(self.n, self.n, &self.covariance)?;
        let mut p_next = a_mat.mul(&p_mat).mul(&a_mat.transpose()).add(&q_mat);
        p_next.symmetrize();
        self.covariance = p_next.data;
        Ok(())
    }

    pub fn update(
        &mut self,
        c: &[f64],
        r: &[f64],
        z: &[f64],
    ) -> Result<KalmanUpdate, ControlError> {
        let meas_n = z.len();
        if meas_n == 0 || meas_n > MAX_STATE {
            return Err(ControlError::InvalidParameter(
                "Kalman measurement dimension must be in 1..=8",
            ));
        }
        if z.iter().any(|v| !v.is_finite()) {
            return Err(ControlError::InvalidParameter("measurement must be finite"));
        }
        let c_mat = DenseMat::from_slice(meas_n, self.n, c)?;
        let mut r_mat = DenseMat::from_slice(meas_n, meas_n, r)?;
        if !r_mat.is_symmetric(SYM_TOL) {
            return Err(ControlError::NotSymmetric);
        }
        r_mat.symmetrize();
        if symmetric_min_eigenvalue(&r_mat)? <= 0.0 {
            return Err(ControlError::NotPositiveDefinite);
        }
        let p_mat = DenseMat::from_slice(self.n, self.n, &self.covariance)?;
        let prior_trace = p_mat.trace();
        let ct = c_mat.transpose();
        let s = c_mat.mul(&p_mat).mul(&ct).add(&r_mat);
        let s_inv = s.inverse()?;
        let k_gain = p_mat.mul(&ct).mul(&s_inv);
        let cx = c_mat.mul_vec(&self.state);
        let innov: Vec<f64> = z.iter().zip(cx.iter()).map(|(zi, cxi)| zi - cxi).collect();
        let dx = k_gain.mul_vec(&innov);
        self.state = self
            .state
            .iter()
            .zip(dx.iter())
            .map(|(x, d)| x + d)
            .collect();

        let i_kc = DenseMat::identity(self.n).sub(&k_gain.mul(&c_mat));
        let mut p_post = i_kc
            .mul(&p_mat)
            .mul(&i_kc.transpose())
            .add(&k_gain.mul(&r_mat).mul(&k_gain.transpose()));
        p_post.symmetrize();
        let is_symmetric = p_post.is_symmetric(SYM_TOL);
        let min_eig = symmetric_min_eigenvalue(&p_post)?;
        let is_positive_definite = min_eig > 0.0;
        let posterior_trace = p_post.trace();
        self.covariance = p_post.data;
        Ok(KalmanUpdate {
            state: self.state.clone(),
            prior_trace,
            posterior_trace,
            is_symmetric,
            is_positive_definite,
            variance_reduced: posterior_trace < prior_trace,
        })
    }
}
