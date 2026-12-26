use acadrust::entities::{EntityType, Leader};
use acadrust::types::Transform;
use acadrust::{CadDocument, Handle, Vector3};
use arc_geom::sheet::Sweep;
use arc_geom::sheet::ops::SetNote;

use crate::change::ops::escaped;

use crate::change::line::shape::turn;

type Done<T> = Result<T, String>;

const TINY: f64 = 1e-9;

fn leader(doc: &mut CadDocument, handle: Handle) -> Done<&mut Leader> {
    match doc.get_entity_mut(handle) {
        Some(EntityType::Leader(own)) => Ok(own),
        _ => Err("this edit moves a leader".to_owned()),
    }
}

fn sound(own: &Leader) -> Done<()> {
    let apart = |pair: &[Vector3]| matches!(pair, [a, b] if (*b - *a).length() > TINY);
    if own.vertices.len() > 1 && own.vertices.windows(2).all(apart) {
        Ok(())
    } else {
        Err("the points of a leader must stay apart".to_owned())
    }
}

fn bend(own: &mut Leader, index: usize, [x, y]: [f64; 2]) -> Done<()> {
    let last = own.vertices.len().saturating_sub(1);
    let held = own
        .vertices
        .get_mut(index)
        .ok_or("this leader has no such point")?;
    let to = Vector3::new(x, y, held.z);
    let by = to - *held;
    *held = to;
    if index == last && !own.annotation_handle.is_null() {
        own.annotation_offset = own.annotation_offset + by;
    }
    sound(own)
}

fn follow(own: &mut Leader, by: Vector3) -> Done<()> {
    let landed = matches!(own.vertices.as_slice(),
        [_, .., a, b] if own.vertices.len() > 2 && (a.y - b.y).abs() <= TINY);
    let kept = own
        .vertices
        .len()
        .saturating_sub(if landed { 2 } else { 1 });
    for at in own.vertices.iter_mut().skip(kept) {
        *at = *at + by;
    }
    sound(own)
}

fn carried(doc: &mut CadDocument, handles: &[Handle], [dx, dy]: [f64; 2]) -> Done<()> {
    let [first, leaders @ ..] = handles else {
        return Err("name what moves".to_owned());
    };
    let by = Vector3::new(dx, dy, 0.0);
    let entity = doc.get_entity_mut(*first).ok_or("it was deleted before")?;
    match entity {
        EntityType::Text(_)
        | EntityType::MText(_)
        | EntityType::Insert(_)
        | EntityType::Tolerance(_) => turn(entity, &Transform::from_translation(by)),
        _ => return Err("a leader points from a text, a block or a tolerance frame".to_owned()),
    }
    for handle in leaders {
        let own = leader(doc, *handle)?;
        if own.annotation_handle != *first {
            return Err("this leader belongs to another text".to_owned());
        }
        follow(own, by)?;
    }
    Ok(())
}

fn worded(doc: &mut CadDocument, handle: Handle, text: &str) -> Done<()> {
    if text.replace("%%v", "").replace("^J", "").trim().is_empty() {
        return Err("`text` needs letters; to remove the item, delete it".to_owned());
    }
    match doc.get_entity_mut(handle) {
        Some(EntityType::Tolerance(own)) => text.clone_into(&mut own.text),
        Some(EntityType::Text(own)) => {
            if text.contains('\n') {
                return Err("this text has one line".to_owned());
            }
            text.clone_into(&mut own.value);
            own.common.raw_record = None;
        }
        Some(EntityType::MText(own)) => {
            own.value = escaped(text);
            own.common.raw_record = None;
        }
        Some(EntityType::MultiLeader(own)) if own.context.has_text_contents => {
            own.context.text_string = escaped(text);
            own.common.raw_record = None;
        }
        Some(EntityType::Dimension(_)) => {
            return Err("the text of a size changes with `set_dim`".to_owned());
        }
        _ => {
            return Err(
                "`text` changes a text, a note, the text of a leader or the cells of a tolerance frame"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

fn over(way: &Sweep, at: Vector3) -> Vector3 {
    let [x, y] = way.at([at.x, at.y]);
    Vector3::new(x, y, at.z)
}

fn along(way: &Sweep, of: Vector3) -> Vector3 {
    let turn = way.turned(of.y.atan2(of.x).to_degrees()).to_radians();
    Vector3::new(turn.cos(), turn.sin(), 0.0)
}

pub(in crate::change) fn sweep(
    doc: &mut CadDocument,
    handle: Handle,
    way: &Sweep,
    picked: &[Handle],
) -> Done<()> {
    let wide = arc_drawing::frame_width(doc, handle);
    match doc.get_entity_mut(handle) {
        Some(EntityType::Leader(own)) => {
            let last = own.vertices.last().copied().unwrap_or_default();
            for at in &mut own.vertices {
                *at = over(way, *at);
            }
            let (end, words) = (over(way, last), last + own.annotation_offset);
            let words = if picked.contains(&own.annotation_handle) {
                over(way, words)
            } else {
                words
            };
            own.annotation_offset = words - end;
            if !way.flips {
                own.horizontal_direction = along(way, own.horizontal_direction);
            }
            own.common.raw_record = None;
            sound(own)
        }
        Some(EntityType::Tolerance(own)) => {
            let wide = wide.ok_or("this frame cannot be read, so it cannot be turned")?;
            let half = own.direction * (wide / 2.0);
            let mut next = along(way, own.direction);
            let mut at = over(way, own.insertion_point);
            if way.flips {
                let middle = over(way, own.insertion_point + half);
                if next.x < -TINY || (next.x <= TINY && next.y < 0.0) {
                    next = next * -1.0;
                }
                at = middle - next * (wide / 2.0);
            }
            (own.insertion_point, own.direction) = (at, next);
            own.common.raw_record = None;
            Ok(())
        }
        _ => Err("only a leader or a tolerance frame turns this way".to_owned()),
    }
}

pub(in crate::change) fn set(
    doc: &mut CadDocument,
    handles: &[Handle],
    want: &SetNote,
) -> Done<()> {
    let numbers = [want.to, want.by];
    if numbers
        .iter()
        .flatten()
        .flatten()
        .any(|own| !own.is_finite())
    {
        return Err("a number in this op is not a number".to_owned());
    }
    match (handles, want) {
        (
            [handle],
            SetNote {
                index: Some(index),
                to: Some(to),
                by: None,
                text: None,
            },
        ) => bend(leader(doc, *handle)?, *index, *to),
        (
            handles,
            SetNote {
                index: None,
                to: None,
                by: Some(by),
                text: None,
            },
        ) => carried(doc, handles, *by),
        (
            [handle],
            SetNote {
                index: None,
                to: None,
                by: None,
                text: Some(text),
            },
        ) => worded(doc, *handle, text),
        _ => Err(
            "`set_note` takes one of: `text`; `index` and `to` [x, y] for a point of a leader (0 is its tip); `by` [dx, dy] for a text and its leaders"
                .to_owned(),
        ),
    }
}
