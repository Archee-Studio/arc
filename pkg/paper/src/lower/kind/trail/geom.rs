use std::f64::consts::TAU;

use arc_kernel::solid::{Point, Vertex};

use super::{Joint, Link, Mark, NEAR, SHARP, SLACK_REL, Step, dot, far, left, less, unit};
use crate::lower::kind::build::Ease;

fn tangent((a, ra): (Point, f64), (b, rb): (Point, f64)) -> Option<Joint> {
    let gap = less(b, a);
    let size = gap.0.hypot(gap.1);
    let sin = (ra - rb) / size;
    if size < NEAR || sin.abs() > 1.0 + 1e-3 {
        return None;
    }
    let sin = sin.clamp(-1.0, 1.0);
    let cos = sin.mul_add(-sin, 1.0).sqrt();
    let way = unit((
        gap.0.mul_add(cos, -(gap.1 * sin)),
        gap.0.mul_add(sin, gap.1 * cos),
    ))?;
    Some(Joint {
        out: far(a, left(way), -ra),
        back: far(b, left(way), -rb),
        middle: a,
        sweep: 0.0,
    })
}

fn middles(a: &Mark, b: &Mark, radius: f64) -> Vec<Point> {
    match (*a, *b) {
        (Mark::Disc { at: a, r: ra }, Mark::Disc { at: b, r: rb }) => {
            let gap = less(b, a);
            let size = gap.0.hypot(gap.1);
            let Some(way) = unit(gap) else {
                return Vec::new();
            };
            let (one, two) = ((ra - radius).abs(), (rb - radius).abs());
            let along = (one.mul_add(one, -(two * two)) + size * size) / (2.0 * size);
            let high = one.mul_add(one, -(along * along));
            let tol = SLACK_REL * one.max(two);
            if high < -(tol * tol) {
                return Vec::new();
            }
            let foot = far(a, way, along);
            let high = high.max(0.0).sqrt();
            vec![far(foot, left(way), high), far(foot, left(way), -high)]
        }
        (Mark::Line { at, way }, Mark::Disc { at: disc, r })
        | (Mark::Disc { at: disc, r }, Mark::Line { at, way }) => {
            let start = far(at, left(way), radius);
            let along = dot(less(disc, start), way);
            let foot = far(start, way, along);
            let off = less(disc, foot);
            let reach = (r - radius).abs();
            let high = reach.mul_add(reach, -dot(off, off));
            let tol = SLACK_REL * reach;
            if high < -(tol * tol) {
                return Vec::new();
            }
            let high = high.max(0.0).sqrt();
            vec![far(foot, way, high), far(foot, way, -high)]
        }
        (Mark::Line { at: a, way: one }, Mark::Line { at: b, way: two }) => {
            let (a, b) = (far(a, left(one), radius), far(b, left(two), radius));
            let cross = dot(left(one), two);
            if cross.abs() < NEAR {
                return Vec::new();
            }
            let size = dot(left(two), less(b, a)) / dot(left(two), one);
            vec![far(a, one, size)]
        }
    }
}

fn touch(mark: &Mark, middle: Point, radius: f64) -> Option<(Point, Point)> {
    match *mark {
        Mark::Line { way, .. } => Some((far(middle, left(way), -radius), way)),
        Mark::Disc { at, r } => {
            let gap = unit(less(middle, at))?;
            let sign = (radius - r).signum();
            let side = (gap.0 * sign, gap.1 * sign);
            Some((far(at, side, -r), (side.1, -side.0)))
        }
    }
}

fn bent(a: &Mark, b: &Mark, radius: f64, sign: f64) -> Option<Joint> {
    let choices = middles(a, b, radius);
    choices
        .into_iter()
        .filter_map(|middle| {
            let (out, one) = touch(a, middle, radius)?;
            let (back, two) = touch(b, middle, radius)?;
            let turn = dot(left(one), two).atan2(dot(one, two));
            let sweep = (turn * sign).rem_euclid(TAU);
            let sweep = if TAU - sweep < 1e-7 { 0.0 } else { sweep };
            Some(Joint {
                out,
                back,
                middle,
                sweep: sweep * sign,
            })
        })
        .min_by(|a, b| a.sweep.abs().total_cmp(&b.sweep.abs()))
}

pub(super) fn joint(a: &Step, b: &Step) -> Option<Joint> {
    match a.link {
        Link::Fillet(size) => bent(&a.mark, &b.mark, -size.max(1e-7), -1.0),
        Link::Round(size) => bent(&a.mark, &b.mark, size.max(1e-7), 1.0),
        Link::Straight => match (a.mark, b.mark) {
            (Mark::Disc { at: a, r: ra }, Mark::Disc { at: b, r: rb }) => tangent((a, ra), (b, rb)),
            (Mark::Line { at, way }, Mark::Disc { at: disc, r })
            | (Mark::Disc { at: disc, r }, Mark::Line { at, way }) => {
                let off = dot(less(disc, at), left(way)) - r;
                let point = far(disc, left(way), -r);
                (off.abs() < 0.02).then_some(Joint {
                    out: point,
                    back: point,
                    middle: disc,
                    sweep: 0.0,
                })
            }
            (Mark::Line { way: one, .. }, Mark::Line { way: two, .. }) => {
                let sign = dot(left(one), two).signum();
                bent(&a.mark, &b.mark, 1e-7 * sign, sign)
            }
        },
    }
}

pub(super) fn push(out: &mut Vec<(Vertex, Ease)>, at: Point, sweep: f64, corner: Ease) {
    out.push((
        Vertex {
            x: at.0,
            y: at.1,
            bulge: (sweep / 4.0).tan(),
        },
        corner,
    ));
}

pub(super) fn curve(out: &mut Vec<(Vertex, Ease)>, middle: Point, from: Point, sweep: f64) {
    if sweep.abs() < 3.2 {
        push(out, from, sweep, SHARP);
        return;
    }
    push(out, from, sweep / 2.0, SHARP);
    let (sin, cos) = (sweep / 2.0).sin_cos();
    let (x, y) = less(from, middle);
    let half = (
        x.mul_add(cos, -(y * sin)) + middle.0,
        x.mul_add(sin, y * cos) + middle.1,
    );
    push(out, half, sweep / 2.0, SHARP);
}
