use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::mcad::num::parse_finite_f64;
use crate::mcad::step::curves::extract_sub_entity;
use crate::mcad::step::model::{StepDocument, StepEntity};
use crate::mcad::step::parse::{parse_entity_ref, split_top_level_csv, strip_parens, unquote_step_str};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StepUnits {
    pub(crate) length_to_mm: f64,
    pub(crate) angle_to_rad: f64,
}

impl Default for StepUnits {
    fn default() -> Self {
        Self {
            length_to_mm: 1.0,
            angle_to_rad: 1.0,
        }
    }
}

fn si_prefix_scale(raw: &str) -> f64 {
    match raw.trim().trim_matches('.').to_ascii_uppercase().as_str() {
        "EXA" => 1e18,
        "PETA" => 1e15,
        "TERA" => 1e12,
        "GIGA" => 1e9,
        "MEGA" => 1e6,
        "KILO" => 1e3,
        "HECTO" => 1e2,
        "DECA" => 1e1,
        "DECI" => 1e-1,
        "CENTI" => 1e-2,
        "MILLI" => 1e-3,
        "MICRO" => 1e-6,
        "NANO" => 1e-9,
        "PICO" => 1e-12,
        "FEMTO" => 1e-15,
        "ATTO" => 1e-18,
        _ => 1.0,
    }
}

fn parse_wrapped_measure(raw: &str) -> Option<f64> {
    let t = raw.trim();
    if let Ok(v) = parse_finite_f64(t, "step.unit.val") {
        return Some(v);
    }
    let open = t.find('(')?;
    let inner = t.get(open..)?.strip_prefix('(')?.strip_suffix(')')?;
    parse_finite_f64(inner.trim(), "step.unit.val").ok()
}

fn resolve_measure_with_unit(
    doc: &StepDocument,
    id: u64,
    is_length: bool,
    depth: usize,
) -> Option<f64> {
    if depth > 8 {
        return None;
    }
    let ent = doc.entities.get(&id)?;
    let args = match ent.name.as_str() {
        "LENGTH_MEASURE_WITH_UNIT"
        | "PLANE_ANGLE_MEASURE_WITH_UNIT"
        | "MEASURE_WITH_UNIT" => ent.args.as_str(),
        "COMPLEX_INSTANCE" => extract_sub_entity(&ent.args, "MEASURE_WITH_UNIT")?,
        _ => return None,
    };
    let fields = split_top_level_csv(args).ok()?;
    let val = parse_wrapped_measure(fields.first()?)?;
    let unit_id = parse_entity_ref(fields.get(1)?)?;
    let base = if is_length {
        resolve_length_mm(doc, unit_id, depth + 1)?
    } else {
        resolve_angle_rad(doc, unit_id, depth + 1)?
    };
    let res = val * base;
    (res.is_finite() && res > 0.0).then_some(res)
}

fn resolve_length_mm(doc: &StepDocument, id: u64, depth: usize) -> Option<f64> {
    if depth > 8 {
        return None;
    }
    let ent = doc.entities.get(&id)?;
    let has_length = ent.name == "LENGTH_UNIT"
        || (ent.name == "COMPLEX_INSTANCE" && ent.args.contains("LENGTH_UNIT"));
    if !has_length {
        return None;
    }
    if let Some(conv) = extract_sub_entity(&ent.args, "CONVERSION_BASED_UNIT") {
        let cf = split_top_level_csv(conv).ok()?;
        if let Some(mref) = cf.get(1).and_then(|s| parse_entity_ref(s))
            && let Some(v) = resolve_measure_with_unit(doc, mref, true, depth + 1)
        {
            return Some(v);
        }
        let name = cf
            .first()
            .and_then(|s| unquote_step_str(s))
            .unwrap_or_default()
            .to_ascii_uppercase();
        return match name.as_str() {
            "INCH" | "IN" => Some(25.4),
            "FOOT" | "FT" => Some(304.8),
            "YARD" | "YD" => Some(914.4),
            "MIL" | "THOU" => Some(0.0254),
            "MICRON" | "MICROMETRE" => Some(1e-3),
            "MILLIMETRE" | "MM" => Some(1.0),
            "CENTIMETRE" | "CM" => Some(10.0),
            "DECIMETRE" | "DM" => Some(100.0),
            "METRE" | "METER" | "M" => Some(1000.0),
            _ => None,
        };
    }
    if let Some(si) = extract_sub_entity(&ent.args, "SI_UNIT") {
        let sf = split_top_level_csv(si).ok()?;
        let prefix = sf.first().map_or("$", String::as_str);
        let unit = sf
            .get(1)
            .map(|s| s.trim().trim_matches('.').to_ascii_uppercase())
            .unwrap_or_default();
        if unit == "METRE" || unit == "METER" || unit.is_empty() {
            return Some(si_prefix_scale(prefix) * 1000.0);
        }
    }
    None
}

fn resolve_angle_rad(doc: &StepDocument, id: u64, depth: usize) -> Option<f64> {
    if depth > 8 {
        return None;
    }
    let ent = doc.entities.get(&id)?;
    let has_angle = ent.name == "PLANE_ANGLE_UNIT"
        || (ent.name == "COMPLEX_INSTANCE" && ent.args.contains("PLANE_ANGLE_UNIT"));
    if !has_angle {
        return None;
    }
    if let Some(conv) = extract_sub_entity(&ent.args, "CONVERSION_BASED_UNIT") {
        let cf = split_top_level_csv(conv).ok()?;
        if let Some(mref) = cf.get(1).and_then(|s| parse_entity_ref(s))
            && let Some(v) = resolve_measure_with_unit(doc, mref, false, depth + 1)
        {
            return Some(v);
        }
        let name = cf
            .first()
            .and_then(|s| unquote_step_str(s))
            .unwrap_or_default()
            .to_ascii_uppercase();
        return match name.as_str() {
            "DEGREE" | "DEG" => Some(PI / 180.0),
            "RADIAN" | "RAD" => Some(1.0),
            _ => None,
        };
    }
    if let Some(si) = extract_sub_entity(&ent.args, "SI_UNIT") {
        let sf = split_top_level_csv(si).ok()?;
        let prefix = sf.first().map_or("$", String::as_str);
        let unit = sf
            .get(1)
            .map(|s| s.trim().trim_matches('.').to_ascii_uppercase())
            .unwrap_or_default();
        if unit == "RADIAN" || unit.is_empty() {
            return Some(si_prefix_scale(prefix));
        }
    }
    None
}

fn context_units(doc: &StepDocument, ent: &StepEntity) -> Option<StepUnits> {
    let raw = if ent.name == "GLOBAL_UNIT_ASSIGNED_CONTEXT" {
        ent.args.as_str()
    } else if ent.name == "COMPLEX_INSTANCE" {
        extract_sub_entity(&ent.args, "GLOBAL_UNIT_ASSIGNED_CONTEXT")?
    } else {
        return None;
    };
    let list_raw = strip_parens(raw.trim())?;
    let mut length = None;
    let mut angle = None;
    for item in split_top_level_csv(list_raw).ok()? {
        let Some(uid) = parse_entity_ref(&item) else {
            continue;
        };
        if length.is_none() {
            length = resolve_length_mm(doc, uid, 0);
        }
        if angle.is_none() {
            angle = resolve_angle_rad(doc, uid, 0);
        }
    }
    if length.is_none() && angle.is_none() {
        return None;
    }
    Some(StepUnits {
        length_to_mm: length.unwrap_or(1.0),
        angle_to_rad: angle.unwrap_or(1.0),
    })
}

pub(crate) fn is_shape_repr_name(name: &str) -> bool {
    matches!(
        name,
        "ADVANCED_BREP_SHAPE_REPRESENTATION"
            | "FACETED_BREP_SHAPE_REPRESENTATION"
            | "TESSELLATED_SHAPE_REPRESENTATION"
            | "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"
            | "GEOMETRICALLY_BOUNDED_SURFACE_SHAPE_REPRESENTATION"
            | "SHAPE_REPRESENTATION"
    )
}

pub(crate) struct UnitTable {
    pub(crate) default: StepUnits,
    pub(crate) by_repr: BTreeMap<u64, StepUnits>,
    pub(crate) by_solid: BTreeMap<u64, StepUnits>,
}

impl UnitTable {
    pub(crate) fn build(doc: &StepDocument) -> Self {
        let mut by_ctx = BTreeMap::new();
        for ent in doc.entities.values() {
            if let Some(u) = context_units(doc, ent) {
                let _ = by_ctx.insert(ent.id, u);
            }
        }
        let default = by_ctx.values().next().copied().unwrap_or_default();
        let mut by_repr = BTreeMap::new();
        let mut by_solid = BTreeMap::new();
        for ent in doc.entities.values() {
            if !is_shape_repr_name(&ent.name) {
                continue;
            }
            let Ok(fields) = split_top_level_csv(&ent.args) else {
                continue;
            };
            let ctx_u = fields
                .get(2)
                .and_then(|s| parse_entity_ref(s))
                .and_then(|cid| by_ctx.get(&cid).copied())
                .unwrap_or(default);
            let _ = by_repr.insert(ent.id, ctx_u);
            if let Some(items_raw) = fields.get(1).and_then(|s| strip_parens(s))
                && let Ok(items) = split_top_level_csv(items_raw)
            {
                for item in items {
                    if let Some(sid) = parse_entity_ref(&item) {
                        let _ = by_solid.entry(sid).or_insert(ctx_u);
                    }
                }
            }
        }
        Self {
            default,
            by_repr,
            by_solid,
        }
    }

    pub(crate) fn for_solid(&self, solid_id: u64) -> StepUnits {
        self.by_solid.get(&solid_id).copied().unwrap_or(self.default)
    }

    pub(crate) fn for_repr(&self, repr_id: u64) -> StepUnits {
        self.by_repr.get(&repr_id).copied().unwrap_or(self.default)
    }
}
