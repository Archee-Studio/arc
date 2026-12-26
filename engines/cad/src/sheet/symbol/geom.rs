use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::sync::Arc;

use arc_design::{Quantity, Value};

use super::xform::{
    Ring, Xform, circle_loop, clip_ops, copy_xforms, fillet_ring, item_xform, mirror_xforms,
    sample_loop, transform_ops,
};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Hatch, Item};
use crate::section::Loop;

const MAX_DEPTH: usize = 16;
const DEFAULT_GAP: f64 = 2.5;
const EPS: f64 = 1e-9;

fn norm_pi(angle: f64) -> f64 {
    let shifted = (angle + FRAC_PI_2).rem_euclid(PI) - FRAC_PI_2;
    if (shifted - FRAC_PI_2).abs() < EPS {
        -FRAC_PI_2
    } else {
        shifted
    }
}

#[derive(Clone, Debug)]
pub(super) struct HatchSpec {
    pub(super) turn: f64,
    pub(super) gap: f64,
    pub(super) cross: bool,
    pub(super) solid: bool,
}

#[derive(Clone, Debug)]
pub(super) enum DrawOp {
    Stroke { stroke: Stroke, past: f64 },
    Mask(Vec<P2>),
    Hatch { loops: Vec<Loop>, spec: HatchSpec },
}

#[derive(Clone, Debug, Default)]
pub(in crate::sheet) struct SymbolLayer {
    pub(super) ops: Vec<DrawOp>,
    pub(super) owners: Vec<Option<Arc<str>>>,
}

impl SymbolLayer {
    pub(in crate::sheet) fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    pub(super) fn extend(&mut self, other: Self) {
        let len = other.ops.len();
        self.ops.extend(other.ops);
        let start = self.owners.len();
        self.owners.extend(other.owners);
        if self.owners.len() < start + len {
            self.owners.resize(start + len, None);
        }
    }

    pub(super) fn extend_owned(&mut self, other: Self, owner: &Arc<str>) {
        let len = other.ops.len();
        self.ops.extend(other.ops);
        self.owners
            .extend(std::iter::repeat_n(Some(Arc::clone(owner)), len));
    }

    pub(in crate::sheet) fn push_stroke(&mut self, ink: Ink, path: Path2, past: f64) {
        self.ops.push(DrawOp::Stroke {
            stroke: Stroke { ink, path },
            past,
        });
        self.owners.push(None);
    }

    pub(in crate::sheet) fn push_mask(&mut self, points: Vec<P2>) {
        if points.len() >= 3 {
            self.ops.push(DrawOp::Mask(points));
            self.owners.push(None);
        }
    }

    pub(super) fn align_hatches(&mut self, target: f64) {
        let target_n = norm_pi(target);
        let tol = 2.0_f64.to_radians();
        let alt = [
            FRAC_PI_4,
            -FRAC_PI_4,
            std::f64::consts::FRAC_PI_6,
            -std::f64::consts::FRAC_PI_6,
            std::f64::consts::FRAC_PI_3,
            -std::f64::consts::FRAC_PI_3,
        ];
        let mut first_raw: Option<f64> = None;
        let mut placed: Vec<(Option<Arc<str>>, f64)> = Vec::new();
        for (idx, op) in self.ops.iter_mut().enumerate() {
            let DrawOp::Hatch { spec, .. } = op else {
                continue;
            };
            if spec.solid || spec.gap <= EPS {
                continue;
            }
            let cur = norm_pi(spec.turn);
            let owner = self.owners.get(idx).cloned().flatten();
            let base = *first_raw.get_or_insert(cur);
            let rel = norm_pi(cur - base);
            let desired = if placed.is_empty() || rel.abs() <= tol {
                target_n
            } else {
                norm_pi(target_n + rel)
            };
            let delta = norm_pi(desired - cur);
            let mut next = if delta.abs() <= tol { cur } else { desired };
            let collides = |cand: f64| {
                placed.iter().any(|(prev_owner, prev_ang)| {
                    let distinct = match (&owner, prev_owner) {
                        (Some(a), Some(b)) => a != b,
                        _ => !placed.is_empty() && rel.abs() > tol,
                    };
                    distinct && norm_pi(cand - *prev_ang).abs() <= tol
                })
            };
            if !placed.is_empty() && collides(next) {
                if let Some(&pick) = alt.iter().find(|&&cand| !collides(norm_pi(cand))) {
                    next = norm_pi(pick);
                } else {
                    next = norm_pi(target_n + FRAC_PI_2);
                }
            }
            spec.turn = norm_pi(next);
            placed.push((owner, spec.turn));
        }
    }

    pub(super) fn emit_faces(&self, map: &dyn Fn(P2) -> P2, out: &mut Vec<(Arc<str>, P2)>) {
        for (op, owner) in self.ops.iter().zip(&self.owners) {
            if let (DrawOp::Hatch { loops, .. }, Some(owner)) = (op, owner)
                && let Some((at, _)) = loops.first().and_then(|ring| ring.first())
            {
                out.push((Arc::clone(owner), map(*at)));
            }
        }
    }

    pub(super) fn emit(&self, map: &dyn Fn(P2) -> P2, scale: f64, turn: f64, out: &mut Vec<Item>) {
        let map_path = |path: &Path2| -> Path2 {
            match path {
                Path2::Line(a, b) => Path2::Line(map(*a), map(*b)),
                Path2::Arc {
                    center,
                    radius,
                    from,
                    sweep,
                } => Path2::Arc {
                    center: map(*center),
                    radius: radius * scale,
                    from: from + turn,
                    sweep: *sweep,
                },
                Path2::Ellipse {
                    center,
                    major,
                    ratio,
                    from,
                    sweep,
                } => {
                    let o = map(P2::default());
                    let m = map(*major);
                    Path2::Ellipse {
                        center: map(*center),
                        major: P2::new(m.x - o.x, m.y - o.y),
                        ratio: *ratio,
                        from: *from,
                        sweep: *sweep,
                    }
                }
                Path2::Bend(pts) => Path2::Bend(pts.iter().map(|(p, b)| (map(*p), *b)).collect()),
                Path2::Poly(pts) => Path2::Poly(pts.iter().map(|p| map(*p)).collect()),
            }
        };
        for op in &self.ops {
            match op {
                DrawOp::Stroke { stroke, past } => {
                    let mut path = map_path(&stroke.path);
                    if *past > EPS
                        && let Path2::Line(a, b) = path
                        && a.to(b) > EPS
                    {
                        let way = a.way(b);
                        path = Path2::Line(a.along(way, -*past), b.along(way, *past));
                    }
                    out.push(Item::Stroke(Stroke {
                        ink: stroke.ink,
                        path,
                    }));
                }
                DrawOp::Mask(points) => {
                    out.push(Item::Shade {
                        points: points.iter().map(|p| map(*p)).collect(),
                        gray: 1.0,
                    });
                }
                DrawOp::Hatch { loops, spec } => {
                    let mapped: Vec<Loop> = loops
                        .iter()
                        .map(|ring| ring.iter().map(|(p, b)| (map(*p), *b)).collect())
                        .collect();
                    out.push(Item::Hatch(Hatch {
                        loops: mapped,
                        turn: spec.turn + turn,
                        gap: if spec.solid { 0.0 } else { spec.gap },
                        cross: spec.cross,
                        phase: 0.0,
                        origin: map(P2::default()),
                    }));
                }
            }
        }
    }
}

pub(super) fn parse_ink(value: Option<&Value>) -> Option<Ink> {
    let Some(raw) = value else {
        return Some(Ink::Outline);
    };
    let name = raw.text()?;
    match name.to_ascii_lowercase().as_str() {
        "outline" => Some(Ink::Outline),
        "hidden" => Some(Ink::Hidden),
        "center" | "centre" => Some(Ink::Center),
        "thin" => Some(Ink::Thin),
        "dim" => Some(Ink::Dim),
        "frame" => Some(Ink::Frame),
        "cut" => Some(Ink::Cut),
        "phantom" => Some(Ink::Phantom),
        "none" => None,
        _ => Some(Ink::Outline),
    }
}

pub(super) fn length_of(value: Option<&Value>) -> Option<f64> {
    value
        .and_then(Value::number)
        .map(|q| q.base)
        .filter(|v| v.is_finite())
}

pub(super) fn angle_of(value: Option<&Value>) -> Option<f64> {
    value
        .and_then(Value::number)
        .and_then(Quantity::angle)
        .filter(|v| v.is_finite())
}

pub(super) fn point2(value: &Value) -> Option<P2> {
    let Value::List(items) = value else {
        return None;
    };
    let x = length_of(items.first())?;
    let y = length_of(items.get(1))?;
    Some(P2::new(x, y))
}

#[derive(Clone, Copy)]
pub(super) struct VertexSpec {
    pub(super) at: P2,
    pub(super) r: f64,
    pub(super) bulge: f64,
}

fn vertex_spec(value: &Value) -> Option<VertexSpec> {
    match value {
        Value::List(items) => {
            let x = length_of(items.first())?;
            let y = length_of(items.get(1))?;
            let r = length_of(items.get(2)).unwrap_or(0.0).max(0.0);
            Some(VertexSpec {
                at: P2::new(x, y),
                r,
                bulge: 0.0,
            })
        }
        Value::Record(_) => {
            let at = value.field("at").and_then(point2)?;
            let r = length_of(value.field("r")).unwrap_or(0.0).max(0.0);
            let bulge = length_of(value.field("bulge")).unwrap_or(0.0);
            Some(VertexSpec { at, r, bulge })
        }
        _ => None,
    }
}

fn parse_points(value: Option<&Value>) -> Vec<VertexSpec> {
    let Some(Value::List(items)) = value else {
        return Vec::new();
    };
    items.iter().filter_map(vertex_spec).collect()
}

fn parse_hatch(value: Option<&Value>) -> Option<HatchSpec> {
    let raw = value?;
    match raw {
        Value::Flag(false) => None,
        Value::Flag(true) => Some(HatchSpec {
            turn: FRAC_PI_4,
            gap: DEFAULT_GAP,
            cross: false,
            solid: false,
        }),
        Value::Number(q) => Some(HatchSpec {
            turn: Quantity::angle(q)?,
            gap: DEFAULT_GAP,
            cross: false,
            solid: false,
        }),
        Value::Record(_) => Some(HatchSpec {
            turn: angle_of(raw.field("turn")).unwrap_or(FRAC_PI_4),
            gap: length_of(raw.field("gap"))
                .filter(|g| *g >= 0.0)
                .unwrap_or(DEFAULT_GAP),
            cross: raw.field("cross").and_then(Value::flag).unwrap_or(false),
            solid: raw.field("solid").and_then(Value::flag).unwrap_or(false),
        }),
        _ => None,
    }
}

struct StyleSpec {
    ink: Option<Ink>,
    past: f64,
    hide: bool,
    hatch: Option<HatchSpec>,
}

fn push_hide_hatch(ops: &mut Vec<DrawOp>, loops: Vec<Loop>, style: &StyleSpec) {
    if style.hide
        && let Some(outer) = loops.first()
    {
        let poly = sample_loop(outer);
        if poly.len() >= 3 {
            ops.push(DrawOp::Mask(poly));
        }
    }
    if let Some(spec) = &style.hatch
        && !loops.is_empty()
    {
        ops.push(DrawOp::Hatch {
            loops,
            spec: spec.clone(),
        });
    }
}

fn eval_line(value: &Value, line_val: &Value, style: &StyleSpec, ops: &mut Vec<DrawOp>) {
    let close = value.field("close").and_then(Value::flag).unwrap_or(false);
    let ring = if close { Ring::Closed } else { Ring::Open };
    let (loop_pts, paths) = fillet_ring(&parse_points(Some(line_val)), ring);
    if close && loop_pts.len() >= 3 {
        push_hide_hatch(ops, vec![loop_pts], style);
    }
    if let Some(ink) = style.ink {
        let past = if close { 0.0 } else { style.past };
        for path in paths {
            ops.push(DrawOp::Stroke {
                stroke: Stroke { ink, path },
                past,
            });
        }
    }
}

fn eval_circle(value: &Value, d: f64, style: &StyleSpec, ops: &mut Vec<DrawOp>) {
    let center = value.field("at").and_then(point2).unwrap_or_default();
    let radius = d * 0.5;
    push_hide_hatch(ops, vec![circle_loop(center, radius)], style);
    if let Some(ink) = style.ink {
        let path = Path2::Arc {
            center,
            radius,
            from: 0.0,
            sweep: TAU,
        };
        ops.push(DrawOp::Stroke {
            stroke: Stroke { ink, path },
            past: 0.0,
        });
    }
}

fn eval_arc(value: &Value, radius: f64, style: &StyleSpec, ops: &mut Vec<DrawOp>) {
    let Some(ink) = style.ink else {
        return;
    };
    let center = value.field("at").and_then(point2).unwrap_or_default();
    let from = angle_of(value.field("from")).unwrap_or(0.0);
    let to = angle_of(value.field("to")).unwrap_or(PI);
    let mut sweep = to - from;
    if sweep < 0.0 {
        sweep += TAU;
    }
    let path = Path2::Arc {
        center,
        radius,
        from,
        sweep,
    };
    ops.push(DrawOp::Stroke {
        stroke: Stroke { ink, path },
        past: 0.0,
    });
}

fn eval_area(rings: &[Value], style: &StyleSpec, ops: &mut Vec<DrawOp>) {
    let mut loops = Vec::new();
    for ring_val in rings {
        if let Some(d) = length_of(ring_val.field("circle"))
            && d > EPS
        {
            let center = ring_val.field("at").and_then(point2).unwrap_or_default();
            loops.push(circle_loop(center, d * 0.5));
        } else {
            let (loop_pts, _) = fillet_ring(&parse_points(Some(ring_val)), Ring::Closed);
            if loop_pts.len() >= 3 {
                loops.push(loop_pts);
            }
        }
    }
    push_hide_hatch(ops, loops.clone(), style);
    let Some(ink) = style.ink else {
        return;
    };
    for ring in &loops {
        let n = ring.len();
        for i in 0..n {
            let (Some(&(a, b)), Some(&(c, _))) = (ring.get(i), ring.get((i + 1) % n)) else {
                continue;
            };
            if a.to(c) <= EPS {
                continue;
            }
            let path = if b.abs() > EPS {
                crate::flat::bow(a, c, b)
            } else {
                Path2::Line(a, c)
            };
            ops.push(DrawOp::Stroke {
                stroke: Stroke { ink, path },
                past: 0.0,
            });
        }
    }
}

fn eval_prim(value: &Value, depth: usize) -> Vec<DrawOp> {
    if let Some(Value::List(items)) = value.field("group") {
        let mut inner = Vec::new();
        eval_list_into(items, depth + 1, &mut inner);
        let xf = item_xform(value);
        let mut placed = Vec::new();
        transform_ops(&inner, xf, &mut placed);
        if let Some(clip_val) = value.field("clip") {
            let clip_pts: Vec<P2> = parse_points(Some(clip_val))
                .into_iter()
                .map(|v| xf.apply(v.at))
                .collect();
            return clip_ops(placed, &clip_pts);
        }
        return placed;
    }
    let style = StyleSpec {
        ink: parse_ink(value.field("ink")),
        past: length_of(value.field("past")).unwrap_or(0.0).max(0.0),
        hide: value.field("hide").and_then(Value::flag).unwrap_or(false),
        hatch: parse_hatch(value.field("hatch")),
    };
    let mut ops = Vec::new();
    if let Some(line_val) = value.field("line") {
        eval_line(value, line_val, &style, &mut ops);
    } else if let Some(d) = length_of(value.field("circle"))
        && d > EPS
    {
        eval_circle(value, d, &style, &mut ops);
    } else if let Some(radius) = length_of(value.field("arc"))
        && radius > EPS
    {
        eval_arc(value, radius, &style, &mut ops);
    } else if let Some(Value::List(rings)) = value.field("area") {
        eval_area(rings, &style, &mut ops);
    }
    ops
}

fn eval_list_into(items: &[Value], depth: usize, out: &mut Vec<DrawOp>) {
    if depth > MAX_DEPTH {
        return;
    }
    for value in items {
        let base = eval_prim(value, depth);
        if base.is_empty() {
            continue;
        }
        for copy_xf in copy_xforms(value) {
            for mir_xf in mirror_xforms(value) {
                transform_ops(&base, copy_xf.then(mir_xf), out);
            }
        }
    }
}

pub(super) fn eval_items(value: &Value, xf: Xform) -> SymbolLayer {
    let Value::List(items) = value else {
        return SymbolLayer::default();
    };
    let mut local = Vec::new();
    eval_list_into(items, 0, &mut local);
    let mut ops = Vec::with_capacity(local.len());
    transform_ops(&local, xf, &mut ops);
    let owners = vec![None; ops.len()];
    SymbolLayer { ops, owners }
}
