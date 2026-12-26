use arc_cad::{P2, Path2};

use crate::ink::Drawing;
use crate::view::Layout;

pub(crate) fn written<'w>(mut lines: impl Iterator<Item = &'w str>) -> Option<Layout> {
    lines.find_map(|line| {
        let low = line.to_lowercase().replace(['-', '\n'], " ");
        if low.contains("first angle") || low.contains("1st angle") {
            Some(Layout::First)
        } else if low.contains("third angle") || low.contains("3rd angle") {
            Some(Layout::Third)
        } else {
            None
        }
    })
}

pub(crate) fn sign(drawing: &Drawing) -> Option<Layout> {
    let strokes = || {
        let model = drawing.strokes.iter().map(|stroke| &stroke.path);
        model.chain(&drawing.signs)
    };
    let lines: Vec<(P2, P2)> = strokes()
        .filter_map(|path| match path {
            Path2::Line(a, b) if (a.x - b.x).abs() < 1e-3 && a.to(*b) < 30.0 => Some((*a, *b)),
            _ => None,
        })
        .collect();
    let rings: Vec<(P2, f64)> = strokes()
        .filter_map(|path| match path {
            Path2::Arc { center, radius, .. } if path.closed() && *radius < 15.0 => {
                Some((*center, *radius))
            }
            _ => None,
        })
        .collect();
    let slopes = |at: P2, r: f64| {
        strokes().any(|path| match path {
            Path2::Line(a, b) => {
                (a.x - b.x).abs() > r
                    && (a.y - b.y).abs() > 0.1 * r
                    && (a.y - b.y).abs() < 2.0 * r
                    && a.to(at).min(b.to(at)) < 8.0 * r
            }
            _ => false,
        })
    };
    rings.iter().find_map(|(at, r)| {
        let outer = rings
            .iter()
            .find(|own| own.0.to(*at) < 1e-3 && own.1 > 1.2 * r && own.1 < 3.0 * r)?;
        let side = |size: f64| {
            lines.iter().find(|(a, b)| {
                (a.to(*b) - 2.0 * size).abs() < 0.05 * size
                    && (f64::midpoint(a.y, b.y) - at.y).abs() < 0.02 * size
                    && (a.x - at.x).abs() > outer.1
                    && (a.x - at.x).abs() < 8.0 * outer.1
            })
        };
        let (small, large) = (side(*r)?, side(outer.1)?);
        let same = (small.0.x - at.x).signum() - (large.0.x - at.x).signum();
        if same.abs() > 0.5 || !slopes(*at, *r) {
            return None;
        }
        let nearer = (small.0.x - at.x).abs() < (large.0.x - at.x).abs();
        Some(if nearer { Layout::Third } else { Layout::First })
    })
}

pub(crate) fn stated(drawing: &Drawing) -> Option<Layout> {
    written(drawing.words.iter().map(|word| word.text.as_str())).or_else(|| sign(drawing))
}
