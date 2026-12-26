use std::time::Instant;

use serde::Serialize;

use super::{
    box_area, box_overlap_area, path_segments, rect_from_box, round2, round3, safe_ratio,
    usize_to_f64, words_bounds,
};
use crate::flat::{Box2, P2};
use crate::paper::{Item, Sheet};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RiskZone {
    pub id: usize,
    pub name: String,
    pub rect_mm: [f64; 4],
    pub score: f64,
    pub stroke_density: f64,
    pub stroke_length_mm: f64,
    pub text_proximity: f64,
    pub dim_crowding: f64,
    pub hatch_overlap: f64,
    pub entity_count: usize,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RiskReport {
    pub elapsed_us: u64,
    pub sheet_size_mm: [f64; 2],
    pub quadrants: Vec<RiskZone>,
    pub ranked_zones: Vec<RiskZone>,
}

struct CellStats {
    box2: Box2,
    name: String,
    stroke_len: f64,
    text_prox: f64,
    dim_crowd: f64,
    hatch_ovl: f64,
    entities: usize,
}

fn seg_box(a: P2, b: P2) -> Box2 {
    Box2::spanned(a, b)
}

fn seg_clip_len(a: P2, b: P2, rect: Box2) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let checks = [
        (-dx, a.x - rect.low.x),
        (dx, rect.high.x - a.x),
        (-dy, a.y - rect.low.y),
        (dy, rect.high.y - a.y),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return 0.0;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            if t > t1 {
                return 0.0;
            }
            t0 = t0.max(t);
        } else {
            if t < t0 {
                return 0.0;
            }
            t1 = t1.min(t);
        }
    }
    if t1 <= t0 { 0.0 } else { a.to(b) * (t1 - t0) }
}

fn quadrant_name(col: usize, row: usize, cols: usize, rows: usize) -> String {
    if cols == 2 && rows == 2 {
        match (col, row) {
            (0, 1) => "top_left".to_owned(),
            (1, 1) => "top_right".to_owned(),
            (0, 0) => "bottom_left".to_owned(),
            _ => "bottom_right".to_owned(),
        }
    } else {
        format!("r{row}_c{col}")
    }
}

fn collect_segments(sheet: &Sheet) -> Vec<(P2, P2)> {
    let mut segs = Vec::new();
    for item in &sheet.items {
        match item {
            Item::Stroke(stroke) => segs.extend(path_segments(&stroke.path, 16)),
            Item::Dim(dim) => segs.extend(dim.lines()),
            Item::Lead(lead) => {
                for pair in lead.points.windows(2) {
                    if let [a, b] = *pair {
                        segs.push((a, b));
                    }
                }
            }
            Item::Radius(radius) => {
                let mut prev = radius.tip;
                for &pt in &radius.path {
                    segs.push((prev, pt));
                    prev = pt;
                }
            }
            Item::Arrow { tip, from } => segs.push((*tip, *from)),
            Item::Sign(sign) => {
                for flat in sign.placed() {
                    if let Item::Stroke(stroke) = flat {
                        segs.extend(path_segments(&stroke.path, 8));
                    }
                }
            }
            _ => {}
        }
    }
    segs
}

fn collect_text_boxes(sheet: &Sheet) -> Vec<Box2> {
    let mut boxes = Vec::new();
    for item in &sheet.items {
        match item {
            Item::Words(words) => {
                if !words.text.trim().is_empty() {
                    boxes.push(words_bounds(words));
                }
            }
            Item::Dim(dim) => {
                if !dim.label.trim().is_empty() {
                    boxes.push(words_bounds(&dim.words()));
                }
            }
            Item::Sign(sign) => {
                for tag in &sign.tags {
                    if !tag.words.text.trim().is_empty() {
                        let mut shifted = tag.words.clone();
                        shifted.at = shifted.at.shift(sign.at.x, sign.at.y);
                        boxes.push(words_bounds(&shifted));
                    }
                }
            }
            _ => {}
        }
    }
    boxes
}

fn collect_dims(sheet: &Sheet) -> Vec<(P2, P2)> {
    sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.ends()),
            _ => None,
        })
        .collect()
}

fn collect_hatch_boxes(sheet: &Sheet) -> Vec<(Box2, bool)> {
    sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(hatch) => {
                let area = Box2::around(
                    hatch
                        .loops
                        .iter()
                        .flat_map(|ring| ring.iter().map(|&(p, _)| p)),
                )?;
                Some((area, hatch.cross))
            }
            _ => None,
        })
        .collect()
}

fn pair_box_dist(a: Box2, b: Box2) -> f64 {
    let dx = if a.high.x < b.low.x {
        b.low.x - a.high.x
    } else if b.high.x < a.low.x {
        a.low.x - b.high.x
    } else {
        0.0
    };
    let dy = if a.high.y < b.low.y {
        b.low.y - a.high.y
    } else if b.high.y < a.low.y {
        a.low.y - b.high.y
    } else {
        0.0
    };
    dx.hypot(dy)
}

fn accumulate_strokes(sheet: &Sheet, cells: &mut [CellStats]) {
    let segs = collect_segments(sheet);
    for &(a, b) in &segs {
        let sb = seg_box(a, b);
        for cell in cells.iter_mut() {
            if sb.meets(cell.box2) || cell.box2.holds(a) || cell.box2.holds(b) {
                let len = seg_clip_len(a, b, cell.box2);
                if len > 0.0 {
                    cell.stroke_len += len;
                    cell.entities += 1;
                }
            }
        }
    }
}

fn accumulate_texts(sheet: &Sheet, cells: &mut [CellStats]) {
    let text_prox_tol = (sheet.text * 2.0).max(4.0);
    let text_boxes = collect_text_boxes(sheet);
    for (i, &ta) in text_boxes.iter().enumerate() {
        for &tb in text_boxes.iter().skip(i + 1) {
            let dist = pair_box_dist(ta, tb);
            if dist < text_prox_tol {
                let weight = 1.0 - safe_ratio(0, 1).max(dist / text_prox_tol);
                let hit_box = ta.joined(tb);
                for cell in cells.iter_mut() {
                    if hit_box.meets(cell.box2) {
                        cell.text_prox += weight;
                    }
                }
            }
        }
    }
}

fn accumulate_dims(sheet: &Sheet, cells: &mut [CellStats]) {
    let dim_tol = (sheet.text * 2.5).max(5.0);
    let dims = collect_dims(sheet);
    for &(a, b) in &dims {
        let db = seg_box(a, b);
        for cell in cells.iter_mut() {
            if db.meets(cell.box2) {
                cell.dim_crowd += 0.2;
                cell.entities += 1;
            }
        }
    }
    for (i, &(a1, b1)) in dims.iter().enumerate() {
        let w1 = a1.way(b1);
        for &(a2, b2) in dims.iter().skip(i + 1) {
            if w1.dot(a2.way(b2)).abs() < 0.98 {
                continue;
            }
            let local_a = P2::new(a2.x - a1.x, a2.y - a1.y);
            let perp = local_a.dot(w1.left()).abs();
            let s = local_a.dot(w1);
            let t = P2::new(b2.x - a1.x, b2.y - a1.y).dot(w1);
            let shared = s.max(t).min(a1.to(b1)) - s.min(t).max(0.0);
            if perp < dim_tol && shared > 0.2 {
                let hit_box = seg_box(a1, b1).joined(seg_box(a2, b2));
                let penalty = 1.0 - (perp / dim_tol);
                for cell in cells.iter_mut() {
                    if hit_box.meets(cell.box2) {
                        cell.dim_crowd += penalty;
                    }
                }
            }
        }
    }
}

fn accumulate_hatches(sheet: &Sheet, cells: &mut [CellStats]) {
    let hatches = collect_hatch_boxes(sheet);
    for (i, &(ha, cross_a)) in hatches.iter().enumerate() {
        if cross_a {
            for cell in cells.iter_mut() {
                if ha.meets(cell.box2) {
                    cell.hatch_ovl += 0.15;
                }
            }
        }
        for &(hb, _) in hatches.iter().skip(i + 1) {
            let ovl = box_overlap_area(ha, hb);
            if ovl > 0.1 {
                let hit_box = ha.joined(hb);
                let norm = (ovl / (box_area(ha).min(box_area(hb)).max(1.0))).clamp(0.0, 2.0);
                for cell in cells.iter_mut() {
                    if hit_box.meets(cell.box2) {
                        cell.hatch_ovl += norm;
                    }
                }
            }
        }
    }
}

fn finalize_zone(id: usize, cell: CellStats) -> RiskZone {
    let area = box_area(cell.box2).max(1.0);
    let stroke_density = (cell.stroke_len / area) * 100.0;
    let score = stroke_density.mul_add(
        2.0,
        cell.text_prox
            .mul_add(3.0, cell.dim_crowd.mul_add(2.5, cell.hatch_ovl * 4.0)),
    );
    let mut reasons = Vec::new();
    if stroke_density >= 3.0 {
        reasons.push("high stroke density".to_owned());
    }
    if cell.text_prox >= 0.5 {
        reasons.push("tight text proximity".to_owned());
    }
    if cell.dim_crowd >= 0.6 {
        reasons.push("crowded dimensions".to_owned());
    }
    if cell.hatch_ovl >= 0.25 {
        reasons.push("overlapping hatch".to_owned());
    }
    RiskZone {
        id,
        name: cell.name,
        rect_mm: rect_from_box(cell.box2),
        score: round2(score),
        stroke_density: round3(stroke_density),
        stroke_length_mm: round2(cell.stroke_len),
        text_proximity: round2(cell.text_prox),
        dim_crowding: round2(cell.dim_crowd),
        hatch_overlap: round2(cell.hatch_ovl),
        entity_count: cell.entities,
        reasons,
    }
}

fn score_grid(sheet: &Sheet, cols: usize, rows: usize) -> Vec<RiskZone> {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let sheet_w = if sheet.width.is_finite() && sheet.width > 0.0 {
        sheet.width
    } else {
        1.0
    };
    let sheet_h = if sheet.height.is_finite() && sheet.height > 0.0 {
        sheet.height
    } else {
        1.0
    };
    let cell_w = sheet_w / usize_to_f64(cols);
    let cell_h = sheet_h / usize_to_f64(rows);
    let mut cells = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let x0 = cell_w * usize_to_f64(col);
            let y0 = cell_h * usize_to_f64(row);
            cells.push(CellStats {
                box2: Box2 {
                    low: P2::new(x0, y0),
                    high: P2::new(x0 + cell_w, y0 + cell_h),
                },
                name: quadrant_name(col, row, cols, rows),
                stroke_len: 0.0,
                text_prox: 0.0,
                dim_crowd: 0.0,
                hatch_ovl: 0.0,
                entities: 0,
            });
        }
    }
    accumulate_strokes(sheet, &mut cells);
    accumulate_texts(sheet, &mut cells);
    accumulate_dims(sheet, &mut cells);
    accumulate_hatches(sheet, &mut cells);
    let mut zones: Vec<RiskZone> = cells
        .into_iter()
        .enumerate()
        .map(|(id, cell)| finalize_zone(id, cell))
        .collect();
    zones.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    zones
}

#[must_use]
pub fn risk_heatmap_grid(sheet: &Sheet, cols: usize, rows: usize) -> RiskReport {
    let start = Instant::now();
    let quadrants = score_grid(sheet, 2, 2);
    let ranked_zones = if cols == 2 && rows == 2 {
        quadrants.clone()
    } else {
        score_grid(sheet, cols, rows)
    };
    let elapsed_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
    RiskReport {
        elapsed_us,
        sheet_size_mm: [sheet.width, sheet.height],
        quadrants,
        ranked_zones,
    }
}

#[must_use]
pub fn risk_heatmap(sheet: &Sheet) -> RiskReport {
    risk_heatmap_grid(sheet, 2, 2)
}
