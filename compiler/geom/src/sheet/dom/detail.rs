use std::collections::HashSet;

use super::super::{Item, Label, Sheet};
use super::page::Page;
use super::say::EXACT;
use super::touch::Touch;
use super::{Ask, DETAIL_MOST, DomError, Snapshot, Space, layer, spaces};

fn members<'a>(sheet: &'a Sheet, name: &str) -> Result<HashSet<&'a str>, DomError> {
    if let Some((_, places)) = sheet.parts.iter().find(|(own, _)| own == name) {
        let all: Vec<&Item> = sheet
            .items
            .iter()
            .chain(sheet.model.iter().flatten())
            .collect();
        return Ok(places
            .iter()
            .filter_map(|index| usize::try_from(*index).ok())
            .filter_map(|index| all.get(index))
            .map(|item| item.look.handle.as_str())
            .collect());
    }
    let named = |wanted: fn(&Label) -> &str| -> HashSet<&'a str> {
        let all = sheet.bundles.iter().zip(&sheet.labels);
        let own = all.filter(|(_, label)| wanted(label) == name);
        own.flat_map(|(group, _)| group.iter().map(String::as_str))
            .collect()
    };
    let holds = |group: &&Vec<String>| group.iter().any(|own| own.eq_ignore_ascii_case(name));
    sheet
        .bundles
        .iter()
        .find(holds)
        .map(|group| group.iter().map(String::as_str).collect())
        .or_else(|| Some(named(|own| &own.name)).filter(|own| !own.is_empty()))
        .or_else(|| Some(named(|own| &own.about)).filter(|own| !own.is_empty()))
        .filter(|_| !name.is_empty())
        .ok_or_else(|| DomError::Part(name.to_owned()))
}

fn checked(sheet: &Sheet, ask: &Ask<'_>) -> Result<(), DomError> {
    if let Some(area) = ask.region {
        let all = [area.min.x, area.min.y, area.max.x, area.max.y];
        if !all.iter().all(|own| own.is_finite())
            || area.min.x > area.max.x
            || area.min.y > area.max.y
        {
            return Err(DomError::Region);
        }
    }
    if let Some(name) = ask.layer
        && !sheet.layers.iter().any(|own| own.name == name)
    {
        return Err(DomError::Layer(name.to_owned()));
    }
    Ok(())
}

pub(super) fn detail(sheet: &Sheet, ask: &Ask<'_>) -> Result<Snapshot, DomError> {
    checked(sheet, ask)?;
    let mut page = Page::new(sheet, ask.most.unwrap_or(DETAIL_MOST));
    if !ask.handles.is_empty() {
        page.letters = usize::MAX;
        page.places = EXACT;
    }
    let part = ask.part.map(|name| members(sheet, name)).transpose()?;
    let inside = match ask.block {
        None => None,
        Some(name) => Some(
            sheet
                .blocks
                .iter()
                .find(|own| own.name == name)
                .ok_or_else(|| DomError::Block(name.to_owned()))?,
        ),
    };
    let rooms = match inside {
        Some(own) => vec![Space {
            name: "block",
            items: &own.items,
        }],
        None => spaces(sheet),
    };
    let wanted: HashSet<String> = ask.handles.iter().map(|own| own.to_uppercase()).collect();
    let known: HashSet<&str> = rooms
        .iter()
        .flat_map(|room| room.items)
        .map(|item| item.look.handle.as_str())
        .collect();
    let missing: Vec<String> = ask
        .handles
        .iter()
        .filter(|own| !known.contains(own.to_uppercase().as_str()))
        .map(|own| (*own).to_owned())
        .collect();
    if !missing.is_empty() {
        return Err(DomError::Handles(missing));
    }
    page.head();
    let mut outside = 0usize;
    for room in rooms {
        let touch = Touch::of(sheet, room.items);
        let fits = |item: &&Item| {
            let own = item.look.handle.as_str();
            part.as_ref().is_none_or(|part| part.contains(own))
                && (wanted.is_empty() || wanted.contains(own))
                && ask.layer.is_none_or(|name| layer(sheet, item) == name)
                && ask.region.is_none_or(|region| {
                    let area = touch.blocks.area(&item.mark);
                    area.is_some_and(|area| area.intersects(region))
                })
        };
        let (own, others): (Vec<&Item>, Vec<&Item>) = room.items.iter().partition(fits);
        page.records(room.name, &own, &touch);
        let shown: HashSet<&str> = own.iter().map(|item| item.look.handle.as_str()).collect();
        let near = |item: &&Item| {
            let ends = touch.ends(item).into_iter().flat_map(|end| end.on);
            let tip = touch.points(item).into_iter().flat_map(|own| own.on);
            ends.chain(tip).any(|handle| shown.contains(handle))
        };
        let (near, far): (Vec<&Item>, Vec<&Item>) = others.into_iter().partition(near);
        if !near.is_empty() {
            page.line(format_args!("also touching these:"));
            page.records(room.name, &near, &touch);
        }
        outside = outside.saturating_add(far.len());
    }
    Ok(page.finish(outside))
}
