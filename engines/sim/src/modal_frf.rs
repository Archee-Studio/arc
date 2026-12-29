use std::f64::consts::TAU;

use crate::error::SimError;

#[derive(Debug, Clone, PartialEq)]
pub struct ModalSystem {
    pub natural_freqs_hz: Vec<f64>,
    pub modal_damping: Vec<f64>,
    pub modal_masses: Vec<f64>,
    pub mode_shapes_at_exc: Vec<f64>,
    pub mode_shapes_at_resp: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrfPoint {
    pub freq_hz: f64,
    pub real: f64,
    pub imag: f64,
    pub magnitude_m_per_n: f64,
    pub phase_rad: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CampbellCrossing {
    pub mode_index: usize,
    pub harmonic_order: u32,
    pub crossing_rpm: f64,
    pub natural_freq_hz: f64,
    pub separation_margin_pct: f64,
    pub safe: bool,
}

fn invalid(field: &'static str, detail: String) -> SimError {
    SimError::InvalidSpec { field, detail }
}

fn usize_to_f64(value: usize, field: &'static str) -> Result<f64, SimError> {
    let n = u32::try_from(value)
        .map_err(|_e| invalid(field, format!("count {value} exceeds u32 range")))?;
    Ok(f64::from(n))
}

impl ModalSystem {
    pub fn validate(&self) -> Result<(), SimError> {
        let n = self.natural_freqs_hz.len();
        if n == 0 {
            return Err(invalid(
                "natural_freqs_hz",
                "must contain at least 1 mode".to_owned(),
            ));
        }
        if self.modal_damping.len() != n
            || self.modal_masses.len() != n
            || self.mode_shapes_at_exc.len() != n
            || self.mode_shapes_at_resp.len() != n
        {
            return Err(invalid(
                "modal_system",
                "all modal vectors must have equal length".to_owned(),
            ));
        }
        for &fn_hz in &self.natural_freqs_hz {
            if !fn_hz.is_finite() {
                return Err(SimError::NonFinite {
                    field: "natural_freqs_hz",
                    value: fn_hz,
                });
            }
            if fn_hz <= 0.0 {
                return Err(invalid("natural_freqs_hz", "must be > 0".to_owned()));
            }
        }
        for &zeta in &self.modal_damping {
            if !zeta.is_finite() {
                return Err(SimError::NonFinite {
                    field: "modal_damping",
                    value: zeta,
                });
            }
            if zeta < 0.0 {
                return Err(invalid("modal_damping", "must be >= 0".to_owned()));
            }
        }
        for &mass in &self.modal_masses {
            if !mass.is_finite() {
                return Err(SimError::NonFinite {
                    field: "modal_masses",
                    value: mass,
                });
            }
            if mass <= 0.0 {
                return Err(invalid("modal_masses", "must be > 0".to_owned()));
            }
        }
        for &phi in &self.mode_shapes_at_exc {
            if !phi.is_finite() {
                return Err(SimError::NonFinite {
                    field: "mode_shapes_at_exc",
                    value: phi,
                });
            }
        }
        for &phi in &self.mode_shapes_at_resp {
            if !phi.is_finite() {
                return Err(SimError::NonFinite {
                    field: "mode_shapes_at_resp",
                    value: phi,
                });
            }
        }
        Ok(())
    }
}

fn eval_frf_point(sys: &ModalSystem, freq_hz: f64) -> Result<FrfPoint, SimError> {
    let w = TAU * freq_hz;
    let w_sq = w * w;
    let mut real = 0.0_f64;
    let mut imag = 0.0_f64;
    for idx in 0..sys.natural_freqs_hz.len() {
        let fn_hz = *sys
            .natural_freqs_hz
            .get(idx)
            .ok_or_else(|| invalid("natural_freqs_hz", "mode index out of bounds".to_owned()))?;
        let zeta = *sys
            .modal_damping
            .get(idx)
            .ok_or_else(|| invalid("modal_damping", "mode index out of bounds".to_owned()))?;
        let mass = *sys
            .modal_masses
            .get(idx)
            .ok_or_else(|| invalid("modal_masses", "mode index out of bounds".to_owned()))?;
        let phi_exc = *sys
            .mode_shapes_at_exc
            .get(idx)
            .ok_or_else(|| invalid("mode_shapes_at_exc", "mode index out of bounds".to_owned()))?;
        let phi_resp = *sys
            .mode_shapes_at_resp
            .get(idx)
            .ok_or_else(|| invalid("mode_shapes_at_resp", "mode index out of bounds".to_owned()))?;
        let wr = TAU * fn_hz;
        let den_re = mass * (wr * wr - w_sq);
        let den_im = mass * (2.0 * zeta * wr * w);
        let den_sq = den_re * den_re + den_im * den_im;
        if !den_sq.is_finite() || den_sq == 0.0 {
            return Err(invalid(
                "freq_hz",
                format!("undamped resonance singularity or overflow at {freq_hz} Hz"),
            ));
        }
        let num = phi_exc * phi_resp;
        real += num * den_re / den_sq;
        imag += -num * den_im / den_sq;
    }
    if !real.is_finite() || !imag.is_finite() {
        return Err(SimError::NonFinite {
            field: "frf",
            value: if real.is_finite() { imag } else { real },
        });
    }
    let magnitude_m_per_n = real.hypot(imag);
    let phase_rad = imag.atan2(real);
    Ok(FrfPoint {
        freq_hz,
        real,
        imag,
        magnitude_m_per_n,
        phase_rad,
    })
}

pub fn sweep_harmonic_frf(
    sys: &ModalSystem,
    f_start_hz: f64,
    f_end_hz: f64,
    steps: usize,
) -> Result<Vec<FrfPoint>, SimError> {
    sys.validate()?;
    if !f_start_hz.is_finite() {
        return Err(SimError::NonFinite {
            field: "f_start_hz",
            value: f_start_hz,
        });
    }
    if !f_end_hz.is_finite() {
        return Err(SimError::NonFinite {
            field: "f_end_hz",
            value: f_end_hz,
        });
    }
    if f_start_hz < 0.0 {
        return Err(invalid("f_start_hz", "must be >= 0".to_owned()));
    }
    if f_end_hz < f_start_hz {
        return Err(invalid("f_end_hz", "must be >= f_start_hz".to_owned()));
    }
    if steps == 0 {
        return Err(invalid("steps", "must be >= 1".to_owned()));
    }
    if steps == 1 {
        if f_end_hz > f_start_hz {
            return Err(invalid(
                "steps",
                "must be >= 2 when f_end_hz > f_start_hz".to_owned(),
            ));
        }
        return Ok(vec![eval_frf_point(sys, f_start_hz)?]);
    }
    let denom = usize_to_f64(steps - 1, "steps")?;
    let span = f_end_hz - f_start_hz;
    let mut points = Vec::with_capacity(steps);
    for i in 0..steps {
        let freq_hz = if i + 1 == steps {
            f_end_hz
        } else {
            f_start_hz + span * usize_to_f64(i, "steps")? / denom
        };
        points.push(eval_frf_point(sys, freq_hz)?);
    }
    Ok(points)
}

pub fn check_campbell_margins(
    natural_freqs_hz: &[f64],
    operating_rpm: f64,
    orders: &[u32],
    min_margin_pct: f64,
) -> Result<Vec<CampbellCrossing>, SimError> {
    if natural_freqs_hz.is_empty() {
        return Err(invalid(
            "natural_freqs_hz",
            "must contain at least 1 mode".to_owned(),
        ));
    }
    if !operating_rpm.is_finite() {
        return Err(SimError::NonFinite {
            field: "operating_rpm",
            value: operating_rpm,
        });
    }
    if operating_rpm <= 0.0 {
        return Err(invalid("operating_rpm", "must be > 0".to_owned()));
    }
    if orders.is_empty() {
        return Err(invalid(
            "orders",
            "must contain at least 1 harmonic order".to_owned(),
        ));
    }
    if !min_margin_pct.is_finite() {
        return Err(SimError::NonFinite {
            field: "min_margin_pct",
            value: min_margin_pct,
        });
    }
    if min_margin_pct < 0.0 {
        return Err(invalid("min_margin_pct", "must be >= 0".to_owned()));
    }
    let cap = natural_freqs_hz
        .len()
        .checked_mul(orders.len())
        .ok_or_else(|| invalid("orders", "crossing count overflow".to_owned()))?;
    let mut crossings = Vec::with_capacity(cap);
    for (mode_index, &natural_freq_hz) in natural_freqs_hz.iter().enumerate() {
        if !natural_freq_hz.is_finite() {
            return Err(SimError::NonFinite {
                field: "natural_freqs_hz",
                value: natural_freq_hz,
            });
        }
        if natural_freq_hz <= 0.0 {
            return Err(invalid("natural_freqs_hz", "must be > 0".to_owned()));
        }
        for &harmonic_order in orders {
            if harmonic_order == 0 {
                return Err(invalid("orders", "harmonic order must be >= 1".to_owned()));
            }
            let crossing_rpm = 60.0 * natural_freq_hz / f64::from(harmonic_order);
            let separation_margin_pct =
                ((crossing_rpm - operating_rpm).abs() / operating_rpm) * 100.0;
            let safe = separation_margin_pct >= min_margin_pct;
            crossings.push(CampbellCrossing {
                mode_index,
                harmonic_order,
                crossing_rpm,
                natural_freq_hz,
                separation_margin_pct,
                safe,
            });
        }
    }
    Ok(crossings)
}
