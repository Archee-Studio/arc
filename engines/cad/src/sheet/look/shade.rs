use arc_mesh::{Detail, Skin, skin, whole};
use arc_solid::{Body, Shape, V3};

use crate::camera::Camera;
use crate::flat::P2;
use crate::share::share_lpt;

const DETAIL: Detail = Detail {
    sag: 0.25,
    fair: false,
};
const BASE: f64 = 0.42;
const SPAN: f64 = 0.50;

const STEEL: [f32; 3] = [0.58, 0.66, 0.74];
const BRASS: [f32; 3] = [0.86, 0.72, 0.32];
const COPPER: [f32; 3] = [0.82, 0.45, 0.30];
const BRONZE: [f32; 3] = [0.74, 0.56, 0.34];
const CAST_IRON: [f32; 3] = [0.36, 0.44, 0.40];
const ALUMINUM: [f32; 3] = [0.79, 0.82, 0.85];
const RUBBER: [f32; 3] = [0.24, 0.25, 0.27];
const OAK: [f32; 3] = [0.68, 0.50, 0.32];
const DEFAULT_GRAY: [f32; 3] = [0.76, 0.78, 0.80];

#[cfg(test)]
pub(super) fn gray_rgb(value: f32) -> [f32; 3] {
    let tone = value.clamp(0.0, 1.0);
    [tone, tone, tone]
}

fn has_token(text: &str, token: &str) -> bool {
    text.split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|word| word == token)
}

pub(super) fn material_base_rgb(material: Option<&str>) -> [f32; 3] {
    let Some(raw) = material else {
        return DEFAULT_GRAY;
    };
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return DEFAULT_GRAY;
    }
    if lower.contains("cast iron")
        || lower.contains("gjl")
        || lower.contains("gjs")
        || lower.contains("en-gj")
        || has_token(&lower, "gg")
        || lower.starts_with("gg2")
        || lower.starts_with("gg3")
    {
        return CAST_IRON;
    }
    if lower.contains("brass") || lower.contains("cuzn") {
        return BRASS;
    }
    if lower.contains("bronze") || lower.contains("cusn") {
        return BRONZE;
    }
    if lower.contains("copper") || has_token(&lower, "cu") {
        return COPPER;
    }
    if lower.contains("aluminum")
        || lower.contains("aluminium")
        || lower.contains("almg")
        || lower.contains("alsi")
        || has_token(&lower, "al")
        || has_token(&lower, "6061")
        || has_token(&lower, "7075")
    {
        return ALUMINUM;
    }
    if lower.contains("rubber")
        || lower.contains("elastomer")
        || lower.contains("viton")
        || has_token(&lower, "nbr")
        || has_token(&lower, "epdm")
        || has_token(&lower, "fkm")
        || has_token(&lower, "ptfe")
    {
        return RUBBER;
    }
    if lower.contains("oak")
        || lower.contains("wood")
        || lower.contains("timber")
        || lower.contains("beech")
        || lower.contains("walnut")
    {
        return OAK;
    }
    if lower.contains("steel")
        || lower.contains("stainless")
        || lower.contains("c45")
        || lower.contains("s235")
        || lower.contains("s355")
        || lower.contains("42crmo4")
        || lower.contains("1.4301")
        || lower.contains("1.4404")
        || has_token(&lower, "304")
        || has_token(&lower, "316")
    {
        return STEEL;
    }
    DEFAULT_GRAY
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "shade factor is clamped between 0 and 1"
)]
pub(super) fn shade_rgb(base: [f32; 3], factor: f64) -> [f32; 3] {
    let gain = factor.clamp(0.0, 1.0) as f32;
    base.map(|channel| (channel.clamp(0.0, 1.0) * gain).clamp(0.0, 1.0))
}

pub(super) fn iso(
    bodies: &[Body],
    materials: &[Option<String>],
    camera: Camera,
) -> Vec<(Vec<P2>, f64, [f32; 3])> {
    let light = (camera.toward + camera.up * 0.65 - camera.right * 0.35).unit();
    let indexed: Vec<(usize, &Body)> = bodies.iter().enumerate().collect();
    let per_body = share_lpt(
        &indexed,
        |(_, body)| body.leaves.len(),
        |&(index, body)| {
            let mat = materials.get(index).and_then(Option::as_deref);
            let base = material_base_rgb(mat);
            let skins: Vec<Skin> = match whole(body, DETAIL) {
                Ok(built) => vec![built],
                Err(_) => {
                    let max_r = body
                        .leaves
                        .iter()
                        .filter_map(|leaf| match &leaf.shape {
                            Shape::Turn { outline, .. } => Some(outline.bounds().1.1),
                            Shape::Extrude { .. } => None,
                        })
                        .fold(0.0_f64, f64::max);
                    body.leaves
                        .iter()
                        .filter(|leaf| !leaf.cut)
                        .map(|leaf| skin(leaf, max_r, DETAIL))
                        .collect()
                }
            };
            let mut local = Vec::new();
            for built in skins {
                for &[i0, i1, i2] in &built.faces {
                    let (Some(&a), Some(&b), Some(&c)) = (
                        built.points.get(i0),
                        built.points.get(i1),
                        built.points.get(i2),
                    ) else {
                        continue;
                    };
                    let normal = (b - a).cross(c - a);
                    if normal.dot(camera.toward) <= 1e-9 {
                        continue;
                    }
                    let unit = normal.unit();
                    let depth = ((a + b + c) * (1.0 / 3.0)).dot(camera.toward);
                    let lambert = unit.dot(light).clamp(0.0, 1.0);
                    let gray = lambert.mul_add(SPAN, BASE);
                    let rgb = shade_rgb(base, gray);
                    let points = [a, b, c].into_iter().map(|p: V3| camera.flat(p)).collect();
                    local.push((depth, points, gray, rgb));
                }
            }
            local
        },
    );
    let mut tris: Vec<(f64, Vec<P2>, f64, [f32; 3])> = per_body.into_iter().flatten().collect();
    tris.sort_by(|x, y| x.0.total_cmp(&y.0));
    tris.into_iter()
        .map(|(_, points, gray, rgb)| (points, gray, rgb))
        .collect()
}

#[cfg(test)]
#[path = "shade.test.rs"]
mod tests;
