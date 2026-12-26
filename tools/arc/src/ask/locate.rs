mod map;
mod rule;
#[cfg(test)]
#[path = "locate.test.rs"]
mod tests;

use std::collections::BTreeMap;

use arc_design::{Design, Node, Value};
use arc_solid::{Body, V3};

use crate::Cause;
use crate::Problem;
use crate::ask::note::{Note, note};
use crate::body::seat::size;

pub(crate) use rule::findings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Carry {
    Both,
    Start,
    End,
    None,
}

impl Carry {
    fn read(text: &str) -> Self {
        match text {
            "start" => Self::Start,
            "end" => Self::End,
            "none" => Self::None,
            _ => Self::Both,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Mount<'a> {
    pub(crate) body: usize,
    pub(crate) inner: &'a str,
    pub(crate) outer: &'a str,
    pub(crate) carry: Carry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Short<'b> {
    pub(crate) from: &'b str,
    pub(crate) to: &'b str,
    pub(crate) gap: f64,
}

impl Short<'_> {
    fn fix(self) -> String {
        format!(
            "close the {} mm gap between {} and {}, where the stops break off: move one of the two along the axle (its `at`) or make one longer",
            size(self.gap),
            self.from,
            self.to
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Finding<'b> {
    Bare {
        axle: &'b str,
    },
    Never {
        axle: &'b str,
        toward: V3,
        short: Option<Short<'b>>,
    },
    Unnamed {
        axle: &'b str,
        toward: V3,
    },
    Twice {
        axle: &'b str,
        toward: V3,
        by: Vec<&'b str>,
    },
    Creep {
        axle: &'b str,
        mount: &'b str,
        toward: V3,
        short: Option<Short<'b>>,
    },
    Seat {
        hub: &'b str,
        by: &'b str,
        seat: f64,
        long: f64,
    },
}

fn way(toward: V3) -> &'static str {
    let (x, y, z) = (toward.x.abs(), toward.y.abs(), toward.z.abs());
    if x >= y && x >= z {
        if toward.x > 0.0 { "right" } else { "left" }
    } else if y >= z {
        if toward.y > 0.0 { "back" } else { "front" }
    } else if toward.z > 0.0 {
        "top"
    } else {
        "bottom"
    }
}

fn mounts<'d>(design: &'d Design, bodies: &[Body]) -> Vec<Mount<'d>> {
    let nodes: BTreeMap<&str, &Node> = design
        .root
        .walk()
        .map(|node| (node.path.as_str(), node))
        .collect();
    let mut rings: BTreeMap<&str, (Option<&str>, Option<&str>)> = BTreeMap::new();
    for node in design.root.walk() {
        let ring = node.hint("cad", "ring").and_then(Value::text);
        let Some((part, _)) = node.path.rsplit_once('.').filter(|_| ring.is_some()) else {
            continue;
        };
        let slot = rings.entry(part).or_default();
        match ring {
            Some("inner") => slot.0 = Some(node.path.as_str()),
            Some("outer") => slot.1 = Some(node.path.as_str()),
            _ => {}
        }
    }
    let each = bodies.iter().enumerate().filter_map(|(index, body)| {
        let part = body.path.split('#').next()?;
        let (Some(inner), Some(outer)) = rings.get(part).copied()? else {
            return None;
        };
        let carry = nodes
            .get(part)
            .and_then(|node| node.hint("cad", "carries"))
            .and_then(Value::text)
            .map_or(Carry::Both, Carry::read);
        Some(Mount {
            body: index,
            inner,
            outer,
            carry,
        })
    });
    each.collect()
}

fn threads(design: &Design) -> Vec<&str> {
    let cut = design.root.walk().filter(|node| node.solid);
    let threaded = cut.filter(|node| node.hint("cad", "thread").is_some());
    threaded.map(|node| node.path.as_str()).collect()
}

fn problem(design: &Design, at: &str, message: String, fix: String) -> Problem {
    let (file, line) = design.line(at).unwrap_or((design.file.as_str(), 1));
    Problem {
        cause: Cause::Clash,
        file: file.to_owned(),
        line,
        at: at.split('#').next().unwrap_or(at).to_owned(),
        message,
        fix,
    }
}

pub(crate) fn located(design: &Design, bodies: &[Body]) -> (Vec<Problem>, Vec<Note>) {
    let found = mounts(design, bodies);
    if found.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let threads = threads(design);
    let mut faults = Vec::new();
    let mut notes = Vec::new();
    for finding in findings(bodies, &found, &threads) {
        match finding {
            Finding::Bare { axle } => notes.push(note(
                design,
                axle.split('#').next().unwrap_or(axle),
                format!("the mounts of {axle} sit in nothing here, so what holds it along its axis is not checked"),
                "verify the whole machine, with the part the mounts sit in",
            )),
            Finding::Never { axle, toward, short } => faults.push(problem(
                design,
                axle,
                format!(
                    "{axle} is held by nothing toward the {}: no mount passes that push from a stop on the axle, ring to ring, into the housing",
                    way(toward)
                ),
                short.map_or_else(|| format!(
                    "stop the inner ring of one mount on the axle on its {} face (shoulder, spacer, circlip or nut) and its outer ring on its {} face (cover, shoulder or circlip in the bore)",
                    way(-toward),
                    way(toward)
                ), Short::fix),
            )),
            Finding::Twice { axle, toward, by } => faults.push(problem(
                design,
                axle,
                format!(
                    "{axle} is held twice toward the {}, by {}: the mounts fight when the axle grows warm",
                    way(toward),
                    by.join(" and ")
                ),
                "hold it once: one mount takes both ways, the other floats with a gap behind its outer ring larger than the axle grows; or each mount takes one way".to_owned(),
            )),
            Finding::Creep {
                axle,
                mount,
                toward,
                short,
            } => faults.push(problem(
                design,
                mount,
                format!(
                    "the inner ring of {mount} has no stop on its {} face, so it can creep along {axle}",
                    way(toward)
                ),
                short.map_or_else(
                    || "put a shoulder, spacer, circlip or lock nut against that face of the inner ring".to_owned(),
                    Short::fix,
                ),
            )),
            Finding::Seat {
                hub,
                by,
                seat,
                long,
            } => faults.push(problem(
                design,
                hub,
                format!(
                    "{hub} is clamped by {by}, but its seat is {} mm for a hub of {} mm, so {by} presses the axle step, not the hub",
                    size(seat),
                    size(long)
                ),
                "make the seat 1 to 3 mm shorter than the hub (2 mm is usual) so the next part presses the hub".to_owned(),
            )),
            Finding::Unnamed { axle, toward } => notes.push(note(
                design,
                axle.split('#').next().unwrap_or(axle),
                format!(
                    "{axle} shows no mount that holds it toward the {}, and fewer than two of its mounts name their rings",
                    way(toward)
                ),
                "give each mount ring `cad = { ring = \"inner\" }` or `{ ring = \"outer\" }` and the mount `cad = { carries = ... }`, as std mounts do, so the hold is checked",
            )),
        }
    }
    (faults, notes)
}
