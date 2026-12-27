use std::f64::consts::{FRAC_PI_2, TAU};

use arc_design::{Bevel, Node, Value, bevel};
use arc_solid::{Edge, Pose, Shape, V3};

use super::{CLOSE, Call, Seat, Tape, times};
use crate::marks::Size;
use crate::marks::trace::{round, tidy};

const SAME: f64 = 1e-4;
const QUARTERS: u32 = 4;

fn degrees(angle: f64) -> String {
    let text = format!("{:.2}", angle.to_degrees());
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn gap(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn cuts(outline: Option<&Value>) -> Vec<((f64, f64), Bevel)> {
    let Some(Value::List(items)) = outline else {
        return Vec::new();
    };
    let cut = |item: &Value| {
        let cut = bevel(item.field("chamfer")?)?;
        Some((place(item)?, cut))
    };
    items.iter().filter_map(cut).collect()
}

fn place(item: &Value) -> Option<(f64, f64)> {
    let Value::List(pair) = item.field("at").unwrap_or(item) else {
        return None;
    };
    let mut pair = pair.iter().filter_map(Value::number).map(|q| q.base);
    Some((pair.next()?, pair.next()?))
}

pub(super) fn spot(item: &Value) -> Option<(f64, f64)> {
    let plain = matches!(item, Value::List(_)) || item.field("chamfer").is_some();
    place(item).filter(|_| plain)
}

pub(super) fn short(root: &Node) -> bool {
    let style = root.hint("cad", "style");
    let way = style.and_then(|style| style.field("chamfer"));
    way.and_then(Value::text) == Some("C")
}

impl Tape<'_> {
    pub(super) fn even(&mut self, seat: &Seat<'_>, size: f64, at: V3) {
        let size = Bevel {
            along: size,
            deep: size,
            angle: None,
        };
        self.cut(seat, &size, None, at, V3::Y);
    }

    fn bevelled(&self, cut: &Bevel, mouth: Option<f64>) -> String {
        let even = (cut.along - cut.deep).abs() < SAME;
        let along = self.written.length(cut.along);
        match (cut.angle, mouth) {
            _ if even && self.short => format!("C{along}"),
            _ if even => format!("{along} x 45\u{b0}"),
            (Some(angle), Some(d)) if tidy(2.0f64.mul_add(cut.deep, d)) => {
                let wide = self.written.length(2.0f64.mul_add(cut.deep, d));
                format!("\u{2300}{wide} x {}\u{b0}", degrees(2.0 * angle))
            }
            (Some(angle), _) => format!("{along} x {}\u{b0}", degrees(angle)),
            (None, _) => format!("{along} x {}", self.written.length(cut.deep)),
        }
    }

    pub(super) fn cut(
        &mut self,
        seat: &Seat<'_>,
        cut: &Bevel,
        mouth: Option<f64>,
        at: V3,
        normal: V3,
    ) {
        let text = self.bevelled(cut, mouth);
        let value = if self.plate.is_some() {
            round(cut.along)
        } else {
            cut.along
        };
        let placed = seat.pose.apply(at);
        let same_call = |note: &super::Call| {
            note.kind == "chamfer"
                && note.text.as_deref() == Some(text.as_str())
                && (note.value - value).abs() < CLOSE
        };
        let already = self.notes.iter().any(|note| {
            same_call(note)
                && ((note.at - placed).size() < CLOSE
                    || note
                        .twins
                        .iter()
                        .any(|twin| (*twin - placed).size() < CLOSE))
        });
        if already {
            return;
        }
        let before = self.notes.len();
        self.told(seat, ("chamfer", Some(text.clone())), cut.along, at, normal);
        if self.notes.len() == before
            && let Some(note) = self.notes.iter_mut().find(|note| same_call(note))
        {
            note.twins.push(placed);
        }
    }

    pub(super) fn leaning(&mut self, seat: &Seat<'_>) {
        let Some(angle) = seat.number("draft").map(|q| q.base) else {
            return;
        };
        let Some(Shape::Extrude { outline, length }) =
            seat.node.pieces.first().map(|piece| &piece.shape)
        else {
            return;
        };
        let (low, high) = outline.bounds();
        let up = seat.node.fact("pull").and_then(Value::text) == Some("up");
        let (tall, middle) = (high.1 - low.1, f64::midpoint(low.1, high.1));
        let (at, normal) = if up {
            let deep = 0.5 * tall * angle.tan();
            (V3::new(length - deep, low.0, middle), V3::Y)
        } else {
            let deep = 0.5 * length * angle.tan();
            (V3::new(0.5 * length, high.0 - deep, middle), V3::Z)
        };
        let text = format!("DRAFT {}\u{b0}", degrees(angle));
        self.told(seat, ("draft", Some(text)), angle, at, normal);
    }

    pub(super) fn ends(&mut self, seat: &Seat<'_>, length: f64, (y, z): (f64, f64)) {
        let round = matches!(seat.node.of.as_str(), "cylinder");
        for (name, x) in [("start_chamfer", 0.0), ("end_chamfer", length)] {
            let Some(size) = seat.node.fact(name).and_then(bevel) else {
                continue;
            };
            let inward = if x > 0.0 { -0.5 } else { 0.5 };
            let hole = seat.node.cut && round;
            let out = if hole { 0.5 } else { -0.5 };
            let at = V3::new(size.along.mul_add(inward, x), y, size.deep.mul_add(out, z));
            self.cut(seat, &size, hole.then_some(2.0 * z), at, V3::Y);
        }
        let bore = seat.number("bore").map_or(0.0, |q| q.base);
        for (name, x) in [("start_mouth", 0.0), ("end_mouth", length)] {
            let Some(size) = seat.node.fact(name).and_then(bevel) else {
                continue;
            };
            let inward = if x > 0.0 { -0.5 } else { 0.5 };
            let out = size.deep.mul_add(0.5, bore / 2.0);
            let at = V3::new(size.along.mul_add(inward, x), y, out);
            self.cut(seat, &size, Some(bore), at, V3::Y);
        }
        for (name, x) in [
            ("start_round", 0.0),
            ("end_round", length),
            ("start_fillet", 0.0),
            ("end_fillet", length),
        ] {
            let value = seat.number(name).map_or(0.0, |q| q.base);
            let inward = if x > 0.0 { -1.0 } else { 1.0 };
            let (inward, out) = if name.ends_with("round") {
                (0.29 * inward, -0.29)
            } else {
                (0.5 * inward, 0.29)
            };
            let at = V3::new(value.mul_add(inward, x), y, value.mul_add(out, z));
            if round && value > 0.0 && !self.bent(seat, (x, z), value, name) {
                continue;
            }
            self.note(seat, "fillet", value, at, V3::Y);
        }
    }

    fn bent(&self, seat: &Seat<'_>, (x, r): (f64, f64), size: f64, name: &str) -> bool {
        let back = if x > 0.0 { -1.0 } else { 1.0 };
        let out = if name.ends_with("round") { -1.0 } else { 1.0 };
        (0..QUARTERS).any(|turn| {
            let (sin, cos) = (f64::from(turn) * TAU / f64::from(QUARTERS)).sin_cos();
            let spot = |t: f64| {
                let (lift, step) = (t * FRAC_PI_2).sin_cos();
                let along = (back * size).mul_add(1.0 - lift, x);
                let high = (out * size).mul_add(1.0 - step, r);
                V3::new(along, high * sin, high * cos)
            };
            self.left(&seat.pose, &spot).is_some()
        })
    }

    pub(super) fn edges(&mut self, seat: &Seat<'_>) {
        let Some(size) = seat.node.fact("chamfer").and_then(bevel) else {
            return;
        };
        let Some(piece) = seat.node.pieces.first().filter(|_| size.along > 0.0) else {
            return;
        };
        let Shape::Extrude { outline, length } = &piece.shape else {
            return;
        };
        let leans = |edge: &Edge| {
            let (u, v) = (edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
            edge.round().is_none() && u.abs().min(v.abs()) > SAME
        };
        for edge in outline.edges().filter(leans) {
            let (u, v) = edge.at(0.5);
            let at = piece.pose.apply(V3::new(*length, u, v));
            self.cut(seat, &size, None, at, piece.pose.x);
        }
    }

    pub(super) fn clipped(&mut self, seat: &Seat<'_>, shape: &Shape) {
        for (corner, size) in cuts(seat.node.fact("outline")) {
            let near = |edge: &Edge| {
                let (from, to) = (gap(edge.a, corner), gap(edge.b, corner));
                let beside = from + to > gap(edge.a, edge.b) + SAME * SAME;
                let met = [from, to].iter().any(|own| (own - size.along).abs() < SAME);
                beside && met && from.max(to) < 4.0 * size.along.max(size.deep)
            };
            let Some(edge) = shape.outline().edges().find(near) else {
                continue;
            };
            let (u, v) = edge.at(0.5);
            let (at, normal) = match shape {
                Shape::Extrude { length, .. } => (V3::new(*length, u, v), V3::X),
                Shape::Turn { .. } => (V3::new(u, 0.0, v), V3::Y),
            };
            self.cut(seat, &size, None, at, normal);
        }
    }

    pub(super) fn relieved(&mut self, node: &Node, pose: &Pose, count: usize) {
        let mark = node.fact("mark").and_then(Value::text);
        let toothed = node.fact("at_teeth").is_some();
        let named = toothed || node.fact("at_shoulder").is_some();
        let Some(mark) = mark.filter(|_| named && self.wants("mark")) else {
            return;
        };
        let mut cuts = node.nodes.iter().filter(|cut| cut.solid);
        let cut = if toothed {
            cuts.next_back()
        } else {
            cuts.next()
        };
        let Some(cut) = cut else {
            return;
        };
        let (Some(inner), Some(piece)) = (cut.poses.first(), cut.pieces.first()) else {
            return;
        };
        if let (true, Shape::Extrude { length, .. }) = (toothed, &piece.shape) {
            let teeth = pose.then(inner).then(&piece.pose);
            let round = node.fact("d").and_then(Value::number);
            let high = round.map_or(0.0, |d| d.base / 2.0);
            self.sizes.push(Size::Note {
                at: teeth.apply(V3::X * (length / 2.0)) + pose.z * high,
                twins: Vec::new(),
                normal: V3::default(),
                label: format!("{}{mark}", times(count)),
            });
            return;
        }
        let points = piece.shape.outline().vertices.iter();
        let Some(low) = points.min_by(|a, b| a.y.total_cmp(&b.y)) else {
            return;
        };
        let place = pose.then(inner).then(&piece.pose);
        let at = place.apply(V3::new(low.x, 0.0, low.y));
        let same = |call: &&mut Call| call.kind == "mark" && call.text.as_deref() == Some(mark);
        if let Some(call) = self.notes.iter_mut().find(same) {
            call.count += count;
            call.twins.push(at);
            return;
        }
        self.notes.push(Call {
            kind: "mark".to_owned(),
            text: Some(mark.to_owned()),
            value: 0.0,
            count,
            at,
            normal: place.y,
            twins: Vec::new(),
        });
    }
}

#[cfg(test)]
#[path = "bevel.test.rs"]
mod tests;
