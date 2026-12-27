use std::f64::consts::FRAC_PI_2;

use crate::flat::{Ink, P2, Path2, bows};
use crate::paper::{ARROW, Hatch, Item, Sheet, Words};
use crate::sheet::clear::knockout::Knockout;
use crate::standard::Look;

#[derive(Clone, Copy, Debug)]
pub enum Step {
    Move(P2),
    Line(P2),
    Curve(P2, P2, P2),
    Close,
}

impl Step {
    #[must_use]
    pub fn moved(self, go: impl Fn(P2) -> P2) -> Self {
        match self {
            Self::Move(p) => Self::Move(go(p)),
            Self::Line(p) => Self::Line(go(p)),
            Self::Curve(a, b, p) => Self::Curve(go(a), go(b), go(p)),
            Self::Close => Self::Close,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Mark {
    Line {
        steps: Vec<Step>,
        width: f64,
        dash: Vec<f64>,
    },
    Area(Vec<Step>),
    EvenOdd(Vec<Step>),
    Text(Words, bool),
    Letters {
        text: String,
        place: [f64; 6],
    },
    Shade {
        steps: Vec<Step>,
        gray: f64,
    },
    Clip(Vec<Step>),
    Free,
}

#[derive(Clone, Debug, Default)]
pub struct Plot {
    pub width: f64,
    pub height: f64,
    pub marks: Vec<Mark>,
    pub title: Option<String>,
    pub source: Option<String>,
    pub about: Vec<String>,
    pub smooth: bool,
}

impl Plot {
    #[must_use]
    pub fn of(sheet: &Sheet) -> Self {
        Self {
            width: sheet.width,
            height: sheet.height,
            marks: marks(sheet),
            title: sheet.title.clone(),
            source: sheet.source.clone(),
            about: Vec::new(),
            smooth: false,
        }
    }
}

fn swept(path: &Path2, sweep: f64, out: &mut Vec<Step>) {
    if !sweep.is_finite() || sweep.abs() < 1e-12 {
        return;
    }
    let sweep = sweep.clamp(-std::f64::consts::TAU, std::f64::consts::TAU);
    let mut parts = 1_u32;
    while parts < 64 && sweep.abs() / f64::from(parts) > FRAC_PI_2 + 1e-9 {
        parts += 1;
    }
    let step = sweep / f64::from(parts);
    let reach = 4.0 / 3.0 * (step / 4.0).tan();
    let slope = |t: f64| match path {
        Path2::Arc { center, radius, .. } => {
            let way = center.way(path.at(t));
            P2::new(-way.y * radius, way.x * radius)
        }
        Path2::Ellipse {
            major, ratio, from, ..
        } => {
            let (sin, cos) = sweep.mul_add(t, *from).sin_cos();
            P2::default()
                .along(*major, -sin)
                .along(major.left(), ratio * cos)
        }
        _ => P2::default(),
    };
    for index in 0..parts {
        let (s, t) = (
            f64::from(index) / f64::from(parts),
            f64::from(index + 1) / f64::from(parts),
        );
        let end = path.at(t);
        out.push(Step::Curve(
            path.at(s).along(slope(s), reach),
            end.along(slope(t), -reach),
            end,
        ));
    }
}

fn piece(path: &Path2, out: &mut Vec<Step>) {
    match path {
        Path2::Line(_, b) => out.push(Step::Line(*b)),
        Path2::Arc { sweep, .. } | Path2::Ellipse { sweep, .. } => swept(path, *sweep, out),
        Path2::Bend(points) => {
            for bow in bows(points) {
                piece(&bow, out);
            }
        }
        Path2::Poly(points) => {
            let kept = crate::sight::poly::simplify_points(points.clone());
            out.extend(kept.iter().skip(1).map(|p| Step::Line(*p)));
        }
    }
}

#[must_use]
pub fn traced(path: &Path2) -> Vec<Step> {
    let mut out = vec![Step::Move(path.at(0.0))];
    piece(path, &mut out);
    if path.closed() {
        out.push(Step::Close);
    }
    out
}

fn area(points: &[P2]) -> Mark {
    let step = |(index, p): (usize, &P2)| {
        if index == 0 {
            Step::Move(*p)
        } else {
            Step::Line(*p)
        }
    };
    let steps = points.iter().enumerate().map(step).chain([Step::Close]);
    Mark::Area(steps.collect())
}

fn arrow(tip: P2, from: P2, size: f64) -> Mark {
    let way = tip.way(from);
    let base = tip.along(way, size);
    let half = size / 6.0;
    area(&[
        tip,
        base.along(way.left(), half),
        base.along(way.left(), -half),
    ])
}

fn thin(a: P2, b: P2, width: f64) -> Mark {
    Mark::Line {
        steps: vec![Step::Move(a), Step::Line(b)],
        width,
        dash: Vec::new(),
    }
}

pub(super) fn straight_len(steps: &[Step]) -> Option<f64> {
    match steps {
        [Step::Move(a), Step::Line(b)] => Some(a.to(*b)),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct SweepEdge {
    y_lo: f64,
    y_hi: f64,
    x_lo: f64,
    x_hi: f64,
    slope: f64,
}

#[derive(Clone, Copy)]
struct ActiveEdge {
    y_lo: f64,
    y_hi: f64,
    x_lo: f64,
    slope: f64,
    x: f64,
    ev_idx: usize,
}

fn edge_x(edge: &ActiveEdge, events: &[SweepEdge], level: f64) -> f64 {
    if edge.slope.is_finite() && edge.slope.abs() <= 1e6 {
        (level - edge.y_lo).mul_add(edge.slope, edge.x_lo)
    } else if let Some(ev) = events.get(edge.ev_idx) {
        let t = (level - ev.y_lo) / (ev.y_hi - ev.y_lo);
        (ev.x_hi - ev.x_lo).mul_add(t, ev.x_lo)
    } else {
        edge.x_lo
    }
}

fn push_sweep_edge(
    events: &mut Vec<SweepEdge>,
    edge: (P2, P2),
    basis: (P2, P2),
    limits: (f64, f64),
) {
    let (a, b) = edge;
    let (way, up) = basis;
    let (first_level, high) = limits;
    let va = a.dot(up);
    let vb = b.dot(up);
    let (y_lo, y_hi, p_lo, p_hi) = if va < vb {
        (va, vb, a, b)
    } else if vb < va {
        (vb, va, b, a)
    } else {
        return;
    };
    if y_hi <= first_level || y_lo >= high {
        return;
    }
    let x_lo = p_lo.dot(way);
    let x_hi = p_hi.dot(way);
    let slope = (x_hi - x_lo) / (y_hi - y_lo);
    events.push(SweepEdge {
        y_lo,
        y_hi,
        x_lo,
        x_hi,
        slope,
    });
}

fn sort_active_edges(active: &mut [ActiveEdge]) {
    let len = active.len();
    if len <= 1 {
        return;
    }
    let budget = len.saturating_mul(8);
    let mut work = 0_usize;
    let mut i = 1_usize;
    while i < len {
        let Some(key) = active.get(i).copied() else {
            break;
        };
        let mut j = i;
        while j > 0 {
            let Some(prev) = active.get(j - 1).copied() else {
                break;
            };
            if prev.x.total_cmp(&key.x).is_gt() {
                if let Some(slot) = active.get_mut(j) {
                    *slot = prev;
                }
                j -= 1;
                work += 1;
                if work > budget {
                    active.sort_by(|a, b| a.x.total_cmp(&b.x));
                    return;
                }
            } else {
                break;
            }
        }
        if j != i
            && let Some(slot) = active.get_mut(j)
        {
            *slot = key;
        }
        i += 1;
    }
}

fn step_active_edges(
    active: &mut Vec<ActiveEdge>,
    events: &[SweepEdge],
    cursor: &mut usize,
    level: f64,
) {
    let mut write = 0_usize;
    let mut sorted = true;
    let mut prev_x = f64::NEG_INFINITY;
    for read in 0..active.len() {
        let Some(cur) = active.get(read).copied() else {
            break;
        };
        if cur.y_hi > level {
            let nx = edge_x(&cur, events, level);
            if nx.total_cmp(&prev_x).is_lt() {
                sorted = false;
            }
            prev_x = nx;
            if write == read {
                if let Some(slot) = active.get_mut(write) {
                    slot.x = nx;
                }
            } else if let Some(slot) = active.get_mut(write) {
                *slot = ActiveEdge { x: nx, ..cur };
            }
            write += 1;
        }
    }
    active.truncate(write);
    while let Some(ev) = events.get(*cursor).copied() {
        if ev.y_lo > level {
            break;
        }
        let ev_idx = *cursor;
        *cursor += 1;
        if ev.y_hi <= level {
            continue;
        }
        let mut edge = ActiveEdge {
            y_lo: ev.y_lo,
            y_hi: ev.y_hi,
            x_lo: ev.x_lo,
            slope: ev.slope,
            x: 0.0,
            ev_idx,
        };
        let nx = edge_x(&edge, events, level);
        if nx.total_cmp(&prev_x).is_lt() {
            sorted = false;
        }
        prev_x = nx;
        edge.x = nx;
        active.push(edge);
    }
    if !sorted {
        sort_active_edges(active);
    }
}

fn hatch_pass(
    edges: &[(P2, P2)],
    turn: f64,
    gap: f64,
    shift: f64,
    width: f64,
    out: &mut Vec<Mark>,
) {
    if edges.is_empty() || !gap.is_finite() || gap <= 0.0 {
        return;
    }
    let way = P2::new(turn.cos(), turn.sin());
    let up = way.left();
    let (low, high) = edges
        .iter()
        .map(|(a, _)| a.dot(up))
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let first_level = ((low - shift) / gap).ceil().mul_add(gap, shift) + 1e-7;
    if !first_level.is_finite() || first_level >= high {
        return;
    }
    let mut events = Vec::with_capacity(edges.len());
    for &edge in edges {
        push_sweep_edge(&mut events, edge, (way, up), (first_level, high));
    }
    events.sort_by(|a, b| a.y_lo.total_cmp(&b.y_lo));
    let mut active: Vec<ActiveEdge> = Vec::with_capacity(64);
    let mut cursor = 0_usize;
    let mut level = first_level;
    while level < high {
        step_active_edges(&mut active, &events, &mut cursor, level);
        let base = P2::default().along(up, level);
        for &[from, to] in active.as_chunks::<2>().0 {
            out.push(thin(base.along(way, from.x), base.along(way, to.x), width));
        }
        level += gap;
    }
}

fn hatch(hatch: &Hatch, width: f64, out: &mut Vec<Mark>) {
    if !hatch.gap.is_finite() || hatch.gap <= 1e-4 {
        let mut steps = Vec::new();
        for points in &hatch.loops {
            let mut ring = points.clone();
            ring.extend(points.first().copied());
            let mut started = false;
            for bow in bows(&ring) {
                let part = traced(&bow);
                if started {
                    steps.extend(part.into_iter().skip(1));
                } else {
                    started = true;
                    steps.extend(part);
                }
            }
            if started {
                steps.push(Step::Close);
            }
        }
        if !steps.is_empty() {
            out.push(Mark::EvenOdd(steps));
        }
        return;
    }
    let mut edges: Vec<(P2, P2)> = Vec::new();
    for points in &hatch.loops {
        let mut ring = points.clone();
        ring.extend(points.first().copied());
        for bow in bows(&ring) {
            let count = if matches!(bow, Path2::Line(..)) {
                1
            } else {
                48
            };
            edges.extend((0..count).map(|index| {
                let at = |index: u32| bow.at(f64::from(index) / f64::from(count));
                (at(index), at(index + 1))
            }));
        }
    }
    let shift = hatch.shift_along(hatch.turn, hatch.gap);
    hatch_pass(&edges, hatch.turn, hatch.gap, shift, width, out);
    if hatch.cross {
        let turn2 = hatch.turn + FRAC_PI_2;
        hatch_pass(
            &edges,
            turn2,
            hatch.gap,
            hatch.shift_along(turn2, hatch.gap),
            width,
            out,
        );
    }
}

fn put(item: &Item, look: &Look, out: &mut Vec<Mark>) {
    match item {
        Item::Stroke(stroke) => out.push(Mark::Line {
            steps: traced(&stroke.path),
            width: look.pen(stroke.ink).width,
            dash: look.pen(stroke.ink).dash.clone(),
        }),
        Item::Words(words) => {
            out.extend(words.split().into_iter().map(|one| Mark::Text(one, true)))
        }
        Item::Dim(dim) => {
            let dim_width = look.pen(Ink::Dim).width;
            out.extend(dim.lines().into_iter().map(|(a, b)| thin(a, b, dim_width)));
            out.extend(dim.arrows().map(|(tip, from)| arrow(tip, from, dim.head())));
            out.extend(
                dim.words()
                    .split()
                    .into_iter()
                    .map(|one| Mark::Text(one, true)),
            );
        }
        Item::Lead(lead) => {
            let dim_width = look.pen(Ink::Dim).width;
            for pair in lead.points.windows(2) {
                if let [a, b] = *pair {
                    out.push(thin(a, b, dim_width));
                }
            }
            match *lead.points.as_slice() {
                [tip, ..] if lead.dot => out.push(Mark::Area(traced(&Path2::Arc {
                    center: tip,
                    radius: 0.5,
                    from: 0.0,
                    sweep: std::f64::consts::TAU,
                }))),
                [tip, from, ..] => out.push(arrow(tip, from, lead.arrow)),
                _ => {}
            }
        }
        Item::Fill(points) => out.push(area(points)),
        Item::Shade { points, gray } => {
            let step = |(index, p): (usize, &P2)| {
                if index == 0 {
                    Step::Move(*p)
                } else {
                    Step::Line(*p)
                }
            };
            let steps = points.iter().enumerate().map(step).chain([Step::Close]);
            out.push(Mark::Shade {
                steps: steps.collect(),
                gray: *gray,
            });
        }
        Item::Sign(sign) => {
            for part in sign.placed() {
                put(&part, look, out);
            }
        }
        Item::Angle(angle) => {
            for part in angle.parts() {
                put(&part, look, out);
            }
        }
        Item::Radius(radius) => {
            for part in radius.parts() {
                put(&part, look, out);
            }
        }
        Item::Arrow { tip, from } => out.push(arrow(*tip, *from, ARROW)),
        Item::Hatch(found) => hatch(found, look.pen(Ink::Hatch).width, out),
    }
}

fn knockout_marks(out: &mut Vec<Mark>, start: usize, knockout: &Knockout) {
    let tail: Vec<Mark> = out.drain(start..).collect();
    for mark in tail {
        if let Mark::Line { steps, width, dash } = &mark
            && let [Step::Move(a), Step::Line(b)] = steps.as_slice()
            && let Some(pieces) = knockout.clip_line(*a, *b)
        {
            for (p, q) in pieces {
                out.push(Mark::Line {
                    steps: vec![Step::Move(p), Step::Line(q)],
                    width: *width,
                    dash: dash.clone(),
                });
            }
        } else {
            out.push(mark);
        }
    }
}

fn marks(sheet: &Sheet) -> Vec<Mark> {
    let mut out = Vec::new();
    for item in &sheet.frame {
        put(item, &sheet.look, &mut out);
    }
    for mark in &mut out {
        if let Mark::Text(_, halo) = mark {
            *halo = false;
        }
    }
    let knockout = Knockout::from_items(&sheet.items);
    for item in &sheet.items {
        let before = out.len();
        put(item, &sheet.look, &mut out);
        if matches!(item, Item::Hatch(found) if found.gap.is_finite() && found.gap > 1e-4)
            && !knockout.is_empty()
        {
            knockout_marks(&mut out, before, &knockout);
        }
    }
    out
}

#[cfg(test)]
#[path = "page.test.rs"]
mod tests;
