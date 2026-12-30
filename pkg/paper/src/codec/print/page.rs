use std::f64::consts::FRAC_PI_2;

pub(crate) use crate::ink::flat::{Ink, P2, Path2, bows};
pub(crate) use crate::ink::paper::{ARROW, Hatch, Item, Look, Sheet, Words};
pub(crate) use crate::project::hatch::clear::knockout::Knockout;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Step {
    Move(P2),
    Line(P2),
    Curve(P2, P2, P2),
    Close,
}

#[derive(Clone, Debug)]
pub(crate) enum Mark {
    Line {
        steps: Vec<Step>,
        width: f64,
        dash: Vec<f64>,
    },
    Area(Vec<Step>),
    EvenOdd(Vec<Step>),
    Text(Words, bool),
    Shade {
        steps: Vec<Step>,
        gray: f64,
    },
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Plot {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) marks: Vec<Mark>,
    pub(crate) source: Option<String>,
    pub(crate) about: Vec<String>,
    pub(crate) smooth: bool,
    pub(crate) lean: f64,
}

impl Plot {
    #[must_use]
    pub(crate) fn of(sheet: &Sheet) -> Self {
        Self {
            width: sheet.width,
            height: sheet.height,
            marks: marks(sheet),
            source: sheet.source.clone(),
            about: Vec::new(),
            smooth: false,
            lean: sheet.look.lean,
        }
    }
}

fn swept(path: &Path2, sweep: f64, out: &mut Vec<Step>) {
    if !sweep.is_finite() || sweep.abs() <= 1e-12 {
        return;
    }
    let mut parts = 1_u32;
    while parts < 1024 && sweep.abs() / f64::from(parts) > FRAC_PI_2 + 1e-9 {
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
            let kept = crate::project::view::sight::poly::simplify_points(points.clone());
            out.extend(kept.iter().skip(1).map(|p| Step::Line(*p)));
        }
    }
}

#[must_use]
pub(crate) fn traced(path: &Path2) -> Vec<Step> {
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

pub(crate) fn straight_len(steps: &[Step]) -> Option<f64> {
    match steps {
        [Step::Move(a), Step::Line(b)] => Some(a.to(*b)),
        _ => None,
    }
}

const MAX_HATCH_LINES: usize = 50_000;

fn hatch_pass(
    edges: &[(P2, P2)],
    turn: f64,
    gap: f64,
    shift: f64,
    width: f64,
    out: &mut Vec<Mark>,
) {
    if !gap.is_finite() || gap <= 0.0 || !shift.is_finite() || !turn.is_finite() {
        return;
    }
    let way = P2::new(turn.cos(), turn.sin());
    let up = way.left();
    let finite_p = |p: P2| p.x.is_finite() && p.y.is_finite();
    let highs = edges
        .iter()
        .filter(|(a, b)| finite_p(*a) && finite_p(*b))
        .map(|(a, _)| a.dot(up));
    let (low, high) = highs.fold((f64::MAX, f64::MIN), |(low, high), v| {
        (low.min(v), high.max(v))
    });
    let mut level = ((low - shift) / gap).ceil().mul_add(gap, shift) + 1e-7;
    let mut iters = 0_usize;
    while level.is_finite() && level < high && iters < MAX_HATCH_LINES {
        let mut hits: Vec<f64> = edges
            .iter()
            .filter(|(a, b)| finite_p(*a) && finite_p(*b))
            .filter_map(|(a, b)| {
                let (s, t) = (a.dot(up) - level, b.dot(up) - level);
                if (s > 0.0) == (t > 0.0) {
                    return None;
                }
                let hit = a.mix(*b, s / (s - t)).dot(way);
                hit.is_finite().then_some(hit)
            })
            .collect();
        hits.sort_by(f64::total_cmp);
        for pair in hits.chunks(2) {
            if let [from, to] = *pair {
                let at = |s: f64| P2::default().along(way, s).along(up, level);
                out.push(thin(at(from), at(to), width));
            }
        }
        iters += 1;
        let next = level + gap;
        if !next.is_finite() || next <= level {
            break;
        }
        level = next;
    }
}

fn hatch(hatch: &Hatch, width: f64, out: &mut Vec<Mark>) {
    if !hatch.gap.is_finite() || hatch.gap <= 1e-4 || !hatch.turn.is_finite() {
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

pub(crate) fn pen_width(look: &Look, ink: Ink) -> f64 {
    let width = look.pen(ink).width;
    let outline = look.pen(Ink::Outline).width;
    if outline <= 0.55
        && matches!(
            ink,
            Ink::Thin | Ink::Hidden | Ink::Center | Ink::Dim | Ink::Hatch
        )
        && (width - 0.25).abs() < 1e-3
    {
        0.18
    } else {
        width
    }
}

fn put(item: &Item, look: &Look, out: &mut Vec<Mark>) {
    match item {
        Item::Stroke(stroke) => out.push(Mark::Line {
            steps: traced(&stroke.path),
            width: pen_width(look, stroke.ink),
            dash: look.pen(stroke.ink).dash.clone(),
        }),
        Item::Words(words) => {
            out.extend(words.split().into_iter().map(|one| Mark::Text(one, true)))
        }
        Item::Dim(dim) => {
            let dim_width = pen_width(look, Ink::Dim);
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
            let dim_width = pen_width(look, Ink::Dim);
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
        Item::Hatch(found) => hatch(found, pen_width(look, Ink::Hatch), out),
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
        if matches!(item, Item::Hatch(found) if found.gap.is_finite() && found.gap > 1e-4 && found.turn.is_finite())
            && !knockout.is_empty()
        {
            knockout_marks(&mut out, before, &knockout);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{P2, Path2, traced};

    #[test]
    fn non_finite_sweep_does_not_hang() {
        let inf_arc = Path2::Arc {
            center: P2::default(),
            radius: 10.0,
            from: 0.0,
            sweep: f64::INFINITY,
        };
        let steps = traced(&inf_arc);
        assert_eq!(steps.len(), 1);
        let nan_arc = Path2::Arc {
            center: P2::default(),
            radius: 10.0,
            from: 0.0,
            sweep: f64::NAN,
        };
        assert_eq!(traced(&nan_arc).len(), 1);
    }

    #[test]
    fn pen_width_narrows_secondary_lines_for_standard_outline() {
        use super::{Ink, Look, pen_width};
        let look = Look::usual();
        assert!((pen_width(&look, Ink::Outline) - 0.5).abs() < 1e-6);
        assert!((pen_width(&look, Ink::Thin) - 0.18).abs() < 1e-6);
        assert!((pen_width(&look, Ink::Hidden) - 0.18).abs() < 1e-6);
        assert!((pen_width(&look, Ink::Center) - 0.18).abs() < 1e-6);
        assert!((pen_width(&look, Ink::Dim) - 0.18).abs() < 1e-6);
        assert!((pen_width(&look, Ink::Hatch) - 0.18).abs() < 1e-6);
    }
}
