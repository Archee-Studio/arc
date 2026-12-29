use std::sync::Arc;

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{ARROW, Dim, Item, Spot, TEXT, wide};
pub(crate) use crate::layout::check::clash::Page;
use crate::layout::marks::Size;
use crate::layout::marks::avoid::tight;
use crate::layout::marks::place::Frame;
use crate::layout::marks::place::trim::thread_label;
use crate::project::hatch::clear::knockout::Knockout;

const OVER: f64 = 1.3;
const LEAST: f64 = 2.5;
const STEP: f64 = 0.5;
const PAST: f64 = 14.0;
const TOUCH: f64 = 0.2;
const ALONG: f64 = 1.5;
const GAP: f64 = 1.0;
const NEAR: f64 = 30.0;
const CHORD: f64 = 0.3;

struct Bore<'s> {
    from: P2,
    way: P2,
    long: f64,
    r: f64,
    label: &'s str,
    value: f64,
}

fn read<'s>(size: &'s Size, frame: &Frame) -> Option<Bore<'s>> {
    let Size::Round {
        from,
        to,
        r,
        label,
        value,
        at: None,
        own: true,
        ..
    } = size
    else {
        return None;
    };
    let (a, b) = (frame.flat(*from), frame.flat(*to));
    let r = r * frame.scale;
    let long = a.to(b);
    let way = a.way(b);
    let square = way.x.abs() < 1e-6 || way.y.abs() < 1e-6;
    let wide = wide(label, TEXT) <= OVER * 2.0 * r && 2.0 * r > LEAST * ARROW;
    (long > 1e-6 && square && wide && !thread_label(label)).then_some(Bore {
        from: a,
        way,
        long,
        r,
        label,
        value: *value,
    })
}

pub(crate) fn seats(size: &Size, frame: &Frame) -> bool {
    read(size, frame).is_some()
}

impl Bore<'_> {
    fn dim(&self, at: f64) -> Dim {
        let across = if self.way.x.abs() < 1e-6 {
            P2::new(1.0, 0.0)
        } else {
            P2::new(0.0, 1.0)
        };
        let middle = self.from.along(self.way, at);
        let ends = (middle.along(across, -self.r), middle.along(across, self.r));
        let turn = across.y.atan2(across.x);
        Dim {
            a: ends.0,
            b: ends.1,
            line: ends.0,
            turn,
            label: self.label.to_owned(),
            value: self.value,
            bare: true,
            slide: 0.0,
            spot: Some(Box::new(Spot {
                starts: ends,
                ends: None,
                text: Some(middle.along(across.left(), GAP + TEXT / 2.0)),
                turn: Some(turn),
                out: Some(false),
                past: 0.0,
                height: TEXT,
                arrow: ARROW,
            })),
            layer: None,
        }
    }

    fn cost(&self, at: f64, solid: &Page, others: &Page, dims: &[Dim]) -> f64 {
        let dim = self.dim(at);
        let mut own = Page::default();
        own.add(&Item::Dim(dim.clone()));
        let across = P2::new(dim.turn.cos(), dim.turn.sin());
        let edges = || solid.rules.iter().filter(|rule| rule.ink == Ink::Outline);
        let bare = [dim.a, dim.b]
            .iter()
            .filter(|tip| !edges().any(|rule| rule.gap(**tip) < TOUCH))
            .fold(0.0, |sum, _| sum + 20.0);
        let line = dim.line.dot(across.left());
        let along = edges().any(|rule| {
            let level = |p: P2| (p.dot(across.left()) - line).abs() < ALONG;
            let (s, t) = (rule.a.dot(across), rule.b.dot(across));
            let (low, high) = (dim.a.dot(across), dim.b.dot(across));
            level(rule.a) && level(rule.b) && s.max(t).min(high) - s.min(t).max(low) > 1.0
        });
        let off = (at - self.long / 2.0).abs();
        let past = (-at).max(at - self.long).max(0.0);
        let met = 50.0f64.mul_add(others.struck(&own), 10.0 * tight(&dim, dims));
        let field = Knockout::from_items(&[Item::Dim(dim.clone())]);
        let near = solid
            .rules
            .iter()
            .filter(|rule| rule.gap(dim.words().at) < NEAR);
        let hit = near.filter(|rule| field.clip_line(rule.a, rule.b).is_some());
        let struck = hit.fold(0.0_f64, |sum, rule| {
            let level = (rule.b.dot(across.left()) - rule.a.dot(across.left())).abs() < 0.1;
            sum + if level { 4.0 } else { 1.0 }
        });
        let struck = struck.min(40.0);
        0.1f64.mul_add(off, past) + bare + struck + met + if along { 6.0 } else { 0.0 }
    }
}

pub(crate) fn lay(sizes: &[&Size], frame: &Frame, items: &mut Vec<Item>, others: &[Item]) {
    let mut bores: Vec<Bore<'_>> = sizes.iter().filter_map(|size| read(size, frame)).collect();
    if bores.is_empty() {
        return;
    }
    bores.sort_by(|a, b| a.r.total_cmp(&b.r));
    let mut solid = Page::default();
    for item in others {
        if matches!(item, Item::Stroke(stroke) if stroke.ink != Ink::Center) {
            solid.add(item);
        }
    }
    let mut drawn = Page::of(items);
    let words = others
        .iter()
        .filter(|item| !matches!(item, Item::Stroke(_) | Item::Hatch(_)));
    words.for_each(|item| drawn.add(item));
    let mut dims: Vec<Dim> = Vec::new();
    for item in items.iter() {
        if let Item::Dim(dim) = item {
            dims.push(dim.clone());
        }
    }
    for bore in bores {
        let half = bore.long / 2.0;
        let steps = std::iter::successors(Some(0.0), |by| Some(by + STEP));
        let steps = steps.take_while(|by| *by <= half + PAST);
        let best = steps
            .flat_map(|by| [half + by, half - by])
            .map(|at| (bore.cost(at, &solid, &drawn, &dims), at))
            .reduce(|a, b| if b.0 < a.0 - 1e-9 { b } else { a });
        let Some((_, at)) = best else { continue };
        let dim = bore.dim(at);
        drawn.add(&Item::Dim(dim.clone()));
        dims.push(dim.clone());
        items.push(Item::Dim(dim));
    }
}

fn pieces(path: &Path2, field: &Knockout) -> Option<Vec<Path2>> {
    match path {
        Path2::Line(a, b) => {
            let kept = field.clip_line(*a, *b)?;
            Some(kept.into_iter().map(|(a, b)| Path2::Line(a, b)).collect())
        }
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let count = (path.length() / CHORD).ceil().clamp(1.0, 2000.0);
            let mut runs: Vec<(f64, f64)> = Vec::new();
            let mut struck = false;
            let mut at = 0.0;
            while at < count {
                let (s, t) = (at / count, (at + 1.0) / count);
                if field.clip_line(path.at(s), path.at(t)).is_some() {
                    struck = true;
                } else if let Some(last) = runs.last_mut().filter(|run| (run.1 - s).abs() < 1e-9) {
                    last.1 = t;
                } else {
                    runs.push((s, t));
                }
                at += 1.0;
            }
            struck.then(|| {
                let arc = |(s, t): (f64, f64)| Path2::Arc {
                    center: *center,
                    radius: *radius,
                    from: sweep.mul_add(s, *from),
                    sweep: sweep * (t - s),
                };
                runs.into_iter().map(arc).collect()
            })
        }
        _ => None,
    }
}

pub(crate) fn clear(items: &mut Vec<Item>, parts: &mut Vec<(Arc<str>, Path2)>) {
    let letters = items
        .iter()
        .filter(|item| matches!(item, Item::Dim(dim) if dim.bare && dim.spot.is_some()));
    let field = Knockout::from_items(&letters.cloned().collect::<Vec<_>>());
    if field.is_empty() {
        return;
    }
    let stroked = |ink: Ink| matches!(ink, Ink::Outline | Ink::Hidden | Ink::Thin);
    *items = std::mem::take(items)
        .into_iter()
        .flat_map(|item| match &item {
            Item::Stroke(stroke) if stroked(stroke.ink) => match pieces(&stroke.path, &field) {
                Some(kept) => {
                    let ink = stroke.ink;
                    let cut = kept
                        .into_iter()
                        .map(|path| Item::Stroke(Stroke { ink, path }));
                    cut.collect()
                }
                None => vec![item],
            },
            _ => vec![item],
        })
        .collect();
    *parts = std::mem::take(parts)
        .into_iter()
        .flat_map(|(name, path)| match pieces(&path, &field) {
            Some(kept) => kept.into_iter().map(|path| (name.clone(), path)).collect(),
            None => vec![(name, path)],
        })
        .collect();
}
