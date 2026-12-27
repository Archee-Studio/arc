use arc_design::{Node, Quantity, Value};
use arc_solid::{Body, Edge, Pose, Shape, V3};

use super::bent::tight;
use super::pitch::{reach, round_the_axis};
use super::{Base, CLOSE, Call, Role, Seat, Size, Tape, bevel, loose, near, recess, times};
use crate::marks::plate::{self, Plate};
use crate::marks::say::Written;
use crate::marks::{apart, edge, steps, trace};
use crate::thread::Thread;

pub(super) fn spans_host(body: Option<&Body>, from: V3, to: V3) -> bool {
    let Some(body) = body else {
        return false;
    };
    let delta = to - from;
    let span = delta.size();
    if span < CLOSE {
        return false;
    }
    let axis = delta * (1.0 / span);
    let side = axis.normal();
    let other = axis.cross(side);
    let mid = from.mix(to, 0.5);
    let (mu, mv) = (mid.dot(side), mid.dot(other));
    let mut host: Option<(f64, f64)> = None;
    for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
        let (mut low_u, mut high_u) = (f64::MAX, f64::MIN);
        let (mut low_v, mut high_v) = (f64::MAX, f64::MIN);
        let (mut low_a, mut high_a) = (f64::MAX, f64::MIN);
        for corner in leaf.bounds.corners() {
            let (u, v, a) = (corner.dot(side), corner.dot(other), corner.dot(axis));
            low_u = low_u.min(u);
            high_u = high_u.max(u);
            low_v = low_v.min(v);
            high_v = high_v.max(v);
            low_a = low_a.min(a);
            high_a = high_a.max(a);
        }
        if mu >= low_u - CLOSE
            && mu <= high_u + CLOSE
            && mv >= low_v - CLOSE
            && mv <= high_v + CLOSE
        {
            host = Some(host.map_or((low_a, high_a), |(a, b)| (a.min(low_a), b.max(high_a))));
        }
    }
    let Some((host_low, host_high)) = host else {
        return false;
    };
    if host_high - host_low < CLOSE {
        return false;
    }
    let (c0, c1) = (from.dot(axis), to.dot(axis));
    c0.min(c1) <= host_low + CLOSE && c0.max(c1) >= host_high - CLOSE
}

impl<'d> Tape<'d> {
    fn bar(&mut self, seat: &Seat<'_>) {
        let size = |name: &str| seat.number(name).map_or(0.0, |q| q.base);
        let length = size("length");
        for name in ["d", "bore"] {
            if let Some(quantity) = seat.number(name)
                && self.bored(seat, quantity, length)
            {
                self.round(seat, name, (0.0, length), quantity);
            }
        }
        if let Some(quantity) = seat.number("d_end") {
            self.round(seat, "d_end", (length * 0.5, length * 1.5), quantity);
        }
        if let Some(quantity) = seat.number("length") {
            let ends = (V3::default(), V3::X * length);
            let label = self.label(seat.node, "length", quantity);
            self.span(seat, "length", ends, label);
        }
        self.ends(seat, length, (0.0, size("d") / 2.0));
    }

    fn draft_angles(&mut self, seat: &Seat<'_>, corners: &[(f64, f64)]) {
        for (deg, a, b) in steps::drafts(corners) {
            let len = (b.0 - a.0).hypot(b.1 - a.1);
            if len <= 1e-6 {
                continue;
            }
            let sx = if b.0 >= a.0 { 1.0 } else { -1.0 };
            let center = seat.pose.apply(V3::new(a.0, 0.0, a.1));
            let arms = (
                seat.pose.apply(V3::new(a.0 + sx, 0.0, a.1)),
                seat.pose.apply(V3::new(
                    a.0 + (b.0 - a.0) / len,
                    0.0,
                    a.1 + (b.1 - a.1) / len,
                )),
            );
            let label = self.written.angle(deg);
            let normal = (arms.1 - center).cross(arms.0 - center).unit();
            let angle = Size::Angle {
                center,
                arms,
                starts: (0.0, 0.0),
                label: label.clone(),
            };
            if let Some((_, _, best_len, idx)) = self
                .drafts
                .iter_mut()
                .find(|(known, axis, _, _)| *known == label && axis.dot(normal).abs() > 0.999)
            {
                if len > *best_len + CLOSE
                    && let Some(slot) = self.sizes.get_mut(*idx)
                {
                    *slot = angle;
                    *best_len = len;
                }
                continue;
            }
            self.drafts.push((label, normal, len, self.sizes.len()));
            self.sizes.push(angle);
        }
    }

    fn outline(&mut self, seat: &Seat<'_>, shape: &Shape) {
        let (low, high) = shape.outline().bounds();
        let corners: Vec<(f64, f64)> = match seat.node.fact("outline") {
            Some(Value::List(items)) => items.iter().filter_map(bevel::spot).collect(),
            _ => Vec::new(),
        };
        let most = if seat.node.fact("view").is_some() {
            8
        } else {
            4
        };
        let distinct = |pick: &dyn Fn(&(f64, f64)) -> f64, low: f64| {
            let mut found: Vec<f64> = corners.iter().map(pick).map(|v| v - low).collect();
            found.sort_by(f64::total_cmp);
            found.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            edge::halved(&mut found);
            found.retain(|v| *v > 1e-6);
            if found.len() > most {
                found = found.split_off(found.len() - 1);
            }
            found
        };
        let flat = seat.node.of == "extrude" && !plate::listed(seat.node);
        self.clipped(seat, shape);
        match shape {
            Shape::Extrude { length, .. } => {
                let [ys, zs] = if let Some(plate) = self.plate {
                    if plate.skips(&seat.node.path) {
                        [Vec::new(), Vec::new()]
                    } else {
                        edge::corners(&corners)
                    }
                } else {
                    self.slanted(seat, *length, (low, &corners), |pick, low| {
                        distinct(pick, low)
                    })
                };
                for (list, way, name) in [(ys, V3::Y, "width"), (zs, V3::Z, "height")] {
                    for &at in list.iter().filter(|_| !flat) {
                        let from = edge::inner(&list, at);
                        let a = V3::new(0.0, low.0, low.1) + way * from;
                        let label = self.label(seat.node, name, &Quantity::length(at - from));
                        self.span(seat, "outline", (a, a + way * (at - from)), label);
                    }
                }
                let ends = (V3::default(), V3::X * *length);
                let label = self.label(seat.node, "length", &Quantity::length(*length));
                self.span(seat, "length", ends, label);
                let tops = shape.outline().edges().map(|edge| edge.at(0.5));
                if let Some(top) = tops.max_by(|a, b| a.1.total_cmp(&b.1)) {
                    self.ends(seat, *length, top);
                }
            }
            Shape::Turn { .. } => {
                for (from, to) in steps::lengths(&corners) {
                    let ends = (V3::X * from, V3::X * to);
                    self.span(seat, "outline", ends, self.written.length(to - from));
                }
                for (ends, r, inner) in steps::rounds(&corners, shape.outline()) {
                    if !self.turned(seat, &corners, (ends, r)) {
                        continue;
                    }
                    let d = Quantity::length(2.0 * r);
                    self.round(seat, if inner { "bore" } else { "outline" }, ends, &d);
                }
                for (value, at) in steps::bevels(&corners) {
                    let at = V3::new(at.0, 0.0, at.1);
                    self.even(seat, value, at);
                }
                if self.wants("angle") || self.wants("draft") {
                    self.draft_angles(seat, &corners);
                }
            }
        }
        if let (true, Shape::Extrude { length, .. }) = (flat, shape) {
            let slot = trace::end(shape.outline()).filter(|_| seat.node.cut);
            let spot = |edge: &Edge| {
                let at = |t: f64| V3::new(*length, edge.at(t).0, edge.at(t).1);
                self.left(&seat.pose, &at).map(|at| (at.y, at.z))
            };
            for (r, tips) in edge::arcs(shape, &spot) {
                if slot.is_some_and(|half| (half - r).abs() > 0.02) {
                    continue;
                }
                for (u, v) in tips {
                    let at = V3::new(*length, u, v);
                    self.note(seat, "fillet", r, at, V3::X);
                    if let Some(note) = self.notes.iter_mut().find(|note| near(note, r)) {
                        note.twins.push(seat.pose.apply(at));
                    }
                }
            }
            return;
        }
        for edge in shape.outline().edges() {
            let Some(round) = edge.round() else { continue };
            let full = 2.0 * round.radius;
            if [high.0 - low.0, high.1 - low.1]
                .iter()
                .any(|size| (size - full).abs() < 1e-6)
            {
                continue;
            }
            let spot = |t: f64| {
                let (u, v) = edge.at(t);
                match shape {
                    Shape::Extrude { length, .. } => V3::new(*length, u, v),
                    Shape::Turn { .. } => V3::new(u, 0.0, v),
                }
            };
            let normal = match shape {
                Shape::Extrude { .. } => V3::X,
                Shape::Turn { .. } => V3::Y,
            };
            let Some(at) = self.left(&seat.pose, &spot) else {
                continue;
            };
            self.note(seat, "fillet", round.radius, at, normal);
        }
    }

    fn solid(&mut self, seat: &Seat<'_>) {
        if self.threaded(seat) {
            return;
        }
        self.leaning(seat);
        match seat.node.of.as_str() {
            "cylinder" | "tube" | "cone" => self.bar(seat),
            "block" => {
                let half = |name: &str| seat.number(name).map_or(0.0, |q| q.base / 2.0);
                let (length, y, z) = (2.0 * half("length"), half("width"), half("height"));
                let low = V3::new(0.0, -y, -z);
                for (name, end) in [
                    ("length", V3::X * length),
                    ("width", V3::Y * (2.0 * y)),
                    ("height", V3::Z * (2.0 * z)),
                ] {
                    if let Some(quantity) = seat.number(name) {
                        let label = self.label(seat.node, name, quantity);
                        self.span(seat, name, (low, low + end), label);
                    }
                }
                self.ends(seat, length, (0.0, z));
                self.edges(seat);
                if seat.node.fact("corners").is_some() {
                    self.cornered(seat);
                } else if let Some(round) = seat.number("round") {
                    let side = round.base.mul_add(-0.29, y);
                    let at = V3::new(length, side, round.base.mul_add(-0.29, z));
                    self.note(seat, "round", round.base, at, V3::X);
                }
            }
            "sweep" => self.pipe(seat),
            _ => {
                if let Some(piece) = seat.node.pieces.first() {
                    self.outline(seat, &piece.shape);
                }
            }
        }
    }

    fn walk(&mut self, node: &'d Node, poses: &[Pose]) {
        let Some((pose, twins)) = poses.split_first() else {
            return;
        };
        self.relieved(node, pose, poses.len());
        if node.hint("cad", "dims").and_then(Value::flag) == Some(false) {
            return;
        }
        self.local = match node.hint("cad", "dims") {
            Some(Value::List(items)) if node.solid => {
                Some(items.iter().filter_map(Value::text).collect())
            }
            _ => None,
        };
        if node.solid {
            let around = node
                .pieces
                .iter()
                .map(|piece| tight(&piece.shape).moved(&pose.then(&piece.pose)))
                .reduce(|a, b| a.joined(&b));
            if let Some(around) = around {
                self.solid(&Seat {
                    node,
                    pose: *pose,
                    around,
                    twins,
                });
            }
        }
        self.local = None;
        let saved_bore_fit = self.parent_bore_fit;
        let saved_outer_fit = self.parent_outer_fit;
        let bore = node.fact("bore").and_then(Value::number);
        let own_bore_fit = bore
            .and_then(|q| q.fit.as_deref())
            .or_else(|| node.fact("bore_fit").and_then(Value::text));
        if let Some(fit) = own_bore_fit {
            self.parent_bore_fit = Some((bore.map(|q| q.base), fit));
        }
        let outer = ["d", "outer", "od"]
            .into_iter()
            .find_map(|key| node.fact(key).and_then(Value::number));
        let own_outer_fit = outer.and_then(|q| q.fit.as_deref()).or_else(|| {
            ["d_fit", "pin_fit", "outer_fit", "fit"]
                .into_iter()
                .find_map(|key| node.fact(key).and_then(Value::text))
        });
        if let (Some(d), Some(fit)) = (outer.map(|q| q.base), own_outer_fit) {
            self.parent_outer_fit = Some((Some(d), fit));
        }
        for child in &node.nodes {
            let placed: Vec<Pose> = poses
                .iter()
                .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
                .collect();
            let around = placed.first().and_then(|first| reach(child, first));
            for shift in &child.shifts {
                if self.plate.is_some() && shift.name != "lift" {
                    continue;
                }
                if shift.name == crate::dead::RING {
                    if self.wants("across") {
                        self.ring(child, shift, pose);
                    }
                    continue;
                }
                if placed.len() == 1
                    && self.wants(shift.name)
                    && let Some(found) = around.and_then(|area| loose::read(child, shift, area))
                {
                    self.loose.push(found.moved(pose, self.sizes.len()));
                    continue;
                }
                if let (Some(around), true) = (around, self.wants(shift.name)) {
                    let ring = shift.name == "across" && round_the_axis(child, shift);
                    let (wide, sign) = if ring { (2.0, "\u{2300}") } else { (1.0, "") };
                    let value = shift.size.base.abs() * wide;
                    let start = shift.to - (shift.to - shift.from) * wide;
                    let size = Quantity {
                        base: value,
                        ..shift.size.clone()
                    };
                    let label = self.label(child, shift.name, &size);
                    let along = shift.name == "at" && !has_bound(&label);
                    let (from, to) = (pose.apply(start), pose.apply(shift.to));
                    if along
                        && (loose::starts_through(child, shift)
                            || recess::covers(&self.recess, from, to))
                    {
                        continue;
                    }
                    self.sizes.push(Size::Span {
                        a: pose.apply(start),
                        b: pose.apply(shift.to),
                        around,
                        label: format!("{sign}{label}"),
                        value,
                        cut: false,
                        base: Base {
                            role: if ring { Role::Ring } else { Role::Place },
                            centres: (shift.name == "pitch", child.cut),
                            stated: shift.stated,
                            ..Base::default()
                        },
                    });
                }
            }
            if let Some(around) = around {
                self.cast(child, pose, around);
            } else if matches!(child.of.as_str(), "fillet" | "chamfer") {
                self.blended(child, pose);
            }
            self.walk(child, &placed);
            let end = self.sizes.len();
            for one in self.loose.iter_mut().filter(|one| one.open) {
                one.close(end);
            }
        }
        self.parent_bore_fit = saved_bore_fit;
        self.parent_outer_fit = saved_outer_fit;
    }
}

pub(crate) fn measure(
    root: &Node,
    only: Option<Vec<&str>>,
    plate: Option<&Plate>,
    threads: &[Thread],
    body: Option<&Body>,
) -> (Vec<Size>, Vec<String>) {
    let mut tape = Tape {
        plate,
        body,
        threads,
        recess: recess::collect(root, &only),
        only,
        written: Written::new(root),
        short: bevel::short(root),
        limits: root.hint("cad", "limits").and_then(Value::flag) == Some(true),
        thru: root.hint("cad", "thru").and_then(Value::flag) == Some(true),
        ..Tape::default()
    };
    tape.walk(root, &[Pose::default()]);
    tape.scatter();
    for call in std::mem::take(&mut tape.notes) {
        let Call {
            text,
            value,
            count,
            at,
            normal,
            twins,
            ..
        } = call;
        let number = tape.written.length(value);
        let text = text.unwrap_or_else(|| format!("R{number}"));
        let label = format!("{}{text}", times(count));
        tape.sizes.push(Size::Note {
            at,
            twins,
            normal,
            label,
        });
    }
    if tape.wants("at") {
        tape.sizes = edge::gathered(std::mem::take(&mut tape.sizes));
    }
    dedup_spans(&mut tape.sizes);
    (tape.sizes, tape.wrong)
}

fn has_bound(label: &str) -> bool {
    label.contains('±') || label.contains(crate::paper::STACK)
}

fn same_axial_span((pa, pb): (V3, V3), (a, b): (V3, V3)) -> bool {
    let pvec = pb - pa;
    let vec = b - a;
    let plen = pvec.size();
    let len = vec.size();
    if plen < CLOSE || (plen - len).abs() >= CLOSE {
        return false;
    }
    let dir = pvec * (1.0 / plen);
    let unit = vec * (1.0 / len);
    if dir.cross(unit).size() >= 1e-3 {
        return false;
    }
    let lo = pa.dot(dir).min(pb.dot(dir));
    let hi = pa.dot(dir).max(pb.dot(dir));
    let slo = a.dot(dir).min(b.dot(dir));
    let shi = a.dot(dir).max(b.dot(dir));
    (lo - slo).abs() < CLOSE && (hi - shi).abs() < CLOSE
}

fn dedup_spans(sizes: &mut Vec<Size>) {
    let mut keep: Vec<Size> = Vec::with_capacity(sizes.len());
    for size in sizes.drain(..) {
        if let Size::Span {
            a,
            b,
            value,
            ref label,
            base,
            ..
        } = size
            && base.role != Role::Ring
            && let Some(prev) = keep.iter_mut().find(|existing| {
                if let Size::Span {
                    a: pa,
                    b: pb,
                    value: pv,
                    label: plabel,
                    base: pbase,
                    ..
                } = existing
                {
                    pbase.role != Role::Ring
                        && (pbase.role == base.role || has_bound(plabel) != has_bound(label))
                        && (*pv - value).abs() < CLOSE
                        && !apart(existing, &size)
                        && same_axial_span((*pa, *pb), (a, b))
                } else {
                    false
                }
            })
        {
            if let Size::Span {
                label: prev_label,
                base: prev_base,
                ..
            } = prev
            {
                let mut merged = *prev_base;
                for (dst, src) in merged.seen.iter_mut().zip(base.seen) {
                    *dst = (*dst).max(src);
                }
                merged.stated |= base.stated;
                if has_bound(label) && !has_bound(prev_label) {
                    *prev = size;
                }
                if let Size::Span { base: dst, .. } = prev {
                    *dst = merged;
                }
            }
            continue;
        }
        keep.push(size);
    }
    *sizes = keep;
}

#[cfg(test)]
#[path = "pack.test.rs"]
mod tests;
