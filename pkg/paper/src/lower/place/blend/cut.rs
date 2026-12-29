use std::f64::consts::TAU;

use crate::lower::kind::Bevel;
use arc_kernel::solid::{Body, FeatureKind, Outline, Pose, Shape, Trim, V3, Vertex};

use super::edge::{End, Run, Track};
use super::elem::{Feet, P, add};

const SKIN: f64 = 1e-3;
const PEEK: f64 = 2e-3;
const PARTS: [f64; 4] = [0.2, 0.5, 0.8, 0.97];
const OVERS: [f64; 3] = [0.4, 0.02, 0.0];
const MARCH: i32 = 48;
const HALVES: i32 = 32;

#[derive(Clone, Copy, Debug)]
pub(super) enum Size {
    Round(f64),
    Bevel(Bevel),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Short {
    Face,
    Meet,
    Slant,
    Fade,
    Axis,
}

pub(super) struct Strip {
    pub(super) run: Run,
    pub(super) feet: Feet,
    region: Vec<(P, f64)>,
    pub(super) reach: f64,
    pub(super) stops: [Stop; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Stop {
    Smooth,
    Wall,
    Free(f64),
}

fn far(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

pub(super) fn outline(points: &[(P, f64)]) -> Outline {
    let vertices = points.iter().map(|((x, y), bulge)| Vertex {
        x: *x,
        y: *y,
        bulge: *bulge,
    });
    Outline {
        vertices: vertices.collect(),
    }
}

pub(super) struct Site<'b> {
    pub(super) solid: &'b Body,
    pub(super) size: Size,
}

fn bevel_reach(cut: Bevel, turn: f64) -> f64 {
    cut.angle.map_or(cut.deep, |angle| {
        cut.along * angle.sin() / (turn.abs() + angle).sin()
    })
}

impl Site<'_> {
    pub(super) fn feet(&self, run: &Run) -> Option<Feet> {
        let wedge = &run.corner.wedge;
        match self.size {
            Size::Round(r) => wedge.round(r),
            Size::Bevel(cut) => Some(wedge.bevel(cut.along, bevel_reach(cut, wedge.angle()))),
        }
    }

    fn odd(&self, run: &Run, t: f64, q: P) -> bool {
        self.solid.contains(run.edge.point(t, q)) != run.corner.hollow
    }

    fn stations(run: &Run, pads: [f64; 2]) -> Vec<f64> {
        let [p0, p1] = pads;
        let (from, to) = (run.from + p0, run.to - p1);
        let mut out = vec![run.middle()];
        if to > from {
            let count = 24;
            out.extend((0..=count).map(|step| {
                let part = f64::from(step) / f64::from(count);
                (to - from).mul_add(part, from)
            }));
        }
        out
    }

    fn holds(&self, run: &Run, feet: &Feet, pads: [f64; 2]) -> bool {
        let wedge = &run.corner.wedge;
        let sides = [(wedge.a, feet.a), (wedge.b, feet.b)];
        Self::stations(run, pads).into_iter().all(|t| {
            sides.iter().all(|(elem, foot)| {
                PARTS.iter().all(|part| {
                    let p = elem.mix(wedge.k, *foot, *part);
                    let inner = elem.inner(p, wedge.into);
                    self.odd(run, t, add(p, inner, SKIN)) && !self.odd(run, t, add(p, inner, -SKIN))
                })
            })
        })
    }

    fn over(&self, run: &Run, feet: &Feet, reach: f64, pads: [f64; 2]) -> f64 {
        let wedge = &run.corner.wedge;
        let sides = [(wedge.a, feet.a), (wedge.b, feet.b)];
        let clear = |over: f64| {
            Self::stations(run, pads).into_iter().all(|t| {
                let corner = add(wedge.k, wedge.into, -over);
                !self.odd(run, t, corner)
                    && sides.iter().all(|(elem, foot)| {
                        [0.0, 0.5, 1.0].iter().all(|part| {
                            let p = elem.mix(wedge.k, *foot, *part);
                            let q = add(p, elem.inner(p, wedge.into), -over);
                            !self.odd(run, t, q)
                        })
                    })
            })
        };
        let sizes = OVERS.map(|over| over.min(0.25 * reach));
        sizes
            .into_iter()
            .find(|over| *over <= 0.0 || (clear(*over) && clear(0.5 * over)))
            .unwrap_or(0.0)
    }

    fn change((from, to): (f64, f64), sample: &dyn Fn(f64) -> bool) -> Option<f64> {
        if sample(from) {
            return Some(from);
        }
        let mut before = from;
        for step in 1..=MARCH {
            let part = f64::from(step) / f64::from(MARCH);
            let now = (to - from).mul_add(part * part, from);
            if sample(now) {
                let (mut low, mut high) = (before, now);
                for _ in 0..HALVES {
                    let middle = f64::midpoint(low, high);
                    if sample(middle) {
                        high = middle;
                    } else {
                        low = middle;
                    }
                }
                return Some(high);
            }
            before = now;
        }
        None
    }

    fn stop(&self, run: &Run, feet: &Feet, reach: f64, side: End) -> Result<Stop, Short> {
        let wedge = &run.corner.wedge;
        let (end, sign) = run.end(side);
        let long = |by: f64| run.edge.long(by) * sign;
        let mm = |t: f64| (t - end) / long(1.0);
        let sides = [(wedge.a, feet.a), (wedge.b, feet.b)];
        let deep = 4.0_f64.mul_add(reach, 2.0);
        let start = end - long(SKIN);
        let mut inner = vec![add(wedge.k, wedge.into, 0.05 * reach)];
        inner.extend(sides.iter().flat_map(|(elem, foot)| {
            [0.5, 0.9].map(|part| {
                let p = elem.mix(wedge.k, *foot, part);
                add(p, elem.inner(p, wedge.into), 0.02 * reach)
            })
        }));
        let mut more = 0.0_f64;
        let mut fades = false;
        for q in inner {
            match Self::change((start, end + long(deep)), &|s| !self.odd(run, s, q)) {
                Some(t) => more = more.max(mm(t)),
                None => fades = true,
            }
        }
        let mut walls: Vec<f64> = Vec::new();
        let outer = sides.iter().flat_map(|(elem, foot)| {
            [0.02, 0.4, 0.95].map(|part| {
                let p = elem.mix(wedge.k, *foot, part);
                add(p, elem.inner(p, wedge.into), -PEEK)
            })
        });
        let back = (0.5 * run.length()).min(reach);
        for q in outer {
            let found = Self::change((end - long(back), end + long(deep)), &|s| {
                self.odd(run, s, q)
            });
            walls.extend(found.map(mm));
        }
        let first = walls.iter().copied().reduce(f64::min);
        let limit = if fades { deep } else { more + PEEK };
        match first.filter(|wall| *wall < limit) {
            Some(_) if walls.iter().any(|wall| *wall < limit && wall.abs() > PEEK) => {
                Err(Short::Slant)
            }
            Some(_) => Ok(Stop::Wall),
            None if fades => Err(Short::Fade),
            None => Ok(Stop::Free(first.map_or(more + 0.02, |wall| {
                0.5_f64.mul_add((wall - more).min(0.04), more)
            }))),
        }
    }

    pub(super) fn strip(&self, run: &Run, smooth: [bool; 2]) -> Result<Strip, Short> {
        let feet = self.feet(run).ok_or(Short::Face)?;
        let k = run.corner.wedge.k;
        let reach = far(k, feet.a).max(far(k, feet.b));
        if matches!(run.edge.track, Track::Ring { .. }) && feet.a.1.min(feet.b.1) < 0.0 {
            return Err(Short::Axis);
        }
        let pad = |smooth: bool| {
            if run.full || smooth {
                run.edge.long(2.0 * SKIN)
            } else {
                run.edge.long(1.05 * reach)
            }
        };
        let pads = smooth.map(pad);
        if !self.holds(run, &feet, pads) {
            return Err(Short::Face);
        }
        let mut stops = [Stop::Smooth; 2];
        for ((stop, smooth), end) in stops.iter_mut().zip(smooth).zip(End::BOTH) {
            if !run.full && !smooth {
                *stop = self.stop(run, &feet, reach, end)?;
            }
        }
        let over = self.over(run, &feet, reach, pads);
        let region = run.corner.wedge.region(&feet, over).ok_or(Short::Face)?;
        Ok(Strip {
            run: *run,
            feet,
            region,
            reach,
            stops,
        })
    }

    pub(super) fn remains(&self, strip: &Strip) -> bool {
        let run = &strip.run;
        let pads = strip.stops.map(|stop| match stop {
            Stop::Smooth => run.edge.long(2.0 * SKIN),
            _ => run.edge.long(1.05 * strip.reach),
        });
        let wedge = &run.corner.wedge;
        let sides = [
            (wedge.a, strip.feet.a, wedge.toward.0),
            (wedge.b, strip.feet.b, wedge.toward.1),
        ];
        Self::stations(run, pads).into_iter().all(|t| {
            sides.iter().all(|(elem, foot, way)| {
                let p = elem.walk(*foot, *way, 0.0);
                let ahead = elem.foot(add(p, elem.way(p), 2.0 * SKIN * sign(elem.way(p), *way)));
                let inner = elem.inner(ahead, wedge.into);
                self.odd(run, t, add(ahead, inner, 0.1 * SKIN))
            })
        })
    }
}

fn sign(a: P, b: P) -> f64 {
    a.0.mul_add(b.0, a.1 * b.1).signum()
}

impl Strip {
    pub(super) fn trim(&self, kind: FeatureKind) -> Trim {
        let run = &self.run;
        let [m0, m1] = self.stops.map(|stop| match stop {
            Stop::Free(more) => run.edge.long(more),
            _ => 0.0,
        });
        let from = run.from - m0;
        let length = run.to + m1 - from;
        let outline = outline(&self.region);
        let shape = match run.edge.track {
            Track::Line { .. } => Shape::Extrude { outline, length },
            Track::Ring { .. } => Shape::Turn {
                outline: Outline {
                    vertices: outline
                        .vertices
                        .into_iter()
                        .map(|vertex| Vertex {
                            y: vertex.y.max(0.0),
                            ..vertex
                        })
                        .collect(),
                },
                sweep: if run.full { TAU } else { length.min(TAU) },
            },
        };
        Trim {
            shape,
            pose: run.edge.pose(from),
            kind,
        }
    }
}

pub(super) fn spun(
    at: V3,
    axis: V3,
    (from, to): (V3, V3),
    points: &[(P, f64)],
    kind: FeatureKind,
) -> Option<Trim> {
    let turn = axis.cross(from).dot(to).atan2(from.dot(to));
    let from = if turn < 0.0 { to } else { from };
    (turn.abs() > 1e-6).then(|| Trim {
        shape: Shape::Turn {
            outline: outline(points),
            sweep: turn.abs(),
        },
        pose: Pose::new(at, axis, from),
        kind,
    })
}
