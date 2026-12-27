use std::collections::{HashMap, HashSet};

use acadrust::entities::EntityType;
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::{CadDocument, tables::BlockRecord};
use arc_cad::P2;

use super::{MODEL, Page, areas, filled, pages, ports, space};
use crate::ring::Area;

const PAPER: &str = "*Paper_Space";
const APART: f64 = 0.02;
const ALIKE: f64 = 0.8;

#[derive(Clone, Debug)]
pub(crate) struct Leaf {
    pub(crate) name: String,
    pub(crate) doc: CadDocument,
}

struct Shown<'p> {
    page: &'p Page,
    windows: Vec<Area>,
    frozen: Vec<Handle>,
}

fn size(own: Area) -> f64 {
    own.wide() * own.high()
}

fn common(a: Area, b: Area) -> f64 {
    let wide = a.high.x.min(b.high.x) - a.low.x.max(b.low.x);
    let high = a.high.y.min(b.high.y) - a.low.y.max(b.low.y);
    wide.max(0.0) * high.max(0.0)
}

fn windows(doc: &CadDocument, name: &str) -> Option<Vec<Area>> {
    let space = space(doc, Some(name)).ok().flatten()?;
    let all = space.openings.iter().map(|own| {
        let (x, y) = (own.half[0] * own.scale, own.half[1] * own.scale);
        own.plain.then(|| Area {
            low: P2::new(own.model[0] - x, own.model[1] - y),
            high: P2::new(own.model[0] + x, own.model[1] + y),
        })
    });
    let all: Option<Vec<Area>> = all.collect();
    all.filter(|all| !all.is_empty())
}

fn shown<'p>(doc: &CadDocument, pages: &'p [Page]) -> Vec<Shown<'p>> {
    let sheets: Vec<&Page> = pages
        .iter()
        .filter(|page| page.name != MODEL && filled(doc, page))
        .collect();
    if sheets.len() < 2 {
        return Vec::new();
    }
    sheets
        .into_iter()
        .filter_map(|page| {
            let mut frozen: Vec<Handle> = ports(doc, page)
                .into_iter()
                .flat_map(|port| port.frozen_layers.iter().copied())
                .collect();
            frozen.sort_unstable();
            Some(Shown {
                page,
                windows: windows(doc, &page.name)?,
                frozen,
            })
        })
        .collect()
}

fn apart(sheets: &[Shown<'_>]) -> bool {
    sheets.iter().enumerate().all(|(index, one)| {
        sheets.iter().skip(index + 1).all(|two| {
            one.windows.iter().all(|a| {
                let least = |b: &Area| size(*a).min(size(*b));
                two.windows
                    .iter()
                    .all(|b| common(*a, *b) <= APART * least(b))
            })
        })
    })
}

fn seat(doc: &CadDocument, handle: Handle, area: Option<Area>) -> Option<P2> {
    area.map(Area::middle)
        .or_else(|| match doc.get_entity(handle)? {
            EntityType::Dimension(own) => {
                let at = own.base().definition_point;
                Some(P2::new(at.x, at.y))
            }
            _ => None,
        })
}

fn cut(doc: &CadDocument, page: &Page, kept: &HashSet<Handle>) -> CadDocument {
    let mut out = doc.clone();
    let own: HashSet<Handle> = page.handles.iter().copied().collect();
    let space = |block: &BlockRecord| block.is_model_space() || block.is_paper_space();
    let gone: Vec<Handle> = out
        .block_records
        .iter()
        .filter(|block| space(block))
        .flat_map(|block| block.entity_handles.iter().copied())
        .filter(|handle| !kept.contains(handle) && !own.contains(handle))
        .collect();
    for handle in gone {
        out.remove_entity(handle);
    }
    let mut paper = Handle::NULL;
    for block in out.block_records.iter_mut() {
        if block.is_model_space() {
            block.entity_handles.retain(|handle| kept.contains(handle));
        } else if block.name.eq_ignore_ascii_case(PAPER) {
            paper = block.handle;
            block.entity_handles.clone_from(&page.handles);
        } else if block.is_paper_space() {
            block.entity_handles.clear();
        }
    }
    for handle in &page.handles {
        if let Some(entity) = out.get_entity_mut(*handle) {
            entity.common_mut().owner_handle = paper;
        }
    }
    out.objects.retain(|_, object| match object {
        ObjectType::Layout(layout) => {
            let own = layout.name == page.name;
            if own {
                layout.block_record = paper;
            }
            own || layout.name.eq_ignore_ascii_case(MODEL)
        }
        _ => true,
    });
    out
}

pub(crate) fn leaves(doc: &CadDocument) -> Result<Vec<Leaf>, String> {
    let pages = pages(doc);
    let sheets = shown(doc, &pages);
    if sheets.len() < 2 || !apart(&sheets) {
        return Ok(Vec::new());
    }
    let model = pages
        .last()
        .map_or_else(Vec::new, |page| page.handles.clone());
    let mut held: HashMap<usize, HashSet<Handle>> = HashMap::new();
    for (handle, area) in model.iter().zip(areas(doc, &model)?) {
        let home = seat(doc, *handle, area).and_then(|at| {
            let holds = |own: &Shown<'_>| own.windows.iter().any(|window| window.holds(at));
            sheets.iter().position(holds)
        });
        if let Some(home) = home {
            held.entry(home).or_default().insert(*handle);
        }
    }
    if held.len() < 2 {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (index, sheet) in sheets.iter().enumerate() {
        if let Some(kept) = held.get(&index) {
            out.push(Leaf {
                name: sheet.page.name.clone(),
                doc: cut(doc, sheet.page, kept),
            });
        }
    }
    Ok(out)
}

pub(crate) fn piled(doc: &CadDocument) -> Vec<String> {
    let pages = pages(doc);
    let sheets = shown(doc, &pages);
    let same = |one: &Shown<'_>, two: &Shown<'_>| {
        let ([a], [b]) = (one.windows.as_slice(), two.windows.as_slice()) else {
            return false;
        };
        let both = common(*a, *b);
        both > ALIKE * (size(*a) + size(*b) - both) && one.frozen == two.frozen
    };
    sheets
        .iter()
        .enumerate()
        .filter(|(index, one)| {
            let mut others = sheets.iter().enumerate().filter(|(at, _)| at != index);
            others.any(|(_, two)| same(one, two))
        })
        .map(|(_, one)| one.page.name.clone())
        .collect()
}

#[cfg(test)]
#[path = "leaves.test.rs"]
mod tests;
