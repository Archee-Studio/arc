use arc_design::{Design, Node, Value};

use super::board::{Board, LEFT, Pen, Side, Spot, TEXT, spot};
use super::library;
use super::tongue::Tongue;

const WIDE: f64 = 52.0;
const TALL: f64 = 70.0;
const SMALL: f64 = 34.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    Cut(String),
    Whole(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Bold,
    Thin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    pub line: Line,
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub path: String,
    pub lines: Vec<Trace>,
    pub faces: Vec<Vec<[f64; 2]>>,
    pub web: Option<f64>,
}

fn cast(node: &Node) -> bool {
    node.hint("cad", "kind").and_then(Value::text) == Some("cast")
}

#[must_use]
pub fn wants(design: &Design) -> Vec<Want> {
    let mut out = Vec::new();
    let mut known: Vec<&str> = Vec::new();
    for node in design.root.walk() {
        if cast(node) {
            out.push(Want::Cut(node.path.clone()));
        }
        if !node.nodes.iter().any(cast) {
            continue;
        }
        for inner in node.nodes.iter().filter(|inner| !cast(inner)) {
            let name = inner.fact("name").and_then(Value::text);
            let shaped = !inner.poses.is_empty() && inner.walk().any(|piece| piece.solid);
            let Some(name) = name.filter(|_| shaped && library(inner)) else {
                continue;
            };
            if !known.contains(&name) {
                known.push(name);
                out.push(Want::Whole(inner.path.clone()));
            }
        }
    }
    out
}

impl View {
    fn reach(&self) -> Option<([f64; 2], [f64; 2])> {
        let points = self.lines.iter().flat_map(|trace| &trace.points);
        points.fold(None, |known, p| {
            let (low, high) = known.unwrap_or((*p, *p));
            Some((
                [low[0].min(p[0]), low[1].min(p[1])],
                [high[0].max(p[0]), high[1].max(p[1])],
            ))
        })
    }

    fn runs(&self, way: usize, at: f64) -> Vec<(f64, f64)> {
        let mut cuts: Vec<f64> = Vec::new();
        for ring in &self.faces {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let ([ax, ay], [bx, by]) = (*a, *b);
                let (a, b) = if way == 0 {
                    ((ax, ay), (bx, by))
                } else {
                    ((ay, ax), (by, bx))
                };
                if (a.1 > at) != (b.1 > at) {
                    cuts.push((b.0 - a.0).mul_add((at - a.1) / (b.1 - a.1), a.0));
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        let pairs = cuts.as_chunks::<2>().0.iter();
        pairs.map(|[a, b]| (*a, *b)).collect()
    }

    fn drawn(&self, board: &mut Board, place: &dyn Fn([f64; 2]) -> Spot) {
        for trace in &self.lines {
            let pen = match trace.line {
                Line::Bold => Pen::Bold,
                Line::Thin => Pen::Thin,
            };
            let points: Vec<Spot> = trace.points.iter().map(|p| place(*p)).collect();
            board.trail(pen, &points);
        }
        let closed = |ring: &Vec<[f64; 2]>| {
            let points = ring.iter().chain(ring.first());
            points.map(|p| place(*p)).collect()
        };
        let rings: Vec<Vec<Spot>> = self.faces.iter().map(closed).collect();
        if !rings.is_empty() {
            board.hatch(&rings, LEFT);
        }
    }
}

pub(super) fn whole(view: &View) -> Option<Board> {
    let (low, high) = view.reach()?;
    let (wide, tall) = (high[0] - low[0], high[1] - low[1]);
    let scale = SMALL / wide.max(tall).max(1e-6);
    let mut board = Board::new(wide.mul_add(scale, 4.0), tall.mul_add(scale, 4.0));
    let place = |[x, y]: [f64; 2]| {
        spot(
            (x - low[0]).mul_add(scale, 2.0),
            (high[1] - y).mul_add(scale, 2.0),
        )
    };
    view.drawn(&mut board, &place);
    Some(board)
}

pub(super) fn cut(views: &[&View], tongue: Tongue) -> Option<Board> {
    let reach = views.iter().filter_map(|view| view.reach());
    let sizes = reach.map(|(low, high)| (high[0] - low[0], high[1] - low[1]));
    let (wide, tall) = sizes.fold((1e-6, 1e-6), |(wide, tall): (f64, f64), size| {
        (wide.max(size.0), tall.max(size.1))
    });
    let scale = (WIDE / wide).min(TALL / tall);
    let mut board = Board::new(165.0, tall.mul_add(scale, 26.0));
    let mut from = 15.0;
    for view in views {
        let (low, high) = view.reach()?;
        let top = 12.0;
        let x = |x: f64| (x - low[0]).mul_add(scale, from);
        let y = |y: f64| (high[1] - y).mul_add(scale, top);
        view.drawn(&mut board, &|p| spot(x(p[0]), y(p[1])));
        let ends = (x(low[0]), x(high[0]));
        if let Some(thick) = view.web {
            let level = f64::midpoint(low[1], high[1]);
            if let Some((a, _)) = view.runs(0, level).first() {
                let tip = spot(x(f64::midpoint(low[0], *a)), y(level));
                let end = spot(x(*a) + 14.0, y(level) - 7.0);
                board.trail(Pen::Thin, &[tip, end, spot(end.x + 10.0, end.y)]);
                board.tip(tip, end, 2.0);
                let text = format!("t = {}", tongue.digits(thick));
                board.word(text, TEXT, vec![(spot(end.x, end.y - 0.9), Side::Left)]);
            }
        } else {
            sized(view, &mut board, (&x, &y), (low, high), tongue);
        }
        let foot = y(low[1]);
        let text = tongue.digits(high[0] - low[0]);
        board.across(ends, (foot, foot + 8.0), text);
        from = ends.1 + 32.0;
    }
    Some(board)
}

type Place<'p> = &'p dyn Fn(f64) -> f64;

fn sized(
    view: &View,
    board: &mut Board,
    (x, y): (Place<'_>, Place<'_>),
    (low, high): ([f64; 2], [f64; 2]),
    tongue: Tongue,
) {
    let near = |value: f64| tongue.digits((value * 10.0).round() / 10.0);
    let tall = high[1] - low[1];
    let levels = [0.35, 0.5, 0.65].map(|part| part * tall + low[1]);
    let walls = levels.iter().filter_map(|level| {
        let runs = view.runs(0, *level);
        runs.first().map(|(a, b)| (b - a, *a, *b, *level))
    });
    if let Some((thick, a, b, level)) = walls.min_by(|a, b| a.0.total_cmp(&b.0)) {
        let text = near(thick);
        board.across((x(a), x(b)), (y(level), y(level) + 0.01), text);
    }
    let side = x(low[0]);
    let mut known: Vec<(f64, f64)> = Vec::new();
    for level in [high[1] - 0.005 * tall, low[1] + 0.005 * tall] {
        let runs = view.runs(0, level);
        let Some((first, _)) = runs.first() else {
            continue;
        };
        let at = 0.04 * (high[0] - low[0]) + first;
        let runs = view.runs(1, at);
        let run = runs.into_iter().find(|(a, b)| *a < level && level < *b);
        let Some((a, b)) = run.filter(|(a, b)| b - a < 0.4 * tall) else {
            continue;
        };
        if !known.contains(&(a, b)) {
            known.push((a, b));
            board.upright((y(b), y(a)), (x(*first), side - 5.0), near(b - a));
        }
    }
    let edge = x(high[0]);
    board.upright((y(high[1]), y(low[1])), (edge, edge + 7.0), near(tall));
}

#[cfg(test)]
#[path = "view.test.rs"]
mod tests;
