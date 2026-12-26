use std::collections::HashMap;

use super::super::{Item, Sheet};
use super::page::Page;
use super::say::{ROUGH, count, handle, quote};
use super::shape::{Blocks, Kind};
use super::touch::{Touch, counted};
use super::{PAPER, Snapshot, Space, TEXT_MOST, called, say, spaces, views};
use crate::BBox;

const FILLS_MOST: usize = 8;

impl<'a> Page<'a> {
    fn parts(&mut self) {
        let sheet = self.sheet;
        if sheet.parts.is_empty() {
            return;
        }
        self.line(format_args!("named parts, {}:", sheet.parts.len()));
        for (name, members) in sheet.parts.iter().take(self.most) {
            let kind = members
                .first()
                .and_then(|index| usize::try_from(*index).ok())
                .and_then(|index| sheet.group_of.get(index).copied().flatten())
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| sheet.groups.get(index))
                .map_or_else(String::new, |kind| {
                    format!(" in {}", quote(&kind.name, TEXT_MOST))
                });
            self.line(format_args!(
                " {}{kind}: {}",
                quote(name, TEXT_MOST),
                count(members.len(), "item")
            ));
        }
        let left = sheet.parts.len().saturating_sub(self.most);
        if left > 0 {
            self.line(format_args!(" +{left} more parts: raise `most`"));
        }
    }

    fn drawn(&mut self, space: &Space<'a>, blocks: &Blocks<'a>) {
        let sheet = self.sheet;
        if space.name == PAPER {
            let own = space.items.iter();
            let own: Vec<&Item> = own.filter(|item| Kind::of(&item.mark).drawn()).collect();
            if !own.is_empty() {
                self.line(format_args!("on the paper itself, {}", counted(&own)));
            }
            return;
        }
        let mut home: HashMap<&str, usize> = HashMap::new();
        for (index, group) in sheet.bundles.iter().enumerate() {
            for member in group {
                home.entry(member).or_insert(index);
            }
        }
        let found = views::views(sheet, space.items, blocks);
        let mut all: Vec<(String, Vec<&Item>)> = Vec::new();
        let place = if space.name.is_empty() {
            String::new()
        } else {
            format!(" in {}", space.name)
        };
        for (index, view) in found.found.into_iter().enumerate() {
            let number = index.saturating_add(1);
            let area = say::area(view.area, ROUGH);
            all.push((format!("view {number}{place} {area}"), view.items));
        }
        if !found.rest.is_empty() {
            all.push((format!("outside the views{place}"), found.rest));
        }
        if all.is_empty() {
            return;
        }
        self.line(format_args!(
            "views are found from the gaps between outlines, read one by its x and y as `region`; a group is one part in one view, given by a handle in it and its name in the file:"
        ));
        for (name, items) in all {
            self.line(format_args!("{name}, {}", counted(&items)));
            let mut groups: Vec<(usize, Vec<&Item>)> = Vec::new();
            let mut slots: HashMap<usize, usize> = HashMap::new();
            let mut loose: Vec<&Item> = Vec::new();
            for item in items {
                let Some(group) = home.get(item.look.handle.as_str()) else {
                    loose.push(item);
                    continue;
                };
                let slot = *slots.entry(*group).or_insert_with(|| {
                    groups.push((*group, Vec::new()));
                    groups.len().saturating_sub(1)
                });
                if let Some((_, held)) = groups.get_mut(slot) {
                    held.push(item);
                }
            }
            for (index, held) in groups.iter().take(self.most) {
                let area = held
                    .iter()
                    .filter_map(|item| blocks.area(&item.mark))
                    .reduce(BBox::union)
                    .map_or_else(String::new, |area| say::area(area, ROUGH));
                let first = held.first().map(|item| item.look.handle.as_str());
                self.line(format_args!(
                    " group {}{} {area}: {}",
                    handle(first.unwrap_or_default()),
                    called(sheet, *index),
                    counted(held)
                ));
            }
            let left = groups.len().saturating_sub(self.most);
            if left > 0 {
                self.line(format_args!(" +{left} more groups: raise `most`"));
            }
            if groups.is_empty() {
                continue;
            }
            if !loose.is_empty() {
                self.line(format_args!(" not in a group: {}", counted(&loose)));
            }
        }
    }
}

pub(super) fn overview(sheet: &Sheet, most: usize) -> Snapshot {
    let mut page = Page::new(sheet, most);
    let blocks = Blocks::of(sheet);
    page.head();
    page.setting();
    page.parts();
    for space in spaces(sheet) {
        page.drawn(&space, &blocks);
        if page.opening == 0 {
            page.opening = page.text.len();
        }
        let mut tabled = page.tables(space.name, space.items);
        tabled.extend(page.placed_tables(space.name, space.items, &blocks));
        let touch = Touch::of(sheet, space.items);
        let notes: Vec<&Item> = space
            .items
            .iter()
            .filter(|item| !Kind::of(&item.mark).drawn())
            .filter(|item| !tabled.contains(item.look.handle.as_str()))
            .collect();
        let (fills, notes): (Vec<&Item>, Vec<&Item>) = notes
            .into_iter()
            .partition(|item| Kind::of(&item.mark) == Kind::Hatch);
        if fills.len() > FILLS_MOST {
            let place = if space.name.is_empty() { "" } else { " in " };
            page.line(format_args!(
                "{}{place}{}, {}: read a region, a part or their layer for each",
                Kind::Hatch.words(),
                space.name,
                fills.len()
            ));
        } else {
            page.records(space.name, &fills, &touch);
        }
        page.records(space.name, &notes, &touch);
    }
    page.finish(0)
}
