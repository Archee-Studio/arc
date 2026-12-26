use std::collections::BTreeMap;

use acadrust::CadDocument;
use acadrust::entities::EntityType;

use super::size::drawn;
use crate::change::doc::verdict::SheetCheck;
use crate::change::facts::bare;
use crate::change::line::curve::Curve;
use crate::change::line::shape::outline;
use crate::change::text::tell::{Fault, Note};

fn rounds(entity: &EntityType) -> Vec<f64> {
    let arcs = matches!(entity, EntityType::Arc(_) | EntityType::LwPolyline(_));
    let path = outline(entity).filter(|_| arcs);
    let parts = path.into_iter().flat_map(|path| path.parts);
    let each = parts.filter_map(|part| match part.curve {
        Curve::Round(own) => own.radius(),
        Curve::Line(..) => None,
    });
    each.collect()
}

fn says(text: &str, r: f64) -> bool {
    let name = format!("R{}", (r * 1000.0).round() / 1000.0);
    let text = text.replace(',', ".");
    let mut found = text.match_indices(&name);
    found.any(|(at, _)| {
        let before = text.get(..at).and_then(|own| own.chars().next_back());
        let mut after = text.get(at + name.len()..).unwrap_or("").chars();
        let next = after.next();
        let more = next == Some('.') && after.next().is_some_and(|c| c.is_ascii_digit());
        before.is_none_or(|c| !c.is_alphanumeric())
            && next.is_none_or(|c| !c.is_ascii_digit())
            && !more
    })
}

pub(in crate::change) fn notes(old: &CadDocument, new: &CadDocument) -> Vec<Note> {
    let mut gone: BTreeMap<u64, (f64, f64, u64)> = BTreeMap::new();
    for entity in old.entities() {
        let handle = entity.common().handle;
        let Some(now) = new.get_entity(handle).filter(|now| *now != entity) else {
            continue;
        };
        let (was, now) = (rounds(entity), rounds(now));
        let has = |list: &[f64], r: f64| list.iter().any(|own| (own - r).abs() < 1e-6);
        let fresh = now.iter().copied().find(|r| !has(&was, *r));
        let left = was.iter().copied().find(|r| !has(&now, *r));
        if let (Some(r), Some(to)) = (left, fresh) {
            gone.insert(handle.value(), (r, to, handle.value()));
        }
    }
    let mut out = Vec::new();
    for entity in new.entities() {
        let handle = entity.common().handle;
        let text = match entity {
            EntityType::MultiLeader(own) => Some(own.context.text_string.as_str()),
            _ => drawn(entity),
        };
        let Some(text) = text.filter(|_| old.get_entity(handle) == Some(entity)) else {
            continue;
        };
        let text = bare(text);
        let found = gone.values().find(|(r, ..)| says(&text, *r));
        if let Some((r, to, shape)) = found {
            let text = format!(
                "text {:X} says \"{text}\", but {shape:X} went from R{r} to R{to}; set the text, or its count, if it speaks of this one",
                handle.value()
            );
            out.push(Note::of(
                handle,
                Fault::Failed(SheetCheck::RadiusText),
                text,
            ));
        }
    }
    out
}
