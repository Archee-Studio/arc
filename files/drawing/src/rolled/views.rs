use std::collections::BTreeMap;
use std::rc::Rc;

use arc_syntax::Lines as _;

use super::flat::Flat;
use super::mate::{Body, Lie};
use super::plain;
use super::turned::{Eye, Line, Ring, Runs, eyes, paired, split};

const NEAR: f64 = 0.03;
const LEAST: f64 = 0.5;
const WHOLE: f64 = 0.9;
const SMALLEST: f64 = 8.0;
const TOUCH: f64 = 1.0;
const LEAD: usize = 2;
const LISTED: usize = 6;
const SHOWN: usize = 2;

struct Place {
    low: f64,
    high: f64,
    across: f64,
    handles: [Rc<str>; 2],
}

struct Seen<'a> {
    eye: &'a Eye,
    line: Line,
    places: Vec<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Low,
    High,
}

fn places(line: &Line, wide: f64, runs: &Runs) -> Vec<Place> {
    let below = runs.between(line.lies, line.at - wide, line.at - SMALLEST / 2.0 + NEAR);
    let mut out: Vec<Place> = Vec::new();
    for own in below {
        let level = 2.0f64.mul_add(line.at, -own.level);
        for other in runs.between(line.lies, level - 2.0 * NEAR, level + 2.0 * NEAR) {
            let (low, high) = (own.low.max(other.low), own.high.min(other.high));
            if high - low >= LEAST {
                out.push(Place {
                    low,
                    high,
                    across: other.level - own.level,
                    handles: [Rc::clone(&own.handle), Rc::clone(&other.handle)],
                });
            }
        }
    }
    let (mut low, mut high) = (line.low, line.high);
    loop {
        let near = |own: &&Place| own.low <= high + TOUCH && own.high >= low - TOUCH;
        let (a, b) = out
            .iter()
            .filter(near)
            .fold((low, high), |(a, b), own| (a.min(own.low), b.max(own.high)));
        if a >= low && b <= high {
            break;
        }
        (low, high) = (a, b);
    }
    out.retain(|own| own.low >= low && own.high <= high);
    out
}

impl Seen<'_> {
    fn fits(&self, ring: &Ring, side: Option<Side>) -> Vec<&Place> {
        let own = self.places.iter();
        let own = own.filter(|own| (own.across - ring.across).abs() <= 2.0 * NEAR);
        own.filter(|own| {
            let hides = |other: &Place| {
                other.across >= own.across - 2.0 * NEAR
                    && match side {
                        None => false,
                        Some(Side::High) => other.low >= own.high - NEAR,
                        Some(Side::Low) => other.high <= own.low + NEAR,
                    }
            };
            !self.places.iter().any(hides)
        })
        .collect()
    }

    fn rings(&self) -> impl Iterator<Item = &Ring> {
        self.eye.rings.iter().filter(|own| own.across >= SMALLEST)
    }

    fn told(&self, side: Side) -> usize {
        let told = self
            .rings()
            .filter(|own| !self.fits(own, Some(side)).is_empty());
        told.count()
    }
}

fn side(view: &[Seen<'_>]) -> Option<Side> {
    let [low, high] = [Side::Low, Side::High].map(|side| {
        let each = view.iter().map(|own| own.told(side));
        each.fold(0usize, usize::saturating_add)
    });
    if low >= high.saturating_add(LEAD) {
        Some(Side::Low)
    } else if high >= low.saturating_add(LEAD) {
        Some(Side::High)
    } else {
        None
    }
}

fn owner(line: &Line, place: &Place, bodies: &[Body]) -> Option<String> {
    let mut names: Vec<&str> = Vec::new();
    for body in bodies.iter().filter(|own| own.numbered) {
        let walls = [-0.5, 0.5].map(|half| {
            let level = place.across.mul_add(half, line.at);
            let held = body.edges.iter().filter_map(|edge| {
                let [[a, from], [b, to]] = edge.map(|end| split(line.lies, end));
                let on = (from - level).abs().max((to - level).abs()) <= 2.0 * NEAR;
                on.then(|| (a.max(b).min(place.high) - a.min(b).max(place.low)).max(0.0))
            });
            held.sum::<f64>() >= WHOLE * (place.high - place.low)
        });
        if walls == [true, true] && !names.contains(&body.name.as_str()) {
            names.push(&body.name);
        }
    }
    (!names.is_empty()).then(|| names.join(" or "))
}

fn axis(line: &Line) -> String {
    let (at, low, high) = (plain(line.at), plain(line.low), plain(line.high));
    match line.lies {
        Lie::Level => format!("the level axis y{at} at x{low}..{high}"),
        Lie::Upright => format!("the upright axis x{at} at y{low}..{high}"),
    }
}

fn answers(own: &Seen<'_>, ring: &Ring, side: Option<Side>, bodies: &[Body]) -> Vec<String> {
    let along = match own.line.lies {
        Lie::Level => "x",
        Lie::Upright => "y",
    };
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for place in own.fits(ring, side) {
        let spot = format!("{along}{}..{}", plain(place.low), plain(place.high));
        let (key, said) = owner(&own.line, place, bodies).map_or_else(
            || {
                let [a, b] = &place.handles;
                let said = if a == b {
                    format!("line {a} at {spot}")
                } else {
                    format!("lines {a} {b} at {spot}")
                };
                (said.clone(), said)
            },
            |name| (name.clone(), format!("{name} at {spot}")),
        );
        out.entry(key).or_insert(said);
    }
    out.into_values().collect()
}

pub(super) fn told(out: &mut String, all: &[Flat], bodies: &[Body]) {
    let (eyes, runs) = (eyes(all), Runs::of(all));
    let mut view: BTreeMap<usize, Line> = BTreeMap::new();
    let mut lies: Option<Lie> = None;
    for pair in paired(&eyes, &runs) {
        let held = pair.eyes.iter().zip(&pair.lines);
        let fits = |(eye, line): (&usize, &Line)| {
            let same = |own: &Line| (own.at - line.at).abs() <= NEAR;
            view.get(eye).is_none_or(same) && lies.is_none_or(|own| own == line.lies)
        };
        if !held.clone().all(fits) {
            continue;
        }
        lies = pair.lines.first().map(|own| own.lies);
        for (eye, line) in held {
            view.entry(*eye).or_insert(*line);
        }
    }
    let view: Vec<Seen<'_>> = view
        .into_iter()
        .filter_map(|(at, line)| {
            let eye = eyes.get(at)?;
            Some(Seen {
                eye,
                line,
                places: places(&line, eye.wide(), &runs),
            })
        })
        .collect();
    if view.is_empty() {
        return;
    }
    let side = side(&view);
    let from = match side {
        Some(Side::Low) => "seen from the low end",
        Some(Side::High) => "seen from the high end",
        None => "seen from an end that is not clear",
    };
    out.line(format_args!(
        "one set of axes drawn in two views, worked out from their spacing and widths, {from}: a likely link and no proof, so show it to the person before changing the second view:"
    ));
    for own in &view {
        let [x, y] = own.eye.at.map(plain);
        out.line(format_args!(
            " circles around {x},{y} are {}",
            axis(&own.line)
        ));
        for ring in own.rings() {
            let said = answers(own, ring, side, bodies);
            if said.is_empty() || said.len() > SHOWN {
                continue;
            }
            let handles = if ring.handles.len() > LISTED {
                format!("{} arcs", ring.handles.len())
            } else {
                ring.handles.join(" ")
            };
            out.line(format_args!(
                "  diameter {}, {handles}: {}",
                plain(ring.across),
                said.join(" or ")
            ));
        }
    }
}

#[cfg(test)]
#[path = "views.test.rs"]
mod tests;
