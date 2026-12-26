mod checks;
mod crops;
mod declutter;
mod ground;
mod risk;
mod rules;
mod sheet_fit;

pub use checks::{
    FastCheckReport, FitCalloutIssue, HatchFix, LayoutCollision, OpenBoundIssue, StageCheckIssue,
    fast_check, fast_check_design, validate_fit_callouts, validate_hatch_alternation,
    validate_oil_and_center_distance, validate_open_bounds, validate_sheet_layout,
};
pub use crops::{
    CropOptions, CropRect, EntityDelta, VisualDiffReport, auto_crops, diff_sheets, mm_to_px_rect,
    top_crops,
};
pub use declutter::{DeclutterReport, declutter};
pub use ground::{GroundHit, ground_index, where_drawn, where_drawn_all};
pub use risk::{RiskReport, RiskZone, risk_heatmap, risk_heatmap_grid};
pub use sheet_fit::{
    SheetFitCandidate, SheetFitRecommendation, SheetFitRequest, recommend_sheet_fit,
};

use crate::flat::{Box2, P2, Path2};
use crate::paper::{Item, Sheet, TABLE, TITLE};

pub(super) fn usize_to_f64(value: usize) -> f64 {
    let hi = u32::try_from(value >> 32).unwrap_or(u32::MAX);
    let lo = u32::try_from(value & 0xffff_ffff).unwrap_or(u32::MAX);
    f64::from(hi).mul_add(4_294_967_296.0, f64::from(lo))
}

pub(super) fn safe_ratio(num: usize, den: usize) -> f64 {
    if den == 0 {
        0.0
    } else {
        usize_to_f64(num) / usize_to_f64(den)
    }
}

pub(super) fn f64_to_u32_clamped(value: f64) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let rounded = value.round();
    if rounded >= f64::from(u32::MAX) {
        return u32::MAX;
    }
    let mut bits = 0_u32;
    let mut rem = rounded;
    for shift in (0..32_u32).rev() {
        let unit = f64::from(1_u32 << shift);
        if rem >= unit {
            bits |= 1_u32 << shift;
            rem -= unit;
        }
    }
    bits
}

pub(super) fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

pub(super) fn round3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

pub(super) fn rect_from_box(b: Box2) -> [f64; 4] {
    [
        b.low.x,
        b.low.y,
        (b.high.x - b.low.x).max(0.0),
        (b.high.y - b.low.y).max(0.0),
    ]
}

pub(super) fn box_from_rect(r: [f64; 4]) -> Box2 {
    let [x, y, w, h] = r;
    Box2 {
        low: P2::new(x, y),
        high: P2::new(x + w.max(0.0), y + h.max(0.0)),
    }
}

pub(super) fn box_overlap_area(a: Box2, b: Box2) -> f64 {
    let dx = (a.high.x.min(b.high.x) - a.low.x.max(b.low.x)).max(0.0);
    let dy = (a.high.y.min(b.high.y) - a.low.y.max(b.low.y)).max(0.0);
    dx * dy
}

pub(super) fn box_overlap_dims(a: Box2, b: Box2) -> (f64, f64) {
    let dx = (a.high.x.min(b.high.x) - a.low.x.max(b.low.x)).max(0.0);
    let dy = (a.high.y.min(b.high.y) - a.low.y.max(b.low.y)).max(0.0);
    (dx, dy)
}

pub(super) fn box_area(b: Box2) -> f64 {
    (b.high.x - b.low.x).max(0.0) * (b.high.y - b.low.y).max(0.0)
}

pub(super) fn box_iou(a: Box2, b: Box2) -> f64 {
    let inter = box_overlap_area(a, b);
    if inter <= 0.0 {
        return 0.0;
    }
    let union = box_area(a) + box_area(b) - inter;
    if union <= 1e-12 { 0.0 } else { inter / union }
}

pub(super) fn path_bounds(path: &Path2) -> Option<Box2> {
    match path {
        Path2::Line(a, b) => Some(Box2::spanned(*a, *b)),
        Path2::Arc { center, radius, .. } => {
            let r = radius.abs();
            Some(Box2 {
                low: P2::new(center.x - r, center.y - r),
                high: P2::new(center.x + r, center.y + r),
            })
        }
        _ => {
            let pts = (0..=16_u32).map(|step| path.at(f64::from(step) / 16.0));
            Box2::around(pts)
        }
    }
}

pub(super) fn path_segments(path: &Path2, max_steps: u32) -> Vec<(P2, P2)> {
    match path {
        Path2::Line(a, b) => vec![(*a, *b)],
        Path2::Poly(points) => points
            .windows(2)
            .filter_map(|pair| match *pair {
                [a, b] => Some((a, b)),
                _ => None,
            })
            .collect(),
        Path2::Arc { radius, sweep, .. } => {
            let est = f64_to_u32_clamped((radius.abs() * sweep.abs() / 6.0).ceil());
            let steps = est.clamp(4, max_steps.max(4));
            let mut out = Vec::with_capacity(usize::try_from(steps).unwrap_or(16));
            let mut prev = path.at(0.0);
            for i in 1..=steps {
                let next = path.at(f64::from(i) / f64::from(steps));
                out.push((prev, next));
                prev = next;
            }
            out
        }
        _ => {
            let steps = max_steps.clamp(8, 32);
            let mut out = Vec::with_capacity(usize::try_from(steps).unwrap_or(16));
            let mut prev = path.at(0.0);
            for i in 1..=steps {
                let next = path.at(f64::from(i) / f64::from(steps));
                out.push((prev, next));
                prev = next;
            }
            out
        }
    }
}

pub(super) fn words_bounds(words: &crate::paper::Words) -> Box2 {
    let w = crate::paper::wide(&words.text, words.height).max(words.height * 0.5);
    let h = words.height.max(1.0);
    let way = P2::new(words.turn.cos(), words.turn.sin());
    let up = P2::new(-words.turn.sin(), words.turn.cos());
    let start = match words.anchor {
        crate::paper::Anchor::Left => words.at,
        crate::paper::Anchor::Middle => words.at.along(way, -w * 0.5),
        crate::paper::Anchor::Right => words.at.along(way, -w),
    };
    let end = start.along(way, w);
    Box2::around([start, end, start.along(up, h), end.along(up, h)])
        .unwrap_or_else(|| Box2::spanned(words.at, words.at))
}

pub(super) fn item_bounds(item: &Item) -> Option<Box2> {
    match item {
        Item::Stroke(stroke) => path_bounds(&stroke.path),
        Item::Words(words) => Some(words_bounds(words)),
        Item::Dim(dim) => {
            let mut pts = Vec::new();
            for (a, b) in dim.lines() {
                pts.push(a);
                pts.push(b);
            }
            let wb = words_bounds(&dim.words());
            pts.push(wb.low);
            pts.push(wb.high);
            Box2::around(pts)
        }
        Item::Hatch(hatch) => Box2::around(
            hatch
                .loops
                .iter()
                .flat_map(|ring| ring.iter().map(|&(p, _)| p)),
        ),
        Item::Angle(angle) => {
            let r = angle.r.abs();
            Some(Box2 {
                low: P2::new(angle.center.x - r, angle.center.y - r),
                high: P2::new(angle.center.x + r, angle.center.y + r),
            })
        }
        Item::Radius(radius) => {
            let mut pts = vec![radius.tip];
            pts.extend(radius.path.iter().copied());
            Box2::around(pts)
        }
        Item::Arrow { tip, from } => Some(Box2::spanned(*tip, *from)),
        Item::Lead(lead) => Box2::around(lead.points.iter().copied()),
        Item::Fill(points) | Item::Shade { points, .. } => Box2::around(points.iter().copied()),
        Item::Sign(sign) => {
            let placed = sign.placed();
            placed
                .iter()
                .filter_map(item_bounds)
                .reduce(Box2::joined)
                .or_else(|| Some(Box2::spanned(sign.at, sign.at)))
        }
    }
}

pub(super) fn sheet_inner_box(sheet: &Sheet) -> Box2 {
    let m = sheet.look.margins;
    let low_x = m.left.clamp(0.0, sheet.width * 0.4);
    let low_y = m.bottom.clamp(0.0, sheet.height * 0.4);
    let high_x = (sheet.width - m.right).max(low_x + 1.0);
    let high_y = (sheet.height - m.top).max(low_y + 1.0);
    Box2 {
        low: P2::new(low_x, low_y),
        high: P2::new(high_x, high_y),
    }
}

pub(super) fn reserved_frame_boxes(sheet: &Sheet) -> Vec<(String, Box2)> {
    let mut out = Vec::new();
    for (idx, item) in sheet.frame.iter().enumerate() {
        let Item::Sign(sign) = item else {
            continue;
        };
        if sign.name != TITLE && sign.name != TABLE {
            continue;
        }
        let placed = sign.placed();
        if let Some(area) = placed.iter().filter_map(item_bounds).reduce(Box2::joined)
            && area.high.x - area.low.x > 5.0
            && area.high.y - area.low.y > 5.0
        {
            let kind = if sign.name == TITLE {
                "title_block"
            } else {
                "table"
            };
            out.push((format!("{kind}_{idx}"), area));
        }
    }
    out
}

#[cfg(test)]
#[path = "visual.test.rs"]
mod tests;
