use std::sync::Arc;

use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::ink::paper::{Dim, Item, TEXT, wide};
use crate::project::hatch::clear::knockout::{Knockout, MIN_FRAGMENT};

const PAD_ALONG: f64 = 0.7;
const PAD_PERP: f64 = 1.0;
const WALL_INSET: f64 = 0.5;
const STEEP: f64 = 0.3;

pub(super) struct Band {
    way: P2,
    up: P2,
    along: (f64, f64),
    perp: (f64, f64),
}

impl Band {
    pub(super) fn from_items(items: &[Item]) -> Vec<Self> {
        items.iter().filter_map(Self::from_item).collect()
    }

    fn from_item(item: &Item) -> Option<Self> {
        let Item::Dim(dim) = item else {
            return None;
        };
        if !dim.bare || dim.spot.is_none() {
            return None;
        }
        Self::from_dim(dim)
    }

    fn from_dim(dim: &Dim) -> Option<Self> {
        let (a, b) = dim.ends();
        if a.to(b) < 2.0 * WALL_INSET + 1.0 {
            return None;
        }
        let way = a.way(b);
        let raw_up = way.left();
        let words = dim.words();
        let line_p = dim.line.dot(raw_up);
        let up = if words.at.dot(raw_up) >= line_p {
            raw_up
        } else {
            P2::new(-raw_up.x, -raw_up.y)
        };
        let half = wide(&dim.label, words.height.max(TEXT)) / 2.0 + PAD_ALONG;
        let mid = words.at.dot(way);
        let end_lo = a.dot(way).min(b.dot(way)) + WALL_INSET;
        let end_hi = a.dot(way).max(b.dot(way)) - WALL_INSET;
        let along = ((mid - half).max(end_lo), (mid + half).min(end_hi));
        if along.1 <= along.0 {
            return None;
        }
        let perp_line = dim.line.dot(up);
        let perp = (perp_line - PAD_PERP, words.at.dot(up) + 0.1);
        Some(Self {
            way,
            up,
            along,
            perp,
        })
    }

    fn cut_span(&self, a: P2, b: P2) -> Option<(f64, f64)> {
        let seg = a.way(b);
        if seg.dot(self.way).abs() > STEEP {
            return None;
        }
        let (u0, u1) = (a.dot(self.way), b.dot(self.way));
        let (v0, v1) = (a.dot(self.up), b.dot(self.up));
        if u0.min(u1) < self.along.0 || u0.max(u1) > self.along.1 {
            return None;
        }
        let dv = v1 - v0;
        if dv.abs() < 1e-9 {
            return None;
        }
        let t0 = (self.perp.0 - v0) / dv;
        let t1 = (self.perp.1 - v0) / dv;
        let (lo, hi) = (t0.min(t1).max(0.0), t0.max(t1).min(1.0));
        (hi > lo + 1e-9).then_some((lo, hi))
    }
}

pub(super) fn clip_line(bands: &[Band], a: P2, b: P2) -> Option<Vec<(P2, P2)>> {
    let len = a.to(b);
    if bands.is_empty() || !len.is_finite() || len <= 1e-9 {
        return None;
    }
    let mut cuts: Vec<(f64, f64)> = bands.iter().filter_map(|band| band.cut_span(a, b)).collect();
    if cuts.is_empty() {
        return None;
    }
    cuts.sort_by(|l, r| l.0.total_cmp(&r.0));
    let mut cursor = 0.0_f64;
    let mut out = Vec::new();
    for (start, end) in cuts {
        if start > cursor && (start - cursor) * len >= MIN_FRAGMENT {
            out.push((a.mix(b, cursor), a.mix(b, start)));
        }
        cursor = cursor.max(end);
    }
    if 1.0 > cursor && (1.0 - cursor) * len >= MIN_FRAGMENT {
        out.push((a.mix(b, cursor), b));
    }
    Some(out)
}

pub(super) fn clip_path(bands: &[Band], path: &Path2) -> Option<Vec<Path2>> {
    match path {
        Path2::Line(a, b) => {
            let kept = clip_line(bands, *a, *b)?;
            Some(kept.into_iter().map(|(a, b)| Path2::Line(a, b)).collect())
        }
        _ => None,
    }
}

pub(super) fn clear(
    items: &mut Vec<Item>,
    parts: &mut Vec<(Arc<str>, Path2)>,
    pieces: fn(&Path2, &Knockout) -> Option<Vec<Path2>>,
) {
    let letters: Vec<Item> = items
        .iter()
        .filter(|item| matches!(item, Item::Dim(dim) if dim.bare && dim.spot.is_some()))
        .cloned()
        .collect();
    let field = Knockout::from_items(&letters);
    if field.is_empty() {
        return;
    }
    let bands = Band::from_items(&letters);
    let cut_with = |ink: Ink, path: &Path2| {
        let base = pieces(path, &field);
        if ink != Ink::Outline || bands.is_empty() {
            return base;
        }
        let next = base.unwrap_or_else(|| vec![path.clone()]);
        let mut changed = false;
        let out: Vec<Path2> = next
            .into_iter()
            .flat_map(|seg| match clip_path(&bands, &seg) {
                Some(kept) => {
                    changed = true;
                    kept
                }
                None => vec![seg],
            })
            .collect();
        changed.then_some(out)
    };
    let stroked = |ink: Ink| matches!(ink, Ink::Outline | Ink::Hidden | Ink::Thin);
    *items = std::mem::take(items)
        .into_iter()
        .flat_map(|item| match &item {
            Item::Stroke(stroke) if stroked(stroke.ink) => match cut_with(stroke.ink, &stroke.path) {
                Some(kept) => {
                    let ink = stroke.ink;
                    kept.into_iter().map(|path| Item::Stroke(Stroke { ink, path })).collect()
                }
                None => vec![item],
            },
            _ => vec![item],
        })
        .collect();
    *parts = std::mem::take(parts)
        .into_iter()
        .flat_map(|(name, path)| match cut_with(Ink::Outline, &path) {
            Some(kept) => kept.into_iter().map(|path| (name.clone(), path)).collect(),
            None => vec![(name, path)],
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::paper::{ARROW, Spot};

    #[test]
    fn keyway_walls_clear_below_dim_arrow_while_shaft_walls_stay_intact() {
        let dim = Dim {
            a: P2::new(-10.0, 0.0),
            b: P2::new(10.0, 0.0),
            line: P2::new(0.0, 0.0),
            turn: 0.0,
            label: "⌀20 k6".to_owned(),
            value: 20.0,
            bare: true,
            slide: 0.0,
            spot: Some(Box::new(Spot {
                starts: (P2::new(-10.0, 0.0), P2::new(10.0, 0.0)),
                ends: None,
                text: Some(P2::new(0.0, 1.5 + TEXT / 2.0)),
                turn: Some(0.0),
                out: Some(false),
                past: 0.0,
                height: TEXT,
                arrow: ARROW,
            })),
            layer: None,
        };
        let bands = Band::from_items(&[Item::Dim(dim)]);
        let inner = clip_line(&bands, P2::new(-3.0, -10.0), P2::new(-3.0, 10.0)).unwrap_or_default();
        assert_eq!(inner.len(), 2);
        let lower_end = inner.first().map(|seg| seg.1.y).unwrap_or(0.0);
        assert!((lower_end - (-1.0)).abs() < 1e-6, "lower_end={lower_end}");
        let outer = clip_line(&bands, P2::new(-10.0, -10.0), P2::new(-10.0, 10.0));
        assert!(outer.is_none());
    }
}
