use arc_paper::flip::{Reel, Thing as Shown};

use super::things::{Thing, under};

const HIDDEN: f64 = 0.25;

fn waits(needs: &[Vec<usize>]) -> Vec<Vec<bool>> {
    let mut later = vec![vec![false; needs.len()]; needs.len()];
    for (from, row) in later.iter_mut().enumerate() {
        let mut open = vec![from];
        while let Some(at) = open.pop() {
            for (next, _) in needs.iter().enumerate().filter(|(_, needs)| needs.contains(&at)) {
                if let Some(known) = row.get_mut(next).filter(|known| !**known) {
                    *known = true;
                    open.push(next);
                }
            }
        }
    }
    later
}

fn shared(a: &str, b: &str) -> usize {
    a.split('.').zip(b.split('.')).take_while(|(one, two)| one == two).count()
}

pub(super) fn of(things: &[Thing<'_>], pages: &[Vec<usize>], reel: &Reel<'_>) -> Vec<usize> {
    let shown = |one: &Thing<'_>| Shown { names: vec![one.node.path.clone()], sides: one.sides.iter().map(|(_, side)| *side).collect() };
    let seen = reel.hidden(&things.iter().map(shown).collect::<Vec<_>>());
    let hides = |at: usize, other: usize| {
        let shares = seen.get(at).and_then(|row| row.get(other)).into_iter().flatten();
        let levels = things.get(other).map_or(&[][..], |one| &one.sides);
        let path = things.get(at).map_or("", |one| one.node.path.as_str());
        let apart = shares.zip(levels).filter(|(_, (level, _))| !under(path, level));
        apart.map(|(share, _)| *share).fold(0.0, f64::max)
    };
    let page_of = |thing: usize| pages.iter().position(|page| page.contains(&thing));
    let needs: Vec<Vec<usize>> = pages
        .iter()
        .enumerate()
        .map(|(at, page)| {
            let own = page.iter().filter_map(|one| things.get(*one)).flat_map(|one| &one.needs);
            own.filter_map(|need| page_of(*need)).filter(|need| *need != at).collect()
        })
        .collect();
    let waits = waits(&needs);
    let members = |at: usize| pages.get(at).map_or(&[][..], Vec::as_slice);
    let lead = |at: usize| members(at).first().and_then(|one| things.get(*one)).map_or("", |one| one.node.path.as_str());
    let mut left: Vec<usize> = (0..pages.len()).collect();
    let mut order: Vec<usize> = Vec::with_capacity(pages.len());
    while !left.is_empty() {
        let last = order.last().map_or("", |at| lead(*at));
        let cost = |at: usize| -> f64 {
            let later = |other: usize| waits.get(at).and_then(|row| row.get(other)).copied().unwrap_or(false);
            let others = left.iter().filter(|other| **other != at && !later(**other)).flat_map(|other| members(*other));
            let most = others.map(|other| members(at).iter().map(|one| hides(*one, *other)).fold(0.0, f64::max));
            most.filter(|share| *share >= HIDDEN).sum()
        };
        let ready = |at: &usize| needs.get(*at).is_some_and(|needs| needs.iter().all(|need| order.contains(need)));
        let near = |at: usize| shared(lead(at), last);
        let mut open: Vec<usize> = left.iter().copied().filter(ready).collect();
        if open.is_empty() {
            open.clone_from(&left);
        }
        let first = order.is_empty();
        let best = open.into_iter().min_by(|a, b| {
            let harm = if first { std::cmp::Ordering::Equal } else { cost(*a).total_cmp(&cost(*b)) };
            harm.then(near(*b).cmp(&near(*a))).then(a.cmp(b))
        });
        let Some(best) = best else { break };
        order.push(best);
        left.retain(|at| *at != best);
    }
    order
}
