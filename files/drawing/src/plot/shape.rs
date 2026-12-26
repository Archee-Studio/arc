use std::f64::consts::TAU;

use acadrust::entities::{EntityType, MLine, Spline};
use acadrust::types::{Transform, Vector3};
use arc_cad::{P2, Step};

use super::way::{Curve, Ends, TINY, Way, bent, flat, round, smooth, straight, sweep};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pen {
    Solid,
    Dashed,
}

pub(super) const UP: Vector3 = Vector3::new(0.0, 0.0, 1.0);

#[derive(Debug, Default)]
pub(super) struct Shape {
    pub(super) runs: Vec<Vec<Step>>,
    pub(super) areas: Vec<Vec<Step>>,
}

struct Corner {
    at: P2,
    bulge: f64,
    wide: (f64, f64),
}

fn run(steps: Vec<Step>) -> Option<Shape> {
    Some(Shape {
        runs: vec![steps],
        areas: Vec::new(),
    })
}

fn spot(go: &Transform, p: Vector3) -> P2 {
    let p = go.apply(p);
    P2::new(p.x, p.y)
}

fn band(points: &[P2], wide: (f64, f64)) -> Vec<Step> {
    let long: f64 = points
        .iter()
        .zip(points.iter().skip(1))
        .map(|(a, b)| a.to(*b))
        .sum();
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut at = 0.0;
    for (index, p) in points.iter().enumerate() {
        let before = index.checked_sub(1).and_then(|index| points.get(index));
        let next = points.get(index + 1);
        at += before.map_or(0.0, |before| before.to(*p));
        let (from, to) = (before.unwrap_or(p), next.unwrap_or(p));
        if from.to(*to) < TINY || long < TINY {
            continue;
        }
        let half = (wide.1 - wide.0).mul_add(at / long, wide.0) / 2.0;
        let side = from.way(*to).left();
        left.push(p.along(side, half));
        right.push(p.along(side, -half));
    }
    left.extend(right.into_iter().rev());
    straight(&left, Ends::Shut)
}

fn chained(corners: &[Corner], ends: Ends, pen: Pen, way: &Way) -> Shape {
    let mut out = Shape::default();
    let mut joined: Vec<Step> = Vec::new();
    let count = corners.len();
    let last = if ends == Ends::Shut {
        count
    } else {
        count.saturating_sub(1)
    };
    for (a, b) in corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .take(last)
    {
        let steps = way.put(bent(a.at, b.at, a.bulge));
        if a.wide.0 > TINY || a.wide.1 > TINY {
            let size = way.scale();
            let wide = (a.wide.0 * size, a.wide.1 * size);
            out.areas.push(band(&flat(&steps, 1.0), wide));
        } else if pen == Pen::Solid {
            let skip = usize::from(!joined.is_empty());
            joined.extend(steps.into_iter().skip(skip));
        } else {
            out.runs.push(steps);
        }
    }
    if !joined.is_empty() {
        out.runs.push(joined);
    }
    out
}

pub(super) fn spline(curve: &Spline, go: &Transform) -> Option<Vec<Step>> {
    let points = |all: &[Vector3]| all.iter().map(|p| spot(go, *p)).collect::<Vec<P2>>();
    let made = Curve {
        degree: usize::try_from(curve.degree).ok()?,
        knots: &curve.knots,
        points: points(&curve.control_points),
        weights: &curve.weights,
    };
    if let Some(line) = made.line() {
        return Some(straight(&line, Ends::Open));
    }
    let fit = points(&curve.fit_points);
    (fit.len() > 1).then(|| smooth(&fit))
}

fn rails(line: &MLine, go: &Transform) -> Vec<Vec<Step>> {
    let mut out = Vec::new();
    for rail in 0..line
        .vertices
        .iter()
        .map(|v| v.segments.len())
        .max()
        .unwrap_or(0)
    {
        let points: Vec<P2> = line
            .vertices
            .iter()
            .filter_map(|v| {
                let by = *v.segments.get(rail)?.parameters.first()?;
                Some(spot(go, v.position + v.miter * by))
            })
            .collect();
        out.push(straight(&points, line.is_closed().into()));
    }
    out
}

pub(super) fn shape(entity: &EntityType, go: &Transform, pen: Pen) -> Option<Shape> {
    let line = |points: &[Vector3], ends: Ends| {
        let points: Vec<P2> = points.iter().map(|p| spot(go, *p)).collect();
        run(straight(&points, ends))
    };
    match entity {
        EntityType::Line(own) => line(&[own.start, own.end], Ends::Open),
        EntityType::Circle(own) => {
            let way = Way::plane(go, own.normal, own.center.z);
            let center = P2::new(own.center.x, own.center.y);
            run(way.put(round(center, own.radius, 0.0, TAU)))
        }
        EntityType::Arc(own) => {
            let way = Way::plane(go, own.normal, own.center.z);
            let center = P2::new(own.center.x, own.center.y);
            let sweep = sweep(own.start_angle, own.end_angle);
            run(way.put(round(center, own.radius, own.start_angle, sweep)))
        }
        EntityType::Ellipse(own) => {
            let minor = own.normal.cross(&own.major_axis) * own.minor_axis_ratio;
            let way = Way::axes(go, own.center, own.major_axis, minor);
            let sweep = sweep(own.start_parameter, own.end_parameter);
            run(way.put(round(P2::default(), 1.0, own.start_parameter, sweep)))
        }
        EntityType::LwPolyline(own) => {
            let corners: Vec<Corner> = own
                .vertices
                .iter()
                .map(|v| Corner {
                    at: P2::new(v.location.x, v.location.y),
                    bulge: v.bulge,
                    wide: if own.constant_width > 0.0 {
                        (own.constant_width, own.constant_width)
                    } else {
                        (v.start_width, v.end_width)
                    },
                })
                .collect();
            let way = Way::plane(go, own.normal, own.elevation);
            let pen = if own.plinegen { Pen::Solid } else { pen };
            Some(chained(&corners, own.is_closed.into(), pen, &way))
        }
        EntityType::Polyline2D(own) => {
            let corners: Vec<Corner> = own
                .vertices
                .iter()
                .filter(|v| v.flags.bits() & 16 == 0)
                .map(|v| Corner {
                    at: P2::new(v.location.x, v.location.y),
                    bulge: v.bulge,
                    wide: (v.start_width, v.end_width),
                })
                .collect();
            let way = Way::plane(go, own.normal, own.elevation);
            Some(chained(&corners, own.is_closed().into(), pen, &way))
        }
        EntityType::Polyline3D(own) => line(&own.positions(), own.is_closed().into()),
        EntityType::Polyline(own) => {
            let points: Vec<Vector3> = own.vertices.iter().map(|v| v.location).collect();
            line(&points, own.is_closed().into())
        }
        EntityType::Spline(own) => run(spline(own, go)?),
        EntityType::Face3D(own) => line(&own.corners(), Ends::Shut),
        EntityType::MLine(own) => Some(Shape {
            runs: rails(own, go),
            areas: Vec::new(),
        }),
        EntityType::Solid(own) => {
            let way = Way::plane(go, own.normal, 0.0);
            let corners = own.boundary_corners();
            let points: Vec<P2> = corners.iter().map(|p| way.at(p.x, p.y)).collect();
            Some(Shape {
                runs: Vec::new(),
                areas: vec![straight(&points, Ends::Shut)],
            })
        }
        EntityType::XLine(own) => {
            let way = own.direction * 1e5;
            line(&[own.base_point - way, own.base_point + way], Ends::Open)
        }
        EntityType::Ray(own) => line(
            &[own.base_point, own.base_point + own.direction * 1e5],
            Ends::Open,
        ),
        _ => None,
    }
}
