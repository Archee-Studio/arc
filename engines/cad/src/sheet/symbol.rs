mod geom;
mod place;
mod xform;

use std::sync::Arc;

use arc_design::{Node, Value};
use arc_solid::{Body, Pose};

pub(super) use geom::SymbolLayer;
use geom::{eval_items, point2};
use place::{
    collect_overlays, collect_symbols, end_xform, eval_overlay_items, match_overlay_items,
    section_xform, suppress_raw,
};
use xform::Xform;

use super::View;
use super::lines::Center;
use crate::camera::Camera;
use crate::marks::Frame;
use crate::paper::Item;

const VIEW_ORDER: [&str; 8] = [
    "front",
    "section",
    "top",
    "section_top",
    "left",
    "right",
    "bottom",
    "back",
];

fn frame_map(frame: &Frame) -> impl Fn(crate::flat::P2) -> crate::flat::P2 {
    let scale = frame.scale;
    let (sin, cos) = frame.turn.sin_cos();
    move |p: crate::flat::P2| {
        crate::flat::P2::new(
            scale * p.x.mul_add(cos, -(p.y * sin)),
            scale * p.x.mul_add(sin, p.y * cos),
        )
    }
}

pub(super) fn draw_layer(layer: &SymbolLayer, frame: &Frame, items: &mut Vec<Item>) {
    if layer.is_empty() {
        return;
    }
    let map = frame_map(frame);
    layer.emit(&map, frame.scale, frame.turn, items);
}

pub(super) fn collect_faces(
    centers: &[Center],
    frame: &Frame,
    out: &mut Vec<(Arc<str>, crate::flat::P2)>,
) {
    let map = frame_map(frame);
    for center in centers {
        if let Center::Symbol(layer) = center {
            layer.emit_faces(&map, out);
        }
    }
}

pub(super) fn view_area(
    strokes: &[crate::flat::Stroke],
    marks: &[Item],
    centers: &[Item],
) -> crate::flat::Box2 {
    let empty = crate::flat::Box2 {
        low: crate::flat::P2::default(),
        high: crate::flat::P2::default(),
    };
    match (crate::flat::bounds(strokes), super::plan::extent(marks)) {
        (Some(own), Some(marked)) => own.joined(marked),
        (Some(own), None) => own,
        (None, Some(marked)) => marked,
        (None, None) => super::plan::extent(centers).unwrap_or(empty),
    }
}

pub(super) fn views_or_look<'a>(
    order: &mut super::order::Order<'_>,
    bodies: &'a [Body],
    reach: &arc_solid::Box3,
    threads: &[crate::thread::Thread],
    fits: &[super::Size],
    memo: &mut super::look::Memo,
) -> (Vec<View>, Option<super::level::FillSet<'a>>) {
    let (mut views, fills) = if bodies.is_empty() {
        (diagram_views(order.root), None)
    } else {
        let (mut views, fills) = super::look::look(order, bodies, reach, threads, fits, memo);
        apply_symbols(order.root, bodies, &mut views);
        (views, (!fills.is_empty()).then_some(fills))
    };
    apply_overlays(order.root, &mut views);
    (views, fills)
}

fn solved_angle(
    cut: &[(super::hatch::Tone, Vec<crate::section::Loop>)],
    bodies: &[Body],
    own_path: &str,
) -> Option<f64> {
    let matches_own = |body: &Body| {
        let base = body.path.split('#').next().unwrap_or("");
        base == own_path
            || base
                .strip_prefix(own_path)
                .is_some_and(|rest| rest.starts_with('.'))
    };
    cut.iter()
        .filter_map(|(tone, _)| {
            let body = bodies.get(tone.body)?;
            matches_own(body).then(|| (body.path.as_str(), super::hatch::palette(tone.step).0))
        })
        .min_by(|a, b| a.0.cmp(b.0))
        .map(|(_, angle)| angle)
}

pub(super) fn apply_symbols(root: &Node, bodies: &[Body], views: &mut [View]) {
    let mut symbols = Vec::new();
    collect_symbols(root, &[Pose::default()], &mut symbols);
    if symbols.is_empty() {
        return;
    }
    for view in views.iter_mut() {
        if view.name == "iso" {
            continue;
        }
        let full_plane = view
            .planes
            .iter()
            .find(|(_, around)| around.is_none())
            .map(|(p, _)| *p);
        let is_section = full_plane.is_some() && view.name.starts_with("section");
        let mut suppressed = Vec::new();
        let mut layer = SymbolLayer::default();
        for placed in &symbols {
            if is_section
                && let Some(plane) = full_plane
                && let Some(sec_val) = placed.symbol.field("section")
                && let Some(xf) =
                    section_xform(placed.axis_pose, &view.camera, plane.toward, plane.at)
            {
                let mut made = eval_items(sec_val, xf);
                if !made.is_empty() {
                    if let Some(target) = solved_angle(&view.cut, bodies, &placed.path) {
                        made.align_hatches(target);
                    }
                    let owner: Arc<str> = Arc::from(placed.path.as_str());
                    layer.extend_owned(made, &owner);
                    suppressed.push(placed.path.clone());
                }
            } else if !is_section
                && let Some(end_val) = placed.symbol.field("end")
                && let Some(xf) = end_xform(placed.axis_pose, &view.camera)
            {
                let visible = bodies.len() <= 1
                    || view.traces.iter().any(|(name, _)| {
                        let base = name.split('#').next().unwrap_or("");
                        base == placed.path
                            || base
                                .strip_prefix(placed.path.as_str())
                                .is_some_and(|rest| rest.starts_with('.'))
                    });
                if visible {
                    let made = eval_items(end_val, xf);
                    if !made.is_empty() {
                        let owner: Arc<str> = Arc::from(placed.path.as_str());
                        layer.extend_owned(made, &owner);
                        suppressed.push(placed.path.clone());
                    }
                }
            }
        }
        if !layer.is_empty() {
            suppress_raw(
                &mut view.cut,
                &mut view.strokes,
                &view.traces,
                bodies,
                &suppressed,
            );
            view.centers.push(Center::Symbol(layer));
        }
    }
}

pub(super) fn apply_overlays(root: &Node, views: &mut [View]) {
    let mut overlays = Vec::new();
    collect_overlays(root, &[Pose::default()], &mut overlays);
    if overlays.is_empty() {
        return;
    }
    for view in views.iter_mut() {
        let role = if view.cell == (0, 0) {
            place::ViewRole::Main
        } else {
            place::ViewRole::Other
        };
        for placed in &overlays {
            let matched = match_overlay_items(placed.overlay, &view.name, role);
            if matched.is_empty() {
                continue;
            }
            let owned: Vec<Value> = matched.into_iter().cloned().collect();
            let layer = eval_overlay_items(root, placed, &owned, &view.camera);
            if !layer.is_empty() {
                view.centers.push(Center::Symbol(layer));
            }
        }
    }
}

fn view_rank(name: &str) -> (usize, &str) {
    let pos = VIEW_ORDER
        .iter()
        .position(|known| *known == name)
        .unwrap_or(VIEW_ORDER.len());
    (pos, name)
}

fn default_cell(name: &str, index: usize, spare: &mut i32) -> (i32, i32) {
    if index == 0 {
        return (0, 0);
    }
    match name {
        "top" | "section_top" | "bottom" => (1, 0),
        "left" | "right" => (0, 1),
        _ => {
            let col = *spare;
            *spare += 1;
            (0, col)
        }
    }
}

pub(super) fn diagram_views(root: &Node) -> Vec<View> {
    let Some(Value::Record(fields)) = root.hint("cad", "diagram") else {
        return Vec::new();
    };
    if fields.is_empty() {
        return Vec::new();
    }
    let mut entries: Vec<(&str, &Value)> = fields.iter().map(|(k, v)| (k.as_str(), v)).collect();
    entries.sort_by(|a, b| view_rank(a.0).cmp(&view_rank(b.0)));
    let mut views = Vec::new();
    let mut spare = 2_i32;
    for (index, (name, spec)) in entries.into_iter().enumerate() {
        let (items_val, title, offset) = match spec {
            Value::List(_) => (Some(spec), None, None),
            Value::Record(_) => (
                spec.field("items"),
                spec.field("title").and_then(Value::text).map(str::to_owned),
                spec.field("place").and_then(point2),
            ),
            _ => (None, None, None),
        };
        let Some(items_val) = items_val else {
            continue;
        };
        let xf = offset.map_or_else(Xform::default, Xform::shift);
        let layer = eval_items(items_val, xf);
        if layer.is_empty() {
            continue;
        }
        let camera = Camera::named(name).unwrap_or_else(|| Camera {
            right: arc_solid::V3::X,
            up: arc_solid::V3::Z,
            toward: -arc_solid::V3::Y,
        });
        let cell = default_cell(name, index, &mut spare);
        views.push(View {
            name: name.to_owned(),
            camera,
            strokes: Vec::new(),
            shades: Vec::new(),
            cut: Vec::new(),
            centers: vec![Center::Symbol(layer)],
            sizes: Vec::new(),
            title,
            cell,
            planes: Vec::new(),
            at: None,
            scale: None,
            fold: None,
            tips: Vec::new(),
            traces: Vec::new(),
            owners: Vec::new(),
            axes: Vec::new(),
            faced: Vec::new(),
            marks: Vec::new(),
            sketch: None,
            note: None,
        });
    }
    views
}

#[cfg(test)]
#[path = "symbol.test.rs"]
mod tests;
