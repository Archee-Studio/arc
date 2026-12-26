use std::collections::BTreeSet;

use super::Index;
use crate::clash::Plate;
use crate::flat::{Box2, Ink, P2};
use crate::paper::{Anchor, Words};

fn lcg(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    f64::from(u32::try_from(*seed >> 33).unwrap_or(0)) / f64::from(u32::MAX)
}

fn overlaps(a: Box2, b: Box2) -> bool {
    a.high.x >= b.low.x && a.low.x <= b.high.x && a.high.y >= b.low.y && a.low.y <= b.high.y
}

fn key(a: Box2) -> [u64; 4] {
    [
        a.low.x.to_bits(),
        a.low.y.to_bits(),
        a.high.x.to_bits(),
        a.high.y.to_bits(),
    ]
}

#[test]
fn ring_index_with_borders_matches_brute_force_without_duplicates() {
    let mut seed = 0x91A6_14DE_u64;
    let mut rules = vec![
        (P2::new(0.0, 0.0), P2::new(1189.0, 0.0)),
        (P2::new(1189.0, 0.0), P2::new(1189.0, 841.0)),
        (P2::new(1189.0, 841.0), P2::new(0.0, 841.0)),
        (P2::new(0.0, 841.0), P2::new(0.0, 0.0)),
    ];
    let mut texts = Vec::new();
    for i in 0..200 {
        let x0 = lcg(&mut seed) * 1189.0;
        let y0 = lcg(&mut seed) * 841.0;
        rules.push((
            P2::new(x0, y0),
            P2::new(
                x0 + (lcg(&mut seed) - 0.5) * 80.0,
                y0 + (lcg(&mut seed) - 0.5) * 80.0,
            ),
        ));
        let w = Words {
            at: P2::new(lcg(&mut seed) * 1189.0, lcg(&mut seed) * 841.0),
            text: format!("{i}"),
            height: 3.5,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Text,
        };
        texts.push(Plate::new(&w));
    }
    let index = Index::new(&rules, &[], &texts);
    for _ in 0..60 {
        let x = lcg(&mut seed) * 1189.0;
        let y = lcg(&mut seed) * 841.0;
        let q = Box2 {
            low: P2::new(x, y),
            high: P2::new(x + lcg(&mut seed) * 100.0, y + lcg(&mut seed) * 100.0),
        };
        let mut got_r = Vec::new();
        index.rules_in(q, |r| {
            got_r.push(key(Box2::segment(r.0, r.1)));
            false
        });
        let got_rs: BTreeSet<[u64; 4]> = got_r.iter().copied().collect();
        assert_eq!(got_r.len(), got_rs.len());
        let want_rs: BTreeSet<[u64; 4]> = rules
            .iter()
            .copied()
            .map(|(a, b)| Box2::segment(a, b))
            .filter(|b| overlaps(*b, q))
            .map(key)
            .collect();
        assert_eq!(got_rs, want_rs);

        let mut got_t = Vec::new();
        index.texts_in(q, |t| {
            got_t.push(key(t.bounds()));
            false
        });
        let got_ts: BTreeSet<[u64; 4]> = got_t.iter().copied().collect();
        assert_eq!(got_t.len(), got_ts.len());
        let want_ts: BTreeSet<[u64; 4]> = texts
            .iter()
            .map(Plate::bounds)
            .filter(|b| overlaps(*b, q))
            .map(key)
            .collect();
        assert_eq!(got_ts, want_ts);
    }
}

#[test]
fn hatch_region_crossed_len_handles_star_hole_and_vertex_hits() {
    let n = 16_usize;
    let mut outer = Vec::with_capacity(n);
    for i in 0..u32::try_from(n).unwrap_or(16) {
        let ang = std::f64::consts::TAU * f64::from(i) / f64::from(u32::try_from(n).unwrap_or(16));
        let r = if i % 2 == 0 { 50.0 } else { 30.0 };
        outer.push((P2::new(ang.cos() * r, ang.sin() * r), 0.0));
    }
    let hole = vec![
        (P2::new(-10.0, -10.0), 0.0),
        (P2::new(10.0, -10.0), 0.0),
        (P2::new(10.0, 10.0), 0.0),
        (P2::new(-10.0, 10.0), 0.0),
    ];
    let region = super::HatchRegion::from_loops(&[outer, hole]).unwrap();
    let brute = |a: P2, b: P2| {
        if region.contains(a) {
            return 0.0;
        }
        let len = a.to(b);
        let mut ts = vec![0.0_f64, 1.0_f64];
        let r = P2::new(b.x - a.x, b.y - a.y);
        for e in &region.edges {
            if let Some((t, _)) = super::seg_param_edge(a, r, e) {
                ts.push(t);
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.windows(2)
            .filter_map(|w| {
                let [t0, t1] = *w else { return None };
                (t1 - t0 > 1e-6 && region.contains(a.mix(b, f64::midpoint(t0, t1))))
                    .then_some((t1 - t0) * len)
            })
            .sum::<f64>()
    };
    let mut seed = 0xAA11_BB22_CC33_DD44_u64;
    for _ in 0..100 {
        let a = P2::new(lcg(&mut seed) * 140.0 - 70.0, lcg(&mut seed) * 140.0 - 70.0);
        let b = P2::new(lcg(&mut seed) * 140.0 - 70.0, lcg(&mut seed) * 140.0 - 70.0);
        let got = region.crossed_len(a, b);
        let want = brute(a, b);
        assert!(
            (got - want).abs() < 1e-6,
            "a={a:?} b={b:?} got={got} want={want}"
        );
    }
    let vert_got = region.crossed_len(P2::new(-60.0, 0.0), P2::new(60.0, 0.0));
    let vert_want = brute(P2::new(-60.0, 0.0), P2::new(60.0, 0.0));
    assert!((vert_got - vert_want).abs() < 1e-6);
}
