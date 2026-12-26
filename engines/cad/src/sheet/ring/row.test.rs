use super::{MIN_GAP, part, part_in};
use crate::flat::{Box2, P2};
use crate::norm::Number;
use crate::sheet::ring::{Field, Form, Pick, SIDES, Side, Stand, Tip, Wish, ring};

fn lone(at: &[(f64, f64)]) -> Vec<Wish> {
    let wish = |(index, (x, y)): (usize, &(f64, f64))| Wish {
        numbers: vec![index + 1],
        tips: vec![Tip {
            at: P2::new(*x, *y),
            beside: Vec::new(),
        }],
    };
    at.iter().enumerate().map(wish).collect()
}

#[test]
fn a_row_of_balloons_keeps_one_pitch() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(300.0, 120.0),
    };
    let wishes = lone(&[
        (30.0, 112.0),
        (48.0, 114.0),
        (120.0, 113.0),
        (200.0, 112.0),
        (214.0, 115.0),
    ]);
    let spots = ring(
        &wishes,
        &Field {
            area,
            rules: &[],
            outlines: &[],
            texts: &[],
            hatched: false,
            form: Form::new(Stand::Shelf, Number::USUAL),
            shut: [false; 4],
        },
    );
    let mut top: Vec<f64> = spots
        .iter()
        .filter(|spot| spot.up)
        .map(|spot| spot.center.x)
        .collect();
    top.sort_by(f64::total_cmp);
    assert!(top.len() > 2, "{spots:?}");
    let steps: Vec<f64> = top.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let first = steps.first().copied().unwrap_or_default();
    for step in &steps {
        assert!((step - first).abs() < 1e-6, "{steps:?}");
    }
}

#[test]
fn stacked_coaxial_balloons_keep_strict_gap_on_all_four_sides() {
    let base = Form::new(Stand::Shelf, Number::USUAL);
    let wishes = [
        Wish {
            numbers: vec![15, 16],
            tips: vec![Tip {
                at: P2::new(50.0, 50.0),
                beside: Vec::new(),
            }],
        },
        Wish {
            numbers: vec![52, 53],
            tips: vec![Tip {
                at: P2::new(50.5, 50.5),
                beside: Vec::new(),
            }],
        },
        Wish {
            numbers: vec![25, 26, 27],
            tips: vec![Tip {
                at: P2::new(51.0, 51.0),
                beside: Vec::new(),
            }],
        },
    ];
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(120.0, 100.0),
    };
    for side in SIDES {
        let mut picks: Vec<Pick<'_>> = wishes
            .iter()
            .map(|wish| Pick {
                wish,
                side,
                tip: wish.tips[0].at,
                center: side.place(area, 50.0, base.out(side)),
                form: base.many(wish.numbers.len()),
            })
            .collect();
        part_in(&mut picks, Some(area));
        for (i, a) in picks.iter().enumerate() {
            let sa = a.space();
            for b in picks.iter().skip(i + 1) {
                let sb = b.space();
                assert!(!sa.meets(sb), "{side:?}: {sa:?} meets {sb:?}");
                let gap = if side.level() {
                    (sa.low.x - sb.high.x).max(sb.low.x - sa.high.x)
                } else {
                    (sa.low.y - sb.high.y).max(sb.low.y - sa.high.y)
                };
                assert!(gap >= MIN_GAP - 1e-6, "{side:?}: gap {gap} < {MIN_GAP}");
            }
        }
    }
}

#[test]
fn part_clamps_recentering_above_lower_bound() {
    let base = Form::new(Stand::Shelf, Number::USUAL);
    let wishes = [
        Wish {
            numbers: vec![1, 2],
            tips: vec![Tip {
                at: P2::new(10.0, 10.0),
                beside: Vec::new(),
            }],
        },
        Wish {
            numbers: vec![3, 4],
            tips: vec![Tip {
                at: P2::new(10.0, 11.0),
                beside: Vec::new(),
            }],
        },
    ];
    let mut picks: Vec<Pick<'_>> = wishes
        .iter()
        .enumerate()
        .map(|(i, wish)| Pick {
            wish,
            side: Side::Left,
            tip: wish.tips[0].at,
            center: P2::new(-26.0, 10.0 + f64::from(u32::try_from(i).unwrap_or(0))),
            form: base.many(wish.numbers.len()),
        })
        .collect();
    let orig_low = picks[0].space().low.y;
    part(&mut picks);
    assert!(picks[0].space().low.y >= orig_low - 1e-9);
    assert!(picks[1].space().low.y >= picks[0].space().high.y + MIN_GAP - 1e-9);
}
