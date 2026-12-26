use arc_design::{Node, Quantity, Value};
use arc_solid::{Body, Box3, Shape, V3};

use super::pair;
use super::{NEAR, SIDE, node_at, parent_at};
use crate::marks::{Base, Size, Written};

const PARALLEL: f64 = 1e-3;
const AXIS_MATCH: f64 = 0.5;
const MIN_WIDTH: f64 = 1e-6;
const DEFAULT_KEY_FIT: &str = "h9";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotKind {
    Key,
    Groove,
}

struct Slot<'d> {
    body: usize,
    kind: SlotKind,
    mid: V3,
    across: V3,
    width: f64,
    bounds: Box3,
    fit: Option<&'d str>,
    path: &'d str,
}

pub(super) struct SlotMate {
    pub(super) a: V3,
    pub(super) b: V3,
    pub(super) around: Box3,
    pub(super) width: f64,
    pub(super) label: String,
    pub(super) path: String,
    pub(super) other: Option<String>,
}

impl SlotMate {
    pub(super) fn same_site(&self, other: &Self) -> bool {
        if self.label != other.label {
            return false;
        }
        let wa = (self.b - self.a).unit();
        let wb = (other.b - other.a).unit();
        if wa.cross(wb).size() >= PARALLEL {
            return false;
        }
        let mid_a = self.a.mix(self.b, 0.5);
        let mid_b = other.a.mix(other.b, 0.5);
        (mid_b - mid_a).size() < NEAR
    }

    pub(super) fn into_size(self) -> Size {
        Size::Span {
            a: self.a,
            b: self.b,
            around: self.around,
            label: self.label,
            value: self.width,
            cut: true,
            base: Base::default(),
        }
    }
}

fn clean_fit(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|s| !s.is_empty())
}

fn is_key_part(name: &str) -> bool {
    matches!(name, "key" | "taper_key" | "woodruff_key")
}

fn is_slot_part(name: &str) -> bool {
    name.ends_with("way")
        && matches!(
            name.strip_suffix("way"),
            Some(
                "key"
                    | "hub_key"
                    | "taper_key"
                    | "hub_taper_key"
                    | "woodruff_key"
                    | "hub_woodruff_key"
            )
        )
}

fn is_key_fit(fit: &str) -> bool {
    let check = |part: &str| {
        let low = part.trim().to_ascii_lowercase();
        matches!(
            low.as_str(),
            "n9" | "js9" | "p9" | "h9" | "d10" | "f7" | "g6" | "h6" | "h7" | "j6" | "k6"
        )
    };
    if let Some((hole, pin)) = fit.split_once('/') {
        check(hole) && check(pin)
    } else {
        check(fit)
    }
}

fn tol_field<'d>(node: &'d Node, field: &str) -> Option<&'d str> {
    let text = node
        .hint("cad", "tolerances")
        .and_then(|record| record.field(field))
        .and_then(Value::text);
    clean_fit(text)
}

fn explicit_width<'d>(node: &'d Node, parent: Option<&'d Node>) -> (Option<f64>, Option<&'d str>) {
    for name in ["b", "width"] {
        if let Some(size) = node.fact(name).and_then(Value::number)
            && size.base > MIN_WIDTH
        {
            let fit = clean_fit(size.fit.as_deref()).or_else(|| tol_field(node, name));
            return (Some(size.base), fit);
        }
    }
    let from_tol = tol_field(node, "b")
        .or_else(|| tol_field(node, "width"))
        .or_else(|| tol_field(node, "height"));
    if let Some(parent) = parent {
        for name in ["b", "width"] {
            if let Some(size) = parent.fact(name).and_then(Value::number)
                && size.base > MIN_WIDTH
            {
                let fit = from_tol
                    .or_else(|| clean_fit(size.fit.as_deref()))
                    .or_else(|| tol_field(parent, name));
                return (Some(size.base), fit);
            }
        }
        if let Some(size) = parent
            .find("size")
            .and_then(|child| child.fact("width"))
            .and_then(Value::number)
            && size.base > MIN_WIDTH
        {
            let fit = from_tol.or_else(|| clean_fit(size.fit.as_deref()));
            return (Some(size.base), fit);
        }
    }
    (None, from_tol)
}

fn pick_width_axis(
    dx: f64,
    dy: f64,
    dz: f64,
    pose: &arc_solid::Pose,
    target: Option<f64>,
) -> Option<(V3, f64)> {
    let axes = [(pose.x, dx), (pose.y, dy), (pose.z, dz)];
    if let Some(wanted) = target {
        return axes
            .into_iter()
            .filter(|(_, span)| *span > MIN_WIDTH && (*span - wanted).abs() <= AXIS_MATCH)
            .min_by(|a, b| (a.1 - wanted).abs().total_cmp(&(b.1 - wanted).abs()))
            .map(|(axis, span)| (axis.unit(), span));
    }
    axes.into_iter()
        .filter(|(_, span)| *span > MIN_WIDTH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(axis, span)| (axis.unit(), span))
}

fn slots<'d>(root: &'d Node, bodies: &[Body]) -> Vec<Slot<'d>> {
    let mut out = Vec::new();
    for (body, own) in bodies.iter().enumerate() {
        for leaf in &own.leaves {
            let Shape::Extrude { outline, length } = &leaf.shape else {
                continue;
            };
            let Some(node) = node_at(root, &leaf.path) else {
                continue;
            };
            let parent = parent_at(root, &node.path);
            let parent_of = parent.map_or("", |p| p.of.as_str());
            let std_key = is_key_part(&node.of) || is_key_part(parent_of);
            let std_slot = is_slot_part(&node.of) || is_slot_part(parent_of);
            let (target_w, raw_fit) = explicit_width(node, parent);
            let has_key_fit = raw_fit.is_some_and(is_key_fit)
                || node
                    .fact("b")
                    .or_else(|| node.fact("width"))
                    .and_then(Value::number)
                    .and_then(|q| clean_fit(q.fit.as_deref()))
                    .is_some();
            if !(std_key || std_slot || has_key_fit) {
                continue;
            }
            let kind = if leaf.cut || std_slot {
                SlotKind::Groove
            } else {
                SlotKind::Key
            };
            let fit = if std_key || std_slot {
                raw_fit
            } else {
                raw_fit.filter(|f| is_key_fit(f))
            };
            if kind == SlotKind::Key && !std_key && fit.is_none() {
                continue;
            }
            let (low, high) = outline.bounds();
            let dx = *length;
            let dy = high.0 - low.0;
            let dz = high.1 - low.1;
            let Some((across, width)) = pick_width_axis(dx, dy, dz, &leaf.pose, target_w) else {
                continue;
            };
            let local_mid = V3::new(
                dx * 0.5,
                f64::midpoint(low.0, high.0),
                f64::midpoint(low.1, high.1),
            );
            let path = if std_slot || std_key {
                parent.map_or(node.path.as_str(), |p| {
                    if is_slot_part(&p.of) || is_key_part(&p.of) {
                        p.path.as_str()
                    } else {
                        node.path.as_str()
                    }
                })
            } else {
                node.path.as_str()
            };
            out.push(Slot {
                body,
                kind,
                mid: leaf.pose.apply(local_mid),
                across,
                width,
                bounds: leaf.bounds,
                fit,
                path,
            });
        }
    }
    out
}

fn aligned(slot: &Slot<'_>, key: &Slot<'_>) -> bool {
    if slot.body == key.body {
        return false;
    }
    if slot.across.cross(key.across).size() >= PARALLEL {
        return false;
    }
    if (slot.width - key.width).abs() >= NEAR {
        return false;
    }
    if !slot.bounds.meets(&key.bounds, SIDE) {
        return false;
    }
    let delta = key.mid - slot.mid;
    delta.dot(slot.across).abs() < NEAR
}

fn make_mate(slot: &Slot<'_>, fit: &str, other: Option<&str>, written: &Written) -> SlotMate {
    let number = written.number(&Quantity::length(slot.width));
    let half = slot.across * (slot.width * 0.5);
    SlotMate {
        a: slot.mid - half,
        b: slot.mid + half,
        around: slot.bounds,
        width: slot.width,
        label: format!("{number} {fit}"),
        path: slot.path.to_owned(),
        other: other.map(str::to_owned),
    }
}

pub(super) fn mates(root: &Node, bodies: &[Body], written: &Written) -> Vec<SlotMate> {
    let all = slots(root, bodies);
    let mut keys: Vec<(f64, usize)> = all
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.kind == SlotKind::Key)
        .map(|(idx, slot)| (slot.width, idx))
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut used_slots = vec![false; all.len()];
    let mut paired_keys = vec![false; all.len()];
    let mut out = Vec::new();
    for (idx, slot) in all.iter().enumerate() {
        if slot.kind != SlotKind::Groove {
            continue;
        }
        let lo = slot.width - NEAR;
        let hi = slot.width + NEAR;
        let start = keys.partition_point(|&(w, _)| w <= lo);
        let mut best_key: Option<usize> = None;
        for &(w, key_idx) in keys.iter().skip(start) {
            if w >= hi {
                break;
            }
            if key_idx == idx || best_key.is_some_and(|cur| key_idx >= cur) {
                continue;
            }
            if let Some(key) = all.get(key_idx)
                && aligned(slot, key)
            {
                best_key = Some(key_idx);
            }
        }
        if let Some(key_idx) = best_key
            && let Some(key) = all.get(key_idx)
        {
            let pin_fit = key.fit.or(Some(DEFAULT_KEY_FIT));
            if let Some(combined) = pair::fit(slot.fit, pin_fit) {
                let text = match combined {
                    (hole, Some(pin)) => format!("{hole}/{pin}"),
                    (single, None) => single.to_owned(),
                };
                if let Some(flag) = used_slots.get_mut(idx) {
                    *flag = true;
                }
                if let Some(flag) = paired_keys.get_mut(key_idx) {
                    *flag = true;
                }
                out.push(make_mate(slot, &text, Some(key.path), written));
            }
        }
    }
    for (idx, slot) in all.iter().enumerate() {
        if used_slots.get(idx) == Some(&true) || paired_keys.get(idx) == Some(&true) {
            continue;
        }
        let Some(fit) = slot.fit else {
            continue;
        };
        if let Some(combined) = match slot.kind {
            SlotKind::Groove => pair::fit(Some(fit), None),
            SlotKind::Key => pair::fit(None, Some(fit)),
        } {
            let text = match combined {
                (hole, Some(pin)) => format!("{hole}/{pin}"),
                (single, None) => single.to_owned(),
            };
            out.push(make_mate(slot, &text, None, written));
        }
    }
    out
}
