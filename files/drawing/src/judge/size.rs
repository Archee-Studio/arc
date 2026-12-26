use std::f64::consts::TAU;

use arc_cad::{Camera, Ink, P2, Path2};
use arc_solid::{Body, Shape, V3};

use super::size;
use super::tell::Bench;
use crate::ink::{Kind, arc};
use crate::page::{Form, Thing, level, short, spot};

impl Bench<'_> {
    fn axial(&self, p: P2, way: P2) -> bool {
        let near = |thing: &&Thing| match &thing.body {
            Form::Path(path) => level(path, p, way).is_some_and(|own| own.1 < 2.0 * self.near),
            _ => false,
        };
        let things = self.seen.things.iter().filter(near);
        let best = things
            .filter_map(|thing| match &thing.body {
                Form::Path(path) => Some((level(path, p, way)?.0, thing.ink == Ink::Center)),
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        best.is_some_and(|(_, axis)| axis)
    }

    fn edge(&self, p: P2, way: P2) -> Option<f64> {
        let reach = size(&self.own);
        let reach = 0.4 * reach.x.max(reach.y);
        let best = |paths: &mut dyn Iterator<Item = &Path2>| {
            paths
                .filter_map(|path| level(path, p, way))
                .filter(|(_, far, _)| *far < reach)
                .min_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)))
                .map(|(.., level)| level)
        };
        let solid = best(&mut self.made.iter().map(|stroke| &stroke.path));
        let axis = best(&mut self.axes.iter());
        if self.axial(p, way) {
            axis.or(solid)
        } else {
            solid.or(axis)
        }
    }

    fn real(&self, kind: Kind, spots: &[P2]) -> Option<f64> {
        let [a, b] = *spots else { return None };
        match kind {
            Kind::Along(turn) => {
                let way = P2::new(turn.cos(), turn.sin());
                Some((self.edge(a, way)? - self.edge(b, way)?).abs())
            }
            Kind::Radius | Kind::Diameter => {
                let center = if kind == Kind::Radius {
                    a
                } else {
                    a.mix(b, 0.5)
                };
                let wanted = center.to(b);
                let round = self.made.iter().filter_map(|stroke| match &stroke.path {
                    Path2::Arc {
                        center: at, radius, ..
                    } if at.to(center) < 5.0 * self.near => Some(*radius),
                    _ => None,
                });
                let r = round.min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))?;
                Some(if kind == Kind::Radius { r } else { 2.0 * r })
            }
            Kind::Angle | Kind::Arc => None,
        }
    }

    fn touched(&self, kind: Kind, spots: &[P2], gone: &[Path2]) -> bool {
        match kind {
            Kind::Along(turn) => {
                let way = P2::new(turn.cos(), turn.sin());
                let near = |path: &Path2, p: P2| {
                    level(path, p, way).is_some_and(|own| own.1 < 2.0 * self.near)
                };
                let hit = |p: &P2| gone.iter().any(|path| near(path, *p));
                spots.iter().any(hit)
            }
            _ => !gone.is_empty(),
        }
    }

    pub(super) fn size(&self, thing: &Thing, gone: &[Path2]) -> Option<String> {
        let Form::Size {
            kind,
            value,
            stated,
            spots,
        } = &thing.body
        else {
            return None;
        };
        let stated = (*stated)?;
        let slack = 0.0075_f64.max(1e-4 * stated).max(self.near);
        if *kind == Kind::Angle {
            return (*value > 1.0 && (stated - value).abs() > 0.6).then(|| {
                format!(
                    "{} says {} but is drawn at {} deg on the sheet itself",
                    thing.name,
                    thing.text,
                    short(*value)
                )
            });
        }
        let ends: Vec<String> = spots.iter().map(|p| spot(*p)).collect();
        let place = ends.join(" to ");
        let real = self.real(*kind, spots);
        if let Some(real) = real
            && (real - stated).abs() < slack
        {
            return None;
        }
        if (stated - value).abs() > slack {
            return Some(format!(
                "{} says {} but the sheet itself draws {} ({place}); trust the number, not the line",
                thing.name,
                thing.text,
                short(*value)
            ));
        }
        if !self.touched(*kind, spots, gone) {
            return None;
        }
        Some(real.map_or_else(
            || {
                format!(
                    "{} says {} ({place}); the part has nothing there to measure",
                    thing.name, thing.text
                )
            },
            |real| {
                format!(
                    "{} says {} ({place}); the part has {} there",
                    thing.name,
                    thing.text,
                    short(real)
                )
            },
        ))
    }
}

pub(super) fn axes(bodies: &[Body], camera: Camera, by: P2) -> Vec<Path2> {
    let mut out = Vec::new();
    for leaf in bodies.iter().flat_map(|body| &body.leaves) {
        let bounds = leaf.shape.bounds();
        let round = matches!(leaf.shape, Shape::Turn { .. });
        let middle = if round {
            (0.0, 0.0)
        } else {
            let middle = bounds.middle();
            (middle.y, middle.z)
        };
        let end = |x: f64| {
            let p = leaf.pose.apply(V3::new(x, middle.0, middle.1));
            camera.flat(p).shift(by.x, by.y)
        };
        let (a, b) = (end(bounds.low.x), end(bounds.high.x));
        if a.to(b) > 1e-6 {
            out.push(Path2::Line(a, b));
            out.push(Path2::Line(a, a.along(a.way(b).left(), 1e-3)));
            continue;
        }
        out.push(arc(a, 1e-4, 0.0, TAU));
        for edge in leaf.shape.outline().edges() {
            if let Some(round) = edge.round() {
                let p = leaf
                    .pose
                    .apply(V3::new(0.0, round.center.0, round.center.1));
                let p = camera.flat(p).shift(by.x, by.y);
                out.push(arc(p, 1e-4, 0.0, TAU));
            }
        }
    }
    out
}
