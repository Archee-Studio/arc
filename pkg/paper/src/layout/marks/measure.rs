mod bent;
mod bevel;
mod corner;
mod loose;
mod pack;
mod pitch;
mod recess;
mod screw;

use arc_machine::{Node, Quantity, Value};
use arc_kernel::solid::{Body, Box3, Pose, V3};

use crate::layout::marks::limit;
use crate::layout::marks::plate::Plate;
use crate::layout::marks::say::Written;
use crate::layout::marks::trace;
pub(crate) use crate::project::part::thread::Thread;

pub(crate) use crate::layout::marks::measure::bent::tight;
pub(crate) use crate::layout::marks::measure::pack::measure;
pub(crate) use crate::layout::marks::measure::pitch::{reach, round_the_axis};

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
    pub(crate) lying: bool,
    pub(crate) side: Option<crate::layout::rules::steer::Side>,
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
        kind: (usize, bool),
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

pub(crate) const CLOSE: f64 = 1e-3;

pub(crate) struct Call {
    pub(crate) kind: String,
    pub(crate) text: Option<String>,
    pub(crate) value: f64,
    pub(crate) count: usize,
    pub(crate) at: V3,
    pub(crate) normal: V3,
    pub(crate) twins: Vec<V3>,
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
    recess: Vec<recess::Recess>,
    drafts: Vec<(String, V3, f64, usize)>,
    sizes: Vec<Size>,
    notes: Vec<Call>,
    loose: Vec<loose::Loose>,
    written: Written,
}

pub(crate) fn plain(quantity: &Quantity) -> String {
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

pub(crate) fn times(count: usize) -> String {
    if count > 1 {
        format!("{count}x ")
    } else {
        String::new()
    }
}

pub(crate) struct Seat<'d> {
    pub(crate) node: &'d Node,
    pub(crate) pose: Pose,
    pub(crate) around: Box3,
    pub(crate) twins: &'d [Pose],
}

impl Seat<'_> {
    pub(crate) const fn copies(&self) -> usize {
        self.twins.len() + 1
    }

    pub(crate) fn number(&self, name: &str) -> Option<&Quantity> {
        self.node.fact(name).and_then(Value::number)
    }
}

impl Tape<'_> {
    pub(crate) fn label(&mut self, node: &Node, name: &str, quantity: &Quantity) -> String {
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
                return self.written.number(quantity);
            };
            return format!("{}{text}", self.written.number(quantity));
        }
        let quantity = &Quantity {
            fit: class.map(str::to_owned).or_else(|| quantity.fit.clone()),
            ..quantity.clone()
        };
        let fit = quantity.fit.as_ref();
        let Some(fit) = fit.filter(|_| asked.unwrap_or(self.limits)) else {
            return self.written.number(quantity);
        };
        match crate::layout::rules::limit::spelled(quantity.base, (fit, node.cut || name == "bore")) {
            Ok(text) => {
                let bare = Quantity {
                    fit: None,
                    ..quantity.clone()
                };
                format!("{} {text}", self.written.number(&bare))
            }
            Err(message) => {
                self.wrong.push(message);
                self.written.number(quantity)
            }
        }
    }

    pub(crate) fn wants(&self, name: &str) -> bool {
        [&self.only, &self.local]
            .into_iter()
            .flatten()
            .all(|only| only.contains(&name))
    }

    pub(crate) fn span(&mut self, seat: &Seat<'_>, name: &str, ends: (V3, V3), label: String) {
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

    pub(crate) fn round(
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
        let number = self.label(seat.node, name, quantity);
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
            own: quantity.fit.is_some(),
            kind: (0, false),
        });
    }

    pub(crate) fn note(&mut self, seat: &Seat<'_>, kind: &str, value: f64, at: V3, normal: V3) {
        self.told(seat, (kind, None), value, at, normal);
    }

    pub(crate) fn told(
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
