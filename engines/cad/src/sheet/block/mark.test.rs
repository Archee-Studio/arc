use super::{Reach, RingMemo, balloons, balloons_cached};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::norm::Number;
use crate::paper::Item;
use crate::sheet::ring::{Form, Stand, Tip, Wish};

#[test]
fn ring_memo_caches_identical_inputs_and_distinguishes_form_flags() {
    let drawn: Vec<Item> = [
        P2::new(0.0, 0.0),
        P2::new(100.0, 0.0),
        P2::new(100.0, 100.0),
        P2::new(0.0, 100.0),
        P2::new(0.0, 0.0),
    ]
    .windows(2)
    .map(|pair| {
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(pair[0], pair[1]),
        })
    })
    .collect();
    let wishes = vec![Wish {
        numbers: vec![1],
        tips: vec![Tip {
            at: P2::new(10.0, 50.0),
            beside: Vec::new(),
        }],
    }];
    let base = Form::new(Stand::Shelf, Number::USUAL);
    let memo = RingMemo::default();
    let first = balloons_cached(&wishes, base, &drawn, Reach::Part, Some(&memo));
    assert_eq!(memo.len(), 1);
    let second = balloons_cached(&wishes, base, &drawn, Reach::Sizes, Some(&memo));
    assert_eq!(memo.len(), 1);
    assert_eq!(first, second);
    let uncached = balloons(&wishes, base, &drawn, Reach::Part);
    assert_eq!(first, uncached);
    let narrow = balloons_cached(&wishes, base.narrow(), &drawn, Reach::Part, Some(&memo));
    assert_eq!(memo.len(), 2);
    assert_eq!(
        narrow,
        balloons(&wishes, base.narrow(), &drawn, Reach::Part)
    );
    let short = balloons_cached(&wishes, base.short(), &drawn, Reach::Part, Some(&memo));
    assert_eq!(memo.len(), 3);
    assert_eq!(short, balloons(&wishes, base.short(), &drawn, Reach::Part));
}

#[test]
fn balloon_leader_uses_arrow_on_outline_edge_and_dot_inside_face() {
    let corners = [
        P2::new(0.0, 0.0),
        P2::new(100.0, 0.0),
        P2::new(100.0, 100.0),
        P2::new(0.0, 100.0),
        P2::new(0.0, 0.0),
    ];
    let drawn: Vec<Item> = corners
        .windows(2)
        .map(|pair| {
            Item::Stroke(Stroke {
                ink: Ink::Outline,
                path: Path2::Line(pair[0], pair[1]),
            })
        })
        .collect();
    let edge_tip = P2::new(0.0, 50.0);
    let face_tip = P2::new(50.0, 50.0);
    let wishes = vec![
        Wish {
            numbers: vec![1],
            tips: vec![Tip {
                at: edge_tip,
                beside: Vec::new(),
            }],
        },
        Wish {
            numbers: vec![2],
            tips: vec![Tip {
                at: face_tip,
                beside: Vec::new(),
            }],
        },
    ];
    let items = balloons(
        &wishes,
        Form::new(Stand::Shelf, Number::USUAL),
        &drawn,
        Reach::Part,
    );
    let dot_at = |target: P2| {
        items
            .iter()
            .filter_map(|item| match item {
                Item::Sign(sign) => sign.leads.first(),
                _ => None,
            })
            .find(|lead| lead.points.first().is_some_and(|p| p.to(target) < 1e-6))
            .map(|lead| lead.dot)
    };
    assert_eq!(dot_at(edge_tip), Some(false));
    assert_eq!(dot_at(face_tip), Some(true));
}

#[test]
fn wish_prefers_interior_midpoint_over_end_rim_spots() {
    use super::super::Tag;
    use super::wish;
    use crate::camera::Camera;
    use crate::marks::Frame;
    use crate::sight::Glimpse;

    let frame = Frame {
        camera: Camera::named("top").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let tag = Tag {
        numbers: vec![51],
        bodies: vec![0],
    };
    let elongated = Glimpse {
        spots: vec![
            P2::new(10.0, 0.0),
            P2::new(10.0, 50.0),
            P2::new(0.0, 25.0),
            P2::new(20.0, 25.0),
            P2::new(10.0, 25.0),
            P2::new(10.0, 15.0),
            P2::new(10.0, 35.0),
        ],
        area: 1000.0,
    };
    let made = wish(&tag, &[elongated], &frame, &[]);
    assert!(!made.tips.is_empty());
    assert_eq!(made.tips[0].at, P2::new(10.0, 25.0));
    assert!(
        made.tips
            .iter()
            .all(|t| t.at.y > 0.0 && t.at.y < 50.0 && t.at.x > 0.0 && t.at.x < 20.0),
        "rim extreme leaked into interior tips: {:?}",
        made.tips
    );

    let tiny = Glimpse {
        spots: vec![P2::new(3.0, 4.0), P2::new(5.0, 4.0)],
        area: 4.0,
    };
    let kept = wish(&tag, &[tiny], &frame, &[]);
    assert_eq!(kept.tips.len(), 2);
}
