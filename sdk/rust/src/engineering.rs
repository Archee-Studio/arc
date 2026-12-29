use std::fmt;

pub use arc_compiler::emit::EmitError;
pub use arc_compiler::emit::dossier_latex::emit_latex_dossier;
pub use arc_compiler::emit::dossier_model::{
    CalcChapter, CalcCheck, CalcEquation, CalcTable, CalculationBook, DossierBomRow,
};
pub use arc_compiler::emit::dossier_typst::emit_typst_dossier;
pub use arc_cad::mcad::DfmError;
pub use arc_cad::mcad::dfm::{
    ALUMINUM_CTE_PER_K, BearingThermalInput, BearingThermalReport, BucklingRegime,
    CAST_IRON_CTE_PER_K, ColumnBucklingInput, ColumnBucklingReport, EndFixity, HousingMaterial,
    InterferenceFitInput, InterferenceFitReport, MarinFactors, ParentMaterial, STEEL_CTE_PER_K,
    ShaftFatigueInput, ShaftFatigueReport, ThreadEngagementInput, ThreadEngagementReport,
    check_bearing_thermal_expansion, check_euler_johnson_buckling, check_interference_fit,
    check_shaft_fatigue_goodman, check_thread_engagement,
};
pub use arc_compiler::prove::corners::{
    CornerVerdict, IsoFit, ParamBand, evaluate_all_corners, iso286_band, iso286_fit,
};
pub use arc_compiler::prove::{Interval, ProveError};
pub use arc_compiler::solve::SolveError;
pub use arc_compiler::solve::opt::{Dual, IsoSeries, SnapMode, pareto_front, snap_iso_preferred};
pub use arc_compiler::solve::stackup_mc::{
    DEFAULT_MC_SAMPLES, DEFAULT_MC_SEED, StackContrib, StackupReport, StackupSpec, analyze_stackup,
    analyze_stackup_with_config,
};

#[derive(Debug)]
pub enum EngineeringError {
    Prove(ProveError),
    Solve(SolveError),
    Dfm(DfmError),
    Emit(EmitError),
}

impl fmt::Display for EngineeringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prove(err) => fmt::Display::fmt(err, f),
            Self::Solve(err) => fmt::Display::fmt(err, f),
            Self::Dfm(err) => fmt::Display::fmt(err, f),
            Self::Emit(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl std::error::Error for EngineeringError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Prove(err) => Some(err),
            Self::Solve(err) => Some(err),
            Self::Dfm(err) => Some(err),
            Self::Emit(err) => Some(err),
        }
    }
}

impl From<ProveError> for EngineeringError {
    fn from(err: ProveError) -> Self {
        Self::Prove(err)
    }
}

impl From<SolveError> for EngineeringError {
    fn from(err: SolveError) -> Self {
        Self::Solve(err)
    }
}

impl From<DfmError> for EngineeringError {
    fn from(err: DfmError) -> Self {
        Self::Dfm(err)
    }
}

impl From<EmitError> for EngineeringError {
    fn from(err: EmitError) -> Self {
        Self::Emit(err)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DossierPair {
    pub typst: String,
    pub latex: String,
}

pub fn emit_dossier_pair(book: &CalculationBook) -> Result<DossierPair, EngineeringError> {
    let typst = emit_typst_dossier(book)?;
    let latex = emit_latex_dossier(book)?;
    Ok(DossierPair { typst, latex })
}

pub fn verify_iso286_clearance(
    nominal_mm: f64,
    hole_class: &str,
    shaft_class: &str,
    min_clearance_mm: f64,
    max_clearance_mm: f64,
) -> Result<(IsoFit, CornerVerdict), EngineeringError> {
    let fit = iso286_fit(nominal_mm, hole_class, shaft_class)?;
    let params = [fit.hole.clone(), fit.shaft.clone()];
    let verdict = evaluate_all_corners(&params, min_clearance_mm, max_clearance_mm, |xs| {
        let hole = xs.first().copied().unwrap_or(0.0);
        let shaft = xs.get(1).copied().unwrap_or(0.0);
        hole - shaft
    })?;
    Ok((fit, verdict))
}

pub fn stackup_from_iso_fit(
    fit: &IsoFit,
    target_min: f64,
    target_max: f64,
    sigma_level: f64,
) -> Result<StackupReport, EngineeringError> {
    let spec = StackupSpec {
        target_min,
        target_max,
        contribs: vec![
            StackContrib {
                name: fit.hole.name.clone(),
                nominal: fit.hole.nominal,
                tol_plus: fit.hole.hi_tol.max(0.0),
                tol_minus: (-fit.hole.lo_tol).max(0.0),
                sensitivity: 1.0,
                sigma_level,
            },
            StackContrib {
                name: fit.shaft.name.clone(),
                nominal: fit.shaft.nominal,
                tol_plus: fit.shaft.hi_tol.max(0.0),
                tol_minus: (-fit.shaft.lo_tol).max(0.0),
                sensitivity: -1.0,
                sigma_level,
            },
        ],
    };
    Ok(analyze_stackup(&spec)?)
}

#[must_use]
pub fn snap_all_iso_preferred(values: &[f64], series: IsoSeries, mode: SnapMode) -> Vec<f64> {
    values
        .iter()
        .map(|&value| snap_iso_preferred(value, series, mode))
        .collect()
}
