use acadrust::entities::{Dimension, EntityType};
use acadrust::tables::DimStyle;
use acadrust::types::Transform;
use acadrust::xdata::XDataValue;
use acadrust::{CadDocument, Handle, Vector3};

use crate::change::facts::{angular, bare, ends};

pub(in crate::change) fn drawn(entity: &EntityType) -> Option<&str> {
    match entity {
        EntityType::Text(own) => Some(&own.value),
        EntityType::MText(own) => Some(&own.value),
        _ => None,
    }
}

pub(in crate::change) fn write(entity: &mut EntityType, text: String) {
    match entity {
        EntityType::Text(own) => own.value = text,
        EntityType::MText(own) => own.value = text,
        _ => {}
    }
}

fn override_of(size: &Dimension, code: i16) -> Option<f64> {
    let data = &size.base().common.extended_data;
    let values = &data.get_record("ACAD")?.values;
    let mut seen = false;
    let mut rest = values.iter();
    while let Some(value) = rest.next() {
        match value {
            XDataValue::String(name) if name == "DSTYLE" => seen = true,
            XDataValue::Integer16(own) if seen => {
                let held = rest.next()?;
                if *own == code {
                    return match held {
                        XDataValue::Real(real) => Some(*real),
                        XDataValue::Integer16(whole) => Some(f64::from(*whole)),
                        _ => None,
                    };
                }
            }
            _ => {}
        }
    }
    None
}

fn look(size: &Dimension, doc: &CadDocument, code: i16, of: fn(&DimStyle) -> f64) -> f64 {
    override_of(size, code)
        .or_else(|| doc.dim_styles.get(&size.base().style_name).map(of))
        .unwrap_or(0.0)
}

fn raw(size: &Dimension) -> f64 {
    match size {
        Dimension::Linear(own) => own.measurement(),
        Dimension::Aligned(own) => own.measurement(),
        Dimension::Radius(own) => own.measurement(),
        Dimension::Diameter(own) => own.measurement(),
        Dimension::Angular2Ln(own) => own.measurement_radians(),
        Dimension::Angular3Pt(own) => own.measurement_radians(),
        _ => size.base().actual_measurement,
    }
}

pub(in crate::change) fn measured(size: &Dimension, doc: &CadDocument) -> f64 {
    let value = raw(size);
    if angular(size) {
        return value;
    }
    let scale = look(size, doc, 144, |style| style.dimlfac).abs();
    if scale > 0.0 { value * scale } else { value }
}

pub(in crate::change) fn printed(size: &Dimension, doc: &CadDocument) -> String {
    let value = measured(size, doc);
    let (value, digits) = if angular(size) {
        let digits = look(size, doc, 179, |style| f64::from(style.dimadec));
        (value.to_degrees(), digits)
    } else {
        (value, look(size, doc, 271, |style| f64::from(style.dimdec)))
    };
    let step = look(size, doc, 45, |style| style.dimrnd);
    let value = if step > 0.0 && !angular(size) {
        (value / step).round() * step
    } else {
        value
    };
    let digits = (0..=8_u8)
        .rev()
        .find(|known| f64::from(*known) <= digits)
        .unwrap_or(0);
    let mut text = format!("{value:.*}", usize::from(digits));
    let zeros = look(size, doc, 78, |style| f64::from(style.dimzin));
    if (zeros.rem_euclid(16.0) >= 8.0 || angular(size)) && text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    }
    let comma = look(size, doc, 278, |style| f64::from(style.dimdsep));
    if (comma - 44.0).abs() < 0.5 {
        text = text.replace('.', ",");
    }
    text
}

pub(in crate::change) fn label(size: &Dimension, doc: &CadDocument) -> Option<Handle> {
    let name = &size.base().block_name;
    let mut texts = doc
        .entities_in_block(name)
        .filter(|entity| drawn(entity).is_some_and(|text| !bare(text).trim().is_empty()));
    let own = texts.next()?.common().handle;
    texts.next().is_none().then_some(own)
}

pub(in crate::change) fn shown(size: &Dimension, doc: &CadDocument) -> String {
    let text = &size.base().text;
    let label = label(size, doc).and_then(|handle| doc.get_entity(handle));
    if let Some(text) = label.and_then(drawn) {
        return bare(text);
    }
    if text.is_empty() {
        return printed(size, doc);
    }
    bare(&text.replace("<>", &printed(size, doc)))
}

pub(in crate::change) fn numbers(text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut held = String::new();
    for c in text.chars().chain([' ']) {
        if c.is_ascii_digit() || (matches!(c, '.' | ',') && !held.is_empty()) {
            held.push(if c == ',' { '.' } else { c });
        } else if !held.is_empty() {
            out.extend(held.trim_end_matches('.').parse::<f64>().ok());
            held.clear();
        }
    }
    out
}

pub(in crate::change) fn agrees(size: &Dimension, doc: &CadDocument) -> bool {
    let value = measured(size, doc);
    let value = if angular(size) {
        value.to_degrees()
    } else {
        value
    };
    let found = numbers(&shown(size, doc));
    found.is_empty() || found.iter().any(|own| (own - value).abs() < 0.051)
}

pub(in crate::change) fn token(text: &str, old: &str, new: &str) -> Option<String> {
    if old.is_empty() {
        return None;
    }
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_digit() && c != '.' && c != ',');
    let bytes = text.len();
    for (at, _) in text.match_indices(old) {
        let end = at + old.len();
        let before = text.get(..at).unwrap_or("");
        let after = text.get(end..bytes).unwrap_or("");
        let mark = before.rfind('\\').and_then(|at| before.get(at..));
        let inside = mark.is_some_and(|mark| {
            !mark.contains(';')
                && mark
                    .chars()
                    .nth(1)
                    .is_some_and(|c| "AHWCTQfFcp".contains(c))
        });
        let tail = after.chars().next();
        let tail = tail.filter(|c| !matches!(c, '.' | ','));
        let whole = edge(before.chars().next_back()) && edge(tail);
        if whole && !inside {
            return Some(format!("{before}{new}{after}"));
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::change) enum Grip {
    End,
    Middle,
}

#[derive(Clone, Copy)]
pub(in crate::change) struct Frame {
    way: Vector3,
    a: Vector3,
    b: Vector3,
    line: Vector3,
    flat: bool,
}

impl Frame {
    pub(in crate::change) fn of(size: &Dimension) -> Option<Self> {
        let (a, b) = ends(size)?;
        let (way, line, flat) = match size {
            Dimension::Linear(own) => {
                let way = Vector3::new(own.rotation.cos(), own.rotation.sin(), 0.0);
                (way, own.definition_point, false)
            }
            Dimension::Aligned(own) => (b - a, own.definition_point, false),
            _ => (b - a, a, true),
        };
        let long = way.length();
        (long > 1e-9).then(|| Self {
            way: way / long,
            a,
            b,
            line,
            flat,
        })
    }

    fn split(&self, at: Vector3) -> (f64, f64) {
        (
            at.x.mul_add(self.way.x, at.y * self.way.y),
            at.y.mul_add(self.way.x, -(at.x * self.way.y)),
        )
    }

    pub(in crate::change) fn carry(&self, to: &Self, at: Vector3, grip: Grip) -> Vector3 {
        let ((ua, va), (ub, vb)) = (self.split(self.a), self.split(self.b));
        let ((na, wa), (nb, wb)) = (to.split(to.a), to.split(to.b));
        let (u, v) = self.split(at);
        let (line, next) = (self.split(self.line).1, to.split(to.line).1);
        let wide = ub - ua;
        let part = if wide.abs() < 1e-9 {
            0.5
        } else {
            (u - ua) / wide
        };
        let near = if grip == Grip::Middle { 0.0 } else { 0.15 };
        let (du, side) = if part <= near {
            (na - ua, Some((va, wa)))
        } else if part >= 1.0 - near {
            (nb - ub, Some((vb, wb)))
        } else {
            ((na - ua).midpoint(nb - ub), None)
        };
        let dv = match side {
            _ if self.flat => (wa - va).midpoint(wb - vb),
            Some((v0, w0)) if (v - v0).abs() < (v - line).abs() => w0 - v0,
            _ => next - line,
        };
        let (u, v) = (u + du, v + dv);
        Vector3::new(
            u.mul_add(to.way.x, -(v * to.way.y)),
            u.mul_add(to.way.y, v * to.way.x),
            at.z,
        )
    }
}

pub(in crate::change) fn stretch(entity: &mut EntityType, old: &Frame, new: &Frame) {
    if let EntityType::Line(own) = entity {
        own.start = old.carry(new, own.start, Grip::End);
        own.end = old.carry(new, own.end, Grip::End);
        return;
    }
    let held = match entity {
        EntityType::Text(own) => own.alignment_point.unwrap_or(own.insertion_point),
        EntityType::MText(own) => own.insertion_point,
        EntityType::Insert(own) => own.insert_point,
        EntityType::Point(own) => own.location,
        EntityType::Solid(own) => (own.first_corner + own.third_corner) * 0.5,
        _ => {
            let area = entity.as_entity().bounding_box();
            (area.min + area.max) * 0.5
        }
    };
    let grip = drawn(entity).map_or(Grip::End, |_| Grip::Middle);
    let by = old.carry(new, held, grip) - held;
    let angle = new.way.y.atan2(new.way.x) - old.way.y.atan2(old.way.x);
    if angle.abs() > 1e-9 {
        let turn = Transform::from_rotation_with_origin(Vector3::UNIT_Z, angle, held);
        entity.as_entity_mut().apply_transform(&turn);
    }
    entity.as_entity_mut().translate(by);
}

pub(in crate::change) fn refresh(size: &mut Dimension) {
    let value = raw(size);
    size.base_mut().actual_measurement = value;
}
