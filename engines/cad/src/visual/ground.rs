use std::collections::BTreeMap;

use serde::Serialize;

use super::{box_from_rect, path_bounds, rect_from_box, round2};
use crate::check::{ViewBox, prove_views};
use crate::flat::{Box2, P2};
use crate::paper::{Drawing, Sheet};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GroundHit {
    pub view_name: String,
    pub part: String,
    pub bbox_mm: [f64; 4],
    pub visible_stroke_count: usize,
    pub axis_count: usize,
    pub face_marker_count: usize,
}

fn clean_path(path: &str) -> String {
    path.trim()
        .split('.')
        .filter(|seg| !seg.is_empty())
        .map(|seg| seg.split('#').next().unwrap_or(seg))
        .collect::<Vec<_>>()
        .join(".")
}

fn matches_target(part_path: &str, query: &str) -> bool {
    let part = clean_path(part_path);
    let q = clean_path(query);
    if q.is_empty() {
        return true;
    }
    if part == q {
        return true;
    }
    if part
        .strip_prefix(&q)
        .is_some_and(|rest| rest.starts_with('.'))
    {
        return true;
    }
    let suffix = format!(".{q}");
    if part.ends_with(&suffix) {
        return true;
    }
    if let Some((parent, _face)) = q.rsplit_once('.')
        && !parent.is_empty()
        && (part == parent
            || part.ends_with(&format!(".{parent}"))
            || part
                .strip_prefix(parent)
                .is_some_and(|rest| rest.starts_with('.')))
    {
        return true;
    }
    false
}

fn view_distance(point: P2, box2: Box2) -> f64 {
    let dx = if point.x < box2.low.x {
        box2.low.x - point.x
    } else if point.x > box2.high.x {
        point.x - box2.high.x
    } else {
        0.0
    };
    let dy = if point.y < box2.low.y {
        box2.low.y - point.y
    } else if point.y > box2.high.y {
        point.y - box2.high.y
    } else {
        0.0
    };
    dx.hypot(dy)
}

fn nearest_view(point: P2, views: &[(String, Box2)]) -> &str {
    views
        .iter()
        .min_by(|a, b| view_distance(point, a.1).total_cmp(&view_distance(point, b.1)))
        .map_or("sheet", |(name, _)| name.as_str())
}

fn sheet_views(sheet: &Sheet) -> Vec<(String, Box2)> {
    let proved: Vec<ViewBox> = prove_views(sheet).views;
    if proved.is_empty() {
        let name = if sheet.name.trim().is_empty() {
            "sheet".to_owned()
        } else {
            sheet.name.clone()
        };
        return vec![(
            name,
            box_from_rect([0.0, 0.0, sheet.width.max(1.0), sheet.height.max(1.0)]),
        )];
    }
    proved
        .into_iter()
        .map(|view| {
            let [x0, y0, x1, y1] = view.bounds;
            (
                view.name,
                Box2 {
                    low: P2::new(x0.min(x1), y0.min(y1)),
                    high: P2::new(x0.max(x1), y0.max(y1)),
                },
            )
        })
        .collect()
}

struct Accum {
    bounds: Box2,
    strokes: usize,
    axes: usize,
    faces: usize,
}

fn accumulate(
    map: &mut BTreeMap<(String, String), Accum>,
    view: &str,
    part: &str,
    area: Box2,
    stroke: usize,
    axis: usize,
    face: usize,
) {
    let key = (view.to_owned(), part.to_owned());
    map.entry(key)
        .and_modify(|acc| {
            acc.bounds = acc.bounds.joined(area);
            acc.strokes += stroke;
            acc.axes += axis;
            acc.faces += face;
        })
        .or_insert(Accum {
            bounds: area,
            strokes: stroke,
            axes: axis,
            faces: face,
        });
}

fn collect_drawing(
    drawing: &Drawing,
    views: &[(String, Box2)],
    out: &mut BTreeMap<(String, String), Accum>,
) {
    for path in &drawing.paths {
        let Some(area) = path_bounds(path) else {
            continue;
        };
        let center = P2::new(
            f64::midpoint(area.low.x, area.high.x),
            f64::midpoint(area.low.y, area.high.y),
        );
        let view = nearest_view(center, views);
        accumulate(out, view, &drawing.part, area, 1, 0, 0);
    }
    for path in &drawing.axes {
        let Some(area) = path_bounds(path) else {
            continue;
        };
        let center = P2::new(
            f64::midpoint(area.low.x, area.high.x),
            f64::midpoint(area.low.y, area.high.y),
        );
        let view = nearest_view(center, views);
        accumulate(out, view, &drawing.part, area, 0, 1, 0);
    }
    for &face in &drawing.faces {
        let view = nearest_view(face, views);
        accumulate(out, view, &drawing.part, Box2::spanned(face, face), 0, 0, 1);
    }
}

#[must_use]
pub fn where_drawn(sheet: &Sheet, query: &str) -> Vec<GroundHit> {
    let views = sheet_views(sheet);
    let mut acc: BTreeMap<(String, String), Accum> = BTreeMap::new();
    for drawing in &sheet.parts {
        if matches_target(&drawing.part, query) {
            collect_drawing(drawing, &views, &mut acc);
        }
    }
    acc.into_iter()
        .map(|((view_name, part), stats)| {
            let [x, y, w, h] = rect_from_box(stats.bounds);
            GroundHit {
                view_name,
                part,
                bbox_mm: [round2(x), round2(y), round2(w), round2(h)],
                visible_stroke_count: stats.strokes,
                axis_count: stats.axes,
                face_marker_count: stats.faces,
            }
        })
        .collect()
}

#[must_use]
pub fn where_drawn_all(sheet: &Sheet) -> Vec<GroundHit> {
    where_drawn(sheet, "")
}

#[must_use]
pub fn ground_index(sheet: &Sheet) -> BTreeMap<String, Vec<GroundHit>> {
    let mut index: BTreeMap<String, Vec<GroundHit>> = BTreeMap::new();
    for hit in where_drawn_all(sheet) {
        index.entry(hit.part.clone()).or_default().push(hit);
    }
    index
}
