use crate::back::prove::error::ProveError;
use crate::back::prove::interval::Interval;

const MAX_CORNER_PARAMS: usize = 12;

const SIZE_UPPER_MM: [f64; 13] = [
    3.0, 6.0, 10.0, 18.0, 30.0, 50.0, 80.0, 120.0, 180.0, 250.0, 315.0, 400.0, 500.0,
];

const IT5_UM: [i32; 13] = [4, 5, 6, 8, 9, 11, 13, 15, 18, 20, 23, 25, 27];
const IT6_UM: [i32; 13] = [6, 8, 9, 11, 13, 16, 19, 22, 25, 29, 32, 36, 40];
const IT7_UM: [i32; 13] = [10, 12, 15, 18, 21, 25, 30, 35, 40, 46, 52, 57, 63];
const IT8_UM: [i32; 13] = [14, 18, 22, 27, 33, 39, 46, 54, 63, 72, 81, 89, 97];
const IT9_UM: [i32; 13] = [25, 30, 36, 43, 52, 62, 74, 87, 100, 115, 130, 140, 155];
const IT10_UM: [i32; 13] = [40, 48, 58, 70, 84, 100, 120, 140, 160, 185, 210, 230, 250];
const IT11_UM: [i32; 13] = [60, 75, 90, 110, 130, 160, 190, 220, 250, 290, 320, 360, 400];

const SHAFT_G_ES_UM: [i32; 13] = [-2, -4, -5, -6, -7, -9, -10, -12, -14, -15, -17, -18, -20];
const SHAFT_F_ES_UM: [i32; 13] = [-6, -10, -13, -16, -20, -25, -30, -36, -43, -50, -56, -62, -68];
const SHAFT_E_ES_UM: [i32; 13] = [
    -14, -20, -25, -32, -40, -50, -60, -72, -85, -100, -110, -125, -135,
];
const SHAFT_K_EI_UM: [i32; 13] = [0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4, 5];
const SHAFT_P_EI_UM: [i32; 13] = [6, 12, 15, 18, 22, 26, 32, 37, 43, 50, 56, 62, 68];

#[derive(Clone, Debug, PartialEq)]
pub struct ParamBand {
    pub name: String,
    pub nominal: f64,
    pub lo_tol: f64,
    pub hi_tol: f64,
}

impl ParamBand {
    pub fn new(
        name: impl Into<String>,
        nominal: f64,
        lo_tol: f64,
        hi_tol: f64,
    ) -> Result<Self, ProveError> {
        let name = name.into();
        let lo = nominal + lo_tol;
        let hi = nominal + hi_tol;
        if !nominal.is_finite()
            || !lo_tol.is_finite()
            || !hi_tol.is_finite()
            || !lo.is_finite()
            || !hi.is_finite()
            || lo > hi
        {
            return Err(ProveError::InvalidBand { name });
        }
        Ok(Self {
            name,
            nominal,
            lo_tol,
            hi_tol,
        })
    }

    pub fn symmetric(name: impl Into<String>, nominal: f64, tol: f64) -> Result<Self, ProveError> {
        if !tol.is_finite() || tol < 0.0 {
            return Err(ProveError::InvalidBand { name: name.into() });
        }
        Self::new(name, nominal, -tol, tol)
    }

    pub fn lo(&self) -> f64 {
        self.nominal + self.lo_tol
    }

    pub fn hi(&self) -> f64 {
        self.nominal + self.hi_tol
    }

    pub fn to_interval(&self) -> Result<Interval, ProveError> {
        Interval::new(self.lo(), self.hi())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CornerVerdict {
    pub passed: bool,
    pub corners_evaluated: usize,
    pub worst_min: f64,
    pub worst_max: f64,
    pub min_witness: Vec<f64>,
    pub max_witness: Vec<f64>,
    pub margin: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IsoFit {
    pub nominal_mm: f64,
    pub hole: ParamBand,
    pub shaft: ParamBand,
    pub clearance: Interval,
}

pub fn evaluate_all_corners<F>(
    params: &[ParamBand],
    limit_lo: f64,
    limit_hi: f64,
    eval: F,
) -> Result<CornerVerdict, ProveError>
where
    F: Fn(&[f64]) -> f64,
{
    if params.len() > MAX_CORNER_PARAMS {
        return Err(ProveError::TooManyCorners {
            count: params.len(),
            max: MAX_CORNER_PARAMS,
        });
    }
    if !limit_lo.is_finite() || !limit_hi.is_finite() || limit_lo > limit_hi {
        return Err(ProveError::InvalidInterval {
            lo: limit_lo,
            hi: limit_hi,
        });
    }
    for param in params {
        if !param.nominal.is_finite()
            || !param.lo_tol.is_finite()
            || !param.hi_tol.is_finite()
            || !param.lo().is_finite()
            || !param.hi().is_finite()
            || param.lo() > param.hi()
        {
            return Err(ProveError::InvalidBand {
                name: param.name.clone(),
            });
        }
    }

    let n = params.len();
    let n_bits = u32::try_from(n).ok().ok_or(ProveError::TooManyCorners {
        count: n,
        max: MAX_CORNER_PARAMS,
    })?;
    let total = 1_usize
        .checked_shl(n_bits)
        .ok_or(ProveError::TooManyCorners {
            count: n,
            max: MAX_CORNER_PARAMS,
        })?;

    let mut point = vec![0.0_f64; n];
    let mut worst_min = f64::INFINITY;
    let mut worst_max = f64::NEG_INFINITY;
    let mut min_witness = Vec::with_capacity(n);
    let mut max_witness = Vec::with_capacity(n);

    for mask in 0..total {
        for (bit, param) in params.iter().enumerate() {
            let pick_hi = (mask >> bit) & 1 == 1;
            if let Some(slot) = point.get_mut(bit) {
                *slot = if pick_hi { param.hi() } else { param.lo() };
            }
        }
        let val = eval(&point);
        if !val.is_finite() {
            return Err(ProveError::NonFiniteBound);
        }
        if val < worst_min {
            worst_min = val;
            min_witness.clone_from(&point);
        }
        if val > worst_max {
            worst_max = val;
            max_witness.clone_from(&point);
        }
    }

    let lo_margin = worst_min - limit_lo;
    let hi_margin = limit_hi - worst_max;
    let margin = lo_margin.min(hi_margin);
    let passed = worst_min >= limit_lo && worst_max <= limit_hi;

    Ok(CornerVerdict {
        passed,
        corners_evaluated: total,
        worst_min,
        worst_max,
        min_witness,
        max_witness,
        margin,
    })
}

fn size_band_index(nominal_mm: f64) -> Result<usize, ProveError> {
    if !nominal_mm.is_finite() || nominal_mm <= 0.0 || nominal_mm > 500.0 {
        return Err(ProveError::FitSizeOutOfRange {
            nominal: nominal_mm,
        });
    }
    for (idx, &upper) in SIZE_UPPER_MM.iter().enumerate() {
        if nominal_mm <= upper {
            return Ok(idx);
        }
    }
    Err(ProveError::FitSizeOutOfRange {
        nominal: nominal_mm,
    })
}

fn it_tolerance_um(band_idx: usize, grade: u8, spec: &str) -> Result<i32, ProveError> {
    let table = match grade {
        5 => &IT5_UM,
        6 => &IT6_UM,
        7 => &IT7_UM,
        8 => &IT8_UM,
        9 => &IT9_UM,
        10 => &IT10_UM,
        11 => &IT11_UM,
        _ => {
            return Err(ProveError::UnknownFitClass {
                spec: spec.to_owned(),
            });
        }
    };
    table
        .get(band_idx)
        .copied()
        .ok_or_else(|| ProveError::UnknownFitClass {
            spec: spec.to_owned(),
        })
}

fn parse_fit_class(spec: &str) -> Result<(&str, u8), ProveError> {
    let split_idx = spec
        .find(|c: char| c.is_ascii_digit())
        .ok_or_else(|| ProveError::UnknownFitClass {
            spec: spec.to_owned(),
        })?;
    let (letter, grade_str) = spec.split_at(split_idx);
    let grade = grade_str
        .parse::<u8>()
        .ok()
        .ok_or_else(|| ProveError::UnknownFitClass {
            spec: spec.to_owned(),
        })?;
    Ok((letter, grade))
}

pub fn iso286_band(
    name: impl Into<String>,
    nominal_mm: f64,
    class_spec: &str,
) -> Result<ParamBand, ProveError> {
    let band_idx = size_band_index(nominal_mm)?;
    let (letter, grade) = parse_fit_class(class_spec)?;
    let it_um = it_tolerance_um(band_idx, grade, class_spec)?;
    let (lo_um, hi_um) = match letter {
        "H" => (0.0, f64::from(it_um)),
        "h" => (-f64::from(it_um), 0.0),
        "g" => {
            let es = f64::from(
                SHAFT_G_ES_UM
                    .get(band_idx)
                    .copied()
                    .ok_or(ProveError::FitSizeOutOfRange {
                        nominal: nominal_mm,
                    })?,
            );
            (es - f64::from(it_um), es)
        }
        "f" => {
            let es = f64::from(
                SHAFT_F_ES_UM
                    .get(band_idx)
                    .copied()
                    .ok_or(ProveError::FitSizeOutOfRange {
                        nominal: nominal_mm,
                    })?,
            );
            (es - f64::from(it_um), es)
        }
        "e" => {
            let es = f64::from(
                SHAFT_E_ES_UM
                    .get(band_idx)
                    .copied()
                    .ok_or(ProveError::FitSizeOutOfRange {
                        nominal: nominal_mm,
                    })?,
            );
            (es - f64::from(it_um), es)
        }
        "k" => {
            let ei = if grade <= 7 {
                f64::from(
                    SHAFT_K_EI_UM
                        .get(band_idx)
                        .copied()
                        .ok_or(ProveError::FitSizeOutOfRange {
                            nominal: nominal_mm,
                        })?,
                )
            } else {
                0.0
            };
            (ei, ei + f64::from(it_um))
        }
        "p" => {
            let ei = f64::from(
                SHAFT_P_EI_UM
                    .get(band_idx)
                    .copied()
                    .ok_or(ProveError::FitSizeOutOfRange {
                        nominal: nominal_mm,
                    })?,
            );
            (ei, ei + f64::from(it_um))
        }
        "js" | "JS" => {
            let half = f64::from(it_um) * 0.5;
            (-half, half)
        }
        _ => {
            return Err(ProveError::UnknownFitClass {
                spec: class_spec.to_owned(),
            });
        }
    };
    ParamBand::new(name, nominal_mm, lo_um * 1e-3, hi_um * 1e-3)
}

pub fn iso286_fit(
    nominal_mm: f64,
    hole_class: &str,
    shaft_class: &str,
) -> Result<IsoFit, ProveError> {
    let hole = iso286_band(hole_class, nominal_mm, hole_class)?;
    let shaft = iso286_band(shaft_class, nominal_mm, shaft_class)?;
    let clearance = Interval::new(hole.lo() - shaft.hi(), hole.hi() - shaft.lo())?;
    Ok(IsoFit {
        nominal_mm,
        hole,
        shaft,
        clearance,
    })
}

#[cfg(test)]
mod tests {
    use super::{MAX_CORNER_PARAMS, ParamBand, evaluate_all_corners, iso286_fit};
    use crate::back::prove::error::ProveError;

    #[test]
    fn evaluates_all_corners_with_exact_witnesses() {
        let hole = ParamBand::new("hole", 20.0, 0.0, 0.021);
        let shaft = ParamBand::new("shaft", 20.0, -0.020, -0.007);
        assert!(hole.is_ok() && shaft.is_ok());
        if let (Ok(hole), Ok(shaft)) = (hole, shaft) {
            let params = vec![hole, shaft];
            let res = evaluate_all_corners(&params, 0.005, 0.050, |xs| {
                let h = xs.first().copied().unwrap_or(0.0);
                let s = xs.get(1).copied().unwrap_or(0.0);
                h - s
            });
            assert!(res.is_ok());
            if let Ok(verdict) = res {
                assert!(verdict.passed);
                assert_eq!(verdict.corners_evaluated, 4);
                assert!((verdict.worst_min - 0.007).abs() < 1e-12);
                assert!((verdict.worst_max - 0.041).abs() < 1e-12);
                assert_eq!(verdict.min_witness, vec![20.0, 19.993]);
                assert_eq!(verdict.max_witness, vec![20.021, 19.980]);
                assert!((verdict.margin - 0.002).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn rejects_too_many_corner_params() {
        let mut params = Vec::new();
        for i in 0..=MAX_CORNER_PARAMS {
            if let Ok(band) = ParamBand::symmetric(format!("p{i}"), 1.0, 0.01) {
                params.push(band);
            }
        }
        assert_eq!(params.len(), MAX_CORNER_PARAMS + 1);
        let res = evaluate_all_corners(&params, 0.0, 100.0, |xs| xs.iter().sum());
        assert!(matches!(res, Err(ProveError::TooManyCorners { .. })));
    }

    #[test]
    fn iso286_h7_g6_clearance_at_20mm() {
        let res = iso286_fit(20.0, "H7", "g6");
        assert!(res.is_ok());
        if let Ok(fit) = res {
            assert!((fit.hole.lo() - 20.000).abs() < 1e-12);
            assert!((fit.hole.hi() - 20.021).abs() < 1e-12);
            assert!((fit.shaft.lo() - 19.980).abs() < 1e-12);
            assert!((fit.shaft.hi() - 19.993).abs() < 1e-12);
            assert!((fit.clearance.lo() - 0.007).abs() < 1e-12);
            assert!((fit.clearance.hi() - 0.041).abs() < 1e-12);
        }
    }

    #[test]
    fn iso286_h7_p6_interference_at_20mm() {
        let res = iso286_fit(20.0, "H7", "p6");
        assert!(res.is_ok());
        if let Ok(fit) = res {
            assert!(fit.clearance.lo() < 0.0);
            assert!(fit.clearance.hi() < 0.0);
            assert!((fit.clearance.lo() - (-0.035)).abs() < 1e-12);
            assert!((fit.clearance.hi() - (-0.001)).abs() < 1e-12);
        }
    }

    #[test]
    fn rejects_overflowing_band_bounds() {
        let res = ParamBand::new("huge", 1e308, 0.0, 1e308);
        assert!(matches!(res, Err(ProveError::InvalidBand { .. })));
        let sym = ParamBand::symmetric("huge_sym", 1e308, 1e308);
        assert!(matches!(sym, Err(ProveError::InvalidBand { .. })));
        let raw_band = ParamBand {
            name: "raw_huge".to_owned(),
            nominal: 1e308,
            lo_tol: 0.0,
            hi_tol: 1e308,
        };
        let eval_res = evaluate_all_corners(&[raw_band], 0.0, 10.0, |_| 1.0);
        assert!(matches!(eval_res, Err(ProveError::InvalidBand { .. })));
    }
}
