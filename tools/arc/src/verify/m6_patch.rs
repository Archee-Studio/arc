use arc_cad::{Item, M6Hit, M6Report, P2, Sheet, audit_m6};
use arc_syntax::Lines as _;
use serde::Serialize;

#[derive(Clone, Copy, Debug)]
struct Rect {
    low: P2,
    high: P2,
}

const CLEARANCE_MM: f64 = 1.5;
const STEP_MM: f64 = 2.0;
const MAX_RINGS: usize = 24;
const DEFAULT_HALF_W: f64 = 10.0;
const DEFAULT_HALF_H: f64 = 3.5;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct M6Patch {
    pub(crate) kind: String,
    pub(crate) a: String,
    pub(crate) b: String,
    pub(crate) at: [f64; 2],
    pub(crate) shift_mm: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) side: Option<String>,
    pub(crate) snippet: String,
    pub(crate) detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct M6PatchReport {
    pub(crate) clean: bool,
    pub(crate) total: usize,
    pub(crate) patches: Vec<M6Patch>,
}

fn box_overlaps(a: Rect, b: Rect, pad: f64) -> bool {
    let dx = a.high.x.min(b.high.x + pad) - a.low.x.max(b.low.x - pad);
    let dy = a.high.y.min(b.high.y + pad) - a.low.y.max(b.low.y - pad);
    dx > 0.0 && dy > 0.0
}

fn shifted(area: Rect, dx: f64, dy: f64) -> Rect {
    Rect {
        low: P2::new(area.low.x + dx, area.low.y + dy),
        high: P2::new(area.high.x + dx, area.high.y + dy),
    }
}

fn inside_outer(area: Rect, outer: Rect) -> bool {
    area.low.x >= outer.low.x + CLEARANCE_MM
        && area.low.y >= outer.low.y + CLEARANCE_MM
        && area.high.x <= outer.high.x - CLEARANCE_MM
        && area.high.y <= outer.high.y - CLEARANCE_MM
}

fn sheet_bounds(sheet: &Sheet) -> Rect {
    Rect {
        low: P2::new(0.0, 0.0),
        high: P2::new(sheet.width, sheet.height),
    }
}

fn count_f64(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

fn push_item_obstacle(item: &Item, out: &mut Vec<(String, Rect)>) {
    match item {
        Item::Words(words) => {
            let w = count_f64(words.text.chars().count()) * words.height * 0.65;
            let h = words.height * 1.3;
            let area = Rect {
                low: P2::new(words.at.x - w * 0.5, words.at.y - h * 0.5),
                high: P2::new(words.at.x + w * 0.5, words.at.y + h * 0.5),
            };
            out.push((words.text.clone(), area));
        }
        Item::Sign(sign) => {
            for inner in sign.placed() {
                push_item_obstacle(&inner, out);
            }
        }
        Item::Dim(dim) => {
            let w = (count_f64(dim.label.chars().count()) * 2.2).max(6.0);
            let mid = dim.line;
            let area = Rect {
                low: P2::new(mid.x - w * 0.5, mid.y - 2.5),
                high: P2::new(mid.x + w * 0.5, mid.y + 2.5),
            };
            out.push((dim.label.clone(), area));
        }
        Item::Angle(angle) => {
            let w = (count_f64(angle.label.chars().count()) * 2.2).max(6.0);
            let area = Rect {
                low: P2::new(angle.center.x - w * 0.5, angle.center.y - 2.5),
                high: P2::new(angle.center.x + w * 0.5, angle.center.y + 2.5),
            };
            out.push((angle.label.clone(), area));
        }
        Item::Radius(radius) => {
            let w = (count_f64(radius.label.chars().count()) * 2.2).max(6.0);
            let at = radius.center;
            let area = Rect {
                low: P2::new(at.x - w * 0.5, at.y - 2.5),
                high: P2::new(at.x + w * 0.5, at.y + 2.5),
            };
            out.push((radius.label.clone(), area));
        }
        Item::Stroke(_)
        | Item::Hatch(_)
        | Item::Lead(_)
        | Item::Fill(_)
        | Item::Shade { .. }
        | Item::Arrow { .. } => {}
    }
}

fn collect_obstacles(sheet: &Sheet) -> Vec<(String, Rect)> {
    let mut out = Vec::new();
    for item in sheet.items.iter().chain(&sheet.frame) {
        push_item_obstacle(item, &mut out);
    }
    out
}

fn find_box(obstacles: &[(String, Rect)], label: &str, near: P2) -> (Option<usize>, Rect) {
    let mut best: Option<(usize, f64, Rect)> = None;
    for (idx, (name, area)) in obstacles.iter().enumerate() {
        if name != label {
            continue;
        }
        let cx = f64::midpoint(area.low.x, area.high.x);
        let cy = f64::midpoint(area.low.y, area.high.y);
        let dist = (cx - near.x).hypot(cy - near.y);
        if best.is_none_or(|(_, d, _)| dist < d) {
            best = Some((idx, dist, *area));
        }
    }
    match best {
        Some((idx, _, area)) => (Some(idx), area),
        None => (
            None,
            Rect {
                low: P2::new(near.x - DEFAULT_HALF_W, near.y - DEFAULT_HALF_H),
                high: P2::new(near.x + DEFAULT_HALF_W, near.y + DEFAULT_HALF_H),
            },
        ),
    }
}

fn dominant_side(dx: f64, dy: f64) -> Option<String> {
    if dx.abs() < 0.01 && dy.abs() < 0.01 {
        return None;
    }
    let side = if dx.abs() >= dy.abs() {
        if dx > 0.0 { "right" } else { "left" }
    } else if dy > 0.0 {
        "top"
    } else {
        "bottom"
    };
    Some(side.to_owned())
}

fn solve_shift(
    target_idx: Option<usize>,
    area: Rect,
    outer: Rect,
    obstacles: &[(String, Rect)],
) -> (f64, f64) {
    let dirs: [(f64, f64); 8] = [
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 0.0),
        (-1.0, 0.0),
        (1.0, 1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (-1.0, -1.0),
    ];
    for ring in 1..=MAX_RINGS {
        let step = count_f64(ring) * STEP_MM;
        for (ux, uy) in dirs {
            let (dx, dy) = (ux * step, uy * step);
            let moved = shifted(area, dx, dy);
            if !inside_outer(moved, outer) {
                continue;
            }
            let collides = obstacles.iter().enumerate().any(|(idx, (_, other))| {
                Some(idx) != target_idx && box_overlaps(moved, *other, CLEARANCE_MM)
            });
            if !collides {
                return (dx, dy);
            }
        }
    }
    let cx = f64::midpoint(area.low.x, area.high.x);
    let cy = f64::midpoint(area.low.y, area.high.y);
    let dx = if cx < outer.low.x + 12.0 {
        12.0
    } else if cx > outer.high.x - 12.0 {
        -12.0
    } else {
        0.0
    };
    let dy = if cy < outer.low.y + 12.0 {
        12.0
    } else if cy > outer.high.y - 12.0 {
        -12.0
    } else {
        6.0
    };
    (dx, dy)
}

fn patch_for(kind: &str, hit: &M6Hit, outer: Rect, obstacles: &[(String, Rect)]) -> M6Patch {
    let near = P2::new(hit.at[0], hit.at[1]);
    let (target_idx, area) = find_box(obstacles, &hit.a, near);
    let (dx, dy) = solve_shift(target_idx, area, outer, obstacles);
    let side = dominant_side(dx, dy);
    let snippet = match side.as_deref() {
        Some(side) if kind == "balloon" => {
            format!("side = \"{side}\", shift = [{dx:.1} mm, {dy:.1} mm]")
        }
        Some(side) if kind == "text" => {
            format!("shift = [{dx:.1} mm, {dy:.1} mm] (or side = \"{side}\")")
        }
        _ => format!("shift = [{dx:.1} mm, {dy:.1} mm]"),
    };
    M6Patch {
        kind: kind.to_owned(),
        a: hit.a.clone(),
        b: hit.b.clone(),
        at: hit.at,
        shift_mm: [dx, dy],
        side,
        snippet,
        detail: hit.detail.clone(),
    }
}

#[must_use]
pub(crate) fn compute_patches(sheet: &Sheet, report: &M6Report) -> M6PatchReport {
    let outer = sheet_bounds(sheet);
    let obstacles = collect_obstacles(sheet);
    let mut patches = Vec::new();
    for hit in &report.balloon_overlaps {
        patches.push(patch_for("balloon", hit, outer, &obstacles));
    }
    for hit in &report.text_overlaps {
        patches.push(patch_for("text", hit, outer, &obstacles));
    }
    for hit in &report.frame_touches {
        patches.push(patch_for("frame", hit, outer, &obstacles));
    }
    for hit in &report.duplicate_overprints {
        patches.push(patch_for("duplicate", hit, outer, &obstacles));
    }
    let clean = patches.is_empty();
    let total = patches.len();
    M6PatchReport {
        clean,
        total,
        patches,
    }
}

#[must_use]
pub(crate) fn audit_and_patch(sheet: &Sheet) -> M6PatchReport {
    let report = audit_m6(sheet);
    compute_patches(sheet, &report)
}

#[must_use]
pub(crate) fn render_text(report: &M6PatchReport) -> String {
    if report.clean {
        return "m6-patch: clean (0 collisions)\n".to_owned();
    }
    let mut out = String::new();
    out.line(format_args!(
        "m6-patch: {} collision(s) with suggested edits",
        report.total
    ));
    for (idx, patch) in report.patches.iter().enumerate() {
        out.line(format_args!(
            "  {}. [{}] {} <-> {} @ [{:.1}, {:.1}] mm",
            idx + 1,
            patch.kind,
            patch.a,
            patch.b,
            patch.at[0],
            patch.at[1]
        ));
        out.line(format_args!("     try: {}", patch.snippet));
    }
    out
}

pub(crate) fn render_json(report: &M6PatchReport) -> Result<String, String> {
    let body = serde_json::to_string_pretty(report).map_err(|err| format!("{err}\n"))?;
    Ok(format!("{body}\n"))
}

#[cfg(test)]
#[path = "m6_patch.test.rs"]
mod tests;
