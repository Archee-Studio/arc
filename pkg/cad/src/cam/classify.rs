use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::solid::{Body, Leaf, Pose, Shape};

use crate::cam::physics::{is_non_machinable, is_wood};

const CATALOG_TOKENS: [&str; 16] = [
    "balls#",
    ".cage",
    ".inner",
    ".outer",
    "bolt",
    "screw",
    "nut",
    "washer",
    "rivet",
    "circlip",
    "retainingring",
    "retaining_ring",
    "o_ring",
    "oring",
    "gasket",
    "packing",
];

const EXTRA_CATALOG_TOKENS: [&str; 6] = [
    "seal",
    "spring",
    "plaque",
    "dowel",
    "scr_",
    "pin_",
];

const CAST_EXCLUDE_TOKENS: [&str; 22] = [
    "balls",
    ".cage",
    ".inner",
    ".outer",
    "brg_",
    "bolt",
    "screw",
    "nut",
    "washer",
    "rivet",
    "circlip",
    "gasket",
    "packing",
    "seal",
    "plaque",
    "slide",
    "valve_rod",
    "scr_",
    "b_",
    "pin",
    "ring",
    "shaft",
];

const CAST_INCLUDE_TOKENS: [&str; 10] = [
    "crankcase",
    "housing",
    "casing",
    "cc_cover",
    "base",
    "column",
    "chest",
    "pump.cover",
    "engine_cylinder",
    "standard",
];

const TOOTHED_KINDS: [&str; 5] = ["toothed", "bevel", "worm", "worm wheel", "teeth"];

#[derive(Debug, Clone, PartialEq)]
pub enum PartClass {
    TurnedSolid,
    TurnedHollow { bore_radius_mm: f64, length_mm: f64, front: Pose },
    PrismaticMill,
    CastFinish,
    ToothedBlank,
    SkipCatalog(&'static str),
    SkipNonMachinable(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleFeature {
    pub center_xy: [f64; 2],
    pub diameter_mm: f64,
    pub depth_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoltCircleFeature {
    pub center_xy: [f64; 2],
    pub pcd_mm: f64,
    pub hole_count: u16,
    pub hole_diameter_mm: f64,
    pub depth_mm: f64,
    pub start_angle_rad: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MillFeatures {
    pub pockets: Vec<Aabb3>,
    pub holes: Vec<HoleFeature>,
    pub bolt_circles: Vec<BoltCircleFeature>,
}

fn leaf_name(path: &str) -> &str {
    let before_hash = path.split('#').next().unwrap_or(path);
    before_hash.rsplit('.').next().unwrap_or(before_hash)
}

#[must_use]
pub fn is_catalog_hardware(path: &str, name: &str, max_dim_mm: f64) -> bool {
    let lp = path.to_ascii_lowercase();
    let ln = name.to_ascii_lowercase();
    let leaf = leaf_name(&lp);
    if CATALOG_TOKENS.iter().any(|t| lp.contains(t) || ln.contains(t)) {
        return true;
    }
    if EXTRA_CATALOG_TOKENS.iter().any(|t| lp.contains(t) || ln.contains(t)) {
        return true;
    }
    if (leaf.starts_with("b_") || leaf.starts_with("hb") || leaf.starts_with("hd"))
        && max_dim_mm < 65.0
    {
        return true;
    }
    if (leaf.contains("bearing") || lp.contains(".brg")) && max_dim_mm < 80.0 {
        return true;
    }
    if (leaf.ends_with("pin") || ln.ends_with(" pin")) && max_dim_mm < 35.0 {
        return true;
    }
    false
}

#[must_use]
pub fn is_cast_material(material: Option<&str>) -> bool {
    let m = material.unwrap_or("").to_ascii_lowercase();
    m.contains("gx")
        || m.contains("gg")
        || m.contains("gjl")
        || m.contains("gjs")
        || m.contains("cast iron")
        || m.contains("cast steel")
        || m.contains("grey iron")
        || m.contains("adc")
        || m.contains("a380")
}

#[must_use]
pub fn is_real_cast_candidate(
    path: &str,
    name: &str,
    material: Option<&str>,
    cad_kind: Option<&str>,
    max_dim_mm: f64,
) -> bool {
    if cad_kind == Some("cast") {
        return true;
    }
    let Some(mat) = material else {
        return false;
    };
    if is_non_machinable(mat) || is_wood(mat) {
        return false;
    }
    let ml = mat.to_ascii_lowercase();
    if ml.contains("pvc") || ml.contains("acetal") || ml.contains("pom") || ml.contains("ptfe") || ml.contains("abs") {
        return false;
    }
    if max_dim_mm < 20.0 {
        return false;
    }
    let lp = path.to_ascii_lowercase();
    let ln = name.to_ascii_lowercase();
    let leaf = leaf_name(&lp);
    if is_catalog_hardware(path, name, max_dim_mm) {
        return false;
    }
    if leaf == "cc" || leaf == "crankcase" {
        return true;
    }
    if CAST_EXCLUDE_TOKENS.iter().any(|t| leaf.contains(t) || lp.contains(t) || ln.contains(t)) {
        return false;
    }
    if is_cast_material(Some(mat)) {
        return true;
    }
    CAST_INCLUDE_TOKENS.iter().any(|t| lp.contains(t) || ln.contains(t))
}

fn is_round_leaf(leaf: &Leaf) -> Option<f64> {
    let outline = leaf.shape.outline();
    match &leaf.shape {
        Shape::Turn { .. } => Some(outline.bounds().1.1),
        Shape::Extrude { .. } => {
            let (low, high) = outline.bounds();
            let level = (low.0 + high.0).abs() < 1e-6 && (low.1 + high.1).abs() < 1e-6;
            let arcs = outline.edges().all(|edge| {
                edge.round().is_some_and(|arc| arc.center.0.hypot(arc.center.1) < 1e-6)
            });
            (level && arcs).then_some(high.1)
        }
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => None,
    }
}

fn dominant_round_axis(body: &Body) -> Option<(Pose, f64)> {
    body.leaves
        .iter()
        .filter(|leaf| !leaf.cut)
        .filter_map(|leaf| {
            let r = is_round_leaf(leaf)?;
            let b = leaf.shape.bounds();
            let score = r * r * (b.high.x - b.low.x).abs().max(0.01);
            Some((score, leaf.pose, r))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, pose, r)| (pose, r))
}

fn body_max_dim_mm(body: &Body) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for leaf in body.leaves.iter().filter(|l| !l.cut) {
        let b = leaf.shape.bounds().moved(&leaf.pose);
        lo[0] = lo[0].min(b.low.x);
        lo[1] = lo[1].min(b.low.y);
        lo[2] = lo[2].min(b.low.z);
        hi[0] = hi[0].max(b.high.x);
        hi[1] = hi[1].max(b.high.y);
        hi[2] = hi[2].max(b.high.z);
    }
    if !lo[0].is_finite() {
        return 0.0;
    }
    (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2])
}

fn find_coaxial_bore(body: &Body, axis: &Pose) -> Option<(f64, f64, f64)> {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut bore_r = 0.0_f64;
    let inv = axis.inverse();
    for leaf in body.leaves.iter().filter(|l| l.cut) {
        let Some(r) = is_round_leaf(leaf) else { continue };
        let rel = inv.then(&leaf.pose);
        let dir = rel.turn(arc_kernel::solid::V3::new(1.0, 0.0, 0.0));
        if dir.y.hypot(dir.z) > 1e-4 {
            continue;
        }
        if rel.at.y.hypot(rel.at.z) > 0.05 {
            continue;
        }
        let b = leaf.shape.bounds();
        let x0 = rel.apply(arc_kernel::solid::V3::new(b.low.x, 0.0, 0.0)).x;
        let x1 = rel.apply(arc_kernel::solid::V3::new(b.high.x, 0.0, 0.0)).x;
        min_x = min_x.min(x0.min(x1));
        max_x = max_x.max(x0.max(x1));
        if r > bore_r {
            bore_r = r;
        }
    }
    if bore_r >= 16.0 && max_x > min_x + 1.0 && min_x.is_finite() {
        Some((bore_r, min_x, max_x - min_x))
    } else {
        None
    }
}

#[must_use]
pub fn classify_part(
    path: &str,
    name: &str,
    material: Option<&str>,
    cad_kind: Option<&str>,
    body: &Body,
) -> PartClass {
    if let Some(kind) = cad_kind
        && TOOTHED_KINDS.contains(&kind)
    {
        return PartClass::ToothedBlank;
    }
    if let Some(mat) = material {
        if is_non_machinable(mat) {
            return PartClass::SkipNonMachinable("elastomer_or_non_machinable");
        }
        if is_wood(mat) {
            return PartClass::SkipNonMachinable("wood_requires_router");
        }
    } else {
        return PartClass::SkipCatalog("no_material_stated");
    }
    let max_dim = body_max_dim_mm(body);
    if is_catalog_hardware(path, name, max_dim) {
        return PartClass::SkipCatalog("standard_catalog_hardware");
    }
    if max_dim < 2.0 {
        return PartClass::SkipCatalog("micro_part");
    }
    if is_real_cast_candidate(path, name, material, cad_kind, max_dim) {
        return PartClass::CastFinish;
    }
    if let Some((axis, outer_r)) = dominant_round_axis(body) {
        let solid_count = body.leaves.iter().filter(|l| !l.cut).count();
        let all_round_solid = body
            .leaves
            .iter()
            .filter(|l| !l.cut)
            .all(|l| is_round_leaf(l).is_some());
        if solid_count > 0 && all_round_solid && outer_r >= 1.5 {
            if let Some((bore_r, start_x, len)) = find_coaxial_bore(body, &axis) {
                let shifted = axis.then(&Pose::new(
                    arc_kernel::solid::V3::new(start_x, 0.0, 0.0),
                    arc_kernel::solid::V3::new(1.0, 0.0, 0.0),
                    arc_kernel::solid::V3::new(0.0, 1.0, 0.0),
                ));
                return PartClass::TurnedHollow {
                    bore_radius_mm: bore_r,
                    length_mm: len,
                    front: shifted,
                };
            }
            return PartClass::TurnedSolid;
        }
    }
    PartClass::PrismaticMill
}

#[must_use]
pub fn extract_mill_features(body: &Body, part_bounds: &Aabb3) -> MillFeatures {
    let mut pockets = Vec::new();
    let mut holes = Vec::new();
    let cx = part_bounds.center().x;
    let cy = part_bounds.center().y;
    let top_z = part_bounds.max.z;
    for leaf in body.leaves.iter().filter(|l| l.cut) {
        let b = leaf.shape.bounds().moved(&leaf.pose);
        let dx = b.high.x - b.low.x;
        let dy = b.high.y - b.low.y;
        let dz = b.high.z - b.low.z;
        if dx <= 0.5 || dy <= 0.5 || dz <= 0.5 {
            continue;
        }
        let hx = 0.5 * (b.low.x + b.high.x) - cx;
        let hy = 0.5 * (b.low.y + b.high.y) - cy;
        let depth = dz.min(part_bounds.extents().z);
        if let Some(r) = is_round_leaf(leaf) {
            let d = 2.0 * r;
            if (2.0..=25.0).contains(&d) && depth >= 1.0 {
                holes.push(HoleFeature { center_xy: [hx, hy], diameter_mm: d, depth_mm: depth });
            }
        } else if dx >= 12.0 && dy >= 12.0 && depth >= 1.0 && depth < top_z - part_bounds.min.z {
            let p_min = Vec3::new(hx - 0.5 * dx, hy - 0.5 * dy, part_bounds.max.z - depth);
            let p_max = Vec3::new(hx + 0.5 * dx, hy + 0.5 * dy, part_bounds.max.z);
            if let Ok(aabb) = Aabb3::try_new(p_min, p_max) {
                pockets.push(aabb);
            }
        }
    }
    let bolt_circles = detect_bolt_circles(&holes);
    MillFeatures { pockets, holes, bolt_circles }
}

fn detect_bolt_circles(holes: &[HoleFeature]) -> Vec<BoltCircleFeature> {
    if holes.len() < 3 {
        return Vec::new();
    }
    let mut sum_x = 0.0_f64;
    let mut sum_y = 0.0_f64;
    let mut sum_d = 0.0_f64;
    let mut max_depth = 0.0_f64;
    for h in holes {
        sum_x += h.center_xy[0];
        sum_y += h.center_xy[1];
        sum_d += h.diameter_mm;
        max_depth = max_depth.max(h.depth_mm);
    }
    let count_f = f64::from(u16::try_from(holes.len()).unwrap_or(u16::MAX));
    let cx = sum_x / count_f;
    let cy = sum_y / count_f;
    let avg_d = sum_d / count_f;
    let same_d = holes.iter().all(|h| (h.diameter_mm - avg_d).abs() < 0.5);
    if !same_d {
        return Vec::new();
    }
    let radii: Vec<f64> = holes.iter().map(|h| (h.center_xy[0] - cx).hypot(h.center_xy[1] - cy)).collect();
    let avg_r = radii.iter().sum::<f64>() / count_f;
    if avg_r < 5.0 {
        return Vec::new();
    }
    let on_circle = radii.iter().all(|r| (r - avg_r).abs() < 0.5);
    if !on_circle {
        return Vec::new();
    }
    let Some(first) = holes.first() else {
        return Vec::new();
    };
    let start_angle_rad = (first.center_xy[1] - cy).atan2(first.center_xy[0] - cx);
    vec![BoltCircleFeature {
        center_xy: [cx, cy],
        pcd_mm: 2.0 * avg_r,
        hole_count: u16::try_from(holes.len()).unwrap_or(u16::MAX),
        hole_diameter_mm: avg_d,
        depth_mm: max_depth,
        start_angle_rad,
    }]
}
