use super::super::detail::sifted;
use super::{DrawMode, FINE, Medium, MediumKind, axis_span};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::paper::Item;
#[cfg(test)]
use crate::paper::{Anchor, TEXT, Words};
use crate::standard::StandardId;

const TRI_H: f64 = 3.0;
const SHELF_EXT: f64 = 2.5;
const RIPPLE_GAP: f64 = 1.2;
const RIPPLE_RATIOS: [f64; 3] = [1.0, 2.0 / 3.0, 1.0 / 3.0];
const BATH_MIN_STEP: f64 = 4.0;
const BATH_MAX_STEP: f64 = 6.0;
const BATH_TARGET_ROWS: f64 = 12.0;
const BATH_MIN_DASH: f64 = 3.0;
const BATH_MAX_DASH: f64 = 11.0;
const BATH_DASH_RATIO: f64 = 1.4;
const BATH_GAP_RATIO: f64 = 0.65;
const MIN_SEG_PAPER: f64 = 0.75;

fn safe_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sheet) enum LevelInk {
    Thin,
    Hidden,
}

impl LevelInk {
    pub(in crate::sheet) const fn for_standard(standard: StandardId) -> Self {
        match standard {
            StandardId::Tcvn | StandardId::Gost => Self::Hidden,
            _ => Self::Thin,
        }
    }

    pub(in crate::sheet) const fn stroke(self) -> Ink {
        match self {
            Self::Thin => Ink::Thin,
            Self::Hidden => Ink::Hidden,
        }
    }
}

pub(in crate::sheet) fn draw_center(
    from: P2,
    to: P2,
    mode: DrawMode,
    style: LevelInk,
    free: Option<&dyn Fn(P2) -> bool>,
    frame: &Frame,
    items: &mut Vec<Item>,
) {
    let ink = if mode == DrawMode::Bath {
        style.stroke()
    } else {
        Ink::Thin
    };
    let clipped = match free {
        Some(pred) => sifted(&Path2::Line(from, to), FINE, pred),
        None => vec![Path2::Line(from, to)],
    };
    if clipped.is_empty() {
        return;
    }
    let mut widest: Option<(f64, P2, P2)> = None;
    for seg in clipped {
        let path = frame.path(&seg);
        let (a, b) = (path.at(0.0), path.at(1.0));
        let span = a.to(b);
        if widest.is_none_or(|(best, _, _)| span > best) {
            widest = Some((span, a, b));
        }
        items.push(Item::Stroke(Stroke { ink, path }));
    }
    if mode != DrawMode::Surface {
        return;
    }
    let Some((_, a, b)) = widest else {
        return;
    };
    let mid = a.mix(b, 0.5);
    let half_w = TRI_H / 3.0_f64.sqrt();
    let left = P2::new(mid.x - half_w, mid.y + TRI_H);
    let right = P2::new(mid.x + half_w, mid.y + TRI_H);
    let shelf = P2::new(right.x + SHELF_EXT, right.y);
    for (p, q) in [(mid, left), (left, right), (right, mid), (right, shelf)] {
        items.push(Item::Stroke(Stroke {
            ink: Ink::Thin,
            path: Path2::Line(p, q),
        }));
    }
    for (idx, ratio) in RIPPLE_RATIOS.into_iter().enumerate() {
        let row = u32::try_from(idx + 1).unwrap_or(1);
        let ry = mid.y - f64::from(row) * RIPPLE_GAP;
        let rw = half_w * ratio;
        items.push(Item::Stroke(Stroke {
            ink: Ink::Thin,
            path: Path2::Line(P2::new(mid.x - rw, ry), P2::new(mid.x + rw, ry)),
        }));
    }
}

fn bath_ripples(
    medium: &Medium,
    from: f64,
    to: f64,
    scale: f64,
    style: LevelInk,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let s = safe_scale(scale);
    let (floor, _) = axis_span(medium.room, medium.up);
    let depth_span = (medium.high - floor).max(1.0);
    let paper_step = (depth_span * s / BATH_TARGET_ROWS).clamp(BATH_MIN_STEP, BATH_MAX_STEP);
    let step = paper_step / s;
    let paper_dash = (paper_step * BATH_DASH_RATIO).clamp(BATH_MIN_DASH, BATH_MAX_DASH);
    let dash_len = paper_dash / s;
    let gap_len = dash_len * BATH_GAP_RATIO;
    let stride = dash_len + gap_len;
    let min_seg = MIN_SEG_PAPER / s;
    let top = Path2::Line(P2::new(from, medium.high), P2::new(to, medium.high));
    out.extend(sifted(&top, FINE, free).into_iter().map(|path| Stroke {
        ink: style.stroke(),
        path,
    }));
    let mut y = medium.high - step * 0.75;
    let mut row_idx = 0u32;
    while y > floor {
        let row = Path2::Line(P2::new(from, y), P2::new(to, y));
        let phase = if row_idx.is_multiple_of(2) {
            0.0
        } else {
            stride * 0.5
        };
        for seg in sifted(&row, FINE, free) {
            if let Path2::Line(a, b) = seg {
                let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
                let mut x = ((lo - phase) / stride).floor() * stride + phase;
                while x < hi {
                    let s0 = x.max(lo);
                    let s1 = (x + dash_len).min(hi);
                    if s1 - s0 > min_seg {
                        out.push(Stroke {
                            ink: Ink::Thin,
                            path: Path2::Line(P2::new(s0, y), P2::new(s1, y)),
                        });
                    }
                    x += stride;
                }
            }
        }
        row_idx += 1;
        y -= step;
    }
}

fn fill_stipple(
    floor: f64,
    high: f64,
    from: f64,
    to: f64,
    scale: f64,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let s = safe_scale(scale);
    let dy = 2.0 / s;
    let dx = 2.2 / s;
    let tick = 0.35 / s;
    let mut y = high - dy * 0.6;
    let mut row = 0u32;
    while y > floor {
        let shift = if row.is_multiple_of(2) { 0.0 } else { dx * 0.5 };
        let mut x = from + dx * 0.4 + shift;
        while x < to {
            let p = P2::new(x, y);
            if free(p) {
                out.push(Stroke {
                    ink: Ink::Thin,
                    path: Path2::Line(p, P2::new(x + tick, y + tick * 0.3)),
                });
            }
            x += dx;
        }
        row += 1;
        y -= dy;
    }
}

fn fill_soil(
    floor: f64,
    high: f64,
    from: f64,
    to: f64,
    scale: f64,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let s = safe_scale(scale);
    let group_step = 6.0 / s;
    let tick_gap = 1.1 / s;
    let tick_len = 2.2 / s;
    let mut y = high - group_step * 0.5;
    let mut row = 0u32;
    while y > floor {
        let shift = if row.is_multiple_of(2) {
            0.0
        } else {
            group_step * 0.5
        };
        let mut gx = from + shift;
        let mut col = 0u32;
        while gx < to {
            let sign = if (row + col).is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            for i in 0..3u32 {
                let off = f64::from(i) * tick_gap;
                let a = P2::new(gx + off, y);
                let b = P2::new(gx + off + sign * tick_len, y - tick_len);
                if free(a) && free(b) {
                    out.push(Stroke {
                        ink: Ink::Thin,
                        path: Path2::Line(a, b),
                    });
                }
            }
            col += 1;
            gx += group_step;
        }
        row += 1;
        y -= group_step * 0.7;
    }
}

fn fill_concrete(
    floor: f64,
    high: f64,
    from: f64,
    to: f64,
    scale: f64,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let s = safe_scale(scale);
    let cell = 5.0 / s;
    let tri = 1.3 / s;
    let dot = 0.3 / s;
    let mut y = high - cell * 0.5;
    let mut row = 0u32;
    while y > floor {
        let shift = if row.is_multiple_of(2) {
            0.0
        } else {
            cell * 0.5
        };
        let mut x = from + cell * 0.3 + shift;
        while x < to {
            let p0 = P2::new(x, y);
            let p1 = P2::new(x + tri, y + tri * 0.3);
            let p2 = P2::new(x + tri * 0.4, y - tri * 0.85);
            if free(p0) && free(p1) && free(p2) {
                for (a, b) in [(p0, p1), (p1, p2), (p2, p0)] {
                    out.push(Stroke {
                        ink: Ink::Thin,
                        path: Path2::Line(a, b),
                    });
                }
            }
            let dp = P2::new(x - cell * 0.35, y - cell * 0.25);
            if free(dp) {
                out.push(Stroke {
                    ink: Ink::Thin,
                    path: Path2::Line(dp, P2::new(dp.x + dot, dp.y)),
                });
            }
            x += cell;
        }
        row += 1;
        y -= cell;
    }
}

fn fill_gas(
    floor: f64,
    high: f64,
    from: f64,
    to: f64,
    scale: f64,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let s = safe_scale(scale);
    let step = 7.0 / s;
    let dash_len = 3.0 / s;
    let stride = 8.0 / s;
    let min_seg = MIN_SEG_PAPER / s;
    let mut y = high - step * 0.6;
    let mut row_idx = 0u32;
    while y > floor {
        let row = Path2::Line(P2::new(from, y), P2::new(to, y));
        let phase = if row_idx.is_multiple_of(2) {
            0.0
        } else {
            stride * 0.5
        };
        for seg in sifted(&row, FINE, free) {
            if let Path2::Line(a, b) = seg {
                let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
                let mut x = ((lo - phase) / stride).floor() * stride + phase;
                while x < hi {
                    let s0 = x.max(lo);
                    let s1 = (x + dash_len).min(hi);
                    if s1 - s0 > min_seg {
                        out.push(Stroke {
                            ink: Ink::Thin,
                            path: Path2::Line(P2::new(s0, y), P2::new(s1, y)),
                        });
                    }
                    x += stride;
                }
            }
        }
        row_idx += 1;
        y -= step;
    }
}

fn fill_solid(
    floor: f64,
    high: f64,
    from: f64,
    to: f64,
    scale: f64,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let s = safe_scale(scale);
    let spacing = 3.5 / s;
    let span_y = (high - floor).max(0.0);
    let mut c = from - span_y;
    let end = to;
    while c < end {
        let x0 = c.max(from);
        let y0 = floor + (x0 - c);
        let x1 = (c + span_y).min(to);
        let y1 = floor + (x1 - c);
        if x1 > x0 + 1e-4 && y1 > y0 + 1e-4 {
            let diag = Path2::Line(P2::new(x0, y0), P2::new(x1, y1));
            out.extend(sifted(&diag, FINE, free).into_iter().map(|path| Stroke {
                ink: Ink::Thin,
                path,
            }));
        }
        c += spacing;
    }
}

fn fill_horizontal(
    floor: f64,
    high: f64,
    from: f64,
    to: f64,
    scale: f64,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let s = safe_scale(scale);
    let step = 4.0 / s;
    let mut y = high - step * 0.7;
    while y > floor {
        let row = Path2::Line(P2::new(from, y), P2::new(to, y));
        out.extend(sifted(&row, FINE, free).into_iter().map(|path| Stroke {
            ink: Ink::Thin,
            path,
        }));
        y -= step;
    }
}

pub(super) fn emit(
    medium: &Medium,
    from: f64,
    to: f64,
    scale: f64,
    style: LevelInk,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let (floor, _) = axis_span(medium.room, medium.up);
    match medium.mode {
        DrawMode::Bath => bath_ripples(medium, from, to, scale, style, free, out),
        DrawMode::Surface => {
            let top = Path2::Line(P2::new(from, medium.high), P2::new(to, medium.high));
            out.extend(sifted(&top, FINE, free).into_iter().map(|path| Stroke {
                ink: Ink::Thin,
                path,
            }));
        }
        DrawMode::Fill => {
            let top = Path2::Line(P2::new(from, medium.high), P2::new(to, medium.high));
            out.extend(sifted(&top, FINE, free).into_iter().map(|path| Stroke {
                ink: Ink::Thin,
                path,
            }));
            match medium.kind {
                MediumKind::Granular => {
                    fill_stipple(floor, medium.high, from, to, scale, free, out)
                }
                MediumKind::Soil => fill_soil(floor, medium.high, from, to, scale, free, out),
                MediumKind::Concrete => {
                    fill_concrete(floor, medium.high, from, to, scale, free, out)
                }
                MediumKind::Gas => fill_gas(floor, medium.high, from, to, scale, free, out),
                MediumKind::SolidFill => fill_solid(floor, medium.high, from, to, scale, free, out),
                MediumKind::Oil
                | MediumKind::Water
                | MediumKind::Coolant
                | MediumKind::Fuel
                | MediumKind::Liquid => {
                    fill_horizontal(floor, medium.high, from, to, scale, free, out)
                }
            }
        }
    }
}

fn format_elev(at: f64, floor: f64, style: LevelInk) -> String {
    let val = ((at - floor) * 10.0).round() / 10.0;
    if !val.is_finite() || val <= 0.0 {
        return String::new();
    }
    match style {
        LevelInk::Hidden => format!(", {val:.1}\u{a0}mm trên đáy").replace('.', ","),
        LevelInk::Thin => format!(", {val:.1}\u{a0}mm above floor"),
    }
}

pub(in crate::sheet) fn bath_callouts(
    medium: &Medium,
    style: LevelInk,
) -> Vec<(f64, String, bool)> {
    let (floor, _) = axis_span(medium.room, medium.up);
    let (hi_head, lo_head) = match style {
        LevelInk::Hidden => ("Mức dầu cao nhất", "Mức dầu thấp nhất"),
        LevelInk::Thin => ("Max oil level", "Min oil level"),
    };
    let mut out = Vec::new();
    let has_hi = medium.words.iter().any(|(_, _, above)| *above);
    let has_lo = medium.words.iter().any(|(_, _, above)| !*above);
    for (y, text, above) in &medium.words {
        if text.trim().is_empty() {
            let head = if *above { hi_head } else { lo_head };
            let label = format!("{head}{}", format_elev(*y, floor, style));
            out.push((*y, label, *above));
        } else {
            out.push((*y, text.clone(), *above));
        }
    }
    if !has_hi {
        let label = format!("{hi_head}{}", format_elev(medium.high, floor, style));
        out.push((medium.high, label, true));
    }
    if !has_lo {
        let lo_y = floor + (medium.high - floor) * 0.7;
        let label = format!("{lo_head}{}", format_elev(lo_y, floor, style));
        out.push((lo_y, label, false));
    }
    out
}

#[cfg(test)]
fn has_level_label(items: &[Item], medium: &Medium) -> bool {
    items.iter().any(|item| {
        let Item::Words(words) = item else {
            return false;
        };
        let low = words.text.to_lowercase();
        low.contains("mức dầu")
            || low.contains("oil level")
            || medium
                .words
                .iter()
                .any(|(_, text, _)| !text.trim().is_empty() && words.text == *text)
    })
}

#[cfg(test)]
pub(in crate::sheet) fn draw_bath_with_callouts(
    medium: &Medium,
    (from, to): (f64, f64),
    scale: f64,
    style: LevelInk,
    free: &dyn Fn(P2) -> bool,
    items: &mut Vec<Item>,
) {
    let mut strokes = Vec::new();
    emit(medium, from, to, scale, style, free, &mut strokes);
    if strokes.is_empty() {
        return;
    }
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut top_y = f64::NEG_INFINITY;
    let mut bot_y = f64::INFINITY;
    for stroke in &strokes {
        let (a, b) = (stroke.path.at(0.0), stroke.path.at(1.0));
        min_x = min_x.min(a.x.min(b.x));
        max_x = max_x.max(a.x.max(b.x));
        top_y = top_y.max(a.y.max(b.y));
        bot_y = bot_y.min(a.y.min(b.y));
    }
    items.extend(strokes.into_iter().map(Item::Stroke));
    if has_level_label(items, medium) {
        return;
    }
    let s = safe_scale(scale);
    let height = TEXT / s;
    let pad = 1.2 / s;
    let row_gap = (TEXT * 1.9) / s;
    let anchor_x = max_x + 2.0 / s;
    let calls = bath_callouts(medium, style);
    let hi_text = calls
        .iter()
        .find(|(_, _, above)| *above)
        .map(|(_, text, _)| text.clone());
    let lo_text = calls
        .iter()
        .find(|(_, _, above)| !*above)
        .map(|(_, text, _)| text.clone());
    let mid_y = f64::midpoint(top_y, bot_y);
    let hi_y = (top_y + pad).max(mid_y + row_gap * 0.6);
    let lo_y = (hi_y - row_gap).min(top_y - pad);
    let text_x = if max_x - min_x > 80.0 / s {
        f64::midpoint(min_x, max_x)
    } else {
        anchor_x
    };
    let anchor = if max_x - min_x > 80.0 / s {
        Anchor::Middle
    } else {
        Anchor::Left
    };
    if let Some(text) = hi_text {
        items.push(Item::Words(Words {
            at: P2::new(text_x, hi_y),
            text,
            height,
            turn: 0.0,
            anchor,
            ink: Ink::Text,
        }));
    }
    if let Some(text) = lo_text {
        items.push(Item::Words(Words {
            at: P2::new(text_x, lo_y),
            text,
            height,
            turn: 0.0,
            anchor,
            ink: Ink::Text,
        }));
    }
}

#[cfg(test)]
#[path = "draw.test.rs"]
mod tests;
