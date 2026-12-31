use crate::layout::table::block::{CLEAR, CROWD, DEEP, FIRST, FULL, GLIMPSE, Seat, Tag};

const BALANCED_CROWD: f64 = 1.2;
const BALANCED_GLIMPSE: f64 = 0.2;
const BALANCED_DEEP: f64 = 6.0;
const BALANCED_SECTION: f64 = 0.25;
const BALANCED_OTHER: f64 = 0.30;

fn depth_penalty(tag: &Tag, view: &Seat<'_>, scale: f64) -> f64 {
    let Some(area) = view.area else {
        return 0.0;
    };
    let spots = tag.bodies().iter().filter_map(|body| view.tips.get(*body));
    let least = spots
        .flat_map(|tip| &tip.spots)
        .map(|p| {
            let sides = (p.x - area.low.x).min(area.high.x - p.x);
            let low = if view.under {
                p.y - area.low.y
            } else {
                f64::INFINITY
            };
            sides.min(low).min(area.high.y - p.y).max(0.0)
        })
        .fold(f64::INFINITY, f64::min);
    if least.is_finite() {
        scale * least / view.round.max(1e-9)
    } else {
        0.0
    }
}

pub(crate) fn deal_balanced(
    tags: Vec<Tag>,
    views: &[Seat<'_>],
    balanced: bool,
) -> (Vec<Vec<Tag>>, Vec<usize>) {
    let mut dealt: Vec<Vec<Tag>> = vec![Vec::new(); views.len()];
    let mut lost = Vec::new();
    let total: f64 = views.iter().map(|view| view.round).sum();
    let count: f64 = tags.iter().fold(0.0, |count, _| count + 1.0);
    let count = count.max(FULL);
    let (crowd_w, glimpse, deep_w) = if balanced {
        (BALANCED_CROWD, BALANCED_GLIMPSE, BALANCED_DEEP)
    } else {
        (CROWD, GLIMPSE, DEEP)
    };
    for tag in tags {
        let clear = |view: &Seat<'_>| {
            let full = view.area.map_or(0.0, |area| {
                (area.high.x - area.low.x) * (area.high.y - area.low.y)
            });
            tag.area(view.tips).min(CLEAR * full)
        };
        let areas: Vec<f64> = views.iter().map(clear).collect();
        let most = areas.iter().copied().fold(0.0, f64::max);
        let best = views
            .iter()
            .zip(&areas)
            .zip(&dealt)
            .enumerate()
            .filter(|(_, ((_, area), _))| **area > glimpse * most)
            .map(|(index, ((view, area), held))| {
                let held = held.iter().fold(0.0, |count, _| count + 1.0);
                let crowd = held / count * total / view.round.max(1e-9);
                let blind = 1.0 - (area / most).sqrt();
                let later = match index {
                    0 => 0.0,
                    _ if view.under && !view.slant => {
                        if balanced { BALANCED_SECTION } else { FIRST }
                    }
                    _ => {
                        if balanced {
                            BALANCED_OTHER
                        } else {
                            3.0 * FIRST
                        }
                    }
                };
                (
                    crowd_w.mul_add(crowd, blind + later) + depth_penalty(&tag, view, deep_w),
                    index,
                )
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match best.and_then(|(_, index)| dealt.get_mut(index)) {
            Some(held) => held.push(tag),
            None => lost.extend(tag.numbers),
        }
    }
    (dealt, lost)
}
