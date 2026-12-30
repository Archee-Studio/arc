mod pair;

use std::sync::Arc;

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{ARROW, Dim, Item, Spot, TEXT, wide};
pub(crate) use crate::layout::check::clash::Page;
use crate::layout::marks::Size;
use crate::layout::marks::avoid::tight;
use crate::layout::marks::place::Frame;
use crate::layout::marks::place::trim::thread_label;
use crate::project::hatch::clear::knockout::Knockout;
use crate::project::part::ring::{HatchRegion, crossed};

const OVER: f64 = 1.3;
const LEAST: f64 = 2.5;
const STEP: f64 = 0.5;
const PAST: f64 = 45.0;
const COVERED: f64 = 40.0;
const OVERHANG: f64 = 8.0;
const ASIDE: f64 = 0.3;
const BESIDE: f64 = 6.0;
const CLEAR: f64 = 8.0;
const KEYED: f64 = 0.3;
const ROOM: f64 = 40.0;
const BALLS: f64 = 18.0;
const EDGE: f64 = 0.1;
const OUTWARD: f64 = 12.0;
const LYING: f64 = 12.0;
const THIN: f64 = 6.0;
const LATER: f64 = 8.0;
const OFF: f64 = 0.4;
const PRESSED: f64 = 6.0;
const STRANGE: f64 = 30.0;
const SAMPLES: [f64; 11] = [
    -0.5, -0.45, -0.4, -0.35, -0.2, 0.0, 0.2, 0.35, 0.4, 0.45, 0.5,
];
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
    kind: usize,
    ring: bool,
    small: bool,
    past: Option<f64>,
    inner: f64,
}

fn read<'s>(size: &'s Size, frame: &Frame) -> Option<Bore<'s>> {
    let Size::Round {
        from,
        to,
        r,
        label,
        value,
        at,
        own: true,
        kind,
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
    let small = wide(label, TEXT) > OVER * 2.0 * r;
    let wide = (kind.0 > 0 || !small) && 2.0 * r > LEAST * ARROW;
    (long > 1e-6 && square && wide && !thread_label(label)).then_some(Bore {
        small,
        past: at.map(|at| at.clamp(-CLEAR, long + CLEAR)),
        from: a,
        way,
        long,
        r,
        label,
        value: *value,
        kind: kind.0,
        ring: kind.1,
        inner: 0.0,
    })
}

pub(crate) fn seats(size: &Size, frame: &Frame) -> bool {
    read(size, frame).is_some()
}

impl Bore<'_> {
    fn same(&self, other: &Self) -> bool {
        let side = self.way.left();
        let off = (other.from.dot(side) - self.from.dot(side)).abs();
        let level = self.way.dot(other.way.left()).abs() < 1e-6;
        let alike = self.kind == other.kind || !(self.label.contains('/') || self.ring && other.ring);
        self.kind > 0 && alike && self.label == other.label && level && off < 0.1
    }

    fn best(&self, solid: (&Page, &[HatchRegion]), others: (&Page, &[Dim])) -> Option<(f64, Dim)> {
        let half = self.long / 2.0;
        let steps = std::iter::successors(Some(0.0), |by| Some(by + STEP));
        let steps = steps.take_while(|by| *by <= half + PAST);
        let spots = steps.flat_map(|by| [half + by, half - by]);
        let tries = spots.map(|at| self.cost(at, solid, others));
        tries.reduce(|a, b| if b.0 < a.0 - 1e-9 { b } else { a })
    }

    fn dim(&self, at: f64, beside: bool) -> Dim {
        let across = if self.way.x.abs() < 1e-6 {
            P2::new(1.0, 0.0)
        } else {
            P2::new(0.0, 1.0)
        };
        let middle = self.from.along(self.way, at);
        let ends = (middle.along(across, -self.r), middle.along(across, self.r));
        let turn = across.y.atan2(across.x);
        let seat = self.from.along(self.way, at.clamp(0.0, self.long));
        let seat = (seat.along(across, -self.r), seat.along(across, self.r));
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
                starts: if beside { seat } else { ends },
                ends: None,
                text: Some(middle.along(across.left(), GAP + TEXT / 2.0)),
                turn: Some(turn),
                out: Some(false),
                past: if beside { ALONG } else { 0.0 },
                height: TEXT,
                arrow: ARROW,
            })),
            layer: None,
        }
    }

    fn edge(&self) -> f64 {
        EDGE.mul_add(self.long, STEP)
    }

    fn housed(&self, at: f64) -> f64 {
        let bore = self.ring && self.label.contains(" H") && !self.label.contains('/');
        if !bore {
            0.0
        } else if (-self.edge()..=self.long + self.edge()).contains(&at) {
            BALLS
        } else if (at > 0.0) == (self.inner > 0.0) {
            0.0
        } else {
            OUTWARD
        }
    }

    fn broken(&self, dim: &Dim, solid: &Page) -> [usize; 2] {
        let across = P2::new(dim.turn.cos(), dim.turn.sin());
        let words = dim.words().at;
        let half = wide(self.label, TEXT) / 2.0;
        let deep = across.left();
        let seen = |p: P2| (p.dot(across) - words.dot(across), p.dot(deep) - words.dot(deep));
        let mut sides = [Vec::<f64>::new(), Vec::new()];
        for rule in solid.rules.iter().filter(|rule| rule.ink == Ink::Outline) {
            let (s, t) = (seen(rule.a), seen(rule.b));
            let (low, high) = (s.1.min(t.1), s.1.max(t.1));
            let through = low < TEXT / 2.0 && high > -TEXT / 2.0 && high - low > ALONG;
            let steep = (s.0 - t.0).abs() < 0.5 * (high - low);
            let at = (s.0 + t.0) / 2.0;
            if !(through && steep && at.abs() < half) {
                continue;
            }
            let [left, right] = &mut sides;
            let side = if at < 0.0 { left } else { right };
            if side.iter().all(|own| (own - at).abs() > ALONG) {
                side.push(at);
            }
        }
        sides.map(|side| side.len())
    }

    fn outside(&self, solid: &Page, (drawn, dims): (&Page, &[Dim])) -> Option<Dim> {
        let side = self.way.left();
        let out = if self.inner > 0.0 { -1.0 } else { 1.0 };
        let base = if out > 0.0 { self.long } else { 0.0 };
        let near = |p: P2| (p.dot(side) - self.from.dot(side)).abs() < self.r + CLEAR;
        let reach = |p: P2| (p.dot(self.way) - self.from.dot(self.way) - base) * out;
        let far = solid.rules.iter().filter(|rule| near(rule.a) || near(rule.b));
        let far = far.fold(0.0_f64, |far, rule| far.max(reach(rule.a)).max(reach(rule.b)));
        let steps = std::iter::successors(Some(far + CLEAR), |by| Some(by + STEP));
        let mut spots = steps.take_while(|by| *by < far + ROOM).map(|by| self.dim(base + out * by, true));
        spots.find(|dim| {
            let mut own = Page::default();
            own.add(&Item::Dim(dim.clone()));
            tight(dim, dims) < 1e-9 && drawn.struck(&own) < 1e-9
        })
    }

    fn cost(
        &self,
        at: f64,
        (solid, cut): (&Page, &[HatchRegion]),
        others: (&Page, &[Dim]),
    ) -> (f64, Dim) {
        let (others, dims) = others;
        let away = !(0.0..=self.long).contains(&at);
        let edges = || solid.rules.iter().filter(|rule| rule.ink == Ink::Outline);
        let free = self.dim(at, false);
        let loose = [free.a, free.b]
            .iter()
            .filter(|tip| !edges().any(|rule| rule.gap(**tip) < TOUCH))
            .fold(0.0, |sum, _| sum + 20.0);
        let beside = away && (loose > 0.0 || self.small);
        let dim = self.dim(at, beside);
        let mut own = Page::default();
        own.add(&Item::Dim(dim.clone()));
        let across = P2::new(dim.turn.cos(), dim.turn.sin());
        let half = wide(self.label, TEXT);
        let words = dim.words().at;
        let bare = if beside {
            let along = |from: P2, to: P2| {
                cut.iter()
                    .map(|part| {
                        let low = from.dot(across) < words.dot(across);
                        let by = if low { -ASIDE } else { ASIDE };
                        let (a, b) = (from.mix(to, 0.02), to);
                        part.crossed_len(a.along(across, by), b.along(across, by))
                    })
                    .sum::<f64>()
            };
            let lines = dim.spot.as_ref().map_or(0.0, |spot| {
                along(spot.starts.0, dim.a) + along(spot.starts.1, dim.b)
            });
            let off = (-at).max(at - self.long);
            BESIDE + lines + 3.0 * (CLEAR - off).max(0.0)
        } else {
            loose + if self.small { 100.0 } else { 0.0 }
        };
        let covered = SAMPLES.iter().any(|by| {
            let spot = words.along(across, by * half);
            cut.iter().any(|part| part.contains(spot))
        });
        let middle = words.dot(across);
        let held = |p: P2| {
            let on = p.dot(self.way) - self.from.dot(self.way);
            on > -TOUCH && on < self.long + TOUCH
        };
        let over = edges().filter(|rule| !(held(rule.a) && held(rule.b))).any(|rule| {
                let (s, t) = (rule.a.dot(across) - middle, rule.b.dot(across) - middle);
                let deep = words.dot(across.left());
                let (u, v) = (rule.a.dot(across.left()) - deep, rule.b.dot(across.left()) - deep);
                (s - t).abs() < ALONG
                    && s.abs() > KEYED * half
                    && s.abs() < half / 2.0 + GAP / 2.0
                    && u.min(v) < TEXT / 2.0
                    && u.max(v) > -TEXT / 2.0
            });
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
        let met = met + if covered { COVERED } else { 0.0 } + if over { OVERHANG } else { 0.0 };
        let inner = (dim.a.mix(dim.b, 0.01), dim.b.mix(dim.a, 0.01));
        let metal: f64 = cut.iter().map(|part| part.crossed_len(inner.0, inner.1)).sum();
        let tight = [inner.0, inner.1]
            .into_iter()
            .zip([dim.b, dim.a])
            .filter(|(tip, to)| cut.iter().any(|part| part.contains(tip.along(tip.way(*to), 1.0))));
        let home = self.dim(self.long / 2.0, false);
        let strange = |(tip, to): &(P2, P2)| {
            let seat = if tip.to(dim.a) < tip.to(dim.b) { home.a } else { home.b };
            let way = tip.way(*to);
            let held = cut.iter().find(|part| part.contains(tip.along(way, 1.0)));
            let own = held.is_some_and(|part| part.contains(seat.along(way, 1.0)));
            away && !own && self.label.contains('/')
        };
        let press = |pair: (P2, P2)| if strange(&pair) { STRANGE } else { PRESSED };
        let met = 0.5f64.mul_add(metal, met) + tight.map(press).sum::<f64>();
        let field = Knockout::from_items(&[Item::Dim(dim.clone())]);
        let near = solid
            .rules
            .iter()
            .filter(|rule| rule.gap(dim.words().at) < NEAR);
        let hit = near.filter(|rule| field.clip_line(rule.a, rule.b).is_some());
        let struck = hit.fold(0.0_f64, |sum, rule| {
            let level = (rule.b.dot(across.left()) - rule.a.dot(across.left())).abs() < 0.1;
            sum + if rule.ink == Ink::Thin {
                THIN
            } else if level {
                LYING
            } else {
                0.3
            }
        });
        let thin = solid.rules.iter().filter(|rule| rule.ink == Ink::Thin);
        let waved = thin.filter(|rule| crossed((rule.a, rule.b), (dim.a, dim.b)));
        let struck = struck + waved.fold(0.0, |sum, _| sum + THIN);
        let struck = struck.min(40.0);
        let stay = if self.label.contains('/') { 2.0 } else { 0.1 };
        let cost = OFF.mul_add(off, stay * past) + bare + struck + met + self.housed(at);
        (cost + if along { 30.0 } else { 0.0 }, dim)
    }
}

pub(crate) fn lay(sizes: &[&Size], frame: &Frame, items: &mut Vec<Item>, others: &[Item]) {
    let mut bores: Vec<Bore<'_>> = sizes.iter().filter_map(|size| read(size, frame)).collect();
    if bores.is_empty() {
        return;
    }
    bores.sort_by(|a, b| {
        let first = |own: &Bore<'_>| own.from.x - own.from.y;
        a.r.total_cmp(&b.r).then(first(a).total_cmp(&first(b)))
    });
    let mut sites: Vec<Vec<Bore<'_>>> = Vec::new();
    for bore in bores {
        match sites.iter_mut().find(|own| own.iter().any(|own| own.same(&bore))) {
            Some(own) => own.push(bore),
            None => sites.push(vec![bore]),
        }
    }
    for own in &mut sites {
        if own.iter().any(|bore| bore.ring) {
            own.retain(|bore| bore.ring || bore.past.is_some() || bore.label.contains('/'));
        }
    }
    let mut solid = Page::default();
    for item in others {
        if matches!(item, Item::Stroke(stroke) if stroke.ink != Ink::Center) {
            solid.add(item);
        }
    }
    let ends = solid.rules.iter().flat_map(|rule| [rule.a, rule.b]);
    if let Some(area) = Box2::around(ends) {
        let middle = area.low.mix(area.high, 0.5);
        for bore in sites.iter_mut().flatten() {
            let own = bore.from.along(bore.way, bore.long / 2.0);
            bore.inner = middle.dot(bore.way) - own.dot(bore.way);
        }
    }
    let cut: Vec<HatchRegion> = others
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(hatch) => HatchRegion::from_loops(&hatch.loops),
            _ => None,
        })
        .collect();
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
    pair::paired(&mut sites, (&solid, &cut), (&drawn, &dims));
    for own in sites {
        let later = std::iter::successors(Some(0.0), |by| Some(by + LATER));
        let tries = own.iter().zip(later).filter_map(|(bore, later)| {
            let (cost, dim) = bore.best((&solid, &cut), (&drawn, &dims))?;
            Some((cost + later, dim))
        });
        let named = own.iter().find_map(|bore| Some((0.0, bore.dim(bore.past?, true))));
        let free = named.is_none();
        let best = named.or_else(|| tries.reduce(|a, b| if b.0 < a.0 - 1e-9 { b } else { a }));
        let best = best.map(|(cost, dim)| {
            let first = own.first().filter(|bore| free && bore.label.contains('/'));
            let first = first.filter(|bore| bore.broken(&dim, &solid).iter().all(|side| *side > 1));
            let moved = first.and_then(|bore| bore.outside(&solid, (&drawn, &dims)));
            (cost, moved.unwrap_or(dim))
        });
        let Some((_, dim)) = best else { continue };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fit_beside_its_seat_does_not_stand_on_the_metal_of_another_part() {
        let bore = Bore {
            from: P2::new(0.0, 0.0),
            way: P2::new(0.0, 1.0),
            long: 8.0,
            r: 40.0,
            label: "⌀80 H7/d11",
            value: 80.0,
            kind: 1,
            ring: false,
            small: false,
            past: None,
            inner: 0.0,
        };
        let ring = |low: f64, high: f64, from: f64| {
            let corners = [(low, from), (high, from), (high, 24.0), (low, 24.0)];
            HatchRegion::from_loops(&[corners.map(|(x, y)| (P2::new(x, y), 0.0)).to_vec()])
        };
        let pair = |from: f64| -> Vec<HatchRegion> {
            [ring(-40.0, -30.0, from), ring(30.0, 40.0, from)].into_iter().flatten().collect()
        };
        let (cut, same) = (pair(8.5), pair(0.0));
        let page = Page::default();
        let cost = |at: f64, cut: &[HatchRegion]| bore.cost(at, (&page, cut), (&page, &[])).0;
        assert!(cost(16.0, &cut) > cost(16.0, &[]) + 2.0 * STRANGE);
        assert!(cost(16.0, &same) < cost(16.0, &cut) - STRANGE);
        assert!((cost(4.0, &cut) - cost(4.0, &[])).abs() < 1e-6);
    }
}
