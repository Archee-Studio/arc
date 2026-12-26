use acadrust::entities::EntityType;
use acadrust::{CadDocument, Vector3};
use arc_syntax::Touch;

use super::facts::point;
use super::find::{Found, Target};
use crate::change::doc::sheet::home;
use crate::change::line::curve::{Curve, NEAR, Spot};
use crate::change::line::path::{Part, Path, Stop};
use crate::change::line::shape::{flat, tall, traced};

fn chain(spots: &[Spot], back: Option<&Spot>) -> Path {
    let next = spots.iter().skip(1).chain(back);
    let parts = spots.iter().zip(next).filter(|(a, b)| a.far(**b) > NEAR);
    Path {
        parts: parts
            .map(|(a, b)| Part::thin(Curve::Line(*a, *b)))
            .collect(),
        closed: back.is_some(),
    }
}

pub(super) fn outline(word: Touch, spots: &[Vector3]) -> Result<Path, String> {
    let spots: Vec<Spot> = spots.iter().map(|at| flat(*at)).collect();
    let path = match (word, spots.as_slice()) {
        (Touch::Across, spots) => chain(spots, None),
        (_, [a, b]) => {
            let ring = [*a, Spot::new(b.x, a.y), *b, Spot::new(a.x, b.y)];
            chain(&ring, ring.first())
        }
        (_, spots) => chain(spots, spots.first()),
    };
    let least = if word == Touch::Across { 1 } else { 3 };
    if path.parts.len() < least {
        return Err(format!(
            "`{}` needs places that are apart: two or more for a path, two corners of a box or three places and more for an area",
            word.text()
        ));
    }
    Ok(path)
}

pub(super) fn holds(area: &Path, at: Spot) -> bool {
    let crossed = area.parts.iter().filter(|part| {
        let (a, b) = (part.curve.at(0.0), part.curve.at(1.0));
        (a.y > at.y) != (b.y > at.y) && {
            let share = (at.y - a.y) / (b.y - a.y);
            at.x < (b.x - a.x).mul_add(share, a.x)
        }
    });
    crossed.count() % 2 == 1 || area.gap(at) < NEAR
}

fn sides(path: &Path, area: &Path) -> (bool, bool) {
    let stops = path.meets(area, (false, false));
    let touched = !stops.is_empty();
    let pieces = path.pieces(stops);
    let mut middles: Vec<Spot> = pieces
        .iter()
        .filter_map(|one| {
            let piece = path.piece(*one);
            let half = piece.walk(Stop { part: 0, u: 0.0 }, piece.long() / 2.0)?;
            Some(piece.spot(half))
        })
        .collect();
    if middles.is_empty() {
        middles.push(path.spot(Stop { part: 0, u: 0.5 }));
    }
    let inside = middles.iter().filter(|at| holds(area, **at)).count();
    (touched || inside > 0, inside == middles.len())
}

fn ahead(a: &Stop, b: &Stop) -> std::cmp::Ordering {
    a.part.cmp(&b.part).then(a.u.total_cmp(&b.u))
}

pub(super) fn picked(doc: &CadDocument, found: Vec<Found>, word: Touch, path: &Path) -> Vec<Found> {
    let mut out: Vec<(Stop, Found)> = Vec::new();
    for mut one in found {
        let Target::Drawn(handle) = one.target else {
            continue;
        };
        let Some(entity) = doc.get_entity(handle) else {
            continue;
        };
        let first = Stop { part: 0, u: 0.0 };
        if let EntityType::Point(own) = entity {
            if word != Touch::Across && holds(path, flat(own.location)) {
                out.push((first, one));
            }
            continue;
        }
        let shapes = traced(entity, doc, 4);
        if word == Touch::Across {
            let stops = shapes
                .iter()
                .flat_map(|shape| path.meets(shape, (false, false)));
            if let Some(stop) = stops.min_by(ahead) {
                one.facts.push(("hit", point(tall(path.spot(stop), 0.0))));
                out.push((stop, one));
            }
            continue;
        }
        let sides: Vec<(bool, bool)> = shapes.iter().map(|shape| sides(shape, path)).collect();
        let kept = if word == Touch::Inside {
            !sides.is_empty() && sides.iter().all(|(_, whole)| *whole)
        } else {
            sides.iter().any(|(touched, _)| *touched)
        };
        if kept {
            out.push((first, one));
        }
    }
    out.sort_by(|a, b| ahead(&a.0, &b.0));
    out.into_iter().map(|(_, one)| one).collect()
}

pub(super) fn open(doc: &CadDocument, found: Vec<Found>) -> Vec<Found> {
    let space = |one: &Found| match one.target {
        Target::Drawn(handle) => doc
            .get_entity(handle)
            .map_or("block", |own| home(doc, own.common().owner_handle).0),
        _ => "block",
    };
    let model = found.iter().any(|one| space(one) == "model");
    let wanted = if model { "model" } else { "paper" };
    found
        .into_iter()
        .filter(|one| space(one) == wanted)
        .collect()
}
