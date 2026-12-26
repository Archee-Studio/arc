use std::collections::BTreeMap;
use std::f64::consts::TAU;

use arc_cad::Thread;
use arc_design::{Design, Node, Value};
use arc_solid::{Body, Leaf, Pose, Shape, V3};

use super::is_hex_head;
use super::max_host_station;
use super::same_axis;
use super::turned_span;
use crate::ask::note::{Note, base_path, placed};

const PROTRUDE: f64 = 0.5;
const MIN_BOTTOM_FACTOR: f64 = 1.5;
const BOTTOMING_FACTOR: f64 = 1.0;

const FASTENER_FIX: &str =
    "add a mating nut on the protruding tip, thread the hole it enters, or shorten the shank";
const UNTAPPED_FIX: &str =
    "thread the terminal hole to match the fastener, add a distal mating nut, or check engagement";
const BOTTOM_FIX: &str =
    "deepen the drilled hole or shorten the fastener so bottom clearance is at least 1.5 * pitch";
const PITCH_FIX: &str = "match the hole nominal diameter and pitch to the fastener";

pub(super) struct NutSeat {
    pub(super) body_idx: usize,
    pub(super) pose: Pose,
    pub(super) span: (f64, f64),
    pub(super) bore_r: f64,
}

struct HoleSeat<'a> {
    body_idx: usize,
    pose: Pose,
    span: (f64, f64),
    full_span: (f64, f64),
    full_bottom: (f64, f64),
    radius: f64,
    thread: Option<&'a Thread>,
    bottoming_tap: bool,
}

fn project_along(ref_pose: &Pose, dir: V3, other_pose: &Pose, local: (f64, f64)) -> (f64, f64) {
    let a = (other_pose.apply(V3::X * local.0) - ref_pose.at).dot(dir);
    let b = (other_pose.apply(V3::X * local.1) - ref_pose.at).dot(dir);
    (a.min(b), a.max(b))
}

fn full_diameter_bounds(leaf: &Leaf, min_r: f64) -> (f64, f64) {
    let Shape::Turn { outline, .. } = &leaf.shape else {
        return (0.0, 0.0);
    };
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in &outline.vertices {
        if v.y >= min_r - 0.1 {
            lo = lo.min(v.x);
            hi = hi.max(v.x);
        }
    }
    if lo.is_finite() && hi.is_finite() && hi > lo {
        (lo, hi)
    } else {
        let ((b0, _), (b1, _)) = outline.bounds();
        (b0, b1)
    }
}

fn is_bottoming_tap(nodes: &BTreeMap<&str, &Node>, path: &str) -> bool {
    let mut key = base_path(path);
    loop {
        if let Some(node) = nodes.get(key)
            && node.hint("cad", "bottoming_tap").and_then(Value::flag) == Some(true)
        {
            return true;
        }
        let Some((parent, _)) = key.rsplit_once('.') else {
            return false;
        };
        key = parent;
    }
}

fn hole_seats<'a>(
    bodies: &[Body],
    nodes: &BTreeMap<&str, &Node>,
    all_threads: &'a [Thread],
) -> Vec<HoleSeat<'a>> {
    let mut out = Vec::new();
    for (body_idx, body) in bodies.iter().enumerate() {
        for leaf in body.leaves.iter().filter(|leaf| leaf.cut && !leaf.fill) {
            let Some((lo, hi, _, outer_r)) = turned_span(leaf) else {
                continue;
            };
            let path = base_path(&leaf.path);
            let thread = all_threads.iter().find(|t| t.hole && t.path == path);
            let (span, full_bottom, radius) = if let Some(t) = thread {
                let s = t.spans.last().copied().unwrap_or((lo, hi));
                let fb = full_diameter_bounds(leaf, t.minor * 0.5);
                (s, fb, t.major * 0.5)
            } else {
                ((lo, hi), (lo, hi), outer_r)
            };
            out.push(HoleSeat {
                body_idx,
                pose: leaf.pose,
                span,
                full_span: (lo, hi),
                full_bottom,
                radius,
                thread,
                bottoming_tap: is_bottoming_tap(nodes, path),
            });
        }
    }
    out
}

fn find_head<'a>(
    body: &'a Body,
    rod: &Leaf,
    outer_r: f64,
    nodes: &BTreeMap<&str, &Node>,
) -> Option<&'a Leaf> {
    body.leaves.iter().find(|leaf| {
        if leaf.cut || std::ptr::eq(*leaf, rod) || same_axis(&rod.pose, &leaf.pose).is_none() {
            return false;
        }
        if is_hex_head(nodes, leaf) {
            return true;
        }
        match &leaf.shape {
            Shape::Turn { outline, sweep } if *sweep >= TAU - 1e-3 => {
                outline.bounds().1.1 > outer_r * 1.05
            }
            _ => false,
        }
    })
}

fn find_tip_dir(
    body: &Body,
    rod: &Leaf,
    (lo, hi, outer_r): (f64, f64, f64),
    nodes: &BTreeMap<&str, &Node>,
) -> (V3, f64, f64) {
    if let Some(head) = find_head(body, rod, outer_r, nodes) {
        let head_mid = rod
            .pose
            .undo(head.pose.apply(head.shape.bounds().middle()))
            .x;
        return if head_mid < f64::midpoint(lo, hi) {
            (rod.pose.x.unit(), hi, lo)
        } else {
            (-rod.pose.x.unit(), lo, hi)
        };
    }
    if let Some(recess) = body
        .leaves
        .iter()
        .find(|leaf| leaf.cut && !leaf.fill && same_axis(&rod.pose, &leaf.pose).is_some())
    {
        let rec_mid = rod
            .pose
            .undo(recess.pose.apply(recess.shape.bounds().middle()))
            .x;
        return if rec_mid < f64::midpoint(lo, hi) {
            (rod.pose.x.unit(), hi, lo)
        } else {
            (-rod.pose.x.unit(), lo, hi)
        };
    }
    (rod.pose.x.unit(), hi, lo)
}

fn has_distal_nut(
    body_idx: usize,
    rod: &Leaf,
    male: &Thread,
    tip_dir: V3,
    s_head: f64,
    max_host: Option<f64>,
    nuts: &[NutSeat],
) -> bool {
    let threshold = max_host.map_or(s_head, |mh| mh - 0.5);
    nuts.iter().any(|nut| {
        if nut.body_idx == body_idx || same_axis(&rod.pose, &nut.pose).is_none() {
            return false;
        }
        if nut.bore_r < male.minor - 0.25 || nut.bore_r > male.major + 0.5 {
            return false;
        }
        let (na, nb) = project_along(&rod.pose, tip_dir, &nut.pose, nut.span);
        let nut_mid = f64::midpoint(na, nb);
        nut_mid > threshold && nb >= s_head - 0.5
    })
}

pub(super) fn check(
    design: &Design,
    bodies: &[Body],
    nodes: &BTreeMap<&str, &Node>,
    all_threads: &[Thread],
    nuts: &[NutSeat],
    out: &mut Vec<Note>,
) {
    let holes = hole_seats(bodies, nodes, all_threads);
    for (body_idx, body) in bodies.iter().enumerate() {
        let male_rod = body.leaves.iter().find_map(|leaf| {
            if leaf.cut || leaf.fill {
                return None;
            }
            let (lo, hi, inner, outer) = turned_span(leaf)?;
            if inner >= 0.05 || hi - lo < 1.2 * outer {
                return None;
            }
            let path = base_path(&leaf.path);
            let thread = all_threads.iter().find(|t| !t.hole && t.path == path)?;
            Some((leaf, thread, (lo, hi, outer)))
        });
        let Some((rod, male, (lo, hi, outer_r))) = male_rod else {
            continue;
        };
        let (tip_dir, tip_local, head_local) = find_tip_dir(body, rod, (lo, hi, outer_r), nodes);
        let hosts: Vec<&Body> = bodies
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != body_idx && !nuts.iter().any(|n| n.body_idx == *idx))
            .map(|(_, host)| host)
            .collect();
        let Some(max_host) = max_host_station(rod, tip_dir, (lo, hi, outer_r), &hosts) else {
            continue;
        };
        let s_tip = (rod.pose.apply(V3::X * tip_local) - rod.pose.at).dot(tip_dir);
        let s_head = (rod.pose.apply(V3::X * head_local) - rod.pose.at).dot(tip_dir);
        if has_distal_nut(body_idx, rod, male, tip_dir, s_head, Some(max_host), nuts) {
            continue;
        }
        let male_s_spans: Vec<(f64, f64)> = male
            .spans
            .iter()
            .map(|&(m0, m1)| project_along(&rod.pose, tip_dir, &rod.pose, (m0, m1)))
            .collect();
        let tip_pt = rod.pose.apply(V3::X * tip_local);
        let tip_inside = hosts.iter().any(|h| h.contains(tip_pt + tip_dir * 0.25))
            || s_tip <= max_host + PROTRUDE;
        let term_lo = s_tip - 0.8 * male.major;
        let term_hi = s_tip;
        if !tip_inside {
            let has_tap = holes.iter().any(|seat| {
                let Some(t) = seat.thread else {
                    return false;
                };
                if seat.body_idx == body_idx || same_axis(&rod.pose, &seat.pose).is_none() {
                    return false;
                }
                if (t.major - male.major).abs() > 0.25 || (t.pitch - male.pitch).abs() > 0.05 {
                    return false;
                }
                let (a, b) = project_along(&rod.pose, tip_dir, &seat.pose, seat.span);
                male_s_spans
                    .iter()
                    .any(|&(m0, m1)| b.min(m1) - a.max(m0) > 0.5)
            });
            if !has_tap {
                out.push(placed(
                    design,
                    &body.path,
                    format!(
                        "{}: threaded fastener shank protrudes without a mating nut or tapped hole",
                        body.path
                    ),
                    FASTENER_FIX,
                ));
            }
            continue;
        }
        let term_taps: Vec<&HoleSeat<'_>> = holes
            .iter()
            .filter(|seat| {
                seat.body_idx != body_idx
                    && seat.thread.is_some()
                    && same_axis(&rod.pose, &seat.pose).is_some()
                    && {
                        let (a, b) = project_along(&rod.pose, tip_dir, &seat.pose, seat.full_span);
                        b >= term_lo && a <= term_hi + 0.5
                    }
            })
            .collect();
        if let Some(seat) = term_taps.first()
            && let Some(t) = seat.thread
        {
            if (t.major - male.major).abs() > 0.25 || (t.pitch - male.pitch).abs() > 0.05 {
                out.push(placed(
                    design,
                    &body.path,
                    format!(
                        "{}: thread mismatch with tapped hole (fastener d={:.2} P={:.2}, hole d={:.2} P={:.2})",
                        body.path, male.major, male.pitch, t.major, t.pitch
                    ),
                    PITCH_FIX,
                ));
                continue;
            }
            let Some(host) = bodies.get(seat.body_idx) else {
                continue;
            };
            let (_, hole_end_s) = project_along(&rod.pose, tip_dir, &seat.pose, seat.full_span);
            let hole_end_pt = rod.pose.at + tip_dir * (hole_end_s + 0.25);
            if host.contains(hole_end_pt) {
                let (_, full_end_s) =
                    project_along(&rod.pose, tip_dir, &seat.pose, seat.full_bottom);
                let clearance = full_end_s - s_tip;
                let factor = if seat.bottoming_tap {
                    BOTTOMING_FACTOR
                } else {
                    MIN_BOTTOM_FACTOR
                };
                let needed = factor * male.pitch;
                if clearance < needed - 1e-4 {
                    out.push(placed(
                        design,
                        &body.path,
                        format!(
                            "{}: blind tapped hole leaves {clearance:.2} mm bottom clearance (need >= {needed:.2} mm)",
                            body.path
                        ),
                        BOTTOM_FIX,
                    ));
                }
            }
            continue;
        }
        let has_term_smooth = holes.iter().any(|seat| {
            seat.body_idx != body_idx
                && seat.thread.is_none()
                && same_axis(&rod.pose, &seat.pose).is_some()
                && seat.radius >= male.minor - 0.25
                && seat.radius <= male.major + 1.5
                && {
                    let (a, b) = project_along(&rod.pose, tip_dir, &seat.pose, seat.full_span);
                    b >= term_lo && a <= term_hi + 0.5
                }
        });
        if has_term_smooth {
            out.push(placed(
                design,
                &body.path,
                format!(
                    "{}: threaded fastener terminates in an untapped bore without a distal mating nut",
                    body.path
                ),
                UNTAPPED_FIX,
            ));
        }
    }
}
