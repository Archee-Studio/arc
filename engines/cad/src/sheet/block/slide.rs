use super::PART;
use crate::check::faults;
use crate::clash::{Page, clashes};
use crate::paper::{Item, Sheet, Sign};

const REACH: u8 = 6;
const SLACK: f64 = 0.25;

fn slid(sign: &Sign, (dx, dy): (f64, f64)) -> Sign {
    let mut sign = sign.clone();
    sign.at = sign.at.shift(dx, dy);
    for lead in sign.leads.iter_mut().filter(|lead| lead.points.len() > 1) {
        if let Some(end) = lead.points.last_mut() {
            *end = end.shift(dx, dy);
        }
    }
    sign
}

fn struck(sizes: &Page, sign: &Sign) -> bool {
    let mut own = Page::default();
    own.add(&Item::Sign(Box::new(sign.clone())));
    let mut plates = own.plates.iter();
    plates.any(|plate| {
        sizes
            .rules
            .iter()
            .any(|rule| plate.span(rule, SLACK).is_some())
    })
}

fn ways(step: f64) -> impl Iterator<Item = (f64, f64)> {
    let along = |by: f64| [(by, 0.0), (-by, 0.0)];
    let across = |by: f64| [(0.0, by), (0.0, -by)];
    let reach = move || (1..=REACH).map(move |count| f64::from(count) * step);
    reach().flat_map(along).chain(reach().flat_map(across))
}

pub(in crate::sheet) fn slide_numbers(sheet: &mut Sheet) {
    let mut sizes = Page::default();
    for item in sheet
        .items
        .iter()
        .filter(|item| matches!(item, Item::Dim(_)))
    {
        sizes.add(item);
    }
    for index in 0..sheet.items.len() {
        let sign = match sheet.items.get(index) {
            Some(Item::Sign(sign)) if sign.name == PART && struck(&sizes, sign) => {
                sign.as_ref().clone()
            }
            _ => continue,
        };
        let wrong = |sheet: &Sheet| clashes(sheet).len() + faults(sheet).len();
        let before = wrong(sheet);
        for by in ways(sheet.text) {
            let moved = slid(&sign, by);
            if struck(&sizes, &moved) {
                continue;
            }
            put(sheet, index, moved);
            if wrong(sheet) < before {
                break;
            }
            put(sheet, index, sign.clone());
        }
    }
}

fn put(sheet: &mut Sheet, index: usize, sign: Sign) {
    if let Some(slot) = sheet.items.get_mut(index) {
        *slot = Item::Sign(Box::new(sign));
    }
}

#[cfg(test)]
#[path = "slide.test.rs"]
mod tests;
