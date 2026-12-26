use acadrust::CadDocument;
use acadrust::entities::EntityType;
use acadrust::types::{Transform, Vector3};
use arc_cad::{Ink, P2};

use super::{Pen, TINY, Word, dashed, named, unit};
use crate::ring::{Area, area};

pub(crate) fn inks(doc: &CadDocument) -> Vec<(Ink, EntityType)> {
    let pen = Pen::new(doc);
    let still = Transform::identity();
    doc.model_space_entities()
        .filter_map(|entity| {
            let ink = match entity {
                EntityType::Text(_) | EntityType::MText(_) => Ink::Text,
                EntityType::Hatch(_) => Ink::Hatch,
                EntityType::Dimension(_) => Ink::Dim,
                _ => pen.paths(entity, &still).map(|_| pen.ink(entity))?,
            };
            Some((ink, entity.clone()))
        })
        .collect()
}

pub(crate) fn named_ink(layer: &str, line: &str) -> Option<Ink> {
    dashed(line).or_else(|| named(layer))
}

pub(crate) struct Window {
    pub(crate) area: Area,
    pub(crate) zoom: f64,
    pub(crate) over: Vec<Area>,
}

fn over(pen: &mut Pen<'_>) -> Vec<Area> {
    let strokes = pen.out.strokes.iter();
    let mut out: Vec<Area> = strokes.filter_map(|stroke| area(&stroke.path)).collect();
    out.extend(pen.out.words.iter().map(Word::area));
    out
}

pub(crate) fn window(doc: &CadDocument) -> Option<Window> {
    let size = unit(doc.header.insertion_units);
    let ports = doc.entities().filter_map(|entity| match entity {
        EntityType::Viewport(port)
            if (port.id != 1 || port.status.locked) && !port.status.is_off =>
        {
            Some(port)
        }
        _ => None,
    });
    let flat = ports.filter(|port| {
        port.view_height > TINY
            && port.height > TINY
            && port.twist_angle.abs() < TINY
            && port.view_direction.x.hypot(port.view_direction.y) < TINY
    });
    let port = flat.max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))?;
    let zoom = port.height / port.view_height;
    let middle = P2::new(
        port.view_center.x + port.view_target.x,
        port.view_center.y + port.view_target.y,
    );
    let go = Transform::from_translation(-port.center)
        .then(&Transform::from_scale(1.0 / zoom))
        .then(&Transform::from_translation(Vector3::new(
            middle.x, middle.y, 0.0,
        )));
    let mut pen = Pen::new(doc);
    for entity in doc.entities() {
        if entity.common().owner_handle == port.common.owner_handle {
            pen.visit(entity, &go, 0);
        }
    }
    let half = P2::new(
        port.width / zoom / 2.0 * size,
        port.height / zoom / 2.0 * size,
    );
    let middle = P2::new(middle.x * size, middle.y * size);
    Some(Window {
        area: Area {
            low: middle.shift(-half.x, -half.y),
            high: middle.shift(half.x, half.y),
        },
        zoom,
        over: over(&mut pen),
    })
}

pub(crate) const fn factor(doc: &CadDocument) -> f64 {
    unit(doc.header.insertion_units)
}
