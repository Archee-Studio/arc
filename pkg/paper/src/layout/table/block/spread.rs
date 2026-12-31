use crate::layout::table::block::{CLEAR, CROWD, DEEP, FIRST, FULL, GLIMPSE, Seat, Tag};

const BALANCED_CROWD: f64 = 1.2;
const BALANCED_GLIMPSE: f64 = 0.2;
const BALANCED_DEEP: f64 = 6.0;
const BALANCED_SECTION: f64 = 0.25;
const BALANCED_SECTION_BONUS: f64 = 0.35;
const BALANCED_OTHER: f64 = 0.30;
const BALANCED_ISO: f64 = 1.60;
const SECTION_QUOTA: f64 = 4.0;
const SECTION_AREA_SHARE: f64 = 0.20;
const PAIR_AFFINITY_BONUS: f64 = 0.85;
const PAIR_CENTROID_TOL: f64 = 3.0;
const PAIR_SMALL_SHARE: f64 = 0.12;

fn tag_box(tag: &Tag, tips: &[crate::project::view::sight::Glimpse]) -> Option<crate::ink::flat::Box2> {
    let mut out: Option<crate::ink::flat::Box2> = None;
    for body in tag.bodies() {
        let Some(glimpse) = tips.get(*body) else {
            continue;
        };
        for &p in &glimpse.spots {
            let b = crate::ink::flat::Box2 { low: p, high: p };
            out = Some(out.map_or(b, |cur| cur.joined(b)));
        }
    }
    out
}

fn coaxial_mate_bonus(tag: &Tag, view: &Seat<'_>, held: &[Tag]) -> f64 {
    if view.slant {
        return 0.0;
    }
    let Some(area) = view.area else {
        return 0.0;
    };
    let full = ((area.high.x - area.low.x) * (area.high.y - area.low.y)).max(1.0);
    let Some(mine) = tag_box(tag, view.tips) else {
        return 0.0;
    };
    let my_area = (mine.high.x - mine.low.x) * (mine.high.y - mine.low.y);
    if my_area > PAIR_SMALL_SHARE * full {
        return 0.0;
    }
    let my_c = crate::ink::flat::P2::new(
        f64::midpoint(mine.low.x, mine.high.x),
        f64::midpoint(mine.low.y, mine.high.y),
    );
    let matched = held.iter().any(|other| {
        let Some(ob) = tag_box(other, view.tips) else {
            return false;
        };
        let o_area = (ob.high.x - ob.low.x) * (ob.high.y - ob.low.y);
        if o_area > PAIR_SMALL_SHARE * full {
            return false;
        }
        let oc = crate::ink::flat::P2::new(
            f64::midpoint(ob.low.x, ob.high.x),
            f64::midpoint(ob.low.y, ob.high.y),
        );
        my_c.to(oc) <= PAIR_CENTROID_TOL
    });
    if matched {
        PAIR_AFFINITY_BONUS
    } else {
        0.0
    }
}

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
                let held_count = held.iter().fold(0.0, |count, _| count + 1.0);
                let crowd = held_count / count * total / view.round.max(1e-9);
                let blind = 1.0 - (area / most).sqrt();
                let later = match index {
                    0 => 0.0,
                    _ if view.slant => {
                        if balanced {
                            BALANCED_ISO
                        } else {
                            3.0 * FIRST
                        }
                    }
                    _ if view.under => {
                        if balanced {
                            let bonus = if held_count < SECTION_QUOTA
                                && *area > SECTION_AREA_SHARE * most
                            {
                                BALANCED_SECTION_BONUS
                            } else {
                                0.0
                            };
                            BALANCED_SECTION - bonus
                        } else {
                            FIRST
                        }
                    }
                    _ => {
                        if balanced {
                            BALANCED_OTHER
                        } else {
                            3.0 * FIRST
                        }
                    }
                };
                let pair_bonus = if balanced {
                    coaxial_mate_bonus(&tag, view, held)
                } else {
                    0.0
                };
                (
                    crowd_w.mul_add(crowd, blind + later - pair_bonus)
                        + depth_penalty(&tag, view, deep_w),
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
