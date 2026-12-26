use serde::Serialize;

use super::layout::{boxes_overlap, frame_boxes, sorted_boxes, sweep_pairs};
use crate::flat::{Box2, Ink, P2, Path2};
use crate::paper::{Item, Sheet, TABLE, TITLE};

const CLUSTER_GAP_MM: f64 = 1.0;
const FRAME_TOL_MM: f64 = 0.5;
const OVERLAP_TOL_MM: f64 = 0.5;
const ALIGN_TOL_MM: f64 = 1.0;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewBox {
    pub name: String,
    pub bounds: [f64; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewClip {
    pub view: String,
    pub target: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewMisalignment {
    pub first: String,
    pub second: String,
    pub axis: &'static str,
    pub delta_min_mm: f64,
    pub delta_max_mm: f64,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ViewsProofReport {
    pub views: Vec<ViewBox>,
    pub border_clips: Vec<ViewClip>,
    pub overlaps: Vec<ViewClip>,
    pub misalignments: Vec<ViewMisalignment>,
}

impl ViewsProofReport {
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.border_clips.is_empty() && self.overlaps.is_empty() && self.misalignments.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewRole {
    Front,
    Top,
    Side,
    Other,
}

fn classify_view(name: &str) -> ViewRole {
    let lower = name.trim().to_ascii_lowercase();
    if lower.starts_with("front")
        || lower.starts_with("elevation")
        || lower == "section"
        || lower.starts_with("section_front")
        || lower.starts_with("section front")
        || lower == "half"
    {
        ViewRole::Front
    } else if lower.starts_with("top")
        || lower.starts_with("plan")
        || lower.starts_with("bottom")
        || lower.starts_with("section_top")
        || lower.starts_with("section top")
    {
        ViewRole::Top
    } else if lower.starts_with("left")
        || lower.starts_with("right")
        || lower.starts_with("side")
        || lower.starts_with("end")
    {
        ViewRole::Side
    } else {
        ViewRole::Other
    }
}

fn is_view_label(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.len() > 32 {
        return false;
    }
    matches!(
        classify_view(&lower),
        ViewRole::Front | ViewRole::Top | ViewRole::Side
    ) || lower.starts_with("iso")
        || lower.starts_with("section")
        || lower.starts_with("detail")
}

fn to_box2(bounds: [f64; 4]) -> Box2 {
    let [x0, y0, x1, y1] = bounds;
    Box2 {
        low: P2::new(x0.min(x1), y0.min(y1)),
        high: P2::new(x0.max(x1), y0.max(y1)),
    }
}

fn path_bounds(path: &Path2) -> Option<Box2> {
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

fn item_geometry_bounds(item: &Item) -> Option<Box2> {
    match item {
        Item::Stroke(stroke) if matches!(stroke.ink, Ink::Outline | Ink::Hidden) => {
            path_bounds(&stroke.path)
        }
        Item::Hatch(hatch) => Box2::around(
            hatch
                .loops
                .iter()
                .flat_map(|ring| ring.iter().map(|&(p, _)| p)),
        ),
        Item::Fill(points) => Box2::around(points.iter().copied()),
        _ => None,
    }
}

struct DisjointSet {
    parent: Vec<usize>,
}

impl DisjointSet {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while let Some(&p) = self.parent.get(x) {
            if p == x {
                break;
            }
            let gp = self.parent.get(p).copied().unwrap_or(p);
            if let Some(slot) = self.parent.get_mut(x) {
                *slot = gp;
            }
            x = gp;
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            let (lo, hi) = (ra.min(rb), ra.max(rb));
            if let Some(slot) = self.parent.get_mut(hi) {
                *slot = lo;
            }
        }
    }
}

fn cluster_boxes(raw: &[Box2]) -> Vec<Box2> {
    if raw.is_empty() {
        return Vec::new();
    }
    let padded = sorted_boxes(
        raw.iter()
            .enumerate()
            .map(|(i, b)| (i, b.padded(CLUSTER_GAP_MM))),
    );
    let mut dsu = DisjointSet::new(raw.len());
    sweep_pairs(&padded, |i, j| {
        if let (Some(&a), Some(&b)) = (raw.get(i), raw.get(j))
            && a.padded(CLUSTER_GAP_MM).meets(b)
        {
            dsu.union(i, j);
        }
    });
    let mut merged: std::collections::BTreeMap<usize, Box2> = std::collections::BTreeMap::new();
    for (idx, &area) in raw.iter().enumerate() {
        let root = dsu.find(idx);
        merged
            .entry(root)
            .and_modify(|existing| *existing = existing.joined(area))
            .or_insert(area);
    }
    let mut out: Vec<Box2> = merged.into_values().collect();
    out.sort_by(|a, b| {
        a.low
            .x
            .total_cmp(&b.low.x)
            .then_with(|| a.low.y.total_cmp(&b.low.y))
    });
    out
}

fn label_distance(point: P2, area: Box2) -> f64 {
    let cx = f64::midpoint(area.low.x, area.high.x);
    let dx = (point.x - cx).max(0.0);
    let x_gap = if point.x < area.low.x {
        area.low.x - point.x
    } else if point.x > area.high.x {
        point.x - area.high.x
    } else {
        0.0
    };
    let y_gap = if point.y < area.low.y {
        area.low.y - point.y
    } else if point.y > area.high.y {
        point.y - area.high.y
    } else {
        0.0
    };
    x_gap.hypot(y_gap) + 0.001 * dx
}

fn extract_views(sheet: &Sheet) -> Vec<ViewBox> {
    let raw: Vec<Box2> = sheet
        .items
        .iter()
        .filter_map(item_geometry_bounds)
        .collect();
    let clusters = cluster_boxes(&raw);
    let labels: Vec<(P2, String)> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Words(words) if is_view_label(&words.text) => {
                Some((words.at, words.text.trim().to_owned()))
            }
            _ => None,
        })
        .collect();
    let mut names: Vec<Option<String>> = vec![None; clusters.len()];
    let mut used = vec![false; clusters.len()];
    for (at, text) in labels {
        let best = clusters
            .iter()
            .enumerate()
            .filter(|(idx, _)| !used.get(*idx).copied().unwrap_or(true))
            .map(|(idx, &area)| (idx, label_distance(at, area)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((idx, dist)) = best
            && dist <= 40.0
        {
            if let Some(slot) = used.get_mut(idx) {
                *slot = true;
            }
            if let Some(slot) = names.get_mut(idx) {
                *slot = Some(text);
            }
        }
    }
    clusters
        .into_iter()
        .zip(names)
        .enumerate()
        .map(|(idx, (area, name))| ViewBox {
            name: name.unwrap_or_else(|| format!("view_{}", idx + 1)),
            bounds: [area.low.x, area.low.y, area.high.x, area.high.y],
        })
        .collect()
}

fn reserved_boxes(sheet: &Sheet) -> (Box2, Vec<Box2>) {
    let (outer, mut reserved) = frame_boxes(sheet);
    for item in &sheet.frame {
        let Item::Sign(sign) = item else {
            continue;
        };
        if sign.name != TITLE && sign.name != TABLE {
            continue;
        }
        let mut pts = Vec::new();
        for flat in sign.placed() {
            if let Item::Stroke(stroke) = flat
                && let Some(area) = path_bounds(&stroke.path)
            {
                pts.push(area.low);
                pts.push(area.high);
            }
        }
        if let Some(area) = Box2::around(pts)
            && !reserved
                .iter()
                .any(|existing| boxes_overlap(*existing, area, 1.0))
        {
            reserved.push(area);
        }
    }
    (outer, reserved)
}

fn check_alignment(
    first: &ViewBox,
    second: &ViewBox,
    a: Box2,
    b: Box2,
    axis: &'static str,
    out: &mut Vec<ViewMisalignment>,
) {
    let (d_min, d_max) = if axis == "x" {
        ((a.low.x - b.low.x).abs(), (a.high.x - b.high.x).abs())
    } else {
        ((a.low.y - b.low.y).abs(), (a.high.y - b.high.y).abs())
    };
    if d_min > ALIGN_TOL_MM || d_max > ALIGN_TOL_MM {
        out.push(ViewMisalignment {
            first: first.name.clone(),
            second: second.name.clone(),
            axis,
            delta_min_mm: d_min,
            delta_max_mm: d_max,
            detail: format!(
                "views \"{}\" and \"{}\" misalign on {axis} by min={d_min:.2} mm, max={d_max:.2} mm",
                first.name, second.name
            ),
        });
    }
}

#[must_use]
pub fn prove_view_bounds(sheet: &Sheet, views: &[ViewBox]) -> ViewsProofReport {
    let (outer, reserved) = reserved_boxes(sheet);
    let boxes: Vec<Box2> = views.iter().map(|v| to_box2(v.bounds)).collect();
    let mut border_clips = Vec::new();
    let mut overlaps = Vec::new();
    let mut misalignments = Vec::new();

    for (view, &area) in views.iter().zip(&boxes) {
        if area.low.x < outer.low.x - FRAME_TOL_MM
            || area.low.y < outer.low.y - FRAME_TOL_MM
            || area.high.x > outer.high.x + FRAME_TOL_MM
            || area.high.y > outer.high.y + FRAME_TOL_MM
        {
            border_clips.push(ViewClip {
                view: view.name.clone(),
                target: "border".to_owned(),
                detail: format!(
                    "view \"{}\" extends outside inner printable border [{:.1}, {:.1}]..[{:.1}, {:.1}]",
                    view.name, outer.low.x, outer.low.y, outer.high.x, outer.high.y
                ),
            });
        }
        for (idx, &block) in reserved.iter().enumerate() {
            if boxes_overlap(area, block, OVERLAP_TOL_MM) {
                overlaps.push(ViewClip {
                    view: view.name.clone(),
                    target: format!("reserved_{}", idx + 1),
                    detail: format!(
                        "view \"{}\" overlaps title block or table reserved_{}",
                        view.name,
                        idx + 1
                    ),
                });
            }
        }
    }

    let sorted = sorted_boxes(boxes.iter().copied().enumerate());
    sweep_pairs(&sorted, |i, j| {
        let (first, second) = (i.min(j), i.max(j));
        let (Some(va), Some(vb), Some(&ba), Some(&bb)) = (
            views.get(first),
            views.get(second),
            boxes.get(first),
            boxes.get(second),
        ) else {
            return;
        };
        if boxes_overlap(ba, bb, OVERLAP_TOL_MM) {
            overlaps.push(ViewClip {
                view: va.name.clone(),
                target: vb.name.clone(),
                detail: format!("views \"{}\" and \"{}\" overlap", va.name, vb.name),
            });
        }
    });
    overlaps.sort_by(|a, b| a.view.cmp(&b.view).then_with(|| a.target.cmp(&b.target)));

    for (i, va) in views.iter().enumerate() {
        let ra = classify_view(&va.name);
        let Some(&ba) = boxes.get(i) else {
            continue;
        };
        for (j, vb) in views.iter().enumerate().skip(i + 1) {
            let rb = classify_view(&vb.name);
            let Some(&bb) = boxes.get(j) else {
                continue;
            };
            match (ra, rb) {
                (ViewRole::Front, ViewRole::Top) | (ViewRole::Top, ViewRole::Front) => {
                    check_alignment(va, vb, ba, bb, "x", &mut misalignments);
                }
                (ViewRole::Front, ViewRole::Side) | (ViewRole::Side, ViewRole::Front) => {
                    check_alignment(va, vb, ba, bb, "y", &mut misalignments);
                }
                _ => {}
            }
        }
    }

    ViewsProofReport {
        views: views.to_vec(),
        border_clips,
        overlaps,
        misalignments,
    }
}

#[must_use]
pub fn prove_views(sheet: &Sheet) -> ViewsProofReport {
    let views = extract_views(sheet);
    prove_view_bounds(sheet, &views)
}
