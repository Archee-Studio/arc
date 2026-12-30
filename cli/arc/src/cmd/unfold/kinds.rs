use std::collections::BTreeSet;

use arc_compiler::syntax::{ItemKind, parse};
use arc_kernel::solid::Body;
use arc_machine::Machine;
use arc_paper::parts_list;

use super::things::{Thing, centre_of, under};

const RINGS: [&str; 2] = ["std/mcad/fasteners/nut.arcl", "std/mcad/fasteners/washer.arcl"];

pub(super) struct Row {
    number: usize,
    pub name: String,
    pub material: String,
    pub bodies: Vec<String>,
}

pub(super) struct Kinds {
    pub pages: Vec<Vec<usize>>,
    pub rows: Vec<Vec<Row>>,
}

fn rows(machine: &Machine, things: &[Thing<'_>]) -> Vec<Vec<Row>> {
    let list = parts_list(machine);
    let own = |thing: &Thing<'_>| {
        let mine = list.iter().filter_map(|line| {
            let bodies: Vec<String> = line.bodies.iter().filter(|body| under(body, &thing.node.path)).cloned().collect();
            (!bodies.is_empty()).then(|| Row {
                number: line.number,
                name: line.name.clone(),
                material: line.material.clone(),
                bodies,
            })
        });
        mine.collect()
    };
    things.iter().map(own).collect()
}

fn plain(name: &str) -> String {
    name.chars().filter(|one| *one != '_').collect::<String>().to_lowercase()
}

fn ring_kinds() -> BTreeSet<String> {
    let sources = RINGS.iter().filter_map(|path| arc_std::text(path));
    let mut names = BTreeSet::new();
    for source in sources {
        for item in parse(source).file.items {
            if let ItemKind::Part(part) = item.kind {
                let _new = names.insert(plain(&part.name));
            }
        }
    }
    names
}

fn runs_through(machine: &Machine, thing: &Thing<'_>, ring: &Thing<'_>) -> bool {
    let inside = |path: &str| -> Vec<&Body> { machine.bodies.iter().filter(|body| under(&body.path, path)).collect() };
    let (rings, posts) = (inside(&ring.node.path), inside(&thing.node.path));
    let held = |ring: &&Body| ring.bounds().is_some_and(|room| posts.iter().any(|post| post.contains(centre_of(room))));
    !rings.is_empty() && rings.iter().all(held)
}

fn group(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(head, _)| head)
}

fn reaches(pages: &[Vec<usize>], things: &[Thing<'_>], from: usize, to: usize) -> bool {
    let needs = |at: usize| {
        let mine = pages.get(at).into_iter().flatten().filter_map(|one| things.get(*one));
        let needs: Vec<usize> = mine.flat_map(|one| &one.needs).copied().collect();
        (0..pages.len()).filter(move |other| *other != at && pages.get(*other).is_some_and(|page| page.iter().any(|one| needs.contains(one))))
    };
    let mut open: Vec<usize> = needs(from).filter(|next| *next != to).collect();
    let mut known = vec![from];
    while let Some(at) = open.pop() {
        if at == to {
            return true;
        }
        if !known.contains(&at) {
            known.push(at);
            open.extend(needs(at));
        }
    }
    false
}

fn sets(machine: &Machine, things: &[Thing<'_>]) -> Vec<Vec<usize>> {
    let kinds = ring_kinds();
    let ring = |one: &Thing<'_>| kinds.contains(&plain(&one.node.of));
    let bare_of_others = |at: usize| things.iter().all(|other| ring(other) || !other.needs.contains(&at));
    let mut pages: Vec<Vec<usize>> = (0..things.len()).map(|at| vec![at]).collect();
    for (at, one) in things.iter().enumerate().filter(|(_, one)| ring(one)) {
        let mut others = things.iter().enumerate().filter(|(other, thing)| *other != at && !ring(thing) && bare_of_others(*other));
        if let Some((bolt, _)) = others.find(|(_, thing)| runs_through(machine, thing, one)) {
            pages.iter_mut().filter(|page| page.first() == Some(&at)).for_each(Vec::clear);
            pages.iter_mut().filter(|page| page.first() == Some(&bolt)).for_each(|page| page.push(at));
        }
    }
    pages.retain(|page| !page.is_empty());
    pages
}

pub(super) struct Kind {
    pub name: String,
    pub material: String,
    pub count: usize,
    pub first: usize,
}

impl Kinds {
    pub(super) fn tally(&self, page: &[usize]) -> Vec<Kind> {
        let mut out: Vec<(usize, Kind)> = Vec::new();
        for at in page {
            for row in self.rows.get(*at).into_iter().flatten() {
                match out.iter_mut().find(|(number, _)| *number == row.number) {
                    Some((_, kind)) => kind.count += row.bodies.len(),
                    None => out.push((row.number, Kind {
                        name: row.name.clone(),
                        material: row.material.clone(),
                        count: row.bodies.len(),
                        first: *at,
                    })),
                }
            }
        }
        out.into_iter().map(|(_, kind)| kind).collect()
    }
}

pub(super) fn of(machine: &Machine, things: &[Thing<'_>]) -> Kinds {
    let rows = rows(machine, things);
    let mut pages = sets(machine, things);
    let kind = |page: &[usize]| -> Option<(Vec<usize>, String)> {
        let mut numbers: Vec<usize> = page.iter().filter_map(|at| rows.get(*at)).flatten().map(|row| row.number).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let lead = things.get(*page.first()?)?;
        let host = things.get(*lead.needs.first()?)?;
        (!numbers.is_empty()).then(|| (numbers, group(&host.node.path).to_owned()))
    };
    let mut at = 0;
    while at < pages.len() {
        let mut next = at + 1;
        while next < pages.len() {
            let same = pages.get(at).zip(pages.get(next)).is_some_and(|(a, b)| kind(a).is_some() && kind(a) == kind(b));
            if same && !reaches(&pages, things, at, next) && !reaches(&pages, things, next, at) && !beside(&pages, things, at, next) {
                let more = pages.remove(next);
                if let Some(page) = pages.get_mut(at) {
                    page.extend(more);
                }
            } else {
                next += 1;
            }
        }
        at += 1;
    }
    Kinds { pages, rows }
}

fn beside(pages: &[Vec<usize>], things: &[Thing<'_>], a: usize, b: usize) -> bool {
    let empty = Vec::new();
    let (a, b) = (pages.get(a).unwrap_or(&empty), pages.get(b).unwrap_or(&empty));
    let stands = |one: &[usize], two: &[usize]| one.iter().filter_map(|at| things.get(*at)).any(|thing| thing.needs.iter().any(|need| two.contains(need)));
    stands(a, b) || stands(b, a)
}
