const R5: &[f64] = &[1.0, 1.6, 2.5, 4.0, 6.3];

const R10: &[f64] = &[1.0, 1.25, 1.6, 2.0, 2.5, 3.15, 4.0, 5.0, 6.3, 8.0];

const R20: &[f64] = &[
    1.0, 1.12, 1.25, 1.4, 1.6, 1.8, 2.0, 2.24, 2.5, 2.8, 3.15, 3.55, 4.0, 4.5, 5.0, 5.6, 6.3, 7.1,
    8.0, 9.0,
];

const R40: &[f64] = &[
    1.0, 1.06, 1.12, 1.18, 1.25, 1.32, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.0, 2.12, 2.24, 2.36, 2.5,
    2.65, 2.8, 3.0, 3.15, 3.35, 3.55, 3.75, 4.0, 4.25, 4.5, 4.75, 5.0, 5.3, 5.6, 6.0, 6.3, 6.7,
    7.1, 7.5, 8.0, 8.5, 9.0, 9.5,
];

const ISO_MODULE: &[f64] = &[
    0.05, 0.06, 0.08, 0.1, 0.12, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.8, 1.0, 1.25, 1.5, 2.0,
    2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 32.0, 40.0, 50.0,
];

const ISO_SPINDLE: &[f64] = &[
    3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 14.0, 15.0, 16.0, 17.0, 18.0, 20.0, 22.0, 25.0,
    28.0, 30.0, 32.0, 35.0, 38.0, 40.0, 42.0, 45.0, 48.0, 50.0, 55.0, 60.0, 65.0, 70.0, 75.0, 80.0,
    85.0, 90.0, 95.0, 100.0, 105.0, 110.0, 120.0, 130.0, 140.0, 150.0, 160.0, 170.0, 180.0, 190.0,
    200.0, 220.0, 240.0, 250.0, 260.0, 280.0, 300.0, 320.0, 340.0, 360.0, 380.0, 400.0, 420.0,
    440.0, 460.0, 480.0, 500.0,
];

const METRIC_FASTENER: &[f64] = &[
    1.0, 1.2, 1.6, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0,
    24.0, 27.0, 30.0, 33.0, 36.0, 39.0, 42.0, 45.0, 48.0, 52.0, 56.0, 60.0, 64.0,
];

const REL_EPS: f64 = 1e-12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IsoSeries {
    R5,
    R10,
    R20,
    R40,
    Module,
    Spindle,
    MetricFastener,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum IsoError {
    #[error("value must be finite, got {value}")]
    NonFinite { value: f64 },
    #[error("value must be strictly positive, got {value}")]
    NonPositive { value: f64 },
    #[error("exponent out of f64 decade range for value {value}")]
    ExponentOverflow { value: f64 },
    #[error("value {value} exceeds maximum {max} in {series:?}")]
    OutOfRange {
        value: f64,
        series: IsoSeries,
        max: f64,
    },
}

pub const fn series_values(series: IsoSeries) -> &'static [f64] {
    match series {
        IsoSeries::R5 => R5,
        IsoSeries::R10 => R10,
        IsoSeries::R20 => R20,
        IsoSeries::R40 => R40,
        IsoSeries::Module => ISO_MODULE,
        IsoSeries::Spindle => ISO_SPINDLE,
        IsoSeries::MetricFastener => METRIC_FASTENER,
    }
}

fn validate_positive(val: f64) -> Result<(), IsoError> {
    if !val.is_finite() {
        return Err(IsoError::NonFinite { value: val });
    }
    if val <= 0.0 {
        return Err(IsoError::NonPositive { value: val });
    }
    Ok(())
}

fn renard_decade(val: f64) -> Result<(i32, f64), IsoError> {
    if !val.is_normal() || val <= 0.0 {
        return Err(IsoError::ExponentOverflow { value: val });
    }
    let mut exp = 0_i32;
    let mut m = val;
    for &(step_exp, step_val) in &[(64_i32, 1e64), (16, 1e16), (4, 1e4), (1, 10.0)] {
        while m >= step_val {
            m /= step_val;
            exp = exp
                .checked_add(step_exp)
                .ok_or(IsoError::ExponentOverflow { value: val })?;
        }
    }
    for &(step_exp, step_val) in &[(64_i32, 1e64), (16, 1e16), (4, 1e4), (1, 10.0)] {
        while m < 1.0 / step_val {
            m *= step_val;
            exp = exp
                .checked_sub(step_exp)
                .ok_or(IsoError::ExponentOverflow { value: val })?;
        }
    }
    if m < 1.0 {
        exp = exp
            .checked_sub(1)
            .ok_or(IsoError::ExponentOverflow { value: val })?;
    }
    let mut scale = 10.0_f64.powi(exp);
    let mut mantissa = val / scale;
    if mantissa >= 10.0 {
        exp = exp
            .checked_add(1)
            .ok_or(IsoError::ExponentOverflow { value: val })?;
        scale = 10.0_f64.powi(exp);
        mantissa = val / scale;
    } else if mantissa < 1.0 {
        exp = exp
            .checked_sub(1)
            .ok_or(IsoError::ExponentOverflow { value: val })?;
        scale = 10.0_f64.powi(exp);
        mantissa = val / scale;
    }
    if !scale.is_finite() || !mantissa.is_finite() {
        return Err(IsoError::ExponentOverflow { value: val });
    }
    Ok((exp, mantissa))
}

fn nearest_renard(val: f64, table: &[f64]) -> Result<f64, IsoError> {
    let (exp, mantissa) = renard_decade(val)?;
    let scale = 10.0_f64.powi(exp);
    let idx = table.partition_point(|&entry| entry < mantissa);
    let (lo, hi) = if idx == 0 {
        let prev = table.last().copied().unwrap_or(1.0) * 10.0_f64.powi(exp - 1);
        let next = table.first().copied().unwrap_or(1.0) * scale;
        (prev, next)
    } else if idx >= table.len() {
        let prev = table.last().copied().unwrap_or(1.0) * scale;
        let next = table.first().copied().unwrap_or(1.0) * 10.0_f64.powi(exp + 1);
        (prev, next)
    } else {
        let prev = table.get(idx - 1).copied().unwrap_or(1.0) * scale;
        let next = table.get(idx).copied().unwrap_or(1.0) * scale;
        (prev, next)
    };
    let chosen = if (val - lo).abs() <= (hi - val).abs() {
        lo
    } else {
        hi
    };
    if !chosen.is_finite() {
        return Err(IsoError::ExponentOverflow { value: val });
    }
    Ok(chosen)
}

fn ceil_renard(val: f64, table: &[f64]) -> Result<f64, IsoError> {
    let target = val * (1.0 - REL_EPS);
    let (exp, mantissa) = renard_decade(target)?;
    let scale = 10.0_f64.powi(exp);
    let idx = table.partition_point(|&entry| entry < mantissa);
    let chosen = if idx < table.len() {
        table.get(idx).copied().unwrap_or(1.0) * scale
    } else {
        table.first().copied().unwrap_or(1.0) * 10.0_f64.powi(exp + 1)
    };
    if !chosen.is_finite() {
        return Err(IsoError::ExponentOverflow { value: val });
    }
    Ok(chosen)
}

fn nearest_discrete(val: f64, table: &[f64]) -> f64 {
    let idx = table.partition_point(|&entry| entry < val);
    if idx == 0 {
        return table.first().copied().unwrap_or(val);
    }
    if idx >= table.len() {
        return table.last().copied().unwrap_or(val);
    }
    let lo = table.get(idx - 1).copied().unwrap_or(val);
    let hi = table.get(idx).copied().unwrap_or(val);
    if (val - lo).abs() <= (hi - val).abs() {
        lo
    } else {
        hi
    }
}

fn ceil_discrete(val: f64, series: IsoSeries, table: &[f64]) -> Result<f64, IsoError> {
    let target = val * (1.0 - REL_EPS);
    let idx = table.partition_point(|&entry| entry < target);
    if let Some(&entry) = table.get(idx) {
        return Ok(entry);
    }
    let max = table.last().copied().unwrap_or(0.0);
    Err(IsoError::OutOfRange {
        value: val,
        series,
        max,
    })
}

pub fn nearest(val: f64, series: IsoSeries) -> Result<f64, IsoError> {
    validate_positive(val)?;
    let table = series_values(series);
    match series {
        IsoSeries::R5 | IsoSeries::R10 | IsoSeries::R20 | IsoSeries::R40 => {
            nearest_renard(val, table)
        }
        IsoSeries::Module | IsoSeries::Spindle | IsoSeries::MetricFastener => {
            Ok(nearest_discrete(val, table))
        }
    }
}

pub fn ceil_std(val: f64, series: IsoSeries) -> Result<f64, IsoError> {
    validate_positive(val)?;
    let table = series_values(series);
    match series {
        IsoSeries::R5 | IsoSeries::R10 | IsoSeries::R20 | IsoSeries::R40 => ceil_renard(val, table),
        IsoSeries::Module | IsoSeries::Spindle | IsoSeries::MetricFastener => {
            ceil_discrete(val, series, table)
        }
    }
}
