pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::Item;
use crate::layout::marks::Frame;
use crate::project::view::detail::sifted;
use crate::project::view::level::pool::Span;
use crate::project::view::level::{DrawMode, Medium, MediumKind};

const TRI_H: f64 = 3.0;
const SHELF_EXT: f64 = 2.5;
const RIPPLE_GAP: f64 = 1.2;
const RIPPLE_RATIOS: [f64; 3] = [1.0, 2.0 / 3.0, 1.0 / 3.0];
const BATH_STEP: f64 = 3.8;
const BATH_LEAST: f64 = 1.6;
const BATH_MOST: f64 = 3.2;
const BATH_CLEAR: f64 = 1.2;
const BATH_FLOOR: f64 = 0.5;
const BATH_DUTY: f64 = 0.55;
const LEVEL_DASH: f64 = 7.0;
const LEVEL_GAP: f64 = 1.2;
const STUMP: f64 = 0.35;
const FINE: u32 = 240;
const MIN_SEG_PAPER: f64 = 0.75;

fn safe_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn level_dashes((a, b): (P2, P2), items: &mut Vec<Item>) {
    let total = a.to(b);
    if !(total.is_finite() && total > 1e-6) {
        return;
    }
    let stride = LEVEL_DASH + LEVEL_GAP;
    let way = a.way(b);
    let mut at = 0.0;
    while at < total - 1e-6 {
        let end = (at + LEVEL_DASH).min(total);
        items.push(Item::Stroke(Stroke {
            ink: Ink::Thin,
            path: Path2::Line(a.along(way, at), a.along(way, end)),
        }));
        at += stride;
    }
}

pub(crate) fn draw_center(
    (from, to): (P2, P2),
    mode: DrawMode,
    frame: &Frame,
    items: &mut Vec<Item>,
) {
    let path = frame.path(&Path2::Line(from, to));
    let (a, b) = (path.at(0.0), path.at(1.0));
    if mode == DrawMode::Bath {
        level_dashes((a, b), items);
        return;
    }
    items.push(Item::Stroke(Stroke {
        ink: mode.ink(),
        path,
    }));
    if mode != DrawMode::Surface {
        return;
    }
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

fn bath_step(scale: f64) -> f64 {
    (BATH_STEP * scale).clamp(BATH_LEAST, BATH_MOST) / scale
}

fn heights(levels: &[f64], floor: f64, scale: f64) -> Vec<f64> {
    let step = bath_step(scale);
    let mut levels = levels.to_vec();
    levels.sort_by(|a, b| b.total_cmp(a));
    let mut out = Vec::new();
    for pair in levels.windows(2) {
        let [high, low] = *pair else { continue };
        let gap = high - low;
        let count = (gap / step).round().max(1.0);
        let every = gap / count;
        if every < BATH_CLEAR / scale {
            continue;
        }
        out.extend(
            std::iter::successors(Some(high - every), |y| Some(y - every))
                .take_while(|y| *y > low + every / 2.0),
        );
    }
    let Some(lowest) = levels.last() else {
        return out;
    };
    out.extend(
        std::iter::successors(Some(lowest - step), |y| Some(y - step)).take_while(|y| *y > floor),
    );
    out
}

fn wall(rows: &[(f64, Vec<Span>)], near: f64) -> f64 {
    let ends: Vec<f64> = rows
        .iter()
        .flat_map(|(_, spans)| spans)
        .flat_map(|(low, high)| [*low, *high])
        .collect();
    let met = |x: f64| ends.iter().filter(|end| (**end - x).abs() < near).count();
    let best = ends.iter().map(|x| (met(*x), *x));
    best.max_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)))
        .map_or(0.0, |(_, x)| x)
}

fn bath(
    levels: &[f64],
    floor: f64,
    scale: f64,
    spans: &dyn Fn(f64) -> Vec<Span>,
    free: &dyn Fn(P2) -> bool,
    out: &mut Vec<Stroke>,
) {
    let s = safe_scale(scale);
    let step = bath_step(s);
    let stride = 2.0 * step;
    let dash = stride * BATH_DUTY;
    let rows: Vec<(f64, Vec<Span>)> = heights(levels, floor, s)
        .into_iter()
        .map(|y| (y, spans(y)))
        .collect();
    let start = wall(&rows, stride / 100.0) - dash / 2.0;
    for (row, (y, spans)) in rows.into_iter().enumerate() {
        let phase = if row.is_multiple_of(2) {
            start
        } else {
            start + stride / 2.0
        };
        for (low, high) in spans {
            let mut x = ((low - phase) / stride).floor() * stride + phase;
            while x < high {
                let (from, to) = (x.max(low), (x + dash).min(high));
                x += stride;
                if to - from < STUMP / s {
                    continue;
                }
                let bare = |by: f64| {
                    let probe = [0.1, 0.5, 0.9].map(|t| P2::new((to - from).mul_add(t, from), y + by));
                    probe.into_iter().any(free)
                };
                if bare(-BATH_FLOOR / s) {
                    out.push(Stroke {
                        ink: Ink::Thin,
                        path: Path2::Line(P2::new(from, y), P2::new(to, y)),
                    });
                }
            }
        }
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

pub(crate) struct Wet<'a> {
    pub(crate) low: P2,
    pub(crate) high: P2,
    pub(crate) scale: f64,
    pub(crate) spans: &'a dyn Fn(f64) -> Vec<Span>,
    pub(crate) free: &'a dyn Fn(P2) -> bool,
}

pub(crate) fn emit(medium: &Medium, wet: &Wet<'_>, out: &mut Vec<Stroke>) {
    let Wet {
        low,
        high,
        scale,
        spans,
        free,
    } = *wet;
    let (floor, from, to, top) = (low.y, low.x, high.x, medium.high);
    match medium.mode {
        DrawMode::Surface => {}
        DrawMode::Bath => {
            let levels: Vec<f64> = medium.words.iter().map(|(at, _)| *at).collect();
            bath(&levels, floor, scale, spans, free, out);
        }
        DrawMode::Fill => match medium.kind {
            MediumKind::Granular => fill_stipple(floor, top, from, to, scale, free, out),
            MediumKind::Soil => fill_soil(floor, top, from, to, scale, free, out),
            MediumKind::Concrete => fill_concrete(floor, top, from, to, scale, free, out),
            MediumKind::Gas => fill_gas(floor, top, from, to, scale, free, out),
            MediumKind::SolidFill => fill_solid(floor, top, from, to, scale, free, out),
            MediumKind::Oil
            | MediumKind::Water
            | MediumKind::Coolant
            | MediumKind::Fuel
            | MediumKind::Liquid => fill_horizontal(floor, top, from, to, scale, free, out),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{BATH_DUTY, LEVEL_DASH, P2, Path2, bath, bath_step, level_dashes};

    #[test]
    fn bath_dashes_meet_wall_and_keep_short_stubs() {
        let mut strokes = Vec::new();
        bath(
            &[20.0, 12.0],
            0.0,
            1.0,
            &|y| {
                if y < 4.0 {
                    vec![(y * 0.25, 19.6)]
                } else {
                    vec![(y * 0.25, 20.0)]
                }
            },
            &|p| p.x >= p.y * 0.25 && p.x <= 20.0 && p.y >= 0.0,
            &mut strokes,
        );
        let segs: Vec<(f64, f64, f64)> = strokes
            .into_iter()
            .filter_map(|s| match s.path {
                Path2::Line(a, b) => Some((a.y, a.x.min(b.x), a.x.max(b.x))),
                _ => None,
            })
            .collect();
        let step = bath_step(1.0);
        let stride = 2.0 * step;
        let max_gap = stride * (1.0 - BATH_DUTY) / 2.0 + 1e-6;
        assert!(!segs.is_empty());
        assert!(segs.iter().all(|(_, lo, hi)| *lo >= -1e-6 && *hi <= 20.0 + 1e-6));
        assert!(segs.iter().any(|(_, _, hi)| (20.0 - *hi).abs() < 1e-6));
        let mut by_row: Vec<(f64, f64)> = Vec::new();
        for (y, _, hi) in &segs {
            if *y < 4.0 {
                continue;
            }
            if let Some(entry) = by_row.iter_mut().find(|(ry, _)| (*ry - *y).abs() < 1e-6) {
                entry.1 = entry.1.max(*hi);
            } else {
                by_row.push((*y, *hi));
            }
        }
        assert!(by_row.len() >= 2);
        let gap_right = by_row
            .iter()
            .map(|(_, hi)| 20.0 - *hi)
            .fold(0.0_f64, f64::max);
        assert!(gap_right <= max_gap);
        assert!(
            segs.iter()
                .filter(|(y, _, _)| *y < 4.0)
                .any(|(_, _, hi)| (19.6 - *hi).abs() < 1e-6)
        );
    }

    #[test]
    fn bath_keeps_clipped_stub_at_wall_and_bounds_free() {
        let mut strokes = Vec::new();
        let levels = [10.0];
        let edge = |y: f64| if y < 6.0 { 10.45 } else { 10.0 };
        bath(
            &levels,
            0.0,
            1.0,
            &|y| vec![(0.0, edge(y))],
            &|p: P2| p.x >= 0.0 && p.x <= edge(p.y) && p.y >= 0.0,
            &mut strokes,
        );
        assert!(strokes.iter().any(|s| match s.path {
            Path2::Line(a, b) => a.y < 6.0 && (a.x.max(b.x) - 10.45).abs() < 1e-6,
            _ => false,
        }));
    }

    #[test]
    fn bath_level_line_uses_distinct_long_dashes() {
        let mut items = Vec::new();
        level_dashes((P2::new(0.0, 0.0), P2::new(20.0, 0.0)), &mut items);
        let lens: Vec<f64> = items
            .iter()
            .filter_map(|item| match item {
                crate::ink::paper::Item::Stroke(s) => Some(s.path.length()),
                _ => None,
            })
            .collect();
        assert_eq!(lens.len(), 3);
        assert!((lens.first().copied().unwrap_or(0.0) - LEVEL_DASH).abs() < 1e-6);
        assert!(lens.last().copied().unwrap_or(0.0) > 0.0);
    }
}
