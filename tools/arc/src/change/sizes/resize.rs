use acadrust::entities::{Dimension, EntityType};
use acadrust::types::Transform;
use acadrust::{CadDocument, Handle, Vector3};

use super::size::{
    Frame, Grip, drawn, label, measured, printed, refresh, shown, stretch, token, write,
};
use crate::change::facts::ends;
use crate::change::line::shape::turn;

#[derive(Default)]
pub(in crate::change) struct Wish {
    pub(in crate::change) from: Option<Vector3>,
    pub(in crate::change) to: Option<Vector3>,
    pub(in crate::change) line: Option<Vector3>,
    pub(in crate::change) value: Option<f64>,
    pub(in crate::change) text: Option<String>,
}

impl Wish {
    pub(in crate::change) const fn any(&self) -> bool {
        self.from.is_some()
            || self.to.is_some()
            || self.line.is_some()
            || self.value.is_some()
            || self.text.is_some()
    }
}

fn picture(doc: &CadDocument, name: &str) -> Vec<Handle> {
    let all = doc.entities_in_block(name);
    all.map(|entity| entity.common().handle).collect()
}

fn put(size: &mut Dimension, (a, b): (Vector3, Vector3), line: Option<Vector3>) {
    let held = size.definition_point();
    match size {
        Dimension::Linear(own) => {
            let way = Vector3::new(own.rotation.cos(), own.rotation.sin(), 0.0);
            let gone = (b - own.second_point).dot(&way);
            (own.first_point, own.second_point) = (a, b);
            size.set_definition_point(line.unwrap_or(held + way * gone));
        }
        Dimension::Aligned(own) => {
            let gone = b - own.second_point;
            (own.first_point, own.second_point) = (a, b);
            size.set_definition_point(line.unwrap_or(held + gone));
        }
        Dimension::Radius(own) => {
            own.angle_vertex = b;
            size.set_definition_point(a);
        }
        Dimension::Diameter(own) => {
            own.angle_vertex = b;
            size.set_definition_point(a);
        }
        _ => {}
    }
}

fn lead(text: &str) -> &str {
    let end = text.find(';').map_or(0, |at| at + 1);
    let own = text.get(..end).unwrap_or("");
    if own.starts_with("\\A") { own } else { "" }
}

fn whole(old: &str, written: Option<&str>, was: &str, now: &str) -> String {
    written
        .filter(|_| old.is_empty() || old == "<>")
        .and_then(|text| text.strip_prefix(lead(text)))
        .and_then(|text| token(text, was, now))
        .unwrap_or_else(|| now.to_owned())
}

fn reach(size: &Dimension, held: f64, wanted: f64) -> Option<(Vector3, Vector3)> {
    let (a, b) = ends(size)?;
    let times = wanted / held;
    if !times.is_finite() {
        return None;
    }
    Some(match size {
        Dimension::Diameter(_) => {
            let centre = (a + b) * 0.5;
            (centre + (a - centre) * times, centre + (b - centre) * times)
        }
        Dimension::Linear(own) => {
            let way = Vector3::new(own.rotation.cos(), own.rotation.sin(), 0.0);
            let along = (b - a).dot(&way);
            (a, b + way * along.mul_add(times, -along))
        }
        _ => (a, a + (b - a) * times),
    })
}

pub(in crate::change) fn resize(
    doc: &mut CadDocument,
    handle: Handle,
    mut wish: Wish,
) -> Result<(), String> {
    let Some(EntityType::Dimension(old)) = doc.get_entity(handle).cloned() else {
        return Ok(());
    };
    if let Some(wanted) = wish.value {
        if wish.from.is_some() || wish.to.is_some() {
            return Err("give `value`, or `from` and `to`".to_owned());
        }
        let (from, to) = reach(&old, measured(&old, doc), wanted)
            .ok_or("only a length, a radius or a diameter has a `value` to set")?;
        (wish.from, wish.to) = (Some(from), Some(to));
    }
    let moved = wish.from.is_some() || wish.to.is_some() || wish.line.is_some();
    let mut new = old.clone();
    if moved {
        let Some((a, b)) = ends(&old) else {
            return Err("only a length, a radius or a diameter has `from` and `to`".to_owned());
        };
        let line = wish.line;
        if line.is_some() && !matches!(*old, Dimension::Linear(_) | Dimension::Aligned(_)) {
            return Err("only a length has a `line`".to_owned());
        }
        put(
            &mut new,
            (wish.from.unwrap_or(a), wish.to.unwrap_or(b)),
            line,
        );
        refresh(&mut new);
    }
    let (was, now) = (printed(&old, doc), printed(&new, doc));
    let label = label(&old, doc);
    let written = label.and_then(|own| doc.get_entity(own)).and_then(drawn);
    let written = written.map(str::to_owned);
    let next = if let Some(text) = &wish.text {
        new.base_mut()
            .set_text_override(Some(text.clone()).filter(|text| !text.is_empty() && text != "<>"));
        let full = if text.is_empty() { "<>" } else { text };
        let head = written.as_deref().map_or("", lead);
        let now = whole(&old.base().text, written.as_deref(), &was, &now);
        Some(format!("{head}{}", full.replace("<>", &now)))
    } else {
        let own = new.base().text.clone();
        if let Some(text) = token(&own, &was, &now).filter(|_| was != now) {
            new.base_mut().set_text_override(Some(text));
        }
        written
            .as_deref()
            .filter(|_| was != now)
            .and_then(|text| token(text, &was, &now))
    };
    let frames = Frame::of(&old).zip(Frame::of(&new)).filter(|_| moved);
    if let Some((a, b)) = &frames {
        let middle = a.carry(b, old.base().text_middle_point, Grip::Middle);
        new.base_mut().text_middle_point = middle;
    }
    for own in picture(doc, &old.base().block_name) {
        let Some(entity) = doc.get_entity(own) else {
            continue;
        };
        let mut entity = entity.clone();
        if let Some((a, b)) = &frames {
            stretch(&mut entity, a, b);
        }
        if let Some(text) = next.as_ref().filter(|_| label == Some(own)) {
            write(&mut entity, text.clone());
        }
        if doc.get_entity(own) != Some(&entity)
            && let Some(held) = doc.get_entity_mut(own)
        {
            *held = entity;
        }
    }
    if let Some(held) = doc.get_entity_mut(handle) {
        *held = EntityType::Dimension(new);
    }
    Ok(())
}

pub(in crate::change) fn shift(doc: &mut CadDocument, handle: Handle, transform: &Transform) {
    let Some(EntityType::Dimension(old)) = doc.get_entity(handle).cloned() else {
        return;
    };
    let mut own = EntityType::Dimension(old.clone());
    turn(&mut own, transform);
    let EntityType::Dimension(mut new) = own else {
        return;
    };
    refresh(&mut new);
    let (was, now) = (printed(&old, doc), printed(&new, doc));
    let label = label(&old, doc);
    for at in picture(doc, &old.base().block_name) {
        if let Some(entity) = doc.get_entity_mut(at) {
            turn(entity, transform);
            let text = drawn(entity).filter(|_| was != now && label == Some(at));
            if let Some(text) = text.and_then(|text| token(text, &was, &now)) {
                write(entity, text);
            }
        }
    }
    if was != now
        && let Some(text) = token(&new.base().text.clone(), &was, &now)
    {
        new.base_mut().set_text_override(Some(text));
    }
    if let Some(held) = doc.get_entity_mut(handle) {
        *held = EntityType::Dimension(new);
    }
}

pub(in crate::change) fn stale(size: &Dimension, doc: &CadDocument) -> bool {
    let text = &size.base().text;
    let full = text.replace("<>", &printed(size, doc));
    let full = if text.is_empty() {
        printed(size, doc)
    } else {
        crate::change::facts::bare(&full)
    };
    label(size, doc).is_some() && {
        let numbers = super::size::numbers(&full);
        let seen = super::size::numbers(&shown(size, doc));
        numbers.iter().any(|one| !seen.contains(one))
    }
}
