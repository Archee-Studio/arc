use arc_cad::{Anchor, Dim, Ink, Item, Lead, P2, Path2, Sheet, Stroke, Words};

use super::tell::place_of;
use super::{Body, Page, Seen, short};
use crate::ink::Kind;
use crate::ring::Area;

const WIDE: f64 = 170.0;
const EDGE: f64 = 22.0;
const SMALL: f64 = 2.5;
const STEPS: [f64; 10] = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    Under,
    Beside,
}

struct Frame {
    low: P2,
    scale: f64,
}

impl Frame {
    fn at(&self, p: P2) -> P2 {
        P2::new(
            (p.x - self.low.x).mul_add(self.scale, EDGE),
            (p.y - self.low.y).mul_add(self.scale, EDGE),
        )
    }
}

const fn words(at: P2, text: String, height: f64, anchor: Anchor, ink: Ink) -> Item {
    Item::Words(Words {
        at,
        text,
        height,
        turn: 0.0,
        anchor,
        ink,
    })
}

const fn line(a: P2, b: P2, ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Line(a, b),
    })
}

fn ruler(items: &mut Vec<Item>, frame: &Frame, (low, high): (f64, f64), edge: Edge) {
    let upright = edge == Edge::Beside;
    let step = STEPS.into_iter().find(|step| step * frame.scale > 14.0);
    let step = step.unwrap_or(2000.0);
    let mut at = (low / step).ceil() * step;
    let base = if upright { frame.low.x } else { frame.low.y };
    while at <= high + 1e-6 {
        let p = frame.at(if upright {
            P2::new(base, at)
        } else {
            P2::new(at, base)
        });
        let (from, to, text) = if upright {
            (
                p.shift(-9.0, 0.0),
                p.shift(-11.0, 0.0),
                p.shift(-12.0, -0.9),
            )
        } else {
            (p.shift(0.0, -9.0), p.shift(0.0, -11.0), p.shift(0.0, -14.5))
        };
        let anchor = if upright {
            Anchor::Right
        } else {
            Anchor::Middle
        };
        items.push(line(from, to, Ink::Thin));
        items.push(words(text, short(at), SMALL, anchor, Ink::Text));
        at += step;
    }
}

fn sized(seen: &Seen, frame: &Frame, items: &mut Vec<Item>) {
    let (mut under, mut beside) = (0.0, 0.0);
    let top = frame.at(P2::new(seen.wide(), seen.high()));
    for thing in &seen.things {
        match &thing.body {
            Body::Size {
                kind: Kind::Along(turn),
                value,
                spots,
                ..
            } => {
                let [a, b] = **spots else { continue };
                let (a, b) = (frame.at(a), frame.at(b));
                let flat = turn.sin().abs() < 0.5;
                let place = if flat {
                    under += 1.0;
                    P2::new(a.x, 7.0_f64.mul_add(under, top.y))
                } else {
                    beside += 1.0;
                    P2::new(7.0_f64.mul_add(beside, top.x), a.y)
                };
                items.push(Item::Dim(Dim {
                    a,
                    b,
                    line: place,
                    turn: *turn,
                    label: thing.text.clone(),
                    value: *value,
                    bare: false,
                    slide: 0.0,
                    spot: None,
                    layer: None,
                }));
            }
            Body::Size { spots, .. } => {
                let Some(tip) = spots.last() else { continue };
                let tip = frame.at(*tip);
                let end = tip.shift(6.0, 6.0);
                items.push(Item::Lead(Lead {
                    points: vec![tip, end],
                    dot: false,
                    arrow: Sheet::blank(1.0).arrow,
                }));
                let text = thing.text.clone();
                items.push(words(end, text, 3.0, Anchor::Left, Ink::Dim));
            }
            Body::Note { at, pointed } => {
                let at = frame.at(*at);
                let end = if *pointed { at.shift(8.0, 8.0) } else { at };
                if *pointed {
                    items.push(Item::Lead(Lead {
                        points: vec![at, end],
                        dot: false,
                        arrow: Sheet::blank(1.0).arrow,
                    }));
                }
                let text = thing.text.replace('\n', " / ");
                items.push(words(end, text, 3.0, Anchor::Left, Ink::Text));
            }
            _ => {}
        }
    }
}

fn drawn(seen: &Seen, frame: &Frame, items: &mut Vec<Item>, all: &[Ink]) {
    for thing in &seen.things {
        let Body::Path(path) = &thing.body else {
            continue;
        };
        let origin = P2::new(
            frame.low.x - EDGE / frame.scale,
            frame.low.y - EDGE / frame.scale,
        );
        let path = super::thing::scaled(path, origin, frame.scale);
        let round = matches!(path, Path2::Arc { .. }) && thing.ink != Ink::Thin;
        if round || all.contains(&thing.ink) {
            let at = path.at(0.12);
            let name = thing.name.clone();
            items.push(words(
                at.shift(0.6, 0.6),
                name,
                SMALL,
                Anchor::Left,
                Ink::Dim,
            ));
        }
        items.push(Item::Stroke(Stroke {
            ink: thing.ink,
            path,
        }));
    }
}

fn sheet(items: Vec<Item>, size: P2) -> Sheet {
    Sheet {
        width: size.x,
        height: size.y,
        items,
        ..Sheet::blank(1.0)
    }
}

impl Page {
    pub fn picture(&self, about: Option<&str>) -> Result<Sheet, String> {
        let Some(about) = about.filter(|about| *about != "views") else {
            return Ok(self.whole());
        };
        let (name, place) = about.split_once('@').unwrap_or((about, ""));
        let (_, seen) = self.pick(name)?;
        let spot = if place.is_empty() {
            None
        } else {
            Some(place_of(place, seen)?)
        };
        let (low, high) = spot.map_or_else(
            || (P2::default(), P2::new(seen.wide(), seen.high())),
            |(p, r)| (p.shift(-r, -r), p.shift(r, r)),
        );
        let (wide, tall) = ((high.x - low.x).max(1e-6), (high.y - low.y).max(1e-6));
        let frame = Frame {
            low,
            scale: (WIDE / wide).min(WIDE / tall),
        };
        let mut items = Vec::new();
        let close = [Ink::Outline, Ink::Hidden, Ink::Center, Ink::Thin];
        let named: &[Ink] = if spot.is_some() { &close } else { &[] };
        drawn(seen, &frame, &mut items, named);
        if spot.is_none() {
            sized(seen, &frame, &mut items);
        }
        let mut size = frame.at(high).shift(EDGE, EDGE);
        if spot.is_some() {
            let edge = Area {
                low: frame.at(low),
                high: frame.at(high),
            };
            items = cropped(items, edge);
        } else {
            for item in &items {
                if let Item::Dim(dim) = item {
                    size = P2::new(size.x.max(dim.line.x + 12.0), size.y.max(dim.line.y + 12.0));
                }
            }
        }
        ruler(&mut items, &frame, (low.x, high.x), Edge::Under);
        ruler(&mut items, &frame, (low.y, high.y), Edge::Beside);
        let title = format!("{name}, mm from its lower left corner");
        let at = P2::new(EDGE, size.y - 5.0);
        items.push(words(at, title, 3.0, Anchor::Left, Ink::Text));
        Ok(sheet(items, size))
    }

    fn whole(&self) -> Sheet {
        let all = self.free().into_iter().reduce(Area::joined);
        let all = all.unwrap_or(Area {
            low: P2::default(),
            high: P2::new(1.0, 1.0),
        });
        let frame = Frame {
            low: all.low,
            scale: 1.5 * WIDE / all.wide().max(all.high()).max(1e-6),
        };
        let origin = P2::new(
            all.low.x - EDGE / frame.scale,
            all.low.y - EDGE / frame.scale,
        );
        let mut items: Vec<Item> = self
            .drawing
            .strokes
            .iter()
            .map(|stroke| {
                Item::Stroke(Stroke {
                    ink: stroke.ink,
                    path: super::thing::scaled(&stroke.path, origin, frame.scale),
                })
            })
            .collect();
        for mark in &self.drawing.marks {
            let at = frame.at(mark.at);
            items.push(words(at, mark.text.clone(), 2.5, Anchor::Middle, Ink::Dim));
        }
        for word in self.drawing.words.iter().filter(|word| !word.paper) {
            let height = (word.height * frame.scale).clamp(1.5, 6.0);
            let text = word.text.replace('\n', " / ");
            items.push(words(
                frame.at(word.at),
                text,
                height,
                Anchor::Left,
                Ink::Text,
            ));
        }
        for seen in &self.views {
            let own = seen.view.area;
            let (a, b) = (
                frame.at(own.low).shift(-2.0, -2.0),
                frame.at(own.high).shift(2.0, 2.0),
            );
            let (c, d) = (P2::new(b.x, a.y), P2::new(a.x, b.y));
            for (p, q) in [(a, c), (c, b), (b, d), (d, a)] {
                items.push(line(p, q, Ink::Dim));
            }
            let name = seen.name.clone();
            items.push(words(d.shift(0.0, 1.5), name, 5.0, Anchor::Left, Ink::Text));
        }
        sheet(items, frame.at(all.high).shift(EDGE, EDGE))
    }
}

fn cropped(items: Vec<Item>, edge: Area) -> Vec<Item> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Stroke(Stroke { ink, path }) => {
                let steps = 400_u32;
                let mut run: Vec<P2> = Vec::new();
                for step in 0..=steps {
                    let p = path.at(f64::from(step) / f64::from(steps));
                    if edge.holds(p) {
                        run.push(p);
                    }
                    if (!edge.holds(p) || step == steps) && run.len() > 1 {
                        let path = Path2::Poly(std::mem::take(&mut run));
                        out.push(Item::Stroke(Stroke { ink, path }));
                    }
                }
            }
            Item::Words(words) if edge.holds(words.at) => out.push(Item::Words(words)),
            _ => {}
        }
    }
    out
}
