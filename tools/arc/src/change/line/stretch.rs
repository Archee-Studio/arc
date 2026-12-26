use acadrust::entities::{BoundaryEdge, Dimension, EntityType, Hatch};
use acadrust::types::{Transform, Vector2};
use acadrust::{CadDocument, Vector3};

use super::curve::{Curve, Spot};
use super::path::Path;
use super::shape::{bulged, drawn, flat, outline, traced};
use crate::change::act::{bodily, carry, only, taken};
use crate::change::facts::ends;
use crate::change::find::Target;
use crate::change::give::{Given, spot};
use crate::change::pick::holds;
use crate::change::sizes::resize::{Wish, resize};
use crate::change::want::{Done, point};

struct Pull<'a> {
    area: &'a Path,
    by: Vector3,
}

impl Pull<'_> {
    fn has(&self, at: Vector3) -> bool {
        holds(self.area, flat(at))
    }

    fn to(&self, at: Vector3) -> Vector3 {
        if self.has(at) { at + self.by } else { at }
    }

    fn near(&self, at: Spot) -> Spot {
        if holds(self.area, at) {
            at + flat(self.by)
        } else {
            at
        }
    }

    fn level(&self, at: Vector2) -> Vector2 {
        let at = self.near(Spot::new(at.x, at.y));
        Vector2::new(at.x, at.y)
    }

    fn arc(&self, curve: &Curve) -> Curve {
        let Curve::Round(round) = curve else {
            return *curve;
        };
        let (a, b) = (curve.at(0.0), curve.at(1.0));
        let (c, d) = (self.near(a), self.near(b));
        let moved = (c.far(a) > 0.0, d.far(b) > 0.0);
        if moved == (false, false) || c.far(d) < 1e-9 {
            return *curve;
        }
        let high = (round.sweep / 4.0).tan() * a.far(b);
        bulged(c, d, high / c.far(d))
    }

    fn fill(&self, own: &mut Hatch) {
        for edge in own.paths.iter_mut().flat_map(|path| &mut path.edges) {
            match edge {
                BoundaryEdge::Line(own) => {
                    (own.start, own.end) = (self.level(own.start), self.level(own.end));
                }
                BoundaryEdge::Polyline(own) => {
                    for at in &mut own.vertices {
                        let to = self.level(Vector2::new(at.x, at.y));
                        (at.x, at.y) = (to.x, to.y);
                    }
                }
                BoundaryEdge::CircularArc(own) => {
                    own.center = self.level(own.center);
                }
                BoundaryEdge::EllipticArc(own) => {
                    own.center = self.level(own.center);
                }
                BoundaryEdge::Spline(own) => {
                    for at in &mut own.control_points {
                        let to = self.level(Vector2::new(at.x, at.y));
                        (at.x, at.y) = (to.x, to.y);
                    }
                    for at in &mut own.fit_points {
                        *at = self.level(*at);
                    }
                }
            }
        }
        for at in &mut own.seed_points {
            *at = self.level(*at);
        }
    }

    fn pulled(&self, entity: &EntityType) -> Option<EntityType> {
        let mut out = entity.clone();
        match &mut out {
            EntityType::Line(own) => {
                (own.start, own.end) = (self.to(own.start), self.to(own.end));
            }
            EntityType::LwPolyline(own) => {
                let side = if own.normal.z < 0.0 { -1.0 } else { 1.0 };
                for one in &mut own.vertices {
                    let to = self.near(Spot::new(one.location.x * side, one.location.y));
                    one.location = Vector2::new(to.x * side, to.y);
                }
            }
            EntityType::Arc(_) => {
                let mut path = outline(entity)?;
                for part in &mut path.parts {
                    part.curve = self.arc(&part.curve);
                }
                return drawn(&path, entity);
            }
            EntityType::Leader(own) => {
                for at in &mut own.vertices {
                    *at = self.to(*at);
                }
            }
            EntityType::Solid(own) => {
                for at in [
                    &mut own.first_corner,
                    &mut own.second_corner,
                    &mut own.third_corner,
                    &mut own.fourth_corner,
                ] {
                    *at = self.to(*at);
                }
            }
            EntityType::Spline(own) => {
                for at in &mut own.fit_points {
                    *at = self.to(*at);
                }
                if own.fit_points.is_empty() {
                    for at in &mut own.control_points {
                        *at = self.to(*at);
                    }
                } else {
                    own.control_points.clear();
                    own.knots.clear();
                    own.weights.clear();
                }
            }
            EntityType::Hatch(own) => self.fill(own),
            _ => {
                if !self.has(spot(entity)?) {
                    return None;
                }
                out.as_entity_mut().translate(self.by);
            }
        }
        Some(out)
    }
}

pub(in crate::change) fn stretch(
    doc: &mut CadDocument,
    target: &Target,
    given: &Given,
    area: Option<&Path>,
) -> Done<()> {
    only(given, &["by"], "stretch")?;
    let area = area.ok_or(
        "`stretch` moves the ends that lie in an area: add a line such as `touching [[0 mm, 0 mm], [50 mm, 50 mm]]`",
    )?;
    let by = taken(given, "by").ok_or("`stretch` needs `by`")?;
    let by = point("by", by)?;
    let handle = bodily(target)?;
    let pull = Pull { area, by };
    let entity = doc.get_entity(handle).cloned();
    let entity = entity.ok_or("it was deleted before")?;
    let shapes = traced(&entity, doc, 4);
    let whole = !shapes.is_empty()
        && shapes.iter().all(|shape| {
            let mut parts = shape.parts.iter();
            parts.all(|part| {
                let mut shares = [0.0, 0.25, 0.5, 0.75, 1.0].into_iter();
                shares.all(|u| holds(area, part.curve.at(u)))
            })
        });
    let way = Transform::from_translation(by);
    if whole {
        carry(doc, handle, &way);
        return Ok(());
    }
    if let EntityType::Dimension(own) = &entity {
        let straight = matches!(**own, Dimension::Linear(_) | Dimension::Aligned(_));
        if let Some((from, to)) = ends(own).filter(|_| straight) {
            let line = own.definition_point();
            let held = [pull.has(from), pull.has(to), pull.has(line)];
            if held == [false; 3] {
                return Ok(());
            }
            return resize(
                doc,
                handle,
                Wish {
                    from: Some(pull.to(from)),
                    to: Some(pull.to(to)),
                    line: pull.has(line).then(|| line + by),
                    ..Wish::default()
                },
            );
        }
        let root = match &**own {
            Dimension::Radius(own) => own.definition_point,
            Dimension::Diameter(own) => (own.definition_point + own.angle_vertex) * 0.5,
            Dimension::Angular3Pt(own) => own.angle_vertex,
            Dimension::Ordinate(own) => own.feature_location,
            _ => return Ok(()),
        };
        if pull.has(root) {
            carry(doc, handle, &way);
        }
        return Ok(());
    }
    if let Some(entity) = pull.pulled(&entity)
        && let Some(held) = doc.get_entity_mut(handle)
    {
        *held = entity;
    }
    Ok(())
}
