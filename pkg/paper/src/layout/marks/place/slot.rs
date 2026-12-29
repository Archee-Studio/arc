pub(crate) use crate::layout::check::clash::Page;
pub(crate) use crate::ink::flat::Box2;
pub(crate) use crate::ink::paper::{ARROW, Dim, Item, TEXT, wide};
use crate::layout::marks::avoid::cost;

pub(crate) fn is_slot_fit(label: &str) -> bool {
    let mut parts = label.split_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    if !first.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return false;
    }
    let Some(fit) = parts.next() else {
        return false;
    };
    fit.split('/').any(|side| {
        let low = side.trim().to_ascii_lowercase();
        matches!(low.as_str(), "n9" | "js9" | "p9")
    })
}

pub(crate) fn anchor(items: &mut [Item], area: Box2, others: &[Item]) {
    let mut page = Page::default();
    for item in others {
        page.add(item);
    }
    page.guard_sections(others);
    for idx in 0..items.len() {
        let Some(Item::Dim(dim)) = items.get(idx).cloned() else {
            continue;
        };
        if dim.bare || !is_slot_fit(&dim.label) || dim.turn.sin().abs() >= 1e-6 {
            continue;
        }
        let (p, q) = dim.ends();
        let mid_x = f64::midpoint(p.x, q.x);
        let half_span = (q.x - p.x).abs() * 0.5;
        let width = wide(&dim.label, TEXT);
        let max_off = half_span + 1.5 * ARROW + width * 0.5 + 2.0;
        if (dim.words().at.x - mid_x).abs() <= max_off {
            continue;
        }
        let rest: Vec<Dim> = items
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != idx)
            .map(|(_, item)| item)
            .chain(others)
            .filter_map(|item| match item {
                Item::Dim(other) => Some(other.clone()),
                _ => None,
            })
            .collect();
        let before = cost(&dim, &page, &rest);
        let mut best: Option<(f64, Dim)> = None;
        for candidate in [0.0_f64, -0.01_f64] {
            let mut probe = dim.clone();
            probe.slide = candidate;
            let x = probe.words().at.x;
            let in_bounds = x >= area.low.x && x <= area.high.x;
            let dist = (x - mid_x).abs();
            let score = if in_bounds { dist } else { dist + 1_000.0 };
            if best.as_ref().is_none_or(|(prev, _)| score < *prev) {
                best = Some((score, probe));
            }
        }
        let Some((_, mut cand)) = best else {
            continue;
        };
        let x = cand.words().at.x;
        let delta = x - mid_x;
        if delta.abs() > max_off {
            cand.slide -= delta.signum() * (delta.abs() - max_off);
        }
        if let Some(spot) = &mut cand.spot
            && let Some(text) = &mut spot.text
        {
            text.x = text.x.clamp(mid_x - max_off, mid_x + max_off);
        }
        if cost(&cand, &page, &rest) <= before + 1e-9
            && let Some(slot) = items.get_mut(idx)
        {
            *slot = Item::Dim(cand);
        }
    }
}
