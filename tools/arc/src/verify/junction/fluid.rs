use std::collections::BTreeMap;

use arc_design::{Design, Node, Value};
use arc_solid::{Body, Box3, Pose, Shape, V3};

use super::PARALLEL;
use super::has_long_shank;
use super::is_hex_head;
use super::radial_gap;
use super::same_axis;
use super::turned_span;
use crate::ask::note::{Note, base_path, placed};
use crate::verify::under;

const SEAL_REACH: f64 = 60.0;
const CAVITY_ZONE: f64 = 0.35;
const PLUG_MARGIN: f64 = 60.0;
const SOFT: [&str; 8] = [
    "nbr",
    "fkm",
    "ptfe",
    "epdm",
    "viton",
    "rubber",
    "elastomer",
    "felt",
];

const EXIT_FIX: &str = "add a rotary seal between the rolling seat and the exterior opening";
const DRAIN_FIX: &str = "add a threaded drain plug near the lowest wall of the cavity";
const VENT_FIX: &str = "add a threaded vent plug near the top of the cavity";

#[derive(Clone, Copy, Debug)]
pub(super) struct MediumCavity {
    pub(super) bounds: Box3,
    pub(super) up: V3,
    pub(super) liquid: bool,
    pub(super) vented: bool,
}

fn cavity_note(design: &Design, message: String, fix: &'static str) -> Note {
    if let Some(fact) = design.root.facts.iter().find(|fact| fact.name == "cad") {
        return Note {
            file: fact.file.clone(),
            line: fact.line,
            at: format!("{}.cad", design.root.path),
            message,
            fix,
        };
    }
    placed(design, &design.root.path, message, fix)
}

fn box_corners(bounds: Box3) -> [V3; 8] {
    let Box3 { low, high } = bounds;
    [
        V3::new(low.x, low.y, low.z),
        V3::new(high.x, low.y, low.z),
        V3::new(low.x, high.y, low.z),
        V3::new(high.x, high.y, low.z),
        V3::new(low.x, low.y, high.z),
        V3::new(high.x, low.y, high.z),
        V3::new(low.x, high.y, high.z),
        V3::new(high.x, high.y, high.z),
    ]
}

pub(super) fn parse_up(value: Option<&Value>) -> V3 {
    let Some(Value::List(items)) = value else {
        return V3::Z;
    };
    let [x, y, z] = items.as_slice() else {
        return V3::Z;
    };
    let (Some(x), Some(y), Some(z)) = (
        x.number().map(|q| q.base),
        y.number().map(|q| q.base),
        z.number().map(|q| q.base),
    ) else {
        return V3::Z;
    };
    let vec = V3::new(x, y, z);
    let len = vec.size();
    if len.is_finite() && len >= 1e-9 {
        vec * (1.0 / len)
    } else {
        V3::Z
    }
}

fn ortho_basis(up: V3) -> (V3, V3) {
    let seed = if up.x.abs() < 0.9 { V3::X } else { V3::Y };
    let u = up.cross(seed).unit();
    let v = up.cross(u).unit();
    (u, v)
}

fn axis_span(bounds: Box3, axis: V3) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for corner in box_corners(bounds) {
        let p = corner.dot(axis);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceKind {
    Medium,
    OilAlias,
}

fn cavity_from_record(
    design: &Design,
    bodies: &[Body],
    value: &Value,
    default_kind: &str,
    source: SourceKind,
) -> Option<MediumCavity> {
    let alias_oil = source == SourceKind::OilAlias;
    let of = value.field("of").and_then(Value::text)?;
    let prefix = format!("{}.", design.root.path);
    let target = if of == design.root.path || of.starts_with(&prefix) {
        of.to_owned()
    } else {
        format!("{prefix}{of}")
    };
    let bounds = bodies
        .iter()
        .flat_map(|body| &body.leaves)
        .filter(|leaf| under(base_path(&leaf.path), &target))
        .map(|leaf| leaf.bounds)
        .reduce(|a, b| a.joined(&b))?;
    let kind = if alias_oil {
        "oil"
    } else {
        value
            .field("kind")
            .and_then(Value::text)
            .unwrap_or(default_kind)
    };
    let liquid = matches!(kind, "oil" | "water" | "coolant" | "fuel" | "liquid");
    let vented = value
        .field("vented")
        .and_then(Value::flag)
        .unwrap_or(alias_oil || kind == "oil");
    Some(MediumCavity {
        bounds,
        up: parse_up(value.field("up")),
        liquid,
        vented,
    })
}

pub(super) fn media_cavities(design: &Design, bodies: &[Body]) -> Vec<MediumCavity> {
    let mut out = Vec::new();
    if let Some(value) = design.root.hint("cad", "medium") {
        match value {
            Value::Flag(false) => return Vec::new(),
            Value::List(items) => {
                for item in items {
                    if let Some(cavity) =
                        cavity_from_record(design, bodies, item, "liquid", SourceKind::Medium)
                    {
                        out.push(cavity);
                    }
                }
            }
            Value::Record(_) => {
                if let Some(cavity) =
                    cavity_from_record(design, bodies, value, "liquid", SourceKind::Medium)
                {
                    out.push(cavity);
                }
            }
            _ => {}
        }
    }
    if let Some(value) = design
        .root
        .hint("cad", "oil")
        .filter(|v| v.flag().is_none())
        && let Some(cavity) = cavity_from_record(design, bodies, value, "oil", SourceKind::OilAlias)
    {
        out.push(cavity);
    }
    out
}

fn is_seal_node(node: &Node) -> bool {
    let soft = node
        .fact("material")
        .and_then(Value::text)
        .is_some_and(|text| {
            let lower = text.to_lowercase();
            SOFT.iter().any(|word| lower.contains(word))
        });
    node.hint("cad", "rolling").and_then(Value::text) == Some("seal")
        || (node.fact("bends").and_then(Value::flag) == Some(true)
            && node.fact("runs_on").is_some())
        || soft
}

struct SeatEntry<'d> {
    path: &'d str,
    pose: Pose,
    ends: (f64, f64),
}

struct SealEntry {
    pose: Pose,
    center: V3,
}

fn node_turn_bounds(node: &Node, pose: &Pose) -> Option<(Pose, (f64, f64))> {
    if let Some(piece) = node.pieces.first()
        && let Shape::Turn { outline, .. } = &piece.shape
    {
        let ((lo, _), (hi, _)) = outline.bounds();
        if lo.is_finite() && hi.is_finite() && hi > lo {
            return Some((pose.then(&piece.pose), (lo, hi)));
        }
    }
    for child in &node.nodes {
        let placed = child.poses.first().copied().unwrap_or_default();
        if let Some(found) = node_turn_bounds(child, &pose.then(&placed)) {
            return Some(found);
        }
    }
    None
}

fn collect<'d>(
    node: &'d Node,
    owner_path: &'d str,
    pose: &Pose,
    seats: &mut Vec<SeatEntry<'d>>,
    seals: &mut Vec<SealEntry>,
) {
    if let Some(kind) = node.hint("cad", "rolling").and_then(Value::text) {
        if matches!(kind, "ball" | "taper" | "cylinder")
            && let Some((at_pose, ends)) = node_turn_bounds(node, pose)
        {
            seats.push(SeatEntry {
                path: owner_path,
                pose: at_pose,
                ends,
            });
        } else if kind == "seal"
            && let Some((at_pose, ends)) = node_turn_bounds(node, pose)
        {
            seals.push(SealEntry {
                pose: at_pose,
                center: at_pose.apply(V3::X * f64::midpoint(ends.0, ends.1)),
            });
        }
    } else if is_seal_node(node)
        && let Some((at_pose, ends)) = node_turn_bounds(node, pose)
    {
        seals.push(SealEntry {
            pose: at_pose,
            center: at_pose.apply(V3::X * f64::midpoint(ends.0, ends.1)),
        });
    }
    let next_owner = if node.hint("cad", "carries").is_some() {
        node.path.as_str()
    } else {
        owner_path
    };
    for child in &node.nodes {
        let child_owner = if node.hint("cad", "carries").is_some() {
            next_owner
        } else {
            child.path.as_str()
        };
        for inner in &child.poses {
            collect(child, child_owner, &pose.then(inner), seats, seals);
        }
    }
}

pub(super) fn unsealed_exits(design: &Design, bodies: &[Body], cavity: Box3, out: &mut Vec<Note>) {
    let mut seats = Vec::new();
    let mut seals = Vec::new();
    collect(
        &design.root,
        &design.root.path,
        &Pose::default(),
        &mut seats,
        &mut seals,
    );
    let cav_mid = cavity.middle();
    let corners = box_corners(cavity);
    let mut reported: Vec<&str> = Vec::new();
    for seat in &seats {
        if reported.contains(&seat.path) {
            continue;
        }
        let axis = seat.pose.x.unit();
        let seat_center = seat
            .pose
            .apply(V3::X * f64::midpoint(seat.ends.0, seat.ends.1));
        let away = (seat_center - cav_mid).dot(axis);
        if away.abs() < 1.0 {
            continue;
        }
        let out_dir = if away > 0.0 { axis } else { -axis };
        let cav_out = corners
            .iter()
            .map(|p| p.dot(out_dir))
            .fold(f64::NEG_INFINITY, f64::max);
        let half_w = (seat.ends.1 - seat.ends.0) * 0.5;
        let seat_proj = seat_center.dot(out_dir);
        let (seat_in, seat_out) = (seat_proj - half_w, seat_proj + half_w);
        let exiting = bodies.iter().flat_map(|b| &b.leaves).find_map(|leaf| {
            if leaf.cut || under(base_path(&leaf.path), seat.path) {
                return None;
            }
            let (lo, hi, inner, outer) = turned_span(leaf)?;
            if inner >= 0.05 || hi - lo <= 2.0 * outer {
                return None;
            }
            same_axis(&seat.pose, &leaf.pose)?;
            let p0 = leaf.pose.apply(V3::X * lo).dot(out_dir);
            let p1 = leaf.pose.apply(V3::X * hi).dot(out_dir);
            let (rod_in, rod_out) = (p0.min(p1), p0.max(p1));
            (rod_in < seat_out - 1.0 && rod_out > seat_out + 1.0 && rod_out > cav_out + 1.0)
                .then_some(rod_out)
        });
        let Some(rod_out) = exiting else {
            continue;
        };
        let sealed = seals.iter().any(|seal| {
            if seal.pose.x.unit().dot(out_dir).abs() <= 1.0 - PARALLEL {
                return false;
            }
            if radial_gap(seat_center, out_dir, seal.center) >= 1.0 {
                return false;
            }
            let s_proj = seal.center.dot(out_dir);
            s_proj >= seat_in - 5.0 && s_proj <= (seat_out + SEAL_REACH).min(rod_out + 5.0)
        });
        if !sealed {
            reported.push(seat.path);
            out.push(placed(
                design,
                seat.path,
                format!(
                    "{}: rotating element exits rolling seat from fluid cavity without an adjacent seal",
                    seat.path
                ),
                EXIT_FIX,
            ));
        }
    }
}

pub(super) fn unvented_cavity(
    design: &Design,
    bodies: &[Body],
    nodes: &BTreeMap<&str, &Node>,
    cavity: MediumCavity,
    out: &mut Vec<Note>,
) {
    let (up_lo, up_hi) = axis_span(cavity.bounds, cavity.up);
    let (u, v) = ortho_basis(cavity.up);
    let (u_lo, u_hi) = axis_span(cavity.bounds, u);
    let (v_lo, v_hi) = axis_span(cavity.bounds, v);
    let up_span = (up_hi - up_lo).max(1.0);
    let low_limit = CAVITY_ZONE.mul_add(up_span, up_lo);
    let high_limit = CAVITY_ZONE.mul_add(-up_span, up_hi);
    let (mut has_drain, mut has_vent) = (false, false);
    for body in bodies {
        if body.leaves.iter().any(|leaf| is_hex_head(nodes, leaf)) && has_long_shank(body) {
            continue;
        }
        for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
            let Some(node) = nodes.get(base_path(&leaf.path)) else {
                continue;
            };
            if node.hint("cad", "thread").is_none() {
                continue;
            }
            let mid = leaf.bounds.middle();
            let pu = mid.dot(u);
            let pv = mid.dot(v);
            let in_footprint = pu >= u_lo - PLUG_MARGIN
                && pu <= u_hi + PLUG_MARGIN
                && pv >= v_lo - PLUG_MARGIN
                && pv <= v_hi + PLUG_MARGIN;
            if !in_footprint {
                continue;
            }
            let p_up = mid.dot(cavity.up);
            has_drain |= p_up <= low_limit;
            has_vent |= p_up >= high_limit;
        }
    }
    let at = format!("{}.cad", design.root.path);
    if !has_drain {
        out.push(cavity_note(
            design,
            format!("{at}: fluid cavity has no drain plug near the bottom"),
            DRAIN_FIX,
        ));
    }
    if !has_vent {
        out.push(cavity_note(
            design,
            format!("{at}: fluid cavity has no vent or upper plug near the top"),
            VENT_FIX,
        ));
    }
}
