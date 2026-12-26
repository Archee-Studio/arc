use super::{EdgeKey, Outcome, each, edge_key, resolve, walk_edges};
use crate::flat::P2;
use crate::print::page::{Mark, Plot, Step};
use crate::print::{pdf_plot, svg_plot};

fn seg(ax: f64, ay: f64, bx: f64, by: f64, width: f64, dash: Vec<f64>) -> Mark {
    Mark::Line {
        steps: vec![Step::Move(P2::new(ax, ay)), Step::Line(P2::new(bx, by))],
        width,
        dash,
    }
}

fn poly(points: &[(f64, f64)], width: f64, dash: Vec<f64>) -> Mark {
    let steps = points
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            let p = P2::new(x, y);
            if i == 0 { Step::Move(p) } else { Step::Line(p) }
        })
        .collect();
    Mark::Line { steps, width, dash }
}

fn kept(marks: &[Mark]) -> Vec<usize> {
    resolve(marks)
        .into_iter()
        .enumerate()
        .filter_map(|(i, o)| (!matches!(o, Outcome::Skip)).then_some(i))
        .collect()
}

fn emitted(marks: &[Mark]) -> Vec<(EdgeKey, u64)> {
    let mut out = Vec::new();
    each(marks, |mark| {
        if let Mark::Line { steps, width, .. } = mark {
            walk_edges(steps, |_, a, b| {
                if let Some(key) = edge_key(0, 0, a, b) {
                    out.push((key, width.to_bits()));
                }
            });
        }
    });
    out
}

#[test]
fn collapses_reversed_and_noisy_duplicates_keeping_highest_priority() {
    let center = vec![12.0, 1.5, 1.5, 1.5];
    let hidden = vec![3.0, 0.75];
    let marks = vec![
        seg(0.0, 0.0, 10.0, 0.0, 0.25, center),
        seg(10.0 + 1e-9, -1e-9, 0.0, 1e-9, 0.25, Vec::new()),
        seg(0.0, 0.0, 10.0, 0.0, 0.25, hidden),
        seg(10.0, 0.0, 0.0, 0.0, 0.5, Vec::new()),
        seg(0.0, 0.0, 10.0, 0.0, 0.5, Vec::new()),
    ];
    assert_eq!(kept(&marks), vec![3]);
}

#[test]
fn preserves_priority_order_center_thin_hidden_outline_frame() {
    let center = vec![12.0, 1.5, 1.5, 1.5];
    let hidden = vec![3.0, 0.75];
    let marks = vec![
        seg(0.0, 0.0, 10.0, 5.0, 0.7, Vec::new()),
        seg(0.0, 0.0, 10.0, 5.0, 0.5, Vec::new()),
        seg(0.0, 0.0, 10.0, 5.0, 0.25, hidden.clone()),
        seg(0.0, 0.0, 10.0, 5.0, 0.25, Vec::new()),
        seg(0.0, 0.0, 10.0, 5.0, 0.25, center.clone()),
    ];
    assert_eq!(kept(&marks), vec![0]);
    let hidden_vs_thin = vec![
        seg(0.0, 0.0, 5.0, 5.0, 0.25, Vec::new()),
        seg(5.0, 5.0, 0.0, 0.0, 0.25, hidden),
        seg(0.0, 0.0, 5.0, 5.0, 0.25, center),
    ];
    assert_eq!(kept(&hidden_vs_thin), vec![1]);
}

#[test]
fn respects_shade_and_clip_boundaries() {
    let sq = vec![
        Step::Move(P2::new(0.0, 0.0)),
        Step::Line(P2::new(10.0, 0.0)),
        Step::Line(P2::new(10.0, 10.0)),
        Step::Close,
    ];
    let marks = vec![
        seg(1.0, 1.0, 9.0, 1.0, 0.5, Vec::new()),
        Mark::Shade {
            steps: sq.clone(),
            gray: 0.8,
        },
        seg(1.0, 1.0, 9.0, 1.0, 0.5, Vec::new()),
        Mark::Clip(sq.clone()),
        seg(2.0, 2.0, 8.0, 2.0, 0.5, Vec::new()),
        Mark::Free,
        Mark::Clip(sq),
        seg(2.0, 2.0, 8.0, 2.0, 0.5, Vec::new()),
        Mark::Free,
    ];
    assert_eq!(kept(&marks), (0..marks.len()).collect::<Vec<_>>());
}

#[test]
fn leaves_zero_length_and_non_finite_lines_untouched() {
    let marks = vec![
        seg(3.0, 3.0, 3.0, 3.0, 0.5, Vec::new()),
        seg(3.0, 3.0, 3.0, 3.0, 0.5, Vec::new()),
        seg(f64::NAN, 0.0, 1.0, 0.0, 0.5, Vec::new()),
        seg(f64::INFINITY, 0.0, 1.0, 0.0, 0.5, Vec::new()),
    ];
    assert_eq!(kept(&marks), vec![0, 1, 2, 3]);
}

#[test]
fn collapses_duplicate_polylines_and_shared_edges() {
    let dup = vec![
        poly(&[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)], 0.25, Vec::new()),
        poly(
            &[(5.0, 5.0), (5.0 + 1e-4, -1e-4), (0.0, 0.0)],
            0.5,
            Vec::new(),
        ),
        poly(&[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)], 0.25, vec![3.0, 0.75]),
    ];
    assert_eq!(kept(&dup), vec![1]);

    let ring_a = Mark::Line {
        steps: vec![
            Step::Move(P2::new(0.0, 0.0)),
            Step::Line(P2::new(10.0, 0.0)),
            Step::Line(P2::new(10.0, 10.0)),
            Step::Line(P2::new(0.0, 10.0)),
            Step::Close,
        ],
        width: 0.25,
        dash: Vec::new(),
    };
    let ring_b = Mark::Line {
        steps: vec![
            Step::Move(P2::new(10.0, 10.0)),
            Step::Line(P2::new(10.0, 0.0)),
            Step::Line(P2::new(0.0, 0.0)),
            Step::Line(P2::new(0.0, 10.0)),
            Step::Close,
        ],
        width: 0.5,
        dash: Vec::new(),
    };
    assert_eq!(kept(&[ring_a.clone(), ring_b]), vec![1]);

    let edges = emitted(&[ring_a, seg(0.0, 0.0, 10.0, 0.0, 0.5, Vec::new())]);
    assert_eq!(edges.len(), 4);
    let key = edge_key(0, 0, P2::new(0.0, 0.0), P2::new(10.0, 0.0)).unwrap();
    assert!(edges.contains(&(key, 0.5_f64.to_bits())));
}

#[test]
fn deduplicates_intra_and_inter_polyline_edges() {
    let backtrack = poly(
        &[(0.0, 0.0), (5.0, 0.0), (0.0, 0.0), (5.0, 0.0), (10.0, 0.0)],
        0.5,
        Vec::new(),
    );
    let overlap = poly(&[(5.0, 0.0), (10.0, 0.0), (10.0, 5.0)], 0.25, Vec::new());
    let edges = emitted(&[backtrack, overlap]);
    assert_eq!(edges.len(), 3);
    let e1 = edge_key(0, 0, P2::new(0.0, 0.0), P2::new(5.0, 0.0)).unwrap();
    let e2 = edge_key(0, 0, P2::new(5.0, 0.0), P2::new(10.0, 0.0)).unwrap();
    let e3 = edge_key(0, 0, P2::new(10.0, 0.0), P2::new(10.0, 5.0)).unwrap();
    assert!(edges.contains(&(e1, 0.5_f64.to_bits())));
    assert!(edges.contains(&(e2, 0.5_f64.to_bits())));
    assert!(edges.contains(&(e3, 0.25_f64.to_bits())));
}

#[test]
fn collapses_duplicate_curves_and_keeps_fills_untouched() {
    let c = |x0: f64, x1: f64, y: f64, w: f64, rev: bool| {
        let (a, b, c1, c2) = (
            P2::new(x0, 0.0),
            P2::new(x1, 0.0),
            P2::new(2.0, y),
            P2::new(6.0, y),
        );
        let steps = if rev {
            vec![Step::Move(b), Step::Curve(c2, c1, a)]
        } else {
            vec![Step::Move(a), Step::Curve(c1, c2, b)]
        };
        Mark::Line {
            steps,
            width: w,
            dash: Vec::new(),
        }
    };
    let area = Mark::Area(vec![
        Step::Move(P2::new(0.0, 0.0)),
        Step::Line(P2::new(8.0, 0.0)),
        Step::Line(P2::new(4.0, 6.0)),
        Step::Close,
    ]);
    let marks = vec![
        c(0.0, 8.0, 4.0, 0.25, false),
        c(0.0, 8.0, 4.0, 0.5, true),
        c(0.0, 8.0, 5.0, 0.5, false),
        area,
    ];
    assert_eq!(kept(&marks), vec![1, 2, 3]);
}

#[test]
fn svg_and_pdf_emit_single_stroke_for_coincident_polylines() {
    let plot = Plot {
        width: 50.0,
        height: 50.0,
        marks: vec![
            poly(&[(5.0, 5.0), (25.0, 5.0), (45.0, 5.0)], 0.25, Vec::new()),
            poly(&[(45.0, 5.0), (25.0, 5.0), (5.0, 5.0)], 0.5, Vec::new()),
            seg(5.0, 5.0, 25.0, 5.0, 0.25, vec![3.0, 0.75]),
        ],
        ..Plot::default()
    };
    let svg = svg_plot(&plot).unwrap();
    assert_eq!(svg.matches("<path ").count(), 1, "{svg}");
    assert!(svg.contains("stroke-width=\"0.500\""), "{svg}");
    assert!(pdf_plot(&plot).unwrap().starts_with(b"%PDF"));
}

#[test]
fn handles_large_input_deterministically() {
    let mut marks = Vec::with_capacity(6000);
    for i in 0..2000_u32 {
        let y = f64::from(i) * 0.5;
        marks.push(poly(&[(0.0, y), (10.0, y), (20.0, y)], 0.25, Vec::new()));
        marks.push(poly(&[(20.0, y), (10.0, y), (0.0, y)], 0.5, Vec::new()));
        marks.push(seg(0.0, y, 10.0, y, 0.25, vec![12.0, 1.5, 1.5, 1.5]));
    }
    assert_eq!(kept(&marks).len(), 2000);
}
