use acadrust::entities::{
    AttachmentPoint, Ellipse, EntityType, Insert, Leader, LeaderCreationType, MText,
};
use acadrust::tables::BlockRecord;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, Handle, Vector3};
use arc_geom::sheet::ops::Item;

use super::Done;
use super::finite;
use super::shape::{pairs, spot_of};
use crate::change::sizes::dimension::{ARROW, look_for};

const DIM_SCALE: i16 = 40;
const DIM_ARROW: i16 = 41;

fn oval(p: &[f64], m: &[f64], q: f64, a: Option<&[f64]>) -> Done<Ellipse> {
    let (centre, major) = (spot_of(p)?, spot_of(m)?);
    finite(&[q])?;
    if major.length() <= 1e-9 || q <= 0.0 || q > 1.0 {
        return Err("an ellipse needs a long axis and a ratio over 0, up to 1".to_owned());
    }
    let mut made = Ellipse::from_center_axes(centre, major, q);
    if let Some(a) = a {
        finite(a)?;
        let [start, end] = a else {
            return Err("an elliptical arc has a start and an end".to_owned());
        };
        (made.start_parameter, made.end_parameter) = (*start, *end);
    }
    Ok(made)
}

fn fits(record: &BlockRecord, name: &str) -> bool {
    record.name.eq_ignore_ascii_case(name.trim())
        && !record.is_model_space()
        && !record.is_paper_space()
}

fn placed(doc: &CadDocument, name: &str, at: &[f64], [sx, sy, ro]: [f64; 3]) -> Done<Insert> {
    finite(&[sx, sy, ro])?;
    if sx == 0.0 || sy == 0.0 {
        return Err("a block needs a scale other than 0".to_owned());
    }
    let record = doc
        .block_records
        .iter()
        .find(|record| fits(record, name))
        .ok_or_else(|| format!("the drawing has no block {name}"))?;
    let filled = record.entity_handles.iter().any(|handle| {
        matches!(
            doc.get_entity(*handle),
            Some(EntityType::AttributeDefinition(_))
        )
    });
    if filled {
        return Err(format!(
            "block {name} has fields to fill in, so copy one that is placed"
        ));
    }
    Ok(Insert::new(record.name.clone(), spot_of(at)?)
        .with_scale(sx, sy, sx.abs())
        .with_rotation(ro.to_radians()))
}

pub(in crate::change) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\\' | '{' | '}' => out.extend(['\\', letter]),
            '\n' => out.push_str("\\P"),
            _ => out.push(letter),
        }
    }
    out
}

const fn anchor(place: u8) -> Option<AttachmentPoint> {
    Some(match place {
        1 => AttachmentPoint::TopLeft,
        2 => AttachmentPoint::TopCenter,
        3 => AttachmentPoint::TopRight,
        4 => AttachmentPoint::MiddleLeft,
        5 => AttachmentPoint::MiddleCenter,
        6 => AttachmentPoint::MiddleRight,
        7 => AttachmentPoint::BottomLeft,
        8 => AttachmentPoint::BottomCenter,
        9 => AttachmentPoint::BottomRight,
        _ => return None,
    })
}

fn pointer(doc: &CadDocument, p: &[f64], scale: f64) -> Done<Leader> {
    let points = pairs(p)?;
    let apart = points
        .windows(2)
        .all(|pair| matches!(pair, [a, b] if (a.x - b.x).hypot(a.y - b.y) > 1e-9));
    if points.len() < 2 || !apart {
        return Err("a leader needs two points or more, all apart".to_owned());
    }
    let mut made = Leader::from_vertices(
        points
            .iter()
            .map(|at| Vector3::new(at.x, at.y, 0.0))
            .collect(),
    );
    made.dimension_style = look_for(doc, None);
    made.arrow_enabled = true;
    made.hookline_enabled = false;
    made.creation_type = LeaderCreationType::NoAnnotation;
    let mut look = ExtendedDataRecord::new("ACAD");
    look.values = vec![
        XDataValue::String("DSTYLE".to_owned()),
        XDataValue::ControlString("{".to_owned()),
        XDataValue::Integer16(DIM_SCALE),
        XDataValue::Real(1.0),
        XDataValue::Integer16(DIM_ARROW),
        XDataValue::Real(ARROW * scale),
        XDataValue::ControlString("}".to_owned()),
    ];
    made.common.extended_data.add_record(look);
    Ok(made)
}

pub(super) fn drawn(doc: &CadDocument, item: &Item, scale: f64) -> Done<Option<EntityType>> {
    Ok(Some(match item {
        Item::Ellipse { p, m, q, a, .. } => EntityType::Ellipse(oval(p, m, *q, a.as_deref())?),
        Item::Insert {
            bk, p, sx, sy, ro, ..
        } => {
            let sx = sx.unwrap_or(1.0);
            let size = [sx, sy.unwrap_or(sx), ro.unwrap_or(0.0)];
            EntityType::Insert(placed(doc, bk, p, size)?)
        }
        Item::Words {
            p,
            s,
            ht,
            ro,
            j,
            wd,
            ..
        } => {
            let (ro, wide) = (ro.unwrap_or(0.0), wd.unwrap_or(0.0));
            finite(&[*ht, ro, wide])?;
            if *ht <= 0.0 || wide < 0.0 || s.trim().is_empty() {
                return Err("text needs letters and a height more than 0".to_owned());
            }
            let mut text = MText::with_value(escaped(s), spot_of(p)?)
                .with_height(*ht)
                .with_width(wide);
            text.rotation = ro.to_radians();
            text.attachment_point =
                anchor(j.unwrap_or(1)).ok_or("text hangs from one of nine places, 1 to 9")?;
            doc.header
                .current_text_style_name
                .clone_into(&mut text.style);
            EntityType::MText(Box::new(text))
        }
        Item::Leader { p, .. } => EntityType::Leader(pointer(doc, p, scale)?),
        _ => return Ok(None),
    }))
}

pub(super) fn noted(doc: &mut CadDocument, leader: Handle, note: Handle) -> Done<()> {
    if !matches!(doc.get_entity(note), Some(EntityType::MText(_))) {
        return Err("a leader points from a paragraph of text".to_owned());
    }
    if let Some(EntityType::Leader(own)) = doc.get_entity_mut(leader) {
        own.annotation_handle = note;
        own.creation_type = LeaderCreationType::WithText;
    }
    if let Some(text) = doc.get_entity_mut(note) {
        text.common_mut().reactors.push(leader);
    }
    Ok(())
}
