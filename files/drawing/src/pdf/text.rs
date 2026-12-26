use std::collections::BTreeMap;

use arc_cad::{Ink, P2, Path2, Stroke};

use super::curve::{DashKind, TINY};
use crate::ink::Word;

const CHAR_WIDTH_RATIO: f64 = 0.55;
const BASELINE_TOL: f64 = 0.3;
const GAP_MERGE_TOL: f64 = 0.8;
const GAP_SPACE_TOL: f64 = 0.25;
const BACK_OVERLAP_TOL: f64 = -0.3;
const CHROMA_LIMIT: f64 = 0.25;
const BORDER_TOL: f64 = 1.0;
const BORDER_SPAN_RATIO: f64 = 0.7;

#[derive(Clone, Debug)]
pub(super) struct RawStroke {
    pub(super) path: Path2,
    pub(super) width_mm: f64,
    pub(super) dash: DashKind,
}

pub(super) fn cmyk_to_rgb(c: f64, m: f64, y: f64, k: f64) -> [f64; 3] {
    let black = (1.0 - k).clamp(0.0, 1.0);
    [
        ((1.0 - c).clamp(0.0, 1.0)) * black,
        ((1.0 - m).clamp(0.0, 1.0)) * black,
        ((1.0 - y).clamp(0.0, 1.0)) * black,
    ]
}

pub(super) fn is_high_chroma(rgb: [f64; 3]) -> bool {
    let [r, g, b] = rgb;
    let high = r.max(g).max(b);
    let low = r.min(g).min(b);
    (high - low) > CHROMA_LIMIT
}

fn estimated_advance(text: &str, height: f64) -> f64 {
    let count = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
    f64::from(count) * CHAR_WIDTH_RATIO * height
}

pub(super) fn coalesce_words(mut words: Vec<Word>) -> Vec<Word> {
    if words.len() <= 1 {
        return words;
    }
    words.sort_by(|a, b| {
        a.at.y
            .total_cmp(&b.at.y)
            .then_with(|| a.at.x.total_cmp(&b.at.x))
    });
    let mut start = 0;
    while let Some(first) = words.get(start) {
        let ref_y = first.at.y;
        let mut ref_h = first.height.max(0.5);
        let mut end = start + 1;
        while let Some(w) = words.get(end) {
            let h = ref_h.max(w.height).max(0.5);
            if (w.at.y - ref_y).abs() <= BASELINE_TOL * h {
                ref_h = h;
                end += 1;
            } else {
                break;
            }
        }
        if let Some(bucket) = words.get_mut(start..end) {
            bucket.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
        }
        start = end;
    }
    let mut out: Vec<Word> = Vec::with_capacity(words.len());
    let mut end_xs: Vec<f64> = Vec::with_capacity(words.len());
    for word in words {
        let adv = estimated_advance(&word.text, word.height);
        if let (Some(prev), Some(prev_end)) = (out.last_mut(), end_xs.last_mut()) {
            let font_h = prev.height.max(word.height).max(0.5);
            let same_size = (prev.height - word.height).abs() <= BASELINE_TOL * font_h;
            let dy = (word.at.y - prev.at.y).abs();
            let dx = word.at.x - *prev_end;
            if same_size
                && dy < BASELINE_TOL * font_h
                && dx >= BACK_OVERLAP_TOL * font_h
                && dx < GAP_MERGE_TOL * font_h
            {
                if dx >= GAP_SPACE_TOL * font_h
                    && !prev.text.ends_with(' ')
                    && !word.text.starts_with(' ')
                {
                    prev.text.push(' ');
                }
                prev.text.push_str(&word.text);
                *prev_end = (*prev_end).max(word.at.x + adv);
                continue;
            }
        }
        end_xs.push(word.at.x + adv);
        out.push(word);
    }
    out
}

fn path_bounds(path: &Path2) -> Option<[f64; 4]> {
    match path {
        Path2::Line(a, b) => Some([a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)]),
        Path2::Arc { center, radius, .. } => Some([
            center.x - *radius,
            center.y - *radius,
            center.x + *radius,
            center.y + *radius,
        ]),
        Path2::Ellipse { center, major, .. } => {
            let r = major.x.hypot(major.y);
            Some([center.x - r, center.y - r, center.x + r, center.y + r])
        }
        Path2::Bend(points) => {
            let (first, _) = points.first()?;
            let [mut min_x, mut min_y, mut max_x, mut max_y] = [first.x, first.y, first.x, first.y];
            for (p, _) in points.iter().skip(1) {
                min_x = min_x.min(p.x);
                min_y = min_y.min(p.y);
                max_x = max_x.max(p.x);
                max_y = max_y.max(p.y);
            }
            Some([min_x, min_y, max_x, max_y])
        }
        Path2::Poly(points) => {
            let first = points.first()?;
            let [mut min_x, mut min_y, mut max_x, mut max_y] = [first.x, first.y, first.x, first.y];
            for p in points.iter().skip(1) {
                min_x = min_x.min(p.x);
                min_y = min_y.min(p.y);
                max_x = max_x.max(p.x);
                max_y = max_y.max(p.y);
            }
            Some([min_x, min_y, max_x, max_y])
        }
    }
}

fn solid_bbox(strokes: &[RawStroke]) -> Option<[f64; 4]> {
    let mut bounds: Option<[f64; 4]> = None;
    for stroke in strokes.iter().filter(|s| s.dash == DashKind::Solid) {
        let Some(item) = path_bounds(&stroke.path) else {
            continue;
        };
        bounds = Some(match bounds {
            Some([x0, y0, x1, y1]) => [
                x0.min(item[0]),
                y0.min(item[1]),
                x1.max(item[2]),
                y1.max(item[3]),
            ],
            None => item,
        });
    }
    bounds
}

fn is_outer_border(stroke: &RawStroke, bbox: [f64; 4]) -> bool {
    let Path2::Line(a, b) = stroke.path else {
        return false;
    };
    let [x0, y0, x1, y1] = bbox;
    let span_x = x1 - x0;
    let span_y = y1 - y0;
    if span_x < 10.0 || span_y < 10.0 {
        return false;
    }
    let horizontal = (a.y - b.y).abs() <= BORDER_TOL
        && ((a.y - y0).abs() <= BORDER_TOL || (a.y - y1).abs() <= BORDER_TOL)
        && (b.x - a.x).abs() >= BORDER_SPAN_RATIO * span_x;
    let vertical = (a.x - b.x).abs() <= BORDER_TOL
        && ((a.x - x0).abs() <= BORDER_TOL || (a.x - x1).abs() <= BORDER_TOL)
        && (b.y - a.y).abs() >= BORDER_SPAN_RATIO * span_y;
    horizontal || vertical
}

fn width_bucket(width: f64) -> u64 {
    let scaled = (width.max(0.0) * 20.0).round_ties_even();
    if !scaled.is_finite() || scaled <= 0.0 {
        return 0;
    }
    let bits = scaled.to_bits();
    let exp = (bits >> 52) & 0x7ff;
    if exp < 1023 {
        return 0;
    }
    let shift = exp - 1023;
    if shift >= 64 {
        return u64::MAX;
    }
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    if shift >= 52 {
        mant << (shift - 52)
    } else {
        mant >> (52 - shift)
    }
}

fn reference_outline_width(strokes: &[RawStroke]) -> f64 {
    let mut has_solid = false;
    let mut any_max = 0.0_f64;
    for s in strokes {
        any_max = any_max.max(s.width_mm);
        if s.dash == DashKind::Solid && s.width_mm > TINY {
            has_solid = true;
        }
    }
    if !has_solid {
        return any_max;
    }
    let bbox = solid_bbox(strokes);
    let mut has_inner = false;
    if let Some(bounds) = bbox {
        for s in strokes {
            if s.dash == DashKind::Solid && s.width_mm > TINY && !is_outer_border(s, bounds) {
                has_inner = true;
                break;
            }
        }
    }
    let filter_border = if has_inner { bbox } else { None };
    let mut buckets: BTreeMap<u64, (usize, f64)> = BTreeMap::new();
    let mut max_w = 0.0_f64;
    let mut total = 0_usize;
    for s in strokes {
        if s.dash != DashKind::Solid || s.width_mm <= TINY {
            continue;
        }
        if let Some(bounds) = filter_border
            && is_outer_border(s, bounds)
        {
            continue;
        }
        let width = s.width_mm;
        max_w = max_w.max(width);
        total += 1;
        let bucket = width_bucket(width);
        let entry = buckets.entry(bucket).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 = entry.1.max(width);
    }
    for (count, width) in buckets.values().rev() {
        if *width < 0.35 * max_w {
            break;
        }
        let dominant = *count >= 3 && (*count * 10 >= total);
        if dominant {
            return *width;
        }
    }
    max_w
}

fn scale_path(path: &Path2, factor: f64) -> Path2 {
    if (factor - 1.0).abs() < 1e-9 {
        return path.clone();
    }
    path.moved(factor, 0.0, P2::default())
}

pub(super) fn classify_strokes(raw_strokes: Vec<RawStroke>, scale: f64) -> Vec<Stroke> {
    let ref_w = reference_outline_width(&raw_strokes);
    raw_strokes
        .into_iter()
        .map(|raw| {
            let ink = match raw.dash {
                DashKind::Center => Ink::Center,
                DashKind::Hidden => Ink::Hidden,
                DashKind::Solid if ref_w > TINY && raw.width_mm < 0.65 * ref_w => Ink::Thin,
                DashKind::Solid => Ink::Outline,
            };
            Stroke {
                ink,
                path: scale_path(&raw.path, scale),
            }
        })
        .collect()
}

fn find_ascii_icase(hay: &str, needle_upper: &[u8]) -> Option<usize> {
    let bytes = hay.as_bytes();
    let nl = needle_upper.len();
    if bytes.len() < nl {
        return None;
    }
    let first = *needle_upper.first()?;
    let limit = bytes.len() - nl;
    let mut i = 0_usize;
    while i <= limit {
        if let Some(&b) = bytes.get(i)
            && b.to_ascii_uppercase() == first
            && let Some(window) = bytes.get(i..i + nl)
            && window.eq_ignore_ascii_case(needle_upper)
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub(super) fn detect_scale(words: &[Word]) -> Option<f64> {
    for (index, word) in words.iter().enumerate() {
        if let Some(pos) = find_ascii_icase(&word.text, b"SCALE") {
            let tail = word.text.get(pos + 5..).unwrap_or("");
            if let Some(ratio) = parse_ratio(tail) {
                return Some(ratio);
            }
            if let Some(next) = words.get(index + 1)
                && let Some(ratio) = parse_ratio(&next.text)
            {
                return Some(ratio);
            }
        }
    }
    None
}

fn parse_ratio(text: &str) -> Option<f64> {
    let text = text.trim_start_matches([':', '=', ' ']);
    let (left, right) = text.split_once(':')?;
    let left_trimmed = left.trim();
    let lb = left_trimmed.as_bytes();
    let mut l_start = lb.len();
    while l_start > 0 {
        let Some(&b) = lb.get(l_start - 1) else {
            break;
        };
        if b.is_ascii_digit() || b == b'.' {
            l_start -= 1;
        } else {
            break;
        }
    }
    let a: f64 = left_trimmed.get(l_start..)?.parse().ok()?;
    let right_trimmed = right.trim();
    let rb = right_trimmed.as_bytes();
    let mut r_end = 0_usize;
    while let Some(&b) = rb.get(r_end) {
        if b.is_ascii_digit() || b == b'.' {
            r_end += 1;
        } else {
            break;
        }
    }
    let b: f64 = right_trimmed.get(..r_end)?.parse().ok()?;
    let ratio = b / a;
    (a > TINY && b > TINY && ratio.is_finite() && (1e-4..1e4).contains(&ratio)).then_some(ratio)
}

#[cfg(test)]
#[path = "text.test.rs"]
mod tests;
