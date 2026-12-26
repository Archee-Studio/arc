use super::{Seat, Tag, deal};
use crate::flat::P2;
use crate::sight::Glimpse;

fn rect_glimpse(w: f64, h: f64) -> Glimpse {
    Glimpse {
        spots: vec![
            P2::new(0.0, 0.0),
            P2::new(w, 0.0),
            P2::new(w, h),
            P2::new(0.0, h),
        ],
        area: w * h,
    }
}

#[test]
fn radial_accessory_routes_to_profile_view_not_plan_sliver() {
    let tag = Tag {
        numbers: vec![40],
        bodies: vec![0],
    };
    let sliver_tips = [rect_glimpse(80.0, 4.0)];
    let profile_tips = [rect_glimpse(18.0, 22.0)];
    let views = [
        Seat {
            tips: &sliver_tips,
            round: 400.0,
            slant: false,
        },
        Seat {
            tips: &profile_tips,
            round: 400.0,
            slant: false,
        },
    ];
    let (dealt, lost) = deal(vec![tag], &views);
    assert!(lost.is_empty());
    assert!(dealt[0].is_empty(), "routed to horizontal sliver view");
    assert_eq!(dealt[1].len(), 1);
    assert_eq!(dealt[1][0].numbers, vec![40]);
}

#[test]
fn long_cylinder_keeps_longitudinal_view_over_small_end_circle() {
    let tag = Tag {
        numbers: vec![10],
        bodies: vec![0],
    };
    let side_tips = [rect_glimpse(200.0, 30.0)];
    let end_tips = [rect_glimpse(30.0, 30.0)];
    let views = [
        Seat {
            tips: &side_tips,
            round: 400.0,
            slant: false,
        },
        Seat {
            tips: &end_tips,
            round: 400.0,
            slant: false,
        },
    ];
    let (dealt, lost) = deal(vec![tag], &views);
    assert!(lost.is_empty());
    assert_eq!(dealt[0].len(), 1);
    assert!(dealt[1].is_empty());
}
