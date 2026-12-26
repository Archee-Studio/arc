use std::collections::HashSet;

use super::super::{Item, Sheet};
use super::shape::{Blocks, Kind};
use crate::{BBox, Point};

const WHOLE: f64 = 0.8;

pub(super) struct View<'a> {
    pub(super) area: BBox,
    pub(super) items: Vec<&'a Item>,
}

pub(super) struct Views<'a> {
    pub(super) found: Vec<View<'a>>,
    pub(super) rest: Vec<&'a Item>,
}

const fn middle(area: BBox) -> Point {
    Point::new(
        f64::midpoint(area.min.x, area.max.x),
        f64::midpoint(area.min.y, area.max.y),
    )
}

pub(super) fn pattern<'a>(sheet: &'a Sheet, item: &'a Item) -> Option<&'a str> {
    let layer = usize::try_from(item.look.layer)
        .ok()
        .and_then(|index| sheet.layers.get(index));
    let own = item.look.linetype.as_deref();
    let name = own.or_else(|| layer.map(|layer| layer.linetype.as_str()))?;
    let upper = name.to_uppercase();
    let dashed = sheet.linetypes.iter().any(|(line, _)| *line == upper);
    dashed.then_some(name)
}

fn joined(mut boxes: Vec<BBox>) -> Vec<BBox> {
    boxes.sort_by(|a, b| {
        a.min
            .x
            .total_cmp(&b.min.x)
            .then(a.min.y.total_cmp(&b.min.y))
    });
    let mut done: Vec<BBox> = Vec::new();
    let mut open: Vec<BBox> = Vec::new();
    for own in boxes {
        let mut own = own;
        let mut index = 0;
        while let Some(held) = open.get(index).copied() {
            if held.max.x < own.min.x {
                done.push(open.swap_remove(index));
            } else if held.intersects(own) {
                own = own.union(open.swap_remove(index));
                index = 0;
            } else {
                index = index.saturating_add(1);
            }
        }
        open.push(own);
    }
    done.append(&mut open);
    done.sort_by(|a, b| {
        b.max
            .y
            .total_cmp(&a.max.y)
            .then(a.min.x.total_cmp(&b.min.x))
    });
    done
}

pub(super) fn views<'a>(sheet: &'a Sheet, items: &'a [Item], blocks: &Blocks<'a>) -> Views<'a> {
    let drawn: Vec<(&Item, Option<BBox>)> = items
        .iter()
        .filter(|item| Kind::of(&item.mark).drawn())
        .map(|item| (item, blocks.area(&item.mark)))
        .collect();
    let whole = drawn
        .iter()
        .filter_map(|(_, area)| *area)
        .reduce(BBox::union);
    let spans = |area: BBox| {
        whole.is_some_and(|whole| {
            area.max.x - area.min.x >= WHOLE * (whole.max.x - whole.min.x)
                && area.max.y - area.min.y >= WHOLE * (whole.max.y - whole.min.y)
        })
    };
    let solid = |item: &Item| pattern(sheet, item).is_none();
    let members: HashSet<&str> = sheet.bundles.iter().flatten().map(String::as_str).collect();
    let held = |item: &Item| members.contains(item.look.handle.as_str());
    let grouped = drawn.iter().any(|(item, _)| held(item));
    let boxes = |all: bool| -> Vec<BBox> {
        drawn
            .iter()
            .filter(|(item, _)| if grouped { held(item) } else { solid(item) })
            .filter_map(|(_, area)| *area)
            .filter(|area| all || !spans(*area))
            .collect()
    };
    let parts = boxes(false);
    let alone = parts.is_empty();
    let parts = joined(if alone { boxes(true) } else { parts });
    let mut found: Vec<View<'a>> = parts
        .into_iter()
        .map(|area| View {
            area,
            items: Vec::new(),
        })
        .collect();
    let mut rest = Vec::new();
    for (item, area) in drawn {
        let home = area.filter(|area| alone || !spans(*area)).and_then(|area| {
            let at = middle(area);
            found.iter_mut().find(|view| view.area.contains(at))
        });
        match home {
            Some(view) => view.items.push(item),
            None => rest.push(item),
        }
    }
    Views { found, rest }
}
