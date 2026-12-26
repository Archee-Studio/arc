use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::fmt::{estimate_bytes, push_list, push_u};
use super::{Book, StepError};
use crate::brep::Brep;

pub use super::pmi_parse::parse_step_pmi;

pub const AP242_SCHEMA: &str =
    "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PmiModel {
    #[serde(default)]
    pub datums: Vec<PmiDatum>,
    #[serde(default)]
    pub tolerances: Vec<PmiTolerance>,
    #[serde(default)]
    pub fits: Vec<PmiFit>,
    #[serde(default)]
    pub finishes: Vec<PmiFinish>,
}

impl PmiModel {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.datums.is_empty()
            && self.tolerances.is_empty()
            && self.fits.is_empty()
            && self.finishes.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PmiDatum {
    pub label: String,
    pub feature_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<[f64; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PmiToleranceKind {
    Flatness,
    Perpendicularity,
    Concentricity,
    Position,
    Runout,
    Cylindricity,
    Diameter,
}

impl PmiToleranceKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flatness => "flatness",
            Self::Perpendicularity => "perpendicularity",
            Self::Concentricity => "concentricity",
            Self::Position => "position",
            Self::Runout => "runout",
            Self::Cylindricity => "cylindricity",
            Self::Diameter => "diameter",
        }
    }

    #[must_use]
    pub const fn step_entity(self) -> &'static str {
        match self {
            Self::Flatness => "FLATNESS_TOLERANCE",
            Self::Perpendicularity => "PERPENDICULARITY_TOLERANCE",
            Self::Concentricity => "CONCENTRICITY_TOLERANCE",
            Self::Position => "POSITION_TOLERANCE",
            Self::Runout => "CIRCULAR_RUNOUT_TOLERANCE",
            Self::Cylindricity => "CYLINDRICITY_TOLERANCE",
            Self::Diameter => "GEOMETRIC_TOLERANCE",
        }
    }

    #[must_use]
    pub fn from_label(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "flatness" | "flatness_tolerance" => Some(Self::Flatness),
            "perpendicularity" | "perpendicularity_tolerance" => Some(Self::Perpendicularity),
            "concentricity" | "concentricity_tolerance" => Some(Self::Concentricity),
            "position" | "position_tolerance" => Some(Self::Position),
            "runout"
            | "run-out"
            | "total run-out"
            | "total_runout"
            | "circular_runout_tolerance"
            | "total_runout_tolerance" => Some(Self::Runout),
            "cylindricity" | "cylindricity_tolerance" => Some(Self::Cylindricity),
            "diameter" | "roundness" | "roundness_tolerance" | "diameter_tolerance" => {
                Some(Self::Diameter)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PmiTolerance {
    pub kind: PmiToleranceKind,
    pub feature_path: String,
    pub value_mm: f64,
    #[serde(default)]
    pub datum_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PmiFit {
    pub feature_path: String,
    pub nominal_mm: f64,
    pub fit_code: String,
    pub lower_mm: f64,
    pub upper_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PmiFinish {
    pub feature_path: String,
    pub ra_um: f64,
}

fn resolve_pds(feature_path: &str, pds_map: &[(String, usize)], root_pds: usize) -> usize {
    let mut best: Option<(usize, usize)> = None;
    for (part_path, pds) in pds_map {
        if feature_path == part_path
            || feature_path
                .strip_prefix(part_path.as_str())
                .is_some_and(|rest| rest.starts_with('.'))
        {
            let score = part_path.len();
            if best.is_none_or(|(prev, _)| score > prev) {
                best = Some((score, *pds));
            }
        }
    }
    best.map_or(root_pds, |(_, pds)| pds)
}

fn emit_shape_aspect(b: &mut Book, feature_path: &str, role: &str, pds: usize) -> usize {
    b.begin("SHAPE_ASPECT('");
    b.w(feature_path);
    b.s("','");
    b.w(role);
    b.s("',");
    b.r(pds);
    b.end(",.T.)")
}

fn emit_length_measure(b: &mut Book, value_mm: f64, len_unit: usize) -> usize {
    let safe = if value_mm.is_finite() { value_mm } else { 0.0 };
    b.begin("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(");
    b.f(safe);
    b.s("),");
    b.r(len_unit);
    b.end(")")
}

fn emit_datum(b: &mut Book, datum: &PmiDatum, pds: usize, ctx: usize) -> usize {
    b.begin("DATUM_FEATURE('");
    b.w(&datum.feature_path);
    b.s("','");
    b.w(&datum.label);
    b.s("',");
    b.r(pds);
    let df = b.end(",.T.)");

    b.begin("DATUM('");
    b.w(&datum.label);
    b.s("','");
    b.w(&datum.feature_path);
    b.s("',");
    b.r(pds);
    b.s(",.F.,'");
    b.w(&datum.label);
    let dt = b.end("')");

    b.begin("SHAPE_ASPECT_RELATIONSHIP('datum_link','',");
    b.r(df);
    b.s(",");
    b.r(dt);
    b.end(")");

    if let Some([ax, ay, az]) = datum.axis
        && ax.is_finite()
        && ay.is_finite()
        && az.is_finite()
    {
        b.begin("DIRECTION('datum_axis',(");
        b.f(ax);
        b.s(",");
        b.f(ay);
        b.s(",");
        b.f(az);
        let dir = b.end("))");
        let rep = b.r2("REPRESENTATION('datum_axis',(", dir, "),", ctx, ")");
        b.begin("PROPERTY_DEFINITION('datum_axis','");
        b.w(&datum.label);
        b.s("',");
        b.r(dt);
        let pd = b.end(")");
        b.r2("PROPERTY_DEFINITION_REPRESENTATION(", pd, ",", rep, ")");
    }
    dt
}

fn emit_tolerance(
    b: &mut Book,
    tol: &PmiTolerance,
    pds: usize,
    len_unit: usize,
    datum_ids: &mut BTreeMap<String, usize>,
    root_pds: usize,
) {
    let sa = emit_shape_aspect(b, &tol.feature_path, "tolerance_aspect", pds);
    let lm = emit_length_measure(b, tol.value_mm, len_unit);
    let modifier = tol.modifier.as_deref().unwrap_or("");
    let kind_str = tol.kind.as_str();
    let entity = tol.kind.step_entity();

    let mut drefs = Vec::with_capacity(tol.datum_refs.len());
    for (idx, dlabel) in tol.datum_refs.iter().enumerate() {
        let datum_id = *datum_ids.entry(dlabel.clone()).or_insert_with(|| {
            b.begin("DATUM('");
            b.w(dlabel);
            b.s("','',");
            b.r(root_pds);
            b.s(",.F.,'");
            b.w(dlabel);
            b.end("')")
        });
        b.begin("DATUM_REFERENCE(");
        push_u(&mut b.buf, idx + 1);
        b.s(",");
        b.r(datum_id);
        drefs.push(b.end(")"));
    }

    if drefs.is_empty() {
        b.begin(entity);
        b.s("('");
        b.w(kind_str);
        b.s("','");
        b.w(modifier);
        b.s("',");
        b.r(lm);
        b.s(",");
        b.r(sa);
        b.end(")");
    } else if entity == "GEOMETRIC_TOLERANCE" {
        b.begin("(GEOMETRIC_TOLERANCE('");
        b.w(kind_str);
        b.s("','");
        b.w(modifier);
        b.s("',");
        b.r(lm);
        b.s(",");
        b.r(sa);
        b.s(")GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE(");
        push_list(&mut b.buf, &drefs);
        b.end("))");
    } else {
        b.begin("(GEOMETRIC_TOLERANCE('");
        b.w(kind_str);
        b.s("','");
        b.w(modifier);
        b.s("',");
        b.r(lm);
        b.s(",");
        b.r(sa);
        b.s(")GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE(");
        push_list(&mut b.buf, &drefs);
        b.s(")");
        b.s(entity);
        b.end("())");
    }
}

fn emit_fit(b: &mut Book, fit: &PmiFit, pds: usize, len_unit: usize, ctx: usize) {
    let sa = emit_shape_aspect(b, &fit.feature_path, "fit_aspect", pds);
    b.begin("DIMENSIONAL_SIZE(");
    b.r(sa);
    b.s(",'");
    b.w(&fit.fit_code);
    let ds = b.end("')");

    let nom_val = if fit.nominal_mm.is_finite() {
        fit.nominal_mm
    } else {
        0.0
    };
    b.begin("MEASURE_REPRESENTATION_ITEM('nominal_size',LENGTH_MEASURE(");
    b.f(nom_val);
    b.s("),");
    b.r(len_unit);
    let nom = b.end(")");

    b.begin("SHAPE_DIMENSION_REPRESENTATION('");
    b.w(&fit.fit_code);
    b.s("',(");
    b.r(nom);
    b.s("),");
    b.r(ctx);
    let rep = b.end(")");

    b.r2(
        "DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(",
        ds,
        ",",
        rep,
        ")",
    );

    let lo = emit_length_measure(b, fit.lower_mm, len_unit);
    let hi = emit_length_measure(b, fit.upper_mm, len_unit);
    let tv = b.r2("TOLERANCE_VALUE(", lo, ",", hi, ")");
    b.r2("PLUS_MINUS_TOLERANCE(", tv, ",", ds, ")");
}

fn emit_finish(b: &mut Book, finish: &PmiFinish, pds: usize, um_unit: usize, ctx: usize) {
    let sa = emit_shape_aspect(b, &finish.feature_path, "surface_finish", pds);
    b.begin("PROPERTY_DEFINITION('surface_roughness_ra','");
    b.w(&finish.feature_path);
    b.s("',");
    b.r(sa);
    let pd = b.end(")");

    let ra = if finish.ra_um.is_finite() {
        finish.ra_um
    } else {
        0.0
    };
    b.begin("MEASURE_REPRESENTATION_ITEM('Ra_um',LENGTH_MEASURE(");
    b.f(ra);
    b.s("),");
    b.r(um_unit);
    let item = b.end(")");

    let rep = b.r2("REPRESENTATION('surface_texture',(", item, "),", ctx, ")");
    b.r2("PROPERTY_DEFINITION_REPRESENTATION(", pd, ",", rep, ")");
}

pub fn step_ap242(
    name: &str,
    parts: &[(String, Brep)],
    pmi: &PmiModel,
) -> Result<Vec<u8>, StepError> {
    let pmi_bytes = (pmi.datums.len() + pmi.tolerances.len() + pmi.fits.len() + pmi.finishes.len())
        .saturating_mul(384);
    let mut b = Book::new(estimate_bytes(parts).saturating_add(pmi_bytes));
    let pre = b.preamble_ap242();
    let (_, _, ctx, _, len_unit) = pre;
    let (root_pds, pds_map) = b.populate_parts(name, parts, pre)?;

    let mut datum_ids = BTreeMap::new();
    for datum in &pmi.datums {
        let pds = resolve_pds(&datum.feature_path, &pds_map, root_pds);
        let id = emit_datum(&mut b, datum, pds, ctx);
        datum_ids.entry(datum.label.clone()).or_insert(id);
    }

    for tol in &pmi.tolerances {
        let pds = resolve_pds(&tol.feature_path, &pds_map, root_pds);
        emit_tolerance(&mut b, tol, pds, len_unit, &mut datum_ids, root_pds);
    }

    for fit in &pmi.fits {
        let pds = resolve_pds(&fit.feature_path, &pds_map, root_pds);
        emit_fit(&mut b, fit, pds, len_unit, ctx);
    }

    if !pmi.finishes.is_empty() {
        let um_unit = b.lit("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MICRO.,.METRE.))");
        for finish in &pmi.finishes {
            let pds = resolve_pds(&finish.feature_path, &pds_map, root_pds);
            emit_finish(&mut b, finish, pds, um_unit, ctx);
        }
    }

    Ok(b.finish_with_schema(name, AP242_SCHEMA))
}

#[cfg(test)]
#[path = "pmi.test.rs"]
mod tests;
