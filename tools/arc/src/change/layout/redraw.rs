use acadrust::entities::{Dimension, EntityType, Line};
use acadrust::types::Transform;
use acadrust::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, Handle, Vector3};
use arc_geom::sheet::ops::SetDim;
use arc_geom::sheet::{
    ANGULAR, CORNER, Gauge, GaugeAsk as Ask, GaugeRefusal as Refusal, Item, LINEAR, Move, Sweep,
    plain_post, redraw, signed,
};

use crate::change::act::{bare, picture, put};
use crate::change::line::shape::turn;
use crate::change::sizes::size::{drawn, refresh, write};

type Done<T> = Result<T, String>;

const POST: i16 = 3;
const UNREAD: &str = "this dimension has a shape or a style that cannot be changed here yet";

fn said(refusal: Refusal) -> String {
    refusal.why().to_owned()
}

fn own(item: &Item) -> Done<Handle> {
    u64::from_str_radix(&item.look.handle, 16)
        .map(Handle::new)
        .map_err(|err| format!("a piece of this dimension has no handle: {err}"))
}

fn flat([x, y]: [f64; 2], z: f64) -> Vector3 {
    Vector3::new(x, y, z)
}

fn carried(change: &Move) -> Option<Transform> {
    let Move::Body {
        from,
        to,
        turn: angle,
    } = change
    else {
        return None;
    };
    let from = flat(*from, 0.0);
    let shift = Transform::from_translation(flat(*to, 0.0) - from);
    Some(if angle.abs() > 1e-9 {
        Transform::from_rotation_with_origin(Vector3::UNIT_Z, angle.to_radians(), from).then(&shift)
    } else {
        shift
    })
}

fn placed(line: &mut Line, [ax, ay, bx, by]: [f64; 4]) {
    line.start = Vector3::new(ax, ay, line.start.z);
    line.end = Vector3::new(bx, by, line.end.z);
}

fn alone(doc: &mut CadDocument, handle: Handle) -> Done<()> {
    let Some(EntityType::Dimension(size)) = doc.get_entity(handle) else {
        return Err(UNREAD.to_owned());
    };
    let name = size.base().block_name.clone();
    let shared = doc.entities().any(|entity| match entity {
        EntityType::Dimension(other) => {
            entity.common().handle != handle && other.base().block_name.eq_ignore_ascii_case(&name)
        }
        EntityType::Insert(other) => other.block_name.eq_ignore_ascii_case(&name),
        _ => false,
    });
    if !shared {
        return Ok(());
    }
    let fresh = picture(doc, &name, 'D')?;
    if let Some(EntityType::Dimension(size)) = doc.get_entity_mut(handle) {
        size.base_mut().block_name = fresh;
    }
    Ok(())
}

fn joined(doc: &mut CadDocument, handle: Handle, want: &SetDim) -> Done<()> {
    let mut asked = [&want.text, &want.post].into_iter().flatten();
    let coded = asked.any(|own| own.contains('\\'));
    let Some(EntityType::Dimension(size)) = doc.get_entity(handle) else {
        return Err(UNREAD.to_owned());
    };
    let name = size.base().block_name.clone();
    let one = || arc_drawing::lined(doc, &name).filter(|_| coded);
    let Some(own) = arc_drawing::stacked(doc, &name).or_else(one) else {
        return Ok(());
    };
    if let Some(record) = doc.block_records.get_mut(&name) {
        record.entity_handles.retain(|at| !own.from.contains(at));
    }
    for at in own.from {
        doc.remove_entity(at);
    }
    let mut words = EntityType::MText(Box::new(own.words));
    bare(&mut words, doc);
    put(doc, words)?;
    Ok(())
}

fn posted(data: &mut ExtendedData, post: &str) {
    let text = XDataValue::String(post.to_owned());
    let mut record = data
        .get_record("ACAD")
        .cloned()
        .unwrap_or_else(|| ExtendedDataRecord::new("ACAD"));
    let style = |own: &XDataValue| matches!(own, XDataValue::String(name) if name == "DSTYLE");
    let start = record.values.iter().position(style).unwrap_or_else(|| {
        record.values.extend([
            XDataValue::String("DSTYLE".to_owned()),
            XDataValue::ControlString("{".to_owned()),
            XDataValue::ControlString("}".to_owned()),
        ]);
        record.values.len().saturating_sub(3)
    });
    let first = start.saturating_add(2);
    let mut at = first;
    while let Some(XDataValue::Integer16(code)) = record.values.get(at) {
        let code = *code;
        at = at.saturating_add(1);
        if code == POST {
            if let Some(held) = record.values.get_mut(at) {
                *held = text;
            }
            data.upsert_record(record);
            return;
        }
        at = at.saturating_add(1);
    }
    let first = first.min(record.values.len());
    record
        .values
        .splice(first..first, [XDataValue::Integer16(POST), text]);
    data.upsert_record(record);
}

fn swung(size: &mut Dimension, kind: u8, gauge: &Gauge) {
    let line = gauge.line.unwrap_or_default();
    let spots: Vec<[f64; 2]> = gauge.points.as_chunks::<2>().0.to_vec();
    let put = |held: &mut Vector3, to: [f64; 2]| *held = flat(to, held.z);
    match (&mut *size, spots.as_slice()) {
        (Dimension::Angular3Pt(own), [a, b, apex]) => {
            put(&mut own.first_point, *a);
            put(&mut own.second_point, *b);
            put(&mut own.angle_vertex, *apex);
            let held = own.definition_point;
            size.set_definition_point(flat(line, held.z));
        }
        (Dimension::Angular2Ln(own), [a, b, c, d]) => {
            put(&mut own.first_point, *a);
            put(&mut own.second_point, *b);
            put(&mut own.angle_vertex, *c);
            put(&mut own.dimension_arc, line);
            let held = own.definition_point;
            size.set_definition_point(flat(*d, held.z));
        }
        _ => return,
    }
    if let Some(value) = gauge.value(kind) {
        size.base_mut().actual_measurement = value.to_radians();
    }
}

fn defined(size: &mut Dimension, kind: u8, gauge: &Gauge) {
    let [ax, ay, bx, by] = *gauge.points.as_slice() else {
        return;
    };
    let moved = |at: Vector3, x: f64, y: f64| Vector3::new(x, y, at.z);
    match size {
        Dimension::Linear(own) if kind == LINEAR => {
            own.first_point = moved(own.first_point, ax, ay);
            own.second_point = moved(own.second_point, bx, by);
        }
        Dimension::Aligned(own) => {
            own.first_point = moved(own.first_point, ax, ay);
            own.second_point = moved(own.second_point, bx, by);
        }
        Dimension::Radius(own) => {
            own.angle_vertex = moved(own.angle_vertex, ax, ay);
            own.definition_point = moved(own.definition_point, bx, by);
        }
        Dimension::Diameter(own) => {
            own.definition_point = moved(own.definition_point, ax, ay);
            own.angle_vertex = moved(own.angle_vertex, bx, by);
        }
        _ => return,
    }
    if let Some([x, y]) = gauge.line {
        let held = size.definition_point();
        size.set_definition_point(moved(held, x, y));
    }
}

pub(in crate::change) fn set(doc: &mut CadDocument, handle: Handle, want: &SetDim) -> Done<()> {
    let ask = Ask {
        sweep: None,
        from: want.from,
        to: want.to,
        index: want.index,
        line: want.line,
        words: want.words,
        text: want.text.clone(),
        post: want.post.clone(),
    };
    if ask == Ask::default() {
        return Err("`set_dim` takes `from`, `to`, `line` or `words`, each [x, y], or `text` with <> for the measured value, or `post`".to_owned());
    }
    asked(doc, handle, want, &ask)
}

pub(in crate::change) fn sweep(doc: &mut CadDocument, handle: Handle, way: Sweep) -> Done<()> {
    let ask = Ask {
        sweep: Some(way),
        ..Ask::default()
    };
    asked(doc, handle, &SetDim::default(), &ask)
}

fn asked(doc: &mut CadDocument, handle: Handle, want: &SetDim, ask: &Ask) -> Done<()> {
    alone(doc, handle)?;
    joined(doc, handle, want)?;
    let held = arc_drawing::picture(doc, handle).ok_or(UNREAD)?;
    let new = held
        .gauge
        .asked(held.kind, ask, &held.items)
        .map_err(said)?;
    let words = held.items.iter().find_map(|item| {
        let at = own(item).ok()?;
        let entity = doc.get_entity(at)?;
        drawn(entity)
            .is_some_and(|text| !text.trim().is_empty())
            .then_some(at)
    });
    let label = held
        .gauge
        .labelled(held.kind, &new, &held.items)
        .map_err(said)?;
    let written = words.zip(label).and_then(|(at, label)| {
        let mut entity = doc.get_entity(at)?.clone();
        write(&mut entity, label);
        Some((at, entity))
    });
    let shown = written
        .as_ref()
        .and_then(|(_, entity)| arc_drawing::worded(doc, entity));
    let drawn = redraw(
        held.kind,
        (&held.gauge, &new),
        &held.items,
        ask,
        shown.as_ref(),
    )
    .map_err(said)?;
    if let Some((at, entity)) = written
        && let Some(held) = doc.get_entity_mut(at)
    {
        *held = entity;
    }
    let model = drawn
        .like
        .and_then(|at| held.items.get(at))
        .map(own)
        .transpose()?;
    for at in drawn.more {
        let like = model.and_then(|like| doc.get_entity(like)).cloned();
        let Some(mut fresh) = like else {
            return Err(said(Refusal::Parts));
        };
        bare(&mut fresh, doc);
        if let EntityType::Line(line) = &mut fresh {
            placed(line, at);
        }
        put(doc, fresh)?;
    }
    let mut middle = None;
    for (item, change) in held.items.iter().zip(&drawn.moves) {
        let at = own(item)?;
        if words == Some(at) {
            middle = carried(change);
        }
        match change {
            Move::Still => {}
            Move::Gone => {
                doc.remove_entity(at);
            }
            Move::Line(ends) => {
                if let Some(EntityType::Line(line)) = doc.get_entity_mut(at) {
                    placed(line, *ends);
                }
            }
            Move::Bow {
                centre: [x, y],
                radius,
                angles: [from, to],
            } => {
                if let Some(EntityType::Arc(arc)) = doc.get_entity_mut(at) {
                    arc.center = Vector3::new(*x, *y, arc.center.z);
                    arc.radius = *radius;
                    arc.start_angle = from.to_radians();
                    arc.end_angle = to.to_radians();
                }
            }
            Move::Body { .. } => {
                if let Some((way, entity)) = carried(change).zip(doc.get_entity_mut(at)) {
                    turn(entity, &way);
                }
            }
        }
    }
    let Some(EntityType::Dimension(size)) = doc.get_entity_mut(handle) else {
        return Err(UNREAD.to_owned());
    };
    defined(size, held.kind, &new);
    if let (Dimension::Linear(own), Some(_)) = (&mut **size, &ask.sweep) {
        own.rotation = new.turn.to_radians();
    }
    let base = size.base_mut();
    if let Some(way) = middle {
        base.text_middle_point = way.apply(base.text_middle_point);
    } else if let Some(way) = &ask.sweep {
        let at = base.text_middle_point;
        base.text_middle_point = flat(way.at([at.x, at.y]), at.z);
    }
    if ask.words.is_some() {
        size.base_mut().text_user_positioned = true;
    }
    if let Some(text) = &want.text {
        let text = Some(text.clone()).filter(|text| !text.is_empty() && text != "<>");
        size.base_mut().set_text_override(text);
    }
    if let Some(post) = &want.post {
        posted(
            &mut size.base_mut().common.extended_data,
            &plain_post(held.kind, &signed(held.kind, post)),
        );
    }
    if matches!(held.kind, ANGULAR | CORNER) {
        swung(size, held.kind, &new);
    } else {
        refresh(size);
    }
    Ok(())
}
