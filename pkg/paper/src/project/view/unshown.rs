use arc_kernel::solid::{Body, Box3};

use crate::layout::sheet::View;
pub(crate) use crate::layout::table::block::Tag;
use crate::project::view::sight::Glimpse;

const FAINT: f64 = 1e-3;
const FAINT_KEEP: f64 = 2.5e-3;

fn kept(view: &View, bounds: &Box3) -> bool {
    view.planes
        .iter()
        .all(|(plane, area)| area.is_some() || !plane.clears(bounds))
}

pub(crate) fn blind(tags: &[Tag], views: &mut [View], bodies: &[Body], keep_fallback: bool) {
    let area = if keep_fallback { FAINT_KEEP } else { FAINT };
    for tag in tags {
        if views.iter().any(|view| tag.area(&view.tips) > 0.0) {
            continue;
        }
        let open = views
            .iter_mut()
            .filter(|view| view.name != "iso" && view.tips.len() == bodies.len());
        for view in open {
            for index in tag.bodies() {
                let Some(bounds) = bodies.get(*index).and_then(Body::bounds) else {
                    continue;
                };
                if !kept(view, &bounds) {
                    continue;
                }
                let spot = view.camera.flat(bounds.middle());
                if let Some(tip) = view.tips.get_mut(*index) {
                    *tip = Glimpse {
                        spots: vec![spot],
                        area,
                    };
                }
            }
        }
    }
}
