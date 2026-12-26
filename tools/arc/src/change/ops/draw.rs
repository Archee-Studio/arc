use std::collections::BTreeMap;

use acadrust::entities::EntityType;
use acadrust::types::Transform;
use acadrust::{CadDocument, Handle, Vector3};
use arc_drawing::{Opening, Space};
use arc_geom::sheet::ops::{Create, Item, Replacement, SheetOp, Side};

use super::super::act::put;
use super::super::facts;
use super::super::give::anchored;
use super::Done;
use super::Use;
use super::claim;
use super::finite;
use super::found;
use super::hex;
use super::more::{drawn, noted};
use super::shape::{Kept, made, points_of, shaped, size_of, spot_of};
use super::style::looked;
use super::targets;
use crate::change::layout::bunch;
use crate::change::layout::redraw;
use crate::change::layout::tie;
use crate::change::sizes::dimension;
use crate::change::sizes::reshape;

fn window_for<'s>(item: &Item, openings: &'s [Opening]) -> Done<Option<&'s Opening>> {
    let points = points_of(item);
    let mut held = openings
        .iter()
        .filter(|opening| !points.is_empty() && points.iter().all(|[x, y]| opening.holds(*x, *y)));
    match (held.next(), held.next()) {
        (None, _) => Ok(None),
        (Some(only), None) if only.plain => Ok(Some(only)),
        (Some(_), None) => Err(
            "this is drawn over a turned or clipped viewport, which cannot take new items yet"
                .to_owned(),
        ),
        (Some(_), Some(_)) => {
            Err("this is drawn where viewports overlap; draw it inside one viewport".to_owned())
        }
    }
}

fn to_model(item: &Item, opening: &Opening) -> Item {
    let moved = |flat: &[f64]| -> Vec<f64> {
        flat.as_chunks::<2>()
            .0
            .iter()
            .flat_map(|[x, y]| opening.model_of(*x, *y))
            .collect()
    };
    let k = opening.scale;
    let mut out = item.clone();
    match &mut out {
        Item::Hatch { ls, sc, .. } => {
            *ls = ls.iter().map(|ring| moved(ring)).collect();
            *sc = Some(sc.unwrap_or(1.0) * k);
        }
        Item::Circle { p, r, .. } | Item::Arc { p, r, .. } => {
            *p = moved(p);
            *r *= k;
        }
        Item::Text { p, ht, .. } => {
            *p = moved(p);
            *ht *= k;
        }
        Item::Words { p, ht, wd, .. } => {
            *p = moved(p);
            *ht *= k;
            *wd = wd.map(|wide| wide * k);
        }
        Item::Ellipse { p, m, .. } => {
            *p = moved(p);
            for part in m {
                *part *= k;
            }
        }
        Item::Dimension { p, at, .. } => {
            *p = moved(p);
            *at = moved(at);
        }
        Item::Line { p, .. }
        | Item::Poly { p, .. }
        | Item::Rect { p, .. }
        | Item::Insert { p, .. }
        | Item::Leader { p, .. } => *p = moved(p),
    }
    out
}

pub(super) fn created(
    doc: &mut CadDocument,
    op: &SheetOp,
    names: &mut BTreeMap<String, String>,
    space: Option<&Space>,
    create: &Create,
) -> Done<()> {
    if !op.handles.is_empty() || create.new_handles.len() != create.items.len() {
        return Err("create names no handles and one new handle per item".to_owned());
    }
    let space = space.ok_or("the drawing shows no sheet to draw on")?;
    let model = doc.header.model_space_block_handle;
    for (item, name) in create.items.iter().zip(&create.new_handles) {
        let opening = match create.on {
            None if !space.model => window_for(item, &space.openings)?,
            _ => None,
        };
        let (owner, item, scale) = match (opening, create.on) {
            (Some(opening), _) => (model, to_model(item, opening), opening.scale),
            (None, Some(Side::Model)) => (model, item.clone(), 1.0),
            (None, _) => (space.owner, item.clone(), 1.0),
        };
        let mut entity = made(doc, &item, scale)?;
        entity.common_mut().owner_handle = owner;
        let handle = put(doc, entity)?;
        claim(doc, names, name, handle)?;
        if let Item::Leader {
            note: Some(note), ..
        } = &item
        {
            let note = found(doc, names, note, Use::Read)?;
            noted(doc, handle, note)?;
        }
    }
    Ok(())
}

fn upright(normal: Vector3) -> bool {
    normal.x.abs() <= 1e-9 && normal.y.abs() <= 1e-9 && normal.z.abs() > 0.0
}

fn elevation(entity: &EntityType) -> Option<f64> {
    let level = |normal: Vector3, z: f64| (upright(normal) && normal.z > 0.0).then_some(z);
    match entity {
        EntityType::Line(own) => ((own.start.z - own.end.z).abs() <= 1e-9)
            .then_some(own.start.z)
            .and_then(|z| level(own.normal, z)),
        EntityType::Circle(own) => level(own.normal, own.center.z),
        EntityType::Arc(own) => level(own.normal, own.center.z),
        EntityType::Ellipse(own) => level(own.normal, own.center.z),
        EntityType::LwPolyline(own) => level(own.normal, own.elevation),
        EntityType::Polyline2D(own) => level(own.normal, own.elevation),
        EntityType::Hatch(own) => level(own.normal, own.elevation),
        _ => Some(0.0),
    }
}

fn same_kind(entity: &EntityType, item: &Item) -> bool {
    matches!(
        (entity, item),
        (EntityType::Line(_), Item::Line { .. })
            | (
                EntityType::LwPolyline(_) | EntityType::Polyline2D(_),
                Item::Poly { .. } | Item::Rect { .. }
            )
            | (EntityType::Circle(_), Item::Circle { .. })
            | (EntityType::Arc(_), Item::Arc { .. })
            | (EntityType::Ellipse(_), Item::Ellipse { .. })
            | (EntityType::Text(_), Item::Text { .. })
            | (EntityType::Hatch(_), Item::Hatch { .. })
            | (EntityType::Dimension(_), Item::Dimension { .. })
    )
}

fn regrown(doc: &mut CadDocument, handle: Handle, item: &Item) -> Done<()> {
    let old = doc
        .get_entity(handle)
        .cloned()
        .ok_or_else(|| format!("handle {} is not on the sheet", hex(handle)))?;
    if !same_kind(&old, item) {
        return Err(format!(
            "this {} ({}) cannot be replaced by that kind of item",
            facts::kind(&old),
            hex(handle)
        ));
    }
    let mut fresh = match (&old, item) {
        (EntityType::Dimension(size), Item::Dimension { .. }) => {
            let base = size.base();
            let (block, look) = (base.block_name.clone(), base.style_name.clone());
            let kept = Kept {
                block: Some(&block),
                look: Some(&look),
                text: &base.text,
                scale: dimension::scale_of(doc, &block),
            };
            size_of(doc, item, &kept)?.ok_or("a dimension needs a dimension item")?
        }
        (EntityType::Text(text), Item::Text { p, s, ht, ro, .. }) => {
            let rotation = ro.unwrap_or(0.0);
            finite(&[*ht, rotation])?;
            if *ht <= 0.0 || s.trim().is_empty() {
                return Err("text needs letters and a height more than 0".to_owned());
            }
            if !upright(text.normal) {
                return Err(format!(
                    "{} lies on a tilted plane, which cannot be redrawn here yet",
                    hex(handle)
                ));
            }
            let flip = if text.normal.z < 0.0 { -1.0 } else { 1.0 };
            let wcs = spot_of(p)?;
            let mut own = text.clone();
            let base = anchored(&own);
            let at = Vector3::new(flip * wcs.x, wcs.y, base.z);
            let shift = at - base;
            own.insertion_point = own.insertion_point + shift;
            if let Some(aligned) = own.alignment_point {
                own.alignment_point = Some(aligned + shift);
            }
            own.value.clone_from(s);
            own.height = *ht;
            own.rotation = (flip * rotation).to_radians();
            EntityType::Text(own)
        }
        _ => {
            let level = elevation(&old).ok_or_else(|| {
                format!(
                    "{} lies on a tilted plane, which cannot be redrawn here yet",
                    hex(handle)
                )
            })?;
            let mut fresh = match drawn(doc, item, 1.0)? {
                Some(own) => own,
                None => shaped(doc, item)?,
            };
            if level.abs() > 1e-12 {
                fresh
                    .as_entity_mut()
                    .apply_transform(&Transform::from_translation(Vector3::new(0.0, 0.0, level)));
            }
            fresh
        }
    };
    *fresh.common_mut() = old.common().clone();
    looked(doc, &mut fresh, item.look())?;
    if let Some(held) = doc.get_entity_mut(handle) {
        *held = fresh;
    }
    Ok(())
}

pub(super) fn replaced(
    doc: &mut CadDocument,
    op: &SheetOp,
    names: &mut BTreeMap<String, String>,
    replacement: &Replacement,
) -> Done<()> {
    if let Replacement::SetDim(want) = replacement {
        let [handle] = targets(doc, op, names, Use::Geometry)?[..] else {
            return Err("this edit changes one dimension".to_owned());
        };
        return redraw::set(doc, handle, want);
    }
    if let Replacement::SetNote(want) = replacement {
        let mut all = targets(doc, op, names, Use::Note)?;
        if let (Some(_), [handle]) = (&want.text, all.as_mut_slice())
            && let Some(EntityType::Leader(own)) = doc.get_entity(*handle)
        {
            if own.annotation_handle.is_null() {
                return Err(
                    "this leader has no text of its own: change the text beside it".to_owned(),
                );
            }
            *handle = found(doc, names, &hex(own.annotation_handle), Use::Note)?;
        }
        return tie::set(doc, &all, want);
    }
    let Replacement::Geometry { items } = replacement else {
        let handles = targets(doc, op, names, Use::Geometry)?;
        let edges = reshape::edges(replacement)
            .iter()
            .map(|name| found(doc, names, name, Use::Read))
            .collect::<Done<Vec<_>>>()?;
        let picked = reshape::Picked {
            targets: &handles,
            edges: &edges,
        };
        let groups = match replacement {
            Replacement::Offset { .. } => Vec::new(),
            _ => handles
                .first()
                .map(|first| bunch::holding(doc, *first))
                .unwrap_or_default(),
        };
        let grown = reshape::reshaped(doc, &picked, replacement)?;
        bunch::join(doc, &groups, &grown);
        let wanted = reshape::names(replacement);
        if grown.len() != wanted.len() {
            return Err(format!(
                "this edit makes {} new entities and names {}",
                grown.len(),
                wanted.len()
            ));
        }
        for (name, handle) in wanted.iter().zip(grown) {
            claim(doc, names, name, handle)?;
        }
        return Ok(());
    };
    let handles = targets(doc, op, names, Use::Geometry)?;
    if handles.len() != items.len() {
        return Err(format!(
            "geometry takes {} entities, one per item",
            items.len()
        ));
    }
    for (handle, item) in handles.into_iter().zip(items) {
        regrown(doc, handle, item)?;
    }
    Ok(())
}
