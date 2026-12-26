use super::flatten;
use crate::flat::{Box2, P2};
use crate::norm::Number;
use crate::sheet::ring::index::Index;
use crate::sheet::ring::{Field, Form, Pick, Side, Stand, Tip, Wish, ring};

#[test]
fn horizontal_rail_flattens_coaxial_pairs_with_clean_gap() {
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(260.0, 120.0),
    };
    let mut wishes = Vec::new();
    for idx in 1_usize..=14 {
        let x = if idx == 4 || idx == 5 {
            80.0 + if idx == 5 { 0.5 } else { 0.0 }
        } else if idx == 9 || idx == 10 {
            180.0 + if idx == 10 { 0.5 } else { 0.0 }
        } else {
            16.0 + f64::from(u32::try_from(idx).unwrap_or(0)) * 16.0
        };
        wishes.push(Wish {
            numbers: vec![idx],
            tips: vec![Tip {
                at: P2::new(x, 112.0),
                beside: Vec::new(),
            }],
        });
    }
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form,
        shut: [false, true, true, true],
    };
    let spots = ring(&wishes, &field);
    assert_eq!(spots.len(), 14, "expected 14 separate balloons on one rail");
    let ys: Vec<f64> = spots.iter().map(|s| s.center.y).collect();
    let first_y = ys[0];
    assert!(
        ys.iter().all(|y| (*y - first_y).abs() < 1e-6),
        "expected all 12 balloons on one aligned y rail: {ys:?}"
    );
    let mut xs: Vec<f64> = spots.iter().map(|s| s.center.x).collect();
    xs.sort_by(f64::total_cmp);
    for pair in xs.windows(2) {
        let shelf_gap = (pair[1] - pair[0]) - 2.0 * form.half();
        assert!(
            shelf_gap >= 1.5 - 1e-6,
            "shelf gap {shelf_gap} < 1.5 mm between {pair:?}"
        );
    }
}

#[test]
fn flatten_keeps_single_row_for_coaxial_top_stack() {
    let base = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(220.0, 100.0),
    };
    let w1 = Wish {
        numbers: vec![15, 16],
        tips: vec![Tip {
            at: P2::new(80.0, 90.0),
            beside: Vec::new(),
        }],
    };
    let w2 = Wish {
        numbers: vec![19, 20],
        tips: vec![Tip {
            at: P2::new(140.0, 90.0),
            beside: Vec::new(),
        }],
    };
    let picks = vec![
        Pick {
            wish: &w1,
            side: Side::Top,
            tip: w1.tips[0].at,
            center: P2::new(80.0, 110.0),
            form: base.many(2),
        },
        Pick {
            wish: &w2,
            side: Side::Top,
            tip: w2.tips[0].at,
            center: P2::new(140.0, 110.0),
            form: base.many(2),
        },
    ];
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form: base,
        shut: [false, true, true, true],
    };
    let index = Index::new(&[], &[], &[]);
    let spots = flatten(picks, &field, &index);
    assert_eq!(spots.len(), 4);
    assert!(spots.iter().all(|s| s.numbers.len() == 1));
    assert!(spots.iter().all(|s| (s.center.y - 110.0).abs() < 1e-6));
}

#[test]
fn flatten_refuses_to_introduce_a_new_dimension_line_crossing() {
    let base = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(220.0, 100.0),
    };
    let w = Wish {
        numbers: vec![1, 2],
        tips: vec![Tip {
            at: P2::new(110.0, 90.0),
            beside: Vec::new(),
        }],
    };
    let picks = vec![Pick {
        wish: &w,
        side: Side::Top,
        tip: w.tips[0].at,
        center: P2::new(110.0, 110.0),
        form: base.many(2),
    }];
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form: base,
        shut: [false, true, true, true],
    };
    let dims = [
        (P2::new(102.0, 95.0), P2::new(102.0, 112.0)),
        (P2::new(118.0, 95.0), P2::new(118.0, 112.0)),
    ];
    let index = Index::new(&[], &[], &[]).with_dims(&dims);
    let spots = flatten(picks, &field, &index);
    assert_eq!(
        spots.len(),
        1,
        "flattening must not cross dimension lines: {spots:?}"
    );
    assert_eq!(spots[0].numbers, vec![1, 2]);
}
