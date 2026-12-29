use core::cmp::Ordering;

use crate::cam::error::CamError;
use crate::cam::toolpath::COORD_EPS;

#[derive(Debug, Clone, PartialEq)]
pub struct NestPart {
    pub id: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub qty: usize,
    pub allow_rotate_90: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetStock {
    pub width_mm: f64,
    pub height_mm: f64,
    pub kerf_mm: f64,
    pub margin_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NestPlacement {
    pub part_id: String,
    pub instance_index: usize,
    pub sheet_index: usize,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub rotated_90: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NestingPlan {
    pub placements: Vec<NestPlacement>,
    pub utilization_pct: f64,
    pub sheets_used: usize,
    pub unplaced: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
struct SkylineNode {
    x: f64,
    y: f64,
    width: f64,
}

#[derive(Debug, Clone)]
struct PartInstance {
    id: String,
    instance_index: usize,
    width_mm: f64,
    height_mm: f64,
    allow_rotate_90: bool,
}

#[derive(Debug, Clone, Copy)]
struct FitCandidate {
    node_idx: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    waste_area: f64,
    rotated_90: bool,
}

fn usize_to_f64(value: usize) -> Result<f64, CamError> {
    u32::try_from(value)
        .ok()
        .map(f64::from)
        .ok_or(CamError::CountOverflow { context: "sheets_used" })
}

fn skyline_fit_y_and_waste(
    nodes: &[SkylineNode],
    start_idx: usize,
    part_w: f64,
    fit_end_x: f64,
) -> Option<(f64, f64)> {
    let first = nodes.get(start_idx)?;
    let start_x = first.x;
    let part_end_x = start_x + part_w;
    let mut max_y = first.y;
    let mut covered_x = start_x;
    let mut idx = start_idx;
    let mut under_area = 0.0_f64;

    while covered_x < fit_end_x - COORD_EPS {
        let node = nodes.get(idx)?;
        if node.y > max_y {
            max_y = node.y;
        }
        if covered_x < part_end_x - COORD_EPS {
            let seg_end = (node.x + node.width).min(part_end_x);
            under_area += (seg_end - covered_x).max(0.0) * node.y;
        }
        covered_x = (node.x + node.width).min(fit_end_x);
        idx = idx.saturating_add(1);
    }

    let waste_area = (max_y * part_w - under_area).max(0.0);
    Some((max_y, waste_area))
}

fn find_best_fit(
    nodes: &[SkylineNode],
    usable_w: f64,
    usable_h: f64,
    kerf_mm: f64,
    part_w: f64,
    part_h: f64,
    allow_rotate_90: bool,
) -> Option<FitCandidate> {
    let orientations: [(f64, f64, bool); 2] = [
        (part_w, part_h, false),
        (part_h, part_w, true),
    ];
    let orient_count = if allow_rotate_90 && (part_w - part_h).abs() > COORD_EPS {
        2usize
    } else {
        1usize
    };

    let mut best: Option<FitCandidate> = None;
    for &(ow, oh, rotated) in orientations.iter().take(orient_count) {
        if ow > usable_w + COORD_EPS || oh > usable_h + COORD_EPS {
            continue;
        }
        for (idx, node) in nodes.iter().enumerate() {
            if node.x + ow > usable_w + COORD_EPS {
                continue;
            }
            let fit_end_x = (node.x + ow + kerf_mm).min(usable_w);
            let Some((y, waste_area)) = skyline_fit_y_and_waste(nodes, idx, ow, fit_end_x) else {
                continue;
            };
            if y + oh > usable_h + COORD_EPS {
                continue;
            }
            let better = match best {
                None => true,
                Some(b) => {
                    if waste_area < b.waste_area - COORD_EPS {
                        true
                    } else if (waste_area - b.waste_area).abs() <= COORD_EPS {
                        if y < b.y - COORD_EPS {
                            true
                        } else if (y - b.y).abs() <= COORD_EPS {
                            if node.x < b.x - COORD_EPS {
                                true
                            } else if (node.x - b.x).abs() <= COORD_EPS {
                                y + oh < b.y + b.h - COORD_EPS
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                }
            };
            if better {
                best = Some(FitCandidate {
                    node_idx: idx,
                    x: node.x,
                    y,
                    w: ow,
                    h: oh,
                    waste_area,
                    rotated_90: rotated,
                });
            }
        }
    }
    best
}

fn insert_skyline_node(
    nodes: &mut Vec<SkylineNode>,
    candidate: FitCandidate,
    usable_w: f64,
    kerf_mm: f64,
) {
    let span_end = (candidate.x + candidate.w + kerf_mm).min(usable_w);
    let new_y = candidate.y + candidate.h + kerf_mm;
    let new_width = (span_end - candidate.x).max(0.0);

    let new_node = SkylineNode { x: candidate.x, y: new_y, width: new_width };
    let mut updated = Vec::with_capacity(nodes.len().saturating_add(2));

    for (idx, &node) in nodes.iter().enumerate() {
        if idx < candidate.node_idx {
            updated.push(node);
            continue;
        }
        if idx == candidate.node_idx {
            updated.push(new_node);
        }
        let node_end = node.x + node.width;
        if node_end > span_end + COORD_EPS {
            if node.x < span_end {
                updated.push(SkylineNode {
                    x: span_end,
                    y: node.y,
                    width: node_end - span_end,
                });
            } else {
                updated.push(node);
            }
        }
    }

    let mut merged: Vec<SkylineNode> = Vec::with_capacity(updated.len());
    for node in updated {
        if node.width <= COORD_EPS {
            continue;
        }
        if let Some(prev) = merged.last_mut()
            && (prev.y - node.y).abs() <= COORD_EPS
        {
            prev.width += node.width;
            continue;
        }
        merged.push(node);
    }

    *nodes = merged;
}

pub fn nest_parts_blf(parts: &[NestPart], stock: &SheetStock) -> Result<NestingPlan, CamError> {
    if !stock.width_mm.is_finite() || stock.width_mm <= 0.0 {
        return Err(CamError::InvalidStock { field: "width_mm", reason: "must be finite and > 0" });
    }
    if !stock.height_mm.is_finite() || stock.height_mm <= 0.0 {
        return Err(CamError::InvalidStock { field: "height_mm", reason: "must be finite and > 0" });
    }
    if !stock.kerf_mm.is_finite() || stock.kerf_mm < 0.0 {
        return Err(CamError::InvalidStock { field: "kerf_mm", reason: "must be finite and >= 0" });
    }
    if !stock.margin_mm.is_finite() || stock.margin_mm < 0.0 {
        return Err(CamError::InvalidStock { field: "margin_mm", reason: "must be finite and >= 0" });
    }

    let usable_w = stock.width_mm - 2.0 * stock.margin_mm;
    let usable_h = stock.height_mm - 2.0 * stock.margin_mm;
    if usable_w <= COORD_EPS || usable_h <= COORD_EPS {
        return Err(CamError::InvalidStock {
            field: "margin_mm",
            reason: "usable sheet dimensions must be > 0",
        });
    }

    let mut instances = Vec::new();
    for part in parts {
        if part.id.is_empty() {
            return Err(CamError::InvalidToolpath { reason: "part id must not be empty" });
        }
        if !part.width_mm.is_finite() || part.width_mm <= 0.0 {
            return Err(CamError::InvalidStock {
                field: "part.width_mm",
                reason: "must be finite and > 0",
            });
        }
        if !part.height_mm.is_finite() || part.height_mm <= 0.0 {
            return Err(CamError::InvalidStock {
                field: "part.height_mm",
                reason: "must be finite and > 0",
            });
        }
        for idx in 0..part.qty {
            instances.push(PartInstance {
                id: part.id.clone(),
                instance_index: idx,
                width_mm: part.width_mm,
                height_mm: part.height_mm,
                allow_rotate_90: part.allow_rotate_90,
            });
        }
    }

    instances.sort_by(|a, b| {
        let area_a = a.width_mm * a.height_mm;
        let area_b = b.width_mm * b.height_mm;
        let max_a = a.width_mm.max(a.height_mm);
        let max_b = b.width_mm.max(b.height_mm);
        area_b
            .partial_cmp(&area_a)
            .unwrap_or(Ordering::Equal)
            .then_with(|| max_b.partial_cmp(&max_a).unwrap_or(Ordering::Equal))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.instance_index.cmp(&b.instance_index))
    });

    let mut sheets: Vec<Vec<SkylineNode>> = Vec::new();
    let mut placements = Vec::with_capacity(instances.len());
    let mut unplaced = Vec::new();
    let mut placed_area = 0.0_f64;

    for inst in instances {
        let mut chosen: Option<(usize, FitCandidate)> = None;
        for (sheet_idx, skyline) in sheets.iter().enumerate() {
            if let Some(cand) = find_best_fit(
                skyline,
                usable_w,
                usable_h,
                stock.kerf_mm,
                inst.width_mm,
                inst.height_mm,
                inst.allow_rotate_90,
            ) {
                chosen = Some((sheet_idx, cand));
                break;
            }
        }

        if let Some((sheet_idx, cand)) = chosen {
            if let Some(skyline) = sheets.get_mut(sheet_idx) {
                insert_skyline_node(skyline, cand, usable_w, stock.kerf_mm);
            }
            placements.push(NestPlacement {
                part_id: inst.id,
                instance_index: inst.instance_index,
                sheet_index: sheet_idx,
                x_mm: stock.margin_mm + cand.x,
                y_mm: stock.margin_mm + cand.y,
                width_mm: cand.w,
                height_mm: cand.h,
                rotated_90: cand.rotated_90,
            });
            placed_area += cand.w * cand.h;
            continue;
        }

        let mut fresh_skyline = vec![SkylineNode { x: 0.0, y: 0.0, width: usable_w }];
        if let Some(cand) = find_best_fit(
            &fresh_skyline,
            usable_w,
            usable_h,
            stock.kerf_mm,
            inst.width_mm,
            inst.height_mm,
            inst.allow_rotate_90,
        ) {
            let sheet_idx = sheets.len();
            insert_skyline_node(&mut fresh_skyline, cand, usable_w, stock.kerf_mm);
            sheets.push(fresh_skyline);
            placements.push(NestPlacement {
                part_id: inst.id,
                instance_index: inst.instance_index,
                sheet_index: sheet_idx,
                x_mm: stock.margin_mm + cand.x,
                y_mm: stock.margin_mm + cand.y,
                width_mm: cand.w,
                height_mm: cand.h,
                rotated_90: cand.rotated_90,
            });
            placed_area += cand.w * cand.h;
        } else {
            unplaced.push(inst.id);
        }
    }

    let sheets_used = sheets.len();
    let utilization_pct = if sheets_used == 0 {
        0.0
    } else {
        let total_area = usize_to_f64(sheets_used)? * stock.width_mm * stock.height_mm;
        100.0 * placed_area / total_area
    };

    Ok(NestingPlan {
        placements,
        utilization_pct,
        sheets_used,
        unplaced,
    })
}

#[must_use]
pub fn verify_no_overlaps(plan: &NestingPlan, min_kerf_mm: f64) -> bool {
    let eps = 1e-6;
    for (i, a) in plan.placements.iter().enumerate() {
        for b in plan.placements.iter().skip(i.saturating_add(1)) {
            if a.sheet_index != b.sheet_index {
                continue;
            }
            let sep_x = a.x_mm + a.width_mm + min_kerf_mm <= b.x_mm + eps
                || b.x_mm + b.width_mm + min_kerf_mm <= a.x_mm + eps;
            let sep_y = a.y_mm + a.height_mm + min_kerf_mm <= b.y_mm + eps
                || b.y_mm + b.height_mm + min_kerf_mm <= a.y_mm + eps;
            if !sep_x && !sep_y {
                return false;
            }
        }
    }
    true
}
