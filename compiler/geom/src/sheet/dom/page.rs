use std::collections::HashMap;
use std::fmt;

use super::super::{Block, Item, Layer, Mark, Sheet};
use super::say::{EXACT, FENCE, ROUGH, handle, list, num, put, quote, spot};
use super::shape::{Kind, told};
use super::touch::{End, Touch};
use super::views::pattern;
use super::{POINTS_MOST, Snapshot, TEXT_MOST, called, layer, say, shape, spaces};
use crate::Point;

const LEVEL: f64 = 1e-3;

fn on(handles: &[&str]) -> String {
    if handles.is_empty() {
        "nothing".to_owned()
    } else {
        list(handles.iter().copied(), 4)
    }
}

fn measured<'a>(mark: &Mark, ends: &[End<'a>]) -> Option<Vec<End<'a>>> {
    let Mark::Dimension {
        gauge: Some(gauge),
        kind: 0 | 1,
        ..
    } = mark
    else {
        return None;
    };
    let ([a, b], [ax, ay, bx, by]) = (ends, *gauge.points.first_chunk::<4>()?) else {
        return None;
    };
    let (from, to) = (Point::new(ax, ay), Point::new(bx, by));
    let level = |at: Point, tip: &End<'_>| {
        let (x, y) = (b.at.x - a.at.x, b.at.y - a.at.y);
        ((at.x - tip.at.x) * x + (at.y - tip.at.y) * y).abs() <= LEVEL * x.hypot(y)
    };
    let own = |at: Point, tip: &End<'a>| End {
        at,
        on: tip.on.clone(),
        way: None,
    };
    if level(from, a) && level(to, b) {
        Some(vec![own(from, a), own(to, b)])
    } else if level(from, b) && level(to, a) {
        Some(vec![own(from, b), own(to, a)])
    } else {
        None
    }
}

pub(super) fn record(
    sheet: &Sheet,
    item: &Item,
    touch: &Touch<'_>,
    places: usize,
    most: usize,
) -> String {
    let mut out = told(&item.mark, places, most);
    match Kind::of(&item.mark) {
        Kind::Dimension => {
            let ends = touch.ends(item);
            let measured = measured(&item.mark, &ends);
            for (index, end) in measured.as_deref().unwrap_or(&ends).iter().enumerate() {
                let word = if index == 0 { "from" } else { "to" };
                put(
                    &mut out,
                    format_args!(" {word} {} on {}", spot(end.at, places), on(&end.on)),
                );
            }
            if let (Some(_), Some(tip)) = (&measured, ends.first()) {
                put(
                    &mut out,
                    format_args!(", its line through {}", spot(tip.at, places)),
                );
            }
        }
        Kind::Leader => {
            if let Some(own) = touch.points(item) {
                let at = spot(own.at, places);
                let apart = if out.is_empty() { "" } else { " " };
                let place = match (own.on.as_slice(), own.fills.as_slice()) {
                    ([], []) => touch.group(own.at).map_or_else(
                        || "on nothing".to_owned(),
                        |(index, group)| {
                            let name = called(sheet, index);
                            format!("within the box of group {}{name}", handle(group))
                        },
                    ),
                    ([], fills) => format!("in hatch {}", on(fills)),
                    (edges, _) => format!("on {}", on(edges)),
                };
                put(&mut out, format_args!("{apart}points at {at} {place}"));
                if !own.says.is_empty() {
                    put(&mut out, format_args!(" for {}", on(&own.says)));
                }
            }
        }
        Kind::Tolerance => {
            if let Some(area) = touch.blocks.area(&item.mark) {
                put(&mut out, format_args!(" at {}", spot(area.min, places)));
            }
        }
        _ => {}
    }
    out
}

fn title(sheet: &Sheet, item: &Item) -> String {
    let kind = Kind::of(&item.mark);
    let mut out = kind.words().to_owned();
    if let Mark::Insert(own) = &item.mark {
        put(&mut out, format_args!(" {}", quote(&own.block, TEXT_MOST)));
    }
    put(
        &mut out,
        format_args!(" on layer {}", quote(layer(sheet, item), TEXT_MOST)),
    );
    if kind.drawn()
        && let Some(name) = pattern(sheet, item)
    {
        put(
            &mut out,
            format_args!(", linetype {}", quote(name, TEXT_MOST)),
        );
    }
    if item.look.color.is_some() {
        let color = say::color(item.look.color.as_ref());
        put(&mut out, format_args!(", color {color}"));
    }
    if item.look.lineweight.is_some() {
        let weight = say::weight(item.look.lineweight);
        put(&mut out, format_args!(", weight {weight}"));
    }
    out
}

pub(super) struct Page<'a> {
    pub(super) sheet: &'a Sheet,
    pub(super) text: String,
    pub(super) opening: usize,
    pub(super) listed: usize,
    pub(super) shown: Vec<String>,
    pub(super) most: usize,
    pub(super) places: usize,
    pub(super) letters: usize,
}

impl<'a> Page<'a> {
    pub(super) fn new(sheet: &'a Sheet, most: usize) -> Self {
        Self {
            sheet,
            text: String::new(),
            opening: 0,
            listed: 0,
            shown: Vec::new(),
            most,
            places: ROUGH,
            letters: TEXT_MOST,
        }
    }

    pub(super) fn line(&mut self, args: fmt::Arguments<'_>) {
        put(&mut self.text, args);
        self.text.push('\n');
    }

    pub(super) fn records(&mut self, space: &str, items: &[&'a Item], touch: &Touch<'a>) {
        let mut order: Vec<(Kind, String)> = Vec::new();
        let mut held: HashMap<(Kind, String), Vec<&Item>> = HashMap::new();
        for item in items {
            let key = (Kind::of(&item.mark), title(self.sheet, item));
            held.entry(key.clone())
                .or_insert_with(|| {
                    order.push(key);
                    Vec::new()
                })
                .push(item);
        }
        order.sort_by_key(|(kind, _)| *kind);
        for key in order {
            let Some(own) = held.get(&key) else {
                continue;
            };
            let place = if space.is_empty() { "" } else { " in " };
            self.line(format_args!("{}{place}{space}, {}:", key.1, own.len()));
            let most = if key.0.drawn() {
                self.letters.min(POINTS_MOST)
            } else {
                self.letters
            };
            let most = if self.letters == usize::MAX {
                usize::MAX
            } else {
                most
            };
            for item in own.iter().take(self.most) {
                let told = record(self.sheet, item, touch, self.places, most);
                self.line(format_args!(" {} {told}", handle(&item.look.handle)));
                self.listed = self.listed.saturating_add(1);
                self.shown.push(item.look.handle.clone());
            }
            let left = own.len().saturating_sub(self.most);
            if left > 0 {
                let first = own.get(self.most).map(|item| item.look.handle.as_str());
                self.line(format_args!(
                    " +{left} more not listed, the first is {}: raise `most` or narrow by region",
                    handle(first.unwrap_or_default())
                ));
            }
        }
    }

    pub(super) fn head(&mut self) {
        let sheet = self.sheet;
        let [x0, y0, x1, y1] = sheet.extents.map(|own| num(own, ROUGH));
        self.line(format_args!(
            "sheet {} in {}, x{x0}..{x1} y{y0}..{y1}",
            quote(&sheet.layout, TEXT_MOST),
            quote(&sheet.units, TEXT_MOST)
        ));
        self.text.push_str(FENCE);
    }

    pub(super) fn setting(&mut self) {
        let sheet = self.sheet;
        let others: Vec<String> = sheet
            .views
            .iter()
            .filter(|name| **name != sheet.layout)
            .map(|name| quote(name, TEXT_MOST))
            .collect();
        if !others.is_empty() {
            self.line(format_args!("other layouts: {}", others.join(" ")));
        }
        for port in &sheet.viewports {
            self.line(format_args!(
                "viewport at {} size {} shows model around {} at scale {}",
                say::at(port.centre, ROUGH),
                say::at([port.width, port.height], ROUGH),
                say::at(port.view, ROUGH),
                num(port.height / port.view_height, EXACT)
            ));
        }
        let mut used = vec![0usize; sheet.layers.len()];
        for item in spaces(sheet).iter().flat_map(|space| space.items) {
            let index = usize::try_from(item.look.layer).ok();
            if let Some(slot) = index.and_then(|index| used.get_mut(index)) {
                *slot = slot.saturating_add(1);
            }
        }
        let (full, bare): (Vec<_>, Vec<_>) = sheet
            .layers
            .iter()
            .zip(used)
            .partition(|(_, many)| *many > 0);
        let named = |(own, many): &(&Layer, usize)| {
            let mut out = quote(&own.name, TEXT_MOST);
            if *many > 0 {
                put(&mut out, format_args!(" {many}"));
            }
            if own.off {
                out.push_str(" off");
            }
            if own.locked {
                out.push_str(" locked");
            }
            out
        };
        for (word, all) in [("layers", full), ("empty layers", bare)] {
            if all.is_empty() {
                continue;
            }
            let shown: Vec<String> = all.iter().take(self.most).map(named).collect();
            let left = all.len().saturating_sub(shown.len());
            let ending = if left > 0 {
                format!(" and {left} more")
            } else {
                String::new()
            };
            self.line(format_args!("{word}: {}{ending}", shown.join(", ")));
        }
        for (kind, many) in &sheet.skipped {
            self.line(format_args!(
                "the reader could not read {many} of kind {}",
                quote(kind, TEXT_MOST)
            ));
        }
        let own = shape::drawings(sheet);
        let inner: Vec<&Block> = sheet
            .blocks
            .iter()
            .filter(|block| !own.contains(block.name.as_str()))
            .collect();
        if !inner.is_empty() {
            let shown: Vec<String> = inner
                .iter()
                .take(self.most)
                .map(|own| format!("{} {}", quote(&own.name, TEXT_MOST), own.items.len()))
                .collect();
            let left = inner.len().saturating_sub(shown.len());
            let ending = if left > 0 {
                format!(" and {left} more")
            } else {
                String::new()
            };
            self.line(format_args!(
                "block definitions and their item counts: {}{ending}",
                shown.join(", ")
            ));
        }
    }

    pub(super) fn finish(self, outside: usize) -> Snapshot {
        let total = self.sheet.entities().count();
        let counted = total.saturating_sub(self.listed);
        let mut text = self.text;
        let inner = self
            .sheet
            .blocks
            .iter()
            .map(|own| own.items.len())
            .fold(0usize, usize::saturating_add);
        put(
            &mut text,
            format_args!(
                "listed {} of {total} entities; {counted} only counted, {inner} of them inside blocks",
                self.listed
            ),
        );
        if outside > 0 {
            put(&mut text, format_args!(", {outside} outside this request"));
        }
        text.push_str(". Ask by region, layer, part or group, block or handles for the rest.\n");
        Snapshot {
            text,
            opening: self.opening,
            listed: self.listed,
            shown: self.shown,
            counted,
        }
    }
}
