use std::collections::BTreeSet;

use arc_kernel::geom::TopoId;

use crate::mcad::error::StepError;
use crate::mcad::num::normalize_f64;

#[derive(Debug, Clone, PartialEq)]
pub enum PmiTolerance {
    Symmetric(f64),
    Asymmetric { upper_mm: f64, lower_mm: f64 },
    IsoFit { class: String, upper_um: f64, lower_um: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PmiDimension {
    pub id: String,
    pub topo_id: TopoId,
    pub nominal_mm: f64,
    pub tolerance: PmiTolerance,
    pub norm_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PmiDatum {
    pub label: String,
    pub topo_id: TopoId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PmiGdtKind {
    Flatness,
    Cylindricity,
    Perpendicularity,
    Parallelism,
    Position,
    CircularRunout,
    TotalRunout,
}

impl PmiGdtKind {
    #[must_use]
    pub fn requires_datum(self) -> bool {
        match self {
            Self::Flatness | Self::Cylindricity => false,
            Self::Perpendicularity
            | Self::Parallelism
            | Self::Position
            | Self::CircularRunout
            | Self::TotalRunout => true,
        }
    }

    #[must_use]
    pub fn step_entity_name(self) -> &'static str {
        match self {
            Self::Flatness => "FLATNESS_TOLERANCE",
            Self::Cylindricity => "CYLINDRICITY_TOLERANCE",
            Self::Perpendicularity => "PERPENDICULARITY_TOLERANCE",
            Self::Parallelism => "PARALLELISM_TOLERANCE",
            Self::Position => "POSITION_TOLERANCE",
            Self::CircularRunout => "CIRCULAR_RUNOUT_TOLERANCE",
            Self::TotalRunout => "TOTAL_RUNOUT_TOLERANCE",
        }
    }

    #[must_use]
    pub fn from_step_entity_name(name: &str) -> Option<Self> {
        match name {
            "FLATNESS_TOLERANCE" => Some(Self::Flatness),
            "CYLINDRICITY_TOLERANCE" => Some(Self::Cylindricity),
            "PERPENDICULARITY_TOLERANCE" => Some(Self::Perpendicularity),
            "PARALLELISM_TOLERANCE" => Some(Self::Parallelism),
            "POSITION_TOLERANCE" => Some(Self::Position),
            "CIRCULAR_RUNOUT_TOLERANCE" => Some(Self::CircularRunout),
            "TOTAL_RUNOUT_TOLERANCE" => Some(Self::TotalRunout),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PmiModifier {
    Rfs,
    Mmc,
    Lmc,
}

impl PmiModifier {
    #[must_use]
    pub fn as_step_token(self) -> &'static str {
        match self {
            Self::Rfs => "RFS",
            Self::Mmc => "MMC",
            Self::Lmc => "LMC",
        }
    }

    #[must_use]
    pub fn from_step_token(token: &str) -> Option<Self> {
        match token {
            "RFS" => Some(Self::Rfs),
            "MMC" => Some(Self::Mmc),
            "LMC" => Some(Self::Lmc),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PmiGdt {
    pub id: String,
    pub topo_id: TopoId,
    pub kind: PmiGdtKind,
    pub tolerance_mm: f64,
    pub modifier: PmiModifier,
    pub datums: Vec<String>,
    pub norm_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PmiSurfaceFinish {
    pub topo_id: TopoId,
    pub ra_um: f64,
    pub rz_um: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PmiBundle {
    pub dimensions: Vec<PmiDimension>,
    pub datums: Vec<PmiDatum>,
    pub gdts: Vec<PmiGdt>,
    pub finishes: Vec<PmiSurfaceFinish>,
}

impl PmiBundle {
    #[must_use]
    pub fn canonicalized(&self) -> Self {
        let mut out = self.clone();
        out.datums.sort_by(|a, b| a.label.cmp(&b.label));
        out.dimensions.sort_by(|a, b| a.id.cmp(&b.id));
        out.gdts.sort_by(|a, b| a.id.cmp(&b.id));
        out.finishes.sort_by_key(|a| a.topo_id.to_hex());
        out
    }
}

pub(crate) fn is_pmi_entity_name(name: &str) -> bool {
    matches!(
        name,
        "DIMENSIONAL_SIZE"
            | "PLUS_MINUS_TOLERANCE"
            | "LIMITS_AND_FITS"
            | "DATUM_FEATURE"
            | "SURFACE_TEXTURE_SPECIFICATION"
    ) || PmiGdtKind::from_step_entity_name(name).is_some()
}

pub(crate) fn invalid_pmi(reason: impl Into<String>) -> StepError {
    StepError::InvalidPmi { reason: reason.into() }
}

fn check_non_empty(value: &str, field: &str) -> Result<(), StepError> {
    if value.trim().is_empty() || value != value.trim() {
        return Err(invalid_pmi(format!("{field} must be non-empty and trimmed")));
    }
    Ok(())
}

fn check_opt_norm_ref(norm_ref: &Option<String>, field: &str) -> Result<(), StepError> {
    if let Some(r) = norm_ref {
        check_non_empty(r, field)?;
    }
    Ok(())
}

fn check_positive_finite(value: f64, field: &'static str) -> Result<(), StepError> {
    let v = normalize_f64(value, field)?;
    if v <= 0.0 {
        return Err(invalid_pmi(format!("{field} must be positive, got {v}")));
    }
    Ok(())
}

fn validate_tolerance(tol: &PmiTolerance, dim_id: &str) -> Result<(), StepError> {
    match tol {
        PmiTolerance::Symmetric(half) => {
            check_positive_finite(*half, "pmi.tolerance.symmetric")?;
        }
        PmiTolerance::Asymmetric { upper_mm, lower_mm } => {
            let u = normalize_f64(*upper_mm, "pmi.tolerance.upper_mm")?;
            let l = normalize_f64(*lower_mm, "pmi.tolerance.lower_mm")?;
            if u < l {
                return Err(invalid_pmi(format!(
                    "dimension '{dim_id}' upper_mm ({u}) < lower_mm ({l})"
                )));
            }
        }
        PmiTolerance::IsoFit { class, upper_um, lower_um } => {
            check_non_empty(class, "pmi.iso_fit.class")?;
            let u = normalize_f64(*upper_um, "pmi.iso_fit.upper_um")?;
            let l = normalize_f64(*lower_um, "pmi.iso_fit.lower_um")?;
            if u < l {
                return Err(invalid_pmi(format!(
                    "dimension '{dim_id}' iso fit '{class}' upper_um ({u}) < lower_um ({l})"
                )));
            }
        }
    }
    Ok(())
}

pub fn validate_pmi(pmi: &PmiBundle) -> Result<(), StepError> {
    let mut declared_datums: BTreeSet<&str> = BTreeSet::new();
    let mut prev_datum: Option<&str> = None;
    for datum in &pmi.datums {
        check_non_empty(&datum.label, "pmi.datum.label")?;
        if let Some(prev) = prev_datum
            && datum.label.as_str() <= prev
        {
            return Err(invalid_pmi(format!(
                "datums must be strictly sorted and unique: '{prev}' then '{}'",
                datum.label
            )));
        }
        let _ = declared_datums.insert(datum.label.as_str());
        prev_datum = Some(datum.label.as_str());
    }

    let mut prev_dim: Option<&str> = None;
    for dim in &pmi.dimensions {
        check_non_empty(&dim.id, "pmi.dimension.id")?;
        if let Some(prev) = prev_dim
            && dim.id.as_str() <= prev
        {
            return Err(invalid_pmi(format!(
                "dimensions must be strictly sorted and unique: '{prev}' then '{}'",
                dim.id
            )));
        }
        check_positive_finite(dim.nominal_mm, "pmi.dimension.nominal_mm")?;
        validate_tolerance(&dim.tolerance, &dim.id)?;
        check_opt_norm_ref(&dim.norm_ref, "pmi.dimension.norm_ref")?;
        prev_dim = Some(dim.id.as_str());
    }

    let mut prev_gdt: Option<&str> = None;
    for gdt in &pmi.gdts {
        check_non_empty(&gdt.id, "pmi.gdt.id")?;
        if let Some(prev) = prev_gdt
            && gdt.id.as_str() <= prev
        {
            return Err(invalid_pmi(format!(
                "gdts must be strictly sorted and unique: '{prev}' then '{}'",
                gdt.id
            )));
        }
        check_positive_finite(gdt.tolerance_mm, "pmi.gdt.tolerance_mm")?;
        check_opt_norm_ref(&gdt.norm_ref, "pmi.gdt.norm_ref")?;
        if gdt.kind.requires_datum() {
            if gdt.datums.is_empty() {
                return Err(invalid_pmi(format!(
                    "gdt '{}' ({}) requires at least one datum reference",
                    gdt.id,
                    gdt.kind.step_entity_name()
                )));
            }
            let mut seen_refs: BTreeSet<&str> = BTreeSet::new();
            for label in &gdt.datums {
                check_non_empty(label, "pmi.gdt.datum_ref")?;
                if !declared_datums.contains(label.as_str()) {
                    return Err(invalid_pmi(format!(
                        "gdt '{}' references undeclared datum '{label}'",
                        gdt.id
                    )));
                }
                if !seen_refs.insert(label.as_str()) {
                    return Err(invalid_pmi(format!(
                        "gdt '{}' duplicates datum reference '{label}'",
                        gdt.id
                    )));
                }
            }
        } else if !gdt.datums.is_empty() {
            return Err(invalid_pmi(format!(
                "form gdt '{}' ({}) must have 0 datum references",
                gdt.id,
                gdt.kind.step_entity_name()
            )));
        }
        prev_gdt = Some(gdt.id.as_str());
    }

    let mut prev_finish: Option<String> = None;
    for finish in &pmi.finishes {
        check_positive_finite(finish.ra_um, "pmi.finish.ra_um")?;
        if let Some(rz) = finish.rz_um {
            check_positive_finite(rz, "pmi.finish.rz_um")?;
        }
        let hex = finish.topo_id.to_hex();
        if let Some(prev) = &prev_finish
            && hex <= *prev
        {
            return Err(invalid_pmi(format!(
                "surface finishes must be strictly sorted and unique by topo_id: '{prev}' then '{hex}'"
            )));
        }
        prev_finish = Some(hex);
    }

    Ok(())
}
