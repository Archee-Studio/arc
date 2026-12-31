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

use arc_kernel::physics::beam::{
    Beam1D, BeamReaction, BeamStation, min_round_diameter, solve_beam_sampled,
};
use arc_sys::io::json::{JsonError, JsonVal, encode_pretty};

pub use arc_kernel::physics::beam::{
    Beam1D as KernelBeam1D, BeamLoad, BeamReaction as KernelBeamReaction, BeamSegment, BeamSlope,
    BeamSolution, BeamStation as KernelBeamStation, BeamSupport,
    min_round_diameter as beam_min_round_diameter, solve_beam, solve_beam_sampled as solve_beam_n,
};
pub use arc_kernel::physics::PhysicsError;

pub const BEAM_PROFILE_SCHEMA: &str = "arc.beam1d.0.1.0";
pub const BEAM_EQUILIBRIUM_TOL: f64 = 1e-6;

#[derive(Debug)]
pub enum EngineeringError {
    Prove(ProveError),
    Solve(SolveError),
    Dfm(DfmError),
    Emit(EmitError),
    Physics(PhysicsError),
    Json(JsonError),
    EquilibriumFailed {
        force_residual: f64,
        moment_residual: f64,
        torque_residual: f64,
    },
}

impl fmt::Display for EngineeringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prove(err) => fmt::Display::fmt(err, f),
            Self::Solve(err) => fmt::Display::fmt(err, f),
            Self::Dfm(err) => fmt::Display::fmt(err, f),
            Self::Emit(err) => fmt::Display::fmt(err, f),
            Self::Physics(err) => fmt::Display::fmt(err, f),
            Self::Json(err) => fmt::Display::fmt(err, f),
            Self::EquilibriumFailed {
                force_residual,
                moment_residual,
                torque_residual,
            } => write!(
                f,
                "beam equilibrium failed: force={force_residual:.3e}, moment={moment_residual:.3e}, torque={torque_residual:.3e} (limit {BEAM_EQUILIBRIUM_TOL:.1e})"
            ),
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
            Self::Physics(err) => Some(err),
            Self::Json(err) => Some(err),
            Self::EquilibriumFailed { .. } => None,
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

impl From<PhysicsError> for EngineeringError {
    fn from(err: PhysicsError) -> Self {
        Self::Physics(err)
    }
}

impl From<JsonError> for EngineeringError {
    fn from(err: JsonError) -> Self {
        Self::Json(err)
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

#[derive(Clone, Debug, PartialEq)]
pub struct SealedBeamProfile {
    pub schema: String,
    pub world_digest: String,
    pub label: String,
    pub beam_length_m: f64,
    pub reactions: Vec<BeamReaction>,
    pub force_residual: f64,
    pub moment_residual: f64,
    pub torque_residual: f64,
    pub max_bending_moment_nm: f64,
    pub max_m_td_nm: f64,
    pub max_deflection_m: f64,
    pub max_slope_rad: f64,
    pub total_twist_rad: f64,
    pub min_required_diameter_m: f64,
    pub critical_stations: Vec<BeamStation>,
    pub sampled_stations: Vec<BeamStation>,
}

fn json_num(value: f64) -> JsonVal {
    if value.is_finite() {
        JsonVal::Num(if value == 0.0 { 0.0 } else { value })
    } else {
        JsonVal::Null
    }
}

fn reaction_to_json(reaction: &BeamReaction) -> JsonVal {
    JsonVal::obj_from([
        ("x", json_num(reaction.x)),
        (
            "force",
            JsonVal::Array(vec![
                json_num(reaction.force[0]),
                json_num(reaction.force[1]),
                json_num(reaction.force[2]),
            ]),
        ),
        (
            "moment",
            JsonVal::Array(vec![json_num(reaction.moment[0]), json_num(reaction.moment[1])]),
        ),
        ("torque", json_num(reaction.torque)),
    ])
}

fn station_to_json(station: &BeamStation) -> JsonVal {
    JsonVal::obj_from([
        ("x", json_num(station.x)),
        ("vx", json_num(station.vx)),
        ("vy", json_num(station.vy)),
        ("axial", json_num(station.axial)),
        ("mx", json_num(station.mx)),
        ("my", json_num(station.my)),
        ("m_bend", json_num(station.m_bend)),
        ("torque", json_num(station.torque)),
        ("m_td", json_num(station.m_td)),
        ("deflection_x", json_num(station.deflection_x)),
        ("deflection_y", json_num(station.deflection_y)),
        ("deflection_mag", json_num(station.deflection_mag)),
        ("slope_x", json_num(station.slope_x)),
        ("slope_y", json_num(station.slope_y)),
        ("slope_mag", json_num(station.slope_mag)),
        ("twist_rad", json_num(station.twist_rad)),
    ])
}

impl SealedBeamProfile {
    #[must_use]
    pub fn to_json_value(&self) -> JsonVal {
        JsonVal::obj_from([
            ("schema", JsonVal::Str(self.schema.clone())),
            ("world_digest", JsonVal::Str(self.world_digest.clone())),
            ("label", JsonVal::Str(self.label.clone())),
            ("beam_length_m", json_num(self.beam_length_m)),
            (
                "reactions",
                JsonVal::Array(self.reactions.iter().map(reaction_to_json).collect()),
            ),
            ("force_residual", json_num(self.force_residual)),
            ("moment_residual", json_num(self.moment_residual)),
            ("torque_residual", json_num(self.torque_residual)),
            ("max_bending_moment_nm", json_num(self.max_bending_moment_nm)),
            ("max_m_td_nm", json_num(self.max_m_td_nm)),
            ("max_deflection_m", json_num(self.max_deflection_m)),
            ("max_slope_rad", json_num(self.max_slope_rad)),
            ("total_twist_rad", json_num(self.total_twist_rad)),
            (
                "min_required_diameter_m",
                json_num(self.min_required_diameter_m),
            ),
            (
                "critical_stations",
                JsonVal::Array(self.critical_stations.iter().map(station_to_json).collect()),
            ),
            (
                "sampled_stations",
                JsonVal::Array(self.sampled_stations.iter().map(station_to_json).collect()),
            ),
        ])
    }

    pub fn to_json_pretty(&self) -> Result<String, EngineeringError> {
        Ok(encode_pretty(&self.to_json_value())?)
    }
}

pub fn solve_sealed_beam_profile(
    world_digest: &str,
    label: &str,
    beam: &Beam1D,
    sigma_allow_pa: f64,
    samples: usize,
) -> Result<SealedBeamProfile, EngineeringError> {
    let sol = solve_beam_sampled(beam, samples)?;
    let balanced = sol.force_residual.is_finite()
        && sol.moment_residual.is_finite()
        && sol.torque_residual.is_finite()
        && sol.force_residual <= BEAM_EQUILIBRIUM_TOL
        && sol.moment_residual <= BEAM_EQUILIBRIUM_TOL
        && sol.torque_residual <= BEAM_EQUILIBRIUM_TOL;
    if !balanced {
        return Err(EngineeringError::EquilibriumFailed {
            force_residual: sol.force_residual,
            moment_residual: sol.moment_residual,
            torque_residual: sol.torque_residual,
        });
    }
    let min_required_diameter_m = min_round_diameter(sol.max_m_td, sigma_allow_pa)?;
    Ok(SealedBeamProfile {
        schema: BEAM_PROFILE_SCHEMA.to_owned(),
        world_digest: world_digest.to_owned(),
        label: label.to_owned(),
        beam_length_m: beam.length,
        reactions: sol.reactions,
        force_residual: sol.force_residual,
        moment_residual: sol.moment_residual,
        torque_residual: sol.torque_residual,
        max_bending_moment_nm: sol.max_bending_moment,
        max_m_td_nm: sol.max_m_td,
        max_deflection_m: sol.max_deflection,
        max_slope_rad: sol.max_slope,
        total_twist_rad: sol.total_twist_rad,
        min_required_diameter_m,
        critical_stations: sol.critical_stations,
        sampled_stations: sol.stations,
    })
}
