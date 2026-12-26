use acadrust::entities::{MText, Text, TextHorizontalAlignment};
use acadrust::types::Handle;
use acadrust::{CadDocument, EntityType};

use super::gauge::pieces;
use super::mark::anchor;

const TINY: f64 = 1e-6;
const BASE: u8 = 7;

#[derive(Clone, Debug)]
pub struct Stacked {
    pub words: MText,
    pub from: Vec<Handle>,
}

fn flat(text: &Text) -> bool {
    use TextHorizontalAlignment::{Aligned, Fit};
    !matches!(text.horizontal_alignment, Aligned | Fit)
        && !text.value.contains(['\\', '{', '}'])
        && text.normal.x.abs() < TINY
        && text.normal.y.abs() < TINY
        && text.normal.z > 0.0
}

fn alike(a: &Text, b: &Text) -> bool {
    a.style.eq_ignore_ascii_case(&b.style)
        && (a.rotation - b.rotation).abs() < TINY
        && (a.width_factor - b.width_factor).abs() < TINY
        && a.common.layer.eq_ignore_ascii_case(&b.common.layer)
}

fn within(lead: &Text, own: &Text) -> (f64, f64) {
    let by = own.insertion_point - lead.insertion_point;
    let (sin, cos) = lead.rotation.sin_cos();
    (
        by.x.mul_add(cos, by.y * sin),
        by.y.mul_add(cos, -by.x * sin),
    )
}

fn lettered(lead: &Text, value: String, from: Vec<Handle>) -> Stacked {
    let place = anchor(lead);
    let at = place.and(lead.alignment_point);
    let mut words =
        MText::with_value(value, at.unwrap_or(lead.insertion_point)).with_height(lead.height);
    words.common = lead.common.clone();
    words.rectangle_width = 0.0;
    words.rotation = lead.rotation;
    words.style.clone_from(&lead.style);
    words.attachment_point = i16::from(place.unwrap_or(BASE)).into();
    Stacked { words, from }
}

fn written<'a>(doc: &'a CadDocument, block: &str) -> Option<Vec<&'a Text>> {
    let mut texts = Vec::with_capacity(3);
    for handle in pieces(doc, block)? {
        match doc.get_entity(handle)? {
            EntityType::Text(own) if !own.value.trim().is_empty() => texts.push(own),
            EntityType::MText(own) if !own.value.trim().is_empty() => return None,
            _ => {}
        }
    }
    texts.iter().all(|own| flat(own)).then_some(texts)
}

#[must_use]
pub fn lined(doc: &CadDocument, block: &str) -> Option<Stacked> {
    let [lead] = *written(doc, block)?.as_slice() else {
        return None;
    };
    Some(lettered(lead, lead.value.clone(), vec![lead.common.handle]))
}

#[must_use]
pub fn stacked(doc: &CadDocument, block: &str) -> Option<Stacked> {
    let [lead, a, b] = *written(doc, block)?.as_slice() else {
        return None;
    };
    let small = (a.height - b.height).abs() < TINY && a.height < lead.height - TINY;
    let all = [lead, a, b];
    let whole = all
        .iter()
        .all(|own| anchor(own).is_none() && alike(lead, own));
    let plain = |own: &Text| !own.value.contains([';', '^', '/', '#']);
    let (first, second) = (within(lead, a), within(lead, b));
    let level = (first.0 - second.0).abs() <= a.height && first.0.min(second.0) > 0.0;
    let apart = (first.1 - second.1).abs() >= a.height / 2.0;
    if !(small && whole && level && apart && plain(a) && plain(b)) {
        return None;
    }
    let (upper, lower) = if first.1 > second.1 { (a, b) } else { (b, a) };
    let ratio = (a.height / lead.height * 1e4).round() / 1e4;
    let value = format!(
        "{} {{\\H{ratio}x;\\S{}^{};}}",
        lead.value.trim_end(),
        upper.value,
        lower.value
    );
    let from = all.map(|own| own.common.handle).to_vec();
    Some(lettered(lead, value, from))
}
