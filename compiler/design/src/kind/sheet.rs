use std::f64::consts::FRAC_PI_2;

use arc_solid::{FeatureKind, SheetBend, SheetMaterial, SheetPart};

use super::Raw;
use super::build::Sizes;
use crate::value::Wrong;

pub(super) fn build_sheet(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let leg_a = sizes.length("leg_a").unwrap_or(0.0);
    let leg_b = sizes.length("leg_b").unwrap_or(0.0);
    let width = sizes.length("width").unwrap_or(0.0);
    let thickness = sizes.length("thickness").unwrap_or(0.0);
    let bend_radius = sizes.length("bend_radius").unwrap_or(thickness);
    let bend_angle = sizes.length("bend_angle").unwrap_or(FRAC_PI_2);
    let k_factor = sizes
        .fields
        .iter()
        .find(|(name, _)| name == "k_factor")
        .and_then(|(_, v)| v.number())
        .map_or_else(|| SheetMaterial::MildSteel.default_k_factor(), |q| q.base);
    let bend = SheetBend::new(bend_angle, bend_radius, k_factor);
    let part = SheetPart::l_bracket(leg_a, leg_b, width, thickness, bend).map_err(|err| {
        Wrong::new(
            err.to_string(),
            "check leg sizes, thickness, bend radius, angle, and k_factor",
        )
    })?;
    let body = part
        .folded_body("sheet")
        .map_err(|err| Wrong::new(err.to_string(), "adjust sheet-metal parameters"))?;
    Ok(body
        .leaves
        .into_iter()
        .map(|leaf| Raw {
            shape: leaf.shape,
            pose: leaf.pose,
            hollow: leaf.cut,
            trims: Vec::new(),
            kind: FeatureKind::Plain,
            edge_kinds: Vec::new(),
        })
        .collect())
}
