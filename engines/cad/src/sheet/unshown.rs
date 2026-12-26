use arc_solid::{Body, Box3};

use super::View;
use super::block::Tag;
use crate::sight::Glimpse;

const FAINT: f64 = 1e-3;

fn kept(view: &View, bounds: &Box3) -> bool {
    view.planes
        .iter()
        .all(|(plane, area)| area.is_some() || !plane.clears(bounds))
}

fn eligible(view: &View) -> bool {
    view.name != "iso" && !view.name.starts_with("partial ") && !view.name.starts_with("detail ")
}

fn plane_gap(view: &View, bounds: &Box3) -> f64 {
    let mid = bounds.middle();
    view.planes
        .iter()
        .filter(|(_, area)| area.is_none())
        .map(|(plane, _)| plane.toward.dot(mid - plane.at).max(0.0))
        .fold(0.0_f64, f64::max)
}

fn place_tip(view: &mut View, index: usize, bounds: &Box3, len: usize) {
    if view.tips.len() < len {
        view.tips.resize(len, Glimpse::default());
    }
    let spot = view.camera.flat(bounds.middle());
    if let Some(tip) = view.tips.get_mut(index) {
        *tip = Glimpse {
            spots: vec![spot],
            area: FAINT,
        };
    }
}

pub(super) fn blind(tags: &[Tag], views: &mut [View], bodies: &[Body]) {
    for tag in tags {
        if views.iter().any(|view| tag.area(&view.tips) > 0.0) {
            continue;
        }
        let mut attached = false;
        for view in views
            .iter_mut()
            .filter(|view| view.name != "iso" && view.tips.len() == bodies.len())
        {
            for index in tag.bodies() {
                let Some(bounds) = bodies.get(*index).and_then(Body::bounds) else {
                    continue;
                };
                if !kept(view, &bounds) {
                    continue;
                }
                place_tip(view, *index, &bounds, bodies.len());
                attached = true;
            }
        }
        if attached {
            continue;
        }
        for index in tag.bodies() {
            let Some(bounds) = bodies.get(*index).and_then(Body::bounds) else {
                continue;
            };
            let best_kept = views
                .iter_mut()
                .filter(|view| eligible(view) && kept(view, &bounds))
                .min_by_key(|view| (view.at.is_some(), view.scale.is_some()));
            if let Some(view) = best_kept {
                place_tip(view, *index, &bounds, bodies.len());
                attached = true;
            }
        }
        if attached || views.iter().filter(|view| eligible(view)).count() < 2 {
            continue;
        }
        for index in tag.bodies() {
            let Some(bounds) = bodies.get(*index).and_then(Body::bounds) else {
                continue;
            };
            let closest = views
                .iter_mut()
                .filter(|view| eligible(view))
                .min_by(|a, b| {
                    plane_gap(a, &bounds)
                        .total_cmp(&plane_gap(b, &bounds))
                        .then_with(|| a.at.is_some().cmp(&b.at.is_some()))
                });
            if let Some(view) = closest {
                place_tip(view, *index, &bounds, bodies.len());
            }
        }
    }
}

#[cfg(test)]
#[path = "unshown.test.rs"]
mod tests;
