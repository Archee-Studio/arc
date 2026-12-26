use arc_design::{Node, Quantity, Value};
use arc_solid::{Body, Box3, Pose, V3};

use super::limit;
use super::plate::Plate;
use super::say::Written;
use super::trace;
use crate::thread::Thread;

mod bent;
mod bevel;
mod corner;
mod loose;
mod pack;
mod pitch;
mod real;
mod recess;
mod screw;

pub(crate) use bent::tight;
pub(crate) use pack::measure;
pub(crate) use pitch::{reach, round_the_axis};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Role {
    #[default]
    Own,
    Place,
    Ring,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Base {
    pub(crate) role: Role,
    pub(crate) seen: [u8; 6],
    pub(crate) centres: (bool, bool),
    pub(crate) stated: bool,
    pub(crate) side: Option<crate::steer::Side>,
}

pub(crate) const FACES: [V3; 6] = [
    V3::new(1.0, 0.0, 0.0),
    V3::new(-1.0, 0.0, 0.0),
    V3::new(0.0, 1.0, 0.0),
    V3::new(0.0, -1.0, 0.0),
    V3::new(0.0, 0.0, 1.0),
    V3::new(0.0, 0.0, -1.0),
];

impl Base {
    pub(crate) fn faces(&self, toward: V3) -> u8 {
        let mut pairs = FACES.iter().zip(self.seen);
        let found = pairs.find(|(way, _)| way.dot(toward) > 0.999);
        found.map_or(0, |(_, seen)| seen)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Size {
    Span {
        a: V3,
        b: V3,
        around: Box3,
        label: String,
        value: f64,
        cut: bool,
        base: Base,
    },
    Round {
        from: V3,
        to: V3,
        r: f64,
        label: String,
        value: f64,
        hole: bool,
        at: Option<f64>,
        twins: Vec<V3>,
        path: String,
        own: bool,
    },
    Angle {
        center: V3,
        arms: (V3, V3),
        starts: (f64, f64),
        label: String,
    },
    Note {
        at: V3,
        twins: Vec<V3>,
        normal: V3,
        label: String,
    },
}

pub(super) const CLOSE: f64 = 1e-3;

pub(super) struct Call {
    pub(super) kind: String,
    pub(super) text: Option<String>,
    pub(super) value: f64,
    pub(super) count: usize,
    pub(super) at: V3,
    pub(super) normal: V3,
    pub(super) twins: Vec<V3>,
}

fn near(call: &Call, r: f64) -> bool {
    call.kind == "fillet" && (call.value - r).abs() < CLOSE
}

#[derive(Default)]
struct Tape<'d> {
    plate: Option<&'d Plate>,
    body: Option<&'d Body>,
    threads: &'d [Thread],
    limits: bool,
    thru: bool,
    short: bool,
    wrong: Vec<String>,
    only: Option<Vec<&'d str>>,
    local: Option<Vec<&'d str>>,
    parent_bore_fit: Option<(Option<f64>, &'d str)>,
    parent_outer_fit: Option<(Option<f64>, &'d str)>,
    recess: Vec<recess::Recess>,
    drafts: Vec<(String, V3, f64, usize)>,
    sizes: Vec<Size>,
    notes: Vec<Call>,
    loose: Vec<loose::Loose>,
    written: Written,
}

pub(super) fn plain(quantity: &Quantity) -> String {
    let bare = Quantity {
        unit: Some("mm".to_owned()),
        fit: None,
        ..quantity.clone()
    };
    let (number, _) = bare.shown();
    match &quantity.fit {
        Some(fit) => format!("{number} {fit}"),
        None => number,
    }
}

pub(super) fn times(count: usize) -> String {
    if count > 1 {
        format!("{count}x ")
    } else {
        String::new()
    }
}

pub(super) struct Seat<'d> {
    pub(super) node: &'d Node,
    pub(super) pose: Pose,
    pub(super) around: Box3,
    pub(super) twins: &'d [Pose],
}

impl Seat<'_> {
    pub(super) const fn copies(&self) -> usize {
        self.twins.len() + 1
    }

    pub(super) fn number(&self, name: &str) -> Option<&Quantity> {
        self.node.fact(name).and_then(Value::number)
    }
}

fn iso_fit_text(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    (!trimmed.is_empty()
        && trimmed
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic()))
    .then_some(trimmed)
}

fn matching_fact_d(node: &Node, keys: &[&str], value: f64) -> Option<f64> {
    keys.iter().find_map(|key| {
        node.fact(key)
            .and_then(Value::number)
            .map(|q| q.base)
            .filter(|d| (d - value).abs() < CLOSE)
    })
}

impl Tape<'_> {
    fn own_fit<'a>(&'a self, node: &'a Node, name: &str, quantity: &Quantity) -> Option<&'a str> {
        let raw = if name == "bore" {
            let direct = node
                .fact("bore")
                .and_then(Value::number)
                .filter(|q| (q.base - quantity.base).abs() < CLOSE)
                .and_then(|q| q.fit.as_deref());
            let named = node.fact("bore_fit").and_then(Value::text);
            let inherited = self.parent_bore_fit.and_then(|(parent_d, fit)| {
                parent_d
                    .is_none_or(|d| (d - quantity.base).abs() < CLOSE)
                    .then_some(fit)
            });
            direct.or(named).or(inherited)
        } else if matches!(name, "d" | "outline") {
            let direct = node
                .fact("d")
                .and_then(Value::number)
                .filter(|q| (q.base - quantity.base).abs() < CLOSE)
                .and_then(|q| q.fit.as_deref());
            let matches_d = name == "d"
                || matching_fact_d(node, &["d", "outer", "od"], quantity.base).is_some();
            let named = if matches_d {
                ["d_fit", "pin_fit", "outer_fit", "fit"]
                    .into_iter()
                    .find_map(|key| node.fact(key).and_then(Value::text))
            } else {
                None
            };
            let inherited = self.parent_outer_fit.and_then(|(parent_d, fit)| {
                parent_d
                    .is_some_and(|d| (d - quantity.base).abs() < CLOSE)
                    .then_some(fit)
            });
            direct.or(named).or(inherited)
        } else {
            None
        };
        raw.and_then(iso_fit_text)
    }

    fn label_with_fit(&mut self, node: &Node, name: &str, quantity: &Quantity) -> (String, bool) {
        let asked = node.hint("cad", "limits").and_then(Value::flag);
        let given = node.hint("cad", "tolerances");
        let given = given.and_then(|record| record.field(name));
        let class = given.and_then(Value::text);
        if let Some(value) = given.filter(|_| class.is_none()) {
            let Some(text) = limit::bound(value) else {
                self.wrong.push(format!(
                    "`{}.cad.tolerances.{name}` must be 0.1 mm or [0.2 mm, -0.1 mm]",
                    node.path
                ));
                return (self.written.number(quantity), false);
            };
            return (format!("{}{text}", self.written.number(quantity)), true);
        }
        let own_fit = self.own_fit(node, name, quantity).map(str::to_owned);
        let quantity = &Quantity {
            fit: class
                .map(str::to_owned)
                .or_else(|| quantity.fit.clone())
                .or(own_fit),
            ..quantity.clone()
        };
        let has_fit = quantity.fit.is_some();
        let fit = quantity.fit.as_ref();
        let Some(fit) = fit.filter(|_| asked.unwrap_or(self.limits)) else {
            return (self.written.number(quantity), has_fit);
        };
        match crate::limit::spelled(quantity.base, (fit, node.cut || name == "bore")) {
            Ok(text) => {
                let bare = Quantity {
                    fit: None,
                    ..quantity.clone()
                };
                (format!("{} {text}", self.written.number(&bare)), true)
            }
            Err(message) => {
                self.wrong.push(message);
                (self.written.number(quantity), has_fit)
            }
        }
    }

    pub(super) fn label(&mut self, node: &Node, name: &str, quantity: &Quantity) -> String {
        self.label_with_fit(node, name, quantity).0
    }

    pub(super) fn wants(&self, name: &str) -> bool {
        [&self.only, &self.local]
            .into_iter()
            .flatten()
            .all(|only| only.contains(&name))
    }

    pub(super) fn span(&mut self, seat: &Seat<'_>, name: &str, ends: (V3, V3), label: String) {
        let (a, b) = ends;
        let value = (b - a).size();
        if self.wants(name) && value > 1e-6 {
            self.sizes.push(Size::Span {
                a: seat.pose.apply(a),
                b: seat.pose.apply(b),
                around: seat.around,
                label,
                value,
                cut: seat.node.cut,
                base: Base::default(),
            });
        }
    }

    pub(super) fn round(
        &mut self,
        seat: &Seat<'_>,
        name: &str,
        ends: (f64, f64),
        quantity: &Quantity,
    ) {
        let own = match name {
            "bore" if seat.number("bore").is_none() => "outline",
            _ => name,
        };
        if !self.wants(own) || quantity.base < 1e-6 {
            return;
        }
        let hole = seat.node.cut || name == "bore";
        let (number, own_fit) = self.label_with_fit(seat.node, name, quantity);
        let from = seat.pose.apply(V3::X * ends.0);
        let to = seat.pose.apply(V3::X * ends.1);
        let suffix = if hole && self.thru && pack::spans_host(self.body, from, to) {
            " THRU"
        } else {
            ""
        };
        self.sizes.push(Size::Round {
            from,
            to,
            r: quantity.base / 2.0,
            label: format!("{}\u{2300}{number}{suffix}", times(seat.copies())),
            value: quantity.base,
            hole,
            at: seat
                .node
                .hint("cad", "at")
                .and_then(Value::number)
                .map(|at| at.base),
            twins: seat
                .twins
                .iter()
                .map(|pose| pose.apply(V3::X * ends.0))
                .collect(),
            path: seat.node.path.clone(),
            own: own_fit,
        });
    }

    pub(super) fn note(&mut self, seat: &Seat<'_>, kind: &str, value: f64, at: V3, normal: V3) {
        self.told(seat, (kind, None), value, at, normal);
    }

    pub(super) fn told(
        &mut self,
        seat: &Seat<'_>,
        (kind, text): (&str, Option<String>),
        value: f64,
        at: V3,
        normal: V3,
    ) {
        let value = if self.plate.is_some() {
            trace::round(value)
        } else {
            value
        };
        if value < 1e-6 || !self.wants(kind) {
            return;
        }
        let found = self.notes.iter_mut().find(|note| {
            note.kind == kind && note.text == text && (note.value - value).abs() < CLOSE
        });
        if let Some(note) = found {
            note.count += seat.copies();
            return;
        }
        let (at, normal) = (seat.pose.apply(at), seat.pose.turn(normal));
        self.notes.push(Call {
            kind: kind.to_owned(),
            text,
            value,
            count: seat.copies(),
            at,
            normal,
            twins: Vec::new(),
        });
    }
}
