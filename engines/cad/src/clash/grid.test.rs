use std::collections::BTreeSet;

use super::{BoxGrid, Grid, overlaps};
use crate::clash::{Page, Plate, Rule};
use crate::flat::{Box2, Ink, P2};
use crate::paper::{Anchor, Words};

fn lcg(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    f64::from(u32::try_from(*seed >> 33).unwrap_or(0)) / f64::from(u32::MAX)
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Box2 {
    Box2 {
        low: P2::new(x0, y0),
        high: P2::new(x1, y1),
    }
}

fn border_rules() -> [Rule; 4] {
    [
        Rule {
            a: P2::new(0.0, 0.0),
            b: P2::new(1189.0, 0.0),
            ink: Ink::Frame,
        },
        Rule {
            a: P2::new(1189.0, 0.0),
            b: P2::new(1189.0, 841.0),
            ink: Ink::Frame,
        },
        Rule {
            a: P2::new(1189.0, 841.0),
            b: P2::new(0.0, 841.0),
            ink: Ink::Frame,
        },
        Rule {
            a: P2::new(0.0, 841.0),
            b: P2::new(0.0, 0.0),
            ink: Ink::Frame,
        },
    ]
}

#[test]
fn indexed_queries_match_brute_force_linear_scans() {
    let mut seed = 0x5A17_CAFE_u64;
    let mut page = Page::default();
    for i in 0..240 {
        let x0 = lcg(&mut seed) * 500.0;
        let y0 = lcg(&mut seed) * 350.0;
        let x1 = x0 + (lcg(&mut seed) - 0.5) * 90.0;
        let y1 = y0 + (lcg(&mut seed) - 0.5) * 90.0;
        let ink = match i % 3 {
            0 => Ink::Outline,
            1 => Ink::Center,
            _ => Ink::Dim,
        };
        page.rules.push(Rule {
            a: P2::new(x0, y0),
            b: P2::new(x1, y1),
            ink,
        });
    }
    for i in 0..80 {
        let w = Words {
            at: P2::new(lcg(&mut seed) * 500.0, lcg(&mut seed) * 350.0),
            text: format!("D{i}"),
            height: 2.5 + lcg(&mut seed) * 2.0,
            turn: if i % 4 == 0 {
                std::f64::consts::FRAC_PI_2
            } else {
                0.0
            },
            anchor: Anchor::Middle,
            ink: Ink::Text,
        };
        page.plates.push(Plate::new(&w));
    }
    let _built = Grid::build(&page.rules, &page.plates);
    for plate in &page.plates {
        let over = page
            .plates
            .iter()
            .filter(|o| plate.meets(o))
            .fold(0.0, |n, _| n + 1.0)
            * 12.0;
        let lines: f64 = page
            .rules
            .iter()
            .filter(|r| plate.span(r, -0.4).is_some())
            .map(|r| match r.ink {
                Ink::Outline => 10.0,
                Ink::Center => 2.0,
                _ => 8.0,
            })
            .sum();
        assert!((page.cost(plate) - (over + lines)).abs() < 1e-9);
    }
    let brute_crossed: f64 = page
        .plates
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let ps = page
                .plates
                .iter()
                .skip(idx + 1)
                .filter(|o| p.meets(o))
                .fold(0.0, |n, _| n + 1.0);
            let rs = page
                .rules
                .iter()
                .filter(|r| r.ink != Ink::Center && p.span(r, 0.25).is_some())
                .fold(0.0, |n, _| n + 1.0);
            ps + rs
        })
        .sum();
    assert!((page.crossed() - brute_crossed).abs() < 1e-9);
}

#[test]
fn grid_with_sheet_borders_matches_brute_force_without_duplicates() {
    let mut seed = 0xB04D_E412_3456_789A_u64;
    let mut rules: Vec<Rule> = border_rules().to_vec();
    let mut plates = Vec::new();
    for i in 0..200 {
        let x0 = lcg(&mut seed) * 1189.0;
        let y0 = lcg(&mut seed) * 841.0;
        rules.push(Rule {
            a: P2::new(x0, y0),
            b: P2::new(
                x0 + (lcg(&mut seed) - 0.5) * 120.0,
                y0 + (lcg(&mut seed) - 0.5) * 120.0,
            ),
            ink: Ink::Dim,
        });
        plates.push(Plate::new(&Words {
            at: P2::new(lcg(&mut seed) * 1189.0, lcg(&mut seed) * 841.0),
            text: format!("T{i}"),
            height: 3.5,
            turn: if i % 3 == 0 {
                std::f64::consts::FRAC_PI_2
            } else {
                0.0
            },
            anchor: Anchor::Middle,
            ink: Ink::Text,
        }));
    }
    let grid = Grid::build(&rules, &plates);
    let rule_boxes: Vec<Box2> = rules
        .iter()
        .copied()
        .map(|rule| Box2::segment(rule.a, rule.b))
        .collect();
    let plate_boxes: Vec<Box2> = plates.iter().map(Plate::bounds).collect();
    assert_eq!(grid.rule_grid.large.len(), 4);
    for _ in 0..80 {
        let x = lcg(&mut seed) * 1250.0 - 30.0;
        let y = lcg(&mut seed) * 900.0 - 30.0;
        let q = rect(x, y, x + lcg(&mut seed) * 180.0, y + lcg(&mut seed) * 180.0);
        let mut got_r = Vec::new();
        grid.rule_grid.query(q, |i| {
            got_r.push(i);
            false
        });
        let got_rs: BTreeSet<usize> = got_r.iter().copied().collect();
        assert_eq!(got_r.len(), got_rs.len());
        let want_rs: BTreeSet<usize> = rule_boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| overlaps(**b, q))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(got_rs, want_rs);

        let mut got_p = Vec::new();
        grid.plates_in(q, |i| got_p.push(i));
        let got_ps: BTreeSet<usize> = got_p.iter().copied().collect();
        assert_eq!(got_p.len(), got_ps.len());
        let want_ps: BTreeSet<usize> = plate_boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| overlaps(**b, q))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(got_ps, want_ps);
    }
    let full = rect(0.0, 0.0, 1189.0, 841.0);
    let mut got_count = 0_usize;
    grid.rules_in(full, |_| got_count += 1);
    assert_eq!(
        got_count,
        rule_boxes.iter().filter(|b| overlaps(**b, full)).count()
    );
}

#[test]
fn grid_rejects_non_finite_and_inverted_boxes() {
    let grid = BoxGrid::build(vec![
        rect(0.0, 0.0, 20.0, 20.0),
        rect(f64::NAN, 0.0, 20.0, 20.0),
        rect(100_000.0, 100_000.0, 100_020.0, 100_020.0),
    ]);
    let mut hits = Vec::new();
    for q in [rect(f64::NAN, 0.0, 10.0, 10.0), rect(10.0, 0.0, 0.0, 10.0)] {
        grid.query(q, |i| {
            hits.push(i);
            false
        });
    }
    assert!(hits.is_empty());
    grid.query(rect(100_005.0, 100_005.0, 100_015.0, 100_015.0), |i| {
        hits.push(i);
        false
    });
    assert_eq!(hits, vec![2]);
}

#[test]
fn query_seg_visits_every_intersecting_box_once_without_misses() {
    let mut seed = 0x5E60_0001_CAFE_BEEF_u64;
    let mut boxes: Vec<Box2> = border_rules()
        .iter()
        .map(|r| Box2::segment(r.a, r.b))
        .collect();
    for _ in 0..300 {
        let x0 = lcg(&mut seed) * 1189.0 - 50.0;
        let y0 = lcg(&mut seed) * 841.0 - 50.0;
        let w = lcg(&mut seed) * 90.0;
        let h = lcg(&mut seed) * 90.0;
        boxes.push(rect(x0, y0, x0 + w, y0 + h));
    }
    let grid = BoxGrid::build(boxes.clone());
    let seg_hits_box = |a: P2, b: P2, box2: Box2| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        for (p, q) in [
            (-dx, a.x - box2.low.x),
            (dx, box2.high.x - a.x),
            (-dy, a.y - box2.low.y),
            (dy, box2.high.y - a.y),
        ] {
            if p.abs() < 1e-12 {
                if q < 0.0 {
                    return false;
                }
            } else {
                let t = q / p;
                if p < 0.0 {
                    t0 = t0.max(t);
                } else {
                    t1 = t1.min(t);
                }
                if t0 > t1 {
                    return false;
                }
            }
        }
        true
    };
    for _ in 0..150 {
        let a = P2::new(
            lcg(&mut seed) * 1250.0 - 60.0,
            lcg(&mut seed) * 920.0 - 60.0,
        );
        let b = P2::new(
            lcg(&mut seed) * 1250.0 - 60.0,
            lcg(&mut seed) * 920.0 - 60.0,
        );
        let pad = lcg(&mut seed) * 2.5;
        let mut got = Vec::new();
        grid.query_seg(a, b, pad, |i| {
            got.push(i);
            false
        });
        let got_set: BTreeSet<usize> = got.iter().copied().collect();
        assert_eq!(got.len(), got_set.len(), "duplicate hit in query_seg");
        for (idx, box2) in boxes.iter().enumerate() {
            if seg_hits_box(a, b, box2.padded(pad)) {
                assert!(
                    got_set.contains(&idx),
                    "missed box {idx} for {a:?}..{b:?} pad={pad}"
                );
            }
        }
    }
}
