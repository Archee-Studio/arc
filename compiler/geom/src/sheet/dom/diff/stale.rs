use std::collections::{HashMap, HashSet};

use super::super::super::{Item, Mark, Sheet};
use super::super::say::{EXACT, handle, list, sizes, spot};
use super::super::shape::{Kind, told};
use super::super::touch::{End, Meet, Touch};
use super::super::{HANDLES_MOST, TEXT_MOST, called, spaces};
use super::{Key, Side, keyed};

const STALE_MOST: usize = 40;
const REMOVED: &str = "which was removed";

#[derive(Default)]
pub(super) struct Stale {
    pub(super) lines: Vec<String>,
    pub(super) handles: Vec<String>,
    pub(super) untied: usize,
}

impl Stale {
    fn push(&mut self, item: &Item, why: &str) {
        self.handles.push(item.look.handle.clone());
        if self.handles.len() > STALE_MOST {
            return;
        }
        let mut name = told(&item.mark, EXACT, TEXT_MOST);
        if !name.is_empty() {
            name.insert(0, ' ');
        }
        self.lines.push(format!(
            "! {} {}{name} was not updated: {why}",
            Kind::of(&item.mark).word(),
            handle(&item.look.handle)
        ));
    }
}

fn holds<'a>(touch: &Touch<'a>, item: &Item) -> Vec<End<'a>> {
    match Kind::of(&item.mark) {
        Kind::Dimension => touch.ends(item),
        Kind::Leader => touch
            .points(item)
            .into_iter()
            .map(|own| {
                let on = if own.on.is_empty() { own.fills } else { own.on };
                End {
                    at: own.at,
                    on,
                    way: None,
                }
            })
            .collect(),
        _ => Vec::new(),
    }
}

struct Change<'a> {
    before: &'a Touch<'a>,
    after: &'a Touch<'a>,
    fates: &'a HashMap<String, &'static str>,
}

impl Change<'_> {
    fn gone(&self, own: &str) -> bool {
        self.fates.get(own) == Some(&REMOVED)
    }

    fn points(&self, end: &End<'_>, here: &[&str]) -> bool {
        let mut all = end.on.iter();
        all.all(|own| !self.gone(own) && here.contains(own))
    }

    fn measures(&self, end: &End<'_>) -> bool {
        let Some(way) = end.way else {
            return false;
        };
        let runs = |own: &&str| self.before.meets(own, way) == Meet::Runs;
        let best = if end.on.iter().any(runs) {
            Meet::Runs
        } else {
            Meet::Ends
        };
        let all = end.on.iter().copied();
        let mut kept = all
            .filter(|own| !self.gone(own) && self.before.meets(own, way) == best)
            .map(|own| self.after.meets(own, way) == best)
            .peekable();
        kept.peek().is_some() && kept.all(|own| own)
    }
}

const fn measures(mark: &Mark) -> bool {
    matches!(Kind::of(mark), Kind::Dimension | Kind::Leader)
}

fn drawn<'a>(sheet: &'a Sheet, name: &str) -> &'a [Item] {
    let mut all = spaces(sheet).into_iter();
    all.find(|own| own.name == name)
        .map_or(&[], |own| own.items)
}

pub(super) fn stale(
    was: &Side<'_>,
    now: &Side<'_>,
    moved: &HashSet<Key<'_>>,
    removed: &HashSet<Key<'_>>,
) -> Stale {
    let mut out = Stale::default();
    for space in spaces(was.sheet) {
        let of = |keys: &HashSet<Key<'_>>, fate: &'static str| -> Vec<(String, &'static str)> {
            let own = keys.iter().filter(|(name, ..)| *name == space.name);
            own.map(|(_, own, _)| ((*own).to_owned(), fate)).collect()
        };
        let mut fates: HashMap<String, &'static str> = HashMap::new();
        fates.extend(of(moved, "which changed"));
        fates.extend(of(removed, REMOVED));
        let edges = space.items.iter().any(|item| {
            let kind = Kind::of(&item.mark);
            (kind.drawn() || kind == Kind::Hatch) && fates.contains_key(&item.look.handle)
        });
        if !edges {
            continue;
        }
        let before = Touch::of(was.sheet, space.items);
        let next = drawn(now.sheet, space.name);
        let after = Touch::of(now.sheet, next);
        let change = Change {
            before: &before,
            after: &after,
            fates: &fates,
        };
        let twins: HashMap<Key<'_>, &Item> = keyed(space.name, next).into_iter().collect();
        for (key, item) in keyed(space.name, space.items) {
            if !measures(&item.mark) || moved.contains(&key) || removed.contains(&key) {
                continue;
            }
            let ends = holds(&before, item);
            let within = match ends.as_slice() {
                [end] if end.on.is_empty() => before.group(end.at).map(|own| (end.at, own)),
                _ => None,
            };
            if let Some((at, (index, first))) = within {
                let mut all = was.sheet.bundles.get(index).into_iter().flatten();
                if all.all(|own| fates.contains_key(own)) {
                    let name = called(was.sheet, index);
                    out.push(
                        item,
                        &format!(
                            "at {} it was in group {}{name}, all of which changed or was removed",
                            spot(at, EXACT),
                            handle(first)
                        ),
                    );
                }
                continue;
            }
            if ends.iter().all(|end| end.on.is_empty()) {
                out.untied = out.untied.saturating_add(1);
                continue;
            }
            let later = twins
                .get(&key)
                .map_or_else(Vec::new, |item| holds(&after, item));
            let mut steps = Vec::new();
            for (index, end) in ends.iter().enumerate() {
                let lost = end
                    .on
                    .iter()
                    .filter_map(|own| Some((*own, *fates.get(*own)?)))
                    .map(|(own, fate)| format!("{}, {fate}", handle(own)));
                let lost: Vec<String> = lost.collect();
                if lost.is_empty() {
                    continue;
                }
                let here = later.get(index).map_or(&[][..], |own| &own.on);
                let leader = Kind::of(&item.mark) == Kind::Leader;
                let still = if leader {
                    change.points(end, here)
                } else {
                    change.measures(end)
                };
                if still {
                    continue;
                }
                let here = if here.is_empty() {
                    let near = after.nearest(&end.on, end.at).filter(|_| leader);
                    near.map_or_else(
                        || "nothing".to_owned(),
                        |own| format!("nothing; its nearest point is {}", spot(own, EXACT)),
                    )
                } else {
                    list(here.iter().copied(), 4)
                };
                steps.push(format!(
                    "at {} it was on {} (now on {here})",
                    spot(end.at, EXACT),
                    lost.join(" and ")
                ));
            }
            if steps.is_empty() {
                continue;
            }
            out.push(item, &steps.join("; "));
        }
    }
    let cut = out.handles.len().saturating_sub(STALE_MOST);
    if cut > 0 {
        let names = out.handles.iter().skip(STALE_MOST).map(String::as_str);
        let names = list(names, HANDLES_MOST);
        out.lines.push(format!("! {cut} more not updated: {names}"));
    }
    if out.untied > 0 {
        out.lines.push(format!(
            "note: {} had no edge at the ends before this change, so they were not checked",
            sizes(out.untied)
        ));
    }
    out
}
