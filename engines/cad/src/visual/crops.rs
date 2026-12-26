use std::collections::BTreeMap;

use serde::Serialize;

use super::{
    box_from_rect, box_iou, f64_to_u32_clamped, item_bounds, path_segments, rect_from_box, round2,
    round3, safe_ratio, usize_to_f64,
};
use crate::check::{M6Hit, M6Report, audit_m6};
use crate::flat::{Box2, P2};
use crate::paper::{Item, Sheet};
use crate::visual::risk::risk_heatmap_grid;

const DEFAULT_MAX_CROPS: usize = 4;
const DEFAULT_WIDTH_PX: u32 = 1600;
const NMS_IOU_LIMIT: f64 = 0.25;
const DIFF_GRID_W: usize = 160;
const DIFF_GRID_H: usize = 112;
const DIFF_CLUSTER_PAD_MM: f64 = 6.0;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CropOptions {
    pub max_crops: usize,
    pub width_px: u32,
    pub height_px: u32,
    pub min_tile_mm: f64,
    pub max_tile_mm: f64,
    pub pad_mm: f64,
}

impl CropOptions {
    #[must_use]
    pub fn for_sheet(sheet: &Sheet) -> Self {
        let aspect = if sheet.width > 1e-6 {
            (sheet.height / sheet.width).clamp(0.25, 4.0)
        } else {
            0.707
        };
        let height_px = f64_to_u32_clamped(f64::from(DEFAULT_WIDTH_PX) * aspect).max(1);
        Self {
            max_crops: DEFAULT_MAX_CROPS,
            width_px: DEFAULT_WIDTH_PX,
            height_px,
            min_tile_mm: (sheet.width.min(sheet.height) * 0.14).clamp(24.0, 56.0),
            max_tile_mm: (sheet.width.min(sheet.height) * 0.34).clamp(48.0, 120.0),
            pad_mm: 8.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CropRect {
    pub index: usize,
    pub rect_mm: [f64; 4],
    pub rect_px: [u32; 4],
    pub score: f64,
    pub source: String,
    pub reason: String,
}

#[must_use]
pub fn mm_to_px_rect(
    rect_mm: [f64; 4],
    sheet_w: f64,
    sheet_h: f64,
    img_w: u32,
    img_h: u32,
) -> [u32; 4] {
    if sheet_w <= 1e-6 || sheet_h <= 1e-6 || img_w == 0 || img_h == 0 {
        return [0, 0, 0, 0];
    }
    let [x, y, w, h] = rect_mm;
    let sx = f64::from(img_w) / sheet_w;
    let sy = f64::from(img_h) / sheet_h;
    let px_x = f64_to_u32_clamped(x.max(0.0) * sx).min(img_w);
    let px_w = f64_to_u32_clamped(w.max(0.0) * sx)
        .max(1)
        .min(img_w.saturating_sub(px_x));
    let top_mm = (sheet_h - (y + h)).clamp(0.0, sheet_h);
    let px_y = f64_to_u32_clamped(top_mm * sy).min(img_h);
    let px_h = f64_to_u32_clamped(h.max(0.0) * sy)
        .max(1)
        .min(img_h.saturating_sub(px_y));
    [px_x, px_y, px_w, px_h]
}

fn clamp_tile(center: P2, side_w: f64, side_h: f64, sheet: &Sheet) -> [f64; 4] {
    let w = side_w.min(sheet.width).max(1.0);
    let h = side_h.min(sheet.height).max(1.0);
    let x = (center.x - w * 0.5).clamp(0.0, (sheet.width - w).max(0.0));
    let y = (center.y - h * 0.5).clamp(0.0, (sheet.height - h).max(0.0));
    [round2(x), round2(y), round2(w), round2(h)]
}

struct Candidate {
    rect_mm: [f64; 4],
    score: f64,
    source: String,
    reason: String,
}

fn push_m6_candidates(
    hits: &[M6Hit],
    kind: &str,
    base_score: f64,
    sheet: &Sheet,
    opts: &CropOptions,
    out: &mut Vec<Candidate>,
) {
    let side = (opts.min_tile_mm + opts.pad_mm * 2.0).clamp(opts.min_tile_mm, opts.max_tile_mm);
    for hit in hits {
        let center = P2::new(hit.at[0], hit.at[1]);
        out.push(Candidate {
            rect_mm: clamp_tile(center, side, side * 0.75, sheet),
            score: base_score,
            source: format!("m6:{kind}"),
            reason: hit.detail.clone(),
        });
    }
}

#[must_use]
pub fn auto_crops(sheet: &Sheet, m6: &M6Report, opts: CropOptions) -> Vec<CropRect> {
    if opts.max_crops == 0 {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    push_m6_candidates(
        &m6.balloon_overlaps,
        "balloon_overlap",
        140.0,
        sheet,
        &opts,
        &mut candidates,
    );
    push_m6_candidates(
        &m6.text_overlaps,
        "text_overlap",
        130.0,
        sheet,
        &opts,
        &mut candidates,
    );
    push_m6_candidates(
        &m6.frame_touches,
        "frame_touch",
        120.0,
        sheet,
        &opts,
        &mut candidates,
    );
    push_m6_candidates(
        &m6.duplicate_overprints,
        "duplicate",
        110.0,
        sheet,
        &opts,
        &mut candidates,
    );

    let risk = risk_heatmap_grid(sheet, 6, 4);
    for zone in risk.ranked_zones {
        if zone.score <= 0.01 && !candidates.is_empty() {
            continue;
        }
        let b = box_from_rect(zone.rect_mm);
        let center = P2::new(
            f64::midpoint(b.low.x, b.high.x),
            f64::midpoint(b.low.y, b.high.y),
        );
        let w = (b.high.x - b.low.x + opts.pad_mm * 2.0).clamp(opts.min_tile_mm, opts.max_tile_mm);
        let h = (b.high.y - b.low.y + opts.pad_mm * 2.0).clamp(opts.min_tile_mm, opts.max_tile_mm);
        let reason = if zone.reasons.is_empty() {
            format!("density score {:.2}", zone.score)
        } else {
            zone.reasons.join(", ")
        };
        candidates.push(Candidate {
            rect_mm: clamp_tile(center, w, h, sheet),
            score: zone.score,
            source: format!("risk:{}", zone.name),
            reason,
        });
    }

    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));

    let mut picked: Vec<CropRect> = Vec::new();
    for cand in candidates {
        if picked.len() >= opts.max_crops {
            break;
        }
        let cb = box_from_rect(cand.rect_mm);
        let overlaps = picked
            .iter()
            .any(|other| box_iou(cb, box_from_rect(other.rect_mm)) > NMS_IOU_LIMIT);
        if overlaps {
            continue;
        }
        let rect_px = mm_to_px_rect(
            cand.rect_mm,
            sheet.width,
            sheet.height,
            opts.width_px,
            opts.height_px,
        );
        picked.push(CropRect {
            index: picked.len(),
            rect_mm: cand.rect_mm,
            rect_px,
            score: round2(cand.score),
            source: cand.source,
            reason: cand.reason,
        });
    }
    picked
}

#[must_use]
pub fn top_crops(sheet: &Sheet) -> Vec<CropRect> {
    let m6 = audit_m6(sheet);
    auto_crops(sheet, &m6, CropOptions::for_sheet(sheet))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct EntityDelta {
    pub added: usize,
    pub removed: usize,
    pub unchanged: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VisualDiffReport {
    pub old_entities: usize,
    pub new_entities: usize,
    pub strokes: EntityDelta,
    pub dims: EntityDelta,
    pub texts: EntityDelta,
    pub hatches: EntityDelta,
    pub signs: EntityDelta,
    pub ink_overlap_score: f64,
    pub changed_regions_mm: Vec<[f64; 4]>,
    pub summary: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ItemKind {
    Stroke,
    Dim,
    Text,
    Hatch,
    Sign,
}

fn quant(v: f64) -> i64 {
    let scaled = (v * 10.0).round();
    if !scaled.is_finite() {
        return 0;
    }
    let clamped = scaled.clamp(-4e15, 4e15);
    let neg = clamped < 0.0;
    let abs = clamped.abs();
    let bits = abs.to_bits();
    let exp_bits = (bits >> 52) & 0x7ff;
    if exp_bits < 1023 {
        return 0;
    }
    let Some(exp) = u32::try_from(exp_bits).ok() else {
        return 0;
    };
    let Some(shift) = 1075_u32.checked_sub(exp) else {
        return 0;
    };
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let mag = i64::try_from(mant >> shift).unwrap_or(i64::MAX);
    if neg { -mag } else { mag }
}

fn item_key(item: &Item) -> (ItemKind, String) {
    match item {
        Item::Stroke(stroke) => {
            let sig = match &stroke.path {
                crate::flat::Path2::Line(a, b) => format!(
                    "L:{:?}:{},{},{},{}",
                    stroke.ink,
                    quant(a.x),
                    quant(a.y),
                    quant(b.x),
                    quant(b.y)
                ),
                crate::flat::Path2::Arc {
                    center,
                    radius,
                    from,
                    sweep,
                } => format!(
                    "A:{:?}:{},{},{},{},{}",
                    stroke.ink,
                    quant(center.x),
                    quant(center.y),
                    quant(*radius),
                    quant(*from),
                    quant(*sweep)
                ),
                other => format!(
                    "P:{:?}:{}:{}",
                    stroke.ink,
                    quant(other.length()),
                    quant(other.at(0.5).x)
                ),
            };
            (ItemKind::Stroke, sig)
        }
        Item::Dim(dim) => (
            ItemKind::Dim,
            format!(
                "D:{}:{},{},{},{}",
                dim.label,
                quant(dim.a.x),
                quant(dim.a.y),
                quant(dim.b.x),
                quant(dim.b.y)
            ),
        ),
        Item::Words(words) => (
            ItemKind::Text,
            format!(
                "W:{}:{},{}",
                words.text,
                quant(words.at.x),
                quant(words.at.y)
            ),
        ),
        Item::Hatch(hatch) => (
            ItemKind::Hatch,
            format!(
                "H:{}:{}:{}:{}",
                hatch.loops.len(),
                quant(hatch.turn),
                quant(hatch.gap),
                hatch.cross
            ),
        ),
        Item::Sign(sign) => (
            ItemKind::Sign,
            format!(
                "S:{}:{},{}:{}",
                sign.name,
                quant(sign.at.x),
                quant(sign.at.y),
                sign.tags
                    .iter()
                    .map(|t| t.words.text.as_str())
                    .collect::<Vec<_>>()
                    .join("|")
            ),
        ),
        Item::Angle(angle) => (
            ItemKind::Dim,
            format!(
                "ANG:{}:{},{}",
                angle.label,
                quant(angle.center.x),
                quant(angle.center.y)
            ),
        ),
        Item::Radius(radius) => (
            ItemKind::Dim,
            format!(
                "RAD:{}:{},{}",
                radius.label,
                quant(radius.tip.x),
                quant(radius.tip.y)
            ),
        ),
        Item::Arrow { tip, from } => (
            ItemKind::Stroke,
            format!(
                "ARR:{},{},{},{}",
                quant(tip.x),
                quant(tip.y),
                quant(from.x),
                quant(from.y)
            ),
        ),
        Item::Lead(lead) => (
            ItemKind::Stroke,
            format!(
                "LD:{}:{}",
                lead.points.len(),
                lead.points.first().map_or_else(
                    || "0,0".to_owned(),
                    |p| format!("{},{}", quant(p.x), quant(p.y))
                )
            ),
        ),
        Item::Fill(pts) | Item::Shade { points: pts, .. } => (
            ItemKind::Hatch,
            format!(
                "F:{}:{}",
                pts.len(),
                pts.first().map_or_else(
                    || "0,0".to_owned(),
                    |p| format!("{},{}", quant(p.x), quant(p.y))
                )
            ),
        ),
    }
}

fn mark_segment_grid(grid: &mut [bool], a: P2, b: P2, w: f64, h: f64) {
    if w <= 1e-6 || h <= 1e-6 {
        return;
    }
    let len = a.to(b);
    let steps = f64_to_u32_clamped((len / (w.max(h) / 160.0)).ceil()).clamp(1, 200);
    for i in 0..=steps {
        let t = f64::from(i) / f64::from(steps);
        let p = a.mix(b, t);
        let gx = f64_to_u32_clamped((p.x / w) * usize_to_f64(DIFF_GRID_W - 1));
        let gy = f64_to_u32_clamped((p.y / h) * usize_to_f64(DIFF_GRID_H - 1));
        let ix = usize::try_from(gx).unwrap_or(0).min(DIFF_GRID_W - 1);
        let iy = usize::try_from(gy).unwrap_or(0).min(DIFF_GRID_H - 1);
        if let Some(cell) = grid.get_mut(iy * DIFF_GRID_W + ix) {
            *cell = true;
        }
    }
}

fn rasterize_ink_grid(sheet: &Sheet, w: f64, h: f64) -> Vec<bool> {
    let mut grid = vec![false; DIFF_GRID_W * DIFF_GRID_H];
    for item in sheet.frame.iter().chain(&sheet.items) {
        match item {
            Item::Stroke(stroke) => {
                for (a, b) in path_segments(&stroke.path, 12) {
                    mark_segment_grid(&mut grid, a, b, w, h);
                }
            }
            Item::Dim(dim) => {
                for (a, b) in dim.lines() {
                    mark_segment_grid(&mut grid, a, b, w, h);
                }
            }
            Item::Lead(lead) => {
                for pair in lead.points.windows(2) {
                    if let [a, b] = *pair {
                        mark_segment_grid(&mut grid, a, b, w, h);
                    }
                }
            }
            Item::Sign(sign) => {
                for flat in sign.placed() {
                    if let Item::Stroke(stroke) = flat {
                        for (a, b) in path_segments(&stroke.path, 8) {
                            mark_segment_grid(&mut grid, a, b, w, h);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    grid
}

fn cluster_changed_boxes(boxes: Vec<Box2>) -> Vec<[f64; 4]> {
    let mut clusters: Vec<Box2> = Vec::new();
    for b in boxes {
        let padded = b.padded(DIFF_CLUSTER_PAD_MM);
        if let Some(pos) = clusters.iter().position(|existing| existing.meets(padded)) {
            if let Some(slot) = clusters.get_mut(pos) {
                *slot = slot.joined(b);
            }
        } else {
            clusters.push(b);
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0;
        while i < clusters.len() {
            let mut j = i + 1;
            while j < clusters.len() {
                if let (Some(&a), Some(&b)) = (clusters.get(i), clusters.get(j))
                    && a.padded(DIFF_CLUSTER_PAD_MM).meets(b)
                {
                    if let Some(slot) = clusters.get_mut(i) {
                        *slot = a.joined(b);
                    }
                    clusters.remove(j);
                    changed = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }
    clusters.sort_by(|a, b| {
        a.low
            .x
            .total_cmp(&b.low.x)
            .then_with(|| a.low.y.total_cmp(&b.low.y))
    });
    clusters
        .into_iter()
        .map(|b| {
            let [x, y, w, h] = rect_from_box(b);
            [round2(x), round2(y), round2(w), round2(h)]
        })
        .collect()
}

fn count_side(items: &[Item]) -> BTreeMap<(ItemKind, String), Vec<Option<Box2>>> {
    let mut map: BTreeMap<(ItemKind, String), Vec<Option<Box2>>> = BTreeMap::new();
    for item in items {
        map.entry(item_key(item))
            .or_default()
            .push(item_bounds(item));
    }
    map
}

fn delta_slot<'a>(
    kind: ItemKind,
    strokes: &'a mut EntityDelta,
    dims: &'a mut EntityDelta,
    texts: &'a mut EntityDelta,
    hatches: &'a mut EntityDelta,
    signs: &'a mut EntityDelta,
) -> &'a mut EntityDelta {
    match kind {
        ItemKind::Stroke => strokes,
        ItemKind::Dim => dims,
        ItemKind::Text => texts,
        ItemKind::Hatch => hatches,
        ItemKind::Sign => signs,
    }
}

#[must_use]
pub fn diff_sheets(old: &Sheet, new: &Sheet) -> VisualDiffReport {
    let old_map = count_side(&old.items);
    let new_map = count_side(&new.items);

    let mut strokes = EntityDelta::default();
    let mut dims = EntityDelta::default();
    let mut texts = EntityDelta::default();
    let mut hatches = EntityDelta::default();
    let mut signs = EntityDelta::default();
    let mut changed_boxes = Vec::new();

    for (key, old_list) in &old_map {
        let new_list = new_map.get(key);
        let new_len = new_list.map_or(0, Vec::len);
        let same = old_list.len().min(new_len);
        let removed = old_list.len().saturating_sub(same);
        let slot = delta_slot(
            key.0,
            &mut strokes,
            &mut dims,
            &mut texts,
            &mut hatches,
            &mut signs,
        );
        slot.unchanged += same;
        slot.removed += removed;
        if removed > 0 {
            for b in old_list.iter().skip(same).filter_map(|opt| *opt) {
                changed_boxes.push(b);
            }
        }
    }
    for (key, new_list) in &new_map {
        let old_len = old_map.get(key).map_or(0, Vec::len);
        let added = new_list.len().saturating_sub(old_len);
        if added > 0 {
            let slot = delta_slot(
                key.0,
                &mut strokes,
                &mut dims,
                &mut texts,
                &mut hatches,
                &mut signs,
            );
            slot.added += added;
            for b in new_list.iter().skip(old_len).filter_map(|opt| *opt) {
                changed_boxes.push(b);
            }
        }
    }

    let w = old.width.max(new.width).max(1.0);
    let h = old.height.max(new.height).max(1.0);
    let grid_old = rasterize_ink_grid(old, w, h);
    let grid_new = rasterize_ink_grid(new, w, h);
    let mut inter = 0_usize;
    let mut union = 0_usize;
    for (a, b) in grid_old.iter().zip(&grid_new) {
        if *a || *b {
            union += 1;
            if *a && *b {
                inter += 1;
            }
        }
    }
    let ink_overlap_score = if union == 0 {
        1.0
    } else {
        round3(safe_ratio(inter, union))
    };

    let changed_regions_mm = cluster_changed_boxes(changed_boxes);
    let total_added = strokes.added + dims.added + texts.added + hatches.added + signs.added;
    let total_removed =
        strokes.removed + dims.removed + texts.removed + hatches.removed + signs.removed;
    let summary = format!(
        "entities {}->{} (+{total_added}/-{total_removed}) | ink_overlap={ink_overlap_score:.3} | changed_regions={}",
        old.items.len(),
        new.items.len(),
        changed_regions_mm.len()
    );

    VisualDiffReport {
        old_entities: old.items.len(),
        new_entities: new.items.len(),
        strokes,
        dims,
        texts,
        hatches,
        signs,
        ink_overlap_score,
        changed_regions_mm,
        summary,
    }
}
