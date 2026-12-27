use std::f64::consts::TAU;

use arc_design::{Node, Value};
use arc_solid::{Body, Pose, Shape, V3};

use super::geom::{eval_items, point2};
use super::xform::Xform;
use crate::camera::Camera;
use crate::flat::P2;
use crate::merge::{near, path_bounds};
use crate::sheet::rolling::turn_bounds;

const FLAT: f64 = 1e-3;
const ON_AXIS: f64 = 1.0;
const SAME: f64 = 0.03;
const SECTORS: usize = 24;
const SECTORS_F: f64 = 24.0;
const SAMPLES: u32 = 48;

#[derive(Clone, Debug)]
pub(super) struct PlacedSymbol<'a> {
    pub(super) path: String,
    pub(super) axis_pose: Pose,
    pub(super) symbol: &'a Value,
    middle: f64,
}

impl PlacedSymbol<'_> {
    pub(super) fn faces(
        &self,
        traces: &[(std::sync::Arc<str>, crate::flat::Path2)],
        camera: &Camera,
    ) -> bool {
        let heart = camera.flat(self.axis_pose.at);
        let mut seen = [false; SECTORS];
        for (_, path) in traces.iter().filter(|(name, _)| is_own(name, &self.path)) {
            for step in 0..=SAMPLES {
                let at = path.at(f64::from(step) / f64::from(SAMPLES));
                let (x, y) = (at.x - heart.x, at.y - heart.y);
                if x.hypot(y) <= self.middle {
                    continue;
                }
                let turn = y.atan2(x).rem_euclid(TAU) / TAU;
                for (index, sector) in seen.iter_mut().enumerate() {
                    let from = share(index);
                    *sector |= turn >= from && turn < share(index + 1);
                }
            }
        }
        2 * seen.iter().filter(|sector| **sector).count() > SECTORS
    }
}

fn share(index: usize) -> f64 {
    u32::try_from(index).map_or(1.0, f64::from) / SECTORS_F
}

#[derive(Clone, Debug)]
pub(super) struct PlacedOverlay<'a> {
    pub(super) node: &'a Node,
    pub(super) pose: Pose,
    pub(super) overlay: &'a Value,
}

fn turn_axis_pose(node: &Node) -> Option<Pose> {
    if let Some(piece) = node.pieces.first()
        && matches!(piece.shape, Shape::Turn { .. })
    {
        return Some(piece.pose);
    }
    for child in &node.nodes {
        if let Some(piece) = child.pieces.first()
            && matches!(piece.shape, Shape::Turn { .. })
        {
            return Some(
                child
                    .poses
                    .first()
                    .copied()
                    .unwrap_or_default()
                    .then(&piece.pose),
            );
        }
    }
    None
}

fn is_own(body_path: &str, own_path: &str) -> bool {
    let base = body_path.split('#').next().unwrap_or("");
    base == own_path
        || base
            .strip_prefix(own_path)
            .is_some_and(|rest| rest.starts_with('.'))
}

pub(super) fn collect_symbols<'a>(node: &'a Node, poses: &[Pose], out: &mut Vec<PlacedSymbol<'a>>) {
    if let Some(symbol) = node.hint("cad", "symbol")
        && matches!(symbol, Value::Record(_))
    {
        let inner = turn_axis_pose(node).unwrap_or_default();
        let middle = turn_bounds(node).map_or(0.0, |own| f64::midpoint(own.radii.0, own.radii.1));
        for pose in poses {
            out.push(PlacedSymbol {
                path: node.path.clone(),
                axis_pose: pose.then(&inner),
                symbol,
                middle,
            });
        }
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = if child.poses.is_empty() {
            poses.to_vec()
        } else {
            poses
                .iter()
                .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
                .collect()
        };
        collect_symbols(child, &placed, out);
    }
}

pub(super) fn collect_overlays<'a>(
    node: &'a Node,
    poses: &[Pose],
    out: &mut Vec<PlacedOverlay<'a>>,
) {
    if let Some(overlay) = node.hint("cad", "overlay") {
        for pose in poses {
            out.push(PlacedOverlay {
                node,
                pose: *pose,
                overlay,
            });
        }
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = if child.poses.is_empty() {
            poses.to_vec()
        } else {
            poses
                .iter()
                .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
                .collect()
        };
        collect_overlays(child, &placed, out);
    }
}

pub(super) fn section_xform(
    pose: Pose,
    camera: &Camera,
    plane_normal: V3,
    plane_at: V3,
) -> Option<Xform> {
    let axis = pose.x;
    if axis.dot(camera.toward).abs() > FLAT || axis.dot(plane_normal).abs() > FLAT {
        return None;
    }
    if plane_normal.dot(pose.at - plane_at).abs() > ON_AXIS {
        return None;
    }
    let side = camera.toward.cross(axis);
    if side.size() < 1e-6 {
        return None;
    }
    let rad = side.unit();
    let ux = camera.flat(axis);
    let uy = camera.flat(rad);
    Some(Xform {
        origin: camera.flat(pose.at),
        ux,
        uy,
    })
}

pub(super) fn end_xform(pose: Pose, camera: &Camera) -> Option<Xform> {
    if pose.x.dot(camera.toward).abs() < 1.0 - FLAT {
        return None;
    }
    Some(Xform {
        origin: camera.flat(pose.at),
        ux: P2::new(1.0, 0.0),
        uy: P2::new(0.0, 1.0),
    })
}

pub(super) fn suppress_raw(
    view_cut: &mut Vec<(super::super::hatch::Tone, Vec<crate::section::Loop>)>,
    view_strokes: &mut Vec<crate::flat::Stroke>,
    view_traces: &[(std::sync::Arc<str>, crate::flat::Path2)],
    bodies: &[Body],
    suppressed_paths: &[String],
) {
    if suppressed_paths.is_empty() {
        return;
    }
    let is_suppressed = |path: &str| {
        suppressed_paths
            .iter()
            .any(|own| is_own(path, own) || is_own(own, path.split('#').next().unwrap_or("")))
    };
    view_cut.retain(|(tone, _)| {
        bodies
            .get(tone.body)
            .is_none_or(|body| !is_suppressed(&body.path))
    });
    if view_traces.is_empty() {
        return;
    }
    let mut sup_traces = Vec::new();
    let mut keep_traces = Vec::new();
    for (name, path) in view_traces {
        let entry = (path, path_bounds(path, SAME));
        if is_suppressed(name) {
            sup_traces.push(entry);
        } else {
            keep_traces.push(entry);
        }
    }
    if sup_traces.is_empty() {
        return;
    }
    view_strokes.retain(|stroke| {
        let mid = stroke.path.at(0.5);
        let hits = |traces: &[(&crate::flat::Path2, Option<crate::flat::Box2>)]| {
            traces
                .iter()
                .any(|(path, b)| b.is_none_or(|box2| box2.holds(mid)) && near(path, mid))
        };
        if !hits(&sup_traces) {
            return true;
        }
        hits(&keep_traces)
    });
}

pub(super) fn node_anchor(root: &Node, base: &Node, base_pose: Pose, name: &str) -> Option<V3> {
    let target = base.find(name).or_else(|| root.find(name))?;
    let mut acc = base_pose;
    if base.find(name).is_some() {
        let mut cursor = base;
        for step in name.split('.') {
            let child = cursor.nodes.iter().find(|c| c.name == step)?;
            if let Some(p) = child.poses.first() {
                acc = acc.then(p);
            }
            cursor = child;
        }
    } else {
        acc = Pose::default();
        let mut cursor = root;
        for step in name.split('.') {
            let child = cursor.nodes.iter().find(|c| c.name == step)?;
            if let Some(p) = child.poses.first() {
                acc = acc.then(p);
            }
            cursor = child;
        }
    }
    if let Some(piece) = target.pieces.first() {
        return Some(acc.then(&piece.pose).at);
    }
    Some(acc.at)
}

pub(super) fn eval_overlay_items(
    root: &Node,
    placed: &PlacedOverlay<'_>,
    items: &[Value],
    camera: &Camera,
) -> super::geom::SymbolLayer {
    let mut out = super::geom::SymbolLayer::default();
    for item in items {
        let xf = match item.field("at") {
            Some(Value::Text(target)) => node_anchor(root, placed.node, placed.pose, target)
                .map_or_else(
                    || Xform::shift(camera.flat(placed.pose.at)),
                    |pt| Xform::shift(camera.flat(pt)),
                ),
            Some(val) if point2(val).is_some() => {
                let offset = point2(val).unwrap_or_default();
                Xform::shift(offset)
            }
            _ => Xform::shift(camera.flat(placed.pose.at)),
        };
        let mut stripped = item.clone();
        if let Value::Record(ref mut fields) = stripped {
            fields.retain(|(k, _)| k != "at");
        }
        out.extend(eval_items(&Value::List(vec![stripped]), xf));
    }
    out
}

#[derive(Clone, Copy)]
pub(super) enum ViewRole {
    Main,
    Other,
}

pub(super) fn match_overlay_items<'a>(
    overlay: &'a Value,
    view_name: &str,
    role: ViewRole,
) -> Vec<&'a Value> {
    match overlay {
        Value::List(items) => {
            if matches!(role, ViewRole::Main) {
                items.iter().collect()
            } else {
                Vec::new()
            }
        }
        Value::Record(fields) => {
            let mut out = Vec::new();
            for (k, v) in fields {
                let hit = k == view_name
                    || k == "all"
                    || (k == "section" && view_name.starts_with("section"));
                if hit && let Value::List(items) = v {
                    out.extend(items.iter());
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "place.test.rs"]
mod tests;
