use std::collections::BTreeSet;
use std::time::Instant;

use super::{Kind, ObstacleMap};
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Item, Sign, Words};

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Box2 {
    Box2 {
        low: P2::new(x0, y0),
        high: P2::new(x1, y1),
    }
}

fn lcg(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    f64::from(u32::try_from(*seed >> 33).unwrap_or(0)) / f64::from(u32::MAX)
}

fn bkey(b: Box2) -> [u64; 4] {
    [
        b.low.x.to_bits(),
        b.low.y.to_bits(),
        b.high.x.to_bits(),
        b.high.y.to_bits(),
    ]
}

fn skey(a: P2, b: P2) -> [u64; 4] {
    [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()]
}

fn overlaps(b: Box2, q: Box2) -> bool {
    b.high.x >= q.low.x && b.low.x <= q.high.x && b.high.y >= q.low.y && b.low.y <= q.high.y
}

fn borders() -> Vec<(P2, P2)> {
    vec![
        (P2::new(0.0, 0.0), P2::new(1189.0, 0.0)),
        (P2::new(1189.0, 0.0), P2::new(1189.0, 841.0)),
        (P2::new(1189.0, 841.0), P2::new(0.0, 841.0)),
        (P2::new(0.0, 841.0), P2::new(0.0, 0.0)),
    ]
}

fn check_parity(map: &ObstacleMap, boxes: &[Box2], segs: &[(P2, P2)], queries: &[Box2]) {
    for &q in queries {
        let mut got_b = Vec::new();
        map.boxes_in(q, |_, b| {
            got_b.push(bkey(b));
            false
        });
        let got_bs: BTreeSet<[u64; 4]> = got_b.iter().copied().collect();
        assert_eq!(got_b.len(), got_bs.len());
        let want_bs: BTreeSet<[u64; 4]> = boxes
            .iter()
            .copied()
            .filter(|b| overlaps(*b, q))
            .map(bkey)
            .collect();
        assert_eq!(got_bs, want_bs);
        let mut got_s = Vec::new();
        map.segs_in(q, |_, (a, b)| {
            got_s.push(skey(a, b));
            false
        });
        let got_ss: BTreeSet<[u64; 4]> = got_s.iter().copied().collect();
        assert_eq!(got_s.len(), got_ss.len());
        let want_ss: BTreeSet<[u64; 4]> = segs
            .iter()
            .copied()
            .filter(|(a, b)| {
                overlaps(
                    rect(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)),
                    q,
                )
            })
            .map(|(a, b)| skey(a, b))
            .collect();
        assert_eq!(got_ss, want_ss);
    }
}

type Scene = (ObstacleMap, Vec<Box2>, Vec<(P2, P2)>, Vec<Box2>);

fn build_scene(count: usize) -> Scene {
    let mut seed = 0x5CA1_E500_u64 ^ u64::try_from(count).unwrap_or(0);
    let mut map = ObstacleMap::default();
    let mut segs = borders();
    for &(a, b) in &segs {
        map.add_seg(Kind::Frame, a, b);
    }
    let mut boxes = Vec::with_capacity(count);
    let mut queries = Vec::with_capacity(count);
    let half = count / 2;
    for i in 0..count {
        let (x, y) = if i < half {
            let fi = f64::from(u32::try_from(i).unwrap_or(0));
            let fh = f64::from(u32::try_from(half.max(1)).unwrap_or(1));
            (80.0 + lcg(&mut seed) * 20.0, 20.0 + fi / fh * 800.0)
        } else {
            let idx = i - half;
            let col = f64::from(u32::try_from(idx % 16).unwrap_or(0));
            let row = f64::from(u32::try_from(idx / 16).unwrap_or(0));
            (180.0 + col * 58.0 + lcg(&mut seed) * 8.0, 25.0 + row * 22.0)
        };
        let b = rect(
            x,
            y,
            x + 12.0 + lcg(&mut seed) * 6.0,
            y + 6.0 + lcg(&mut seed) * 4.0,
        );
        map.add_box(Kind::View, b);
        boxes.push(b);
        let (a, c) = (P2::new(x, y), P2::new(x + 14.0, y + 8.0));
        map.add_seg(Kind::Dim, a, c);
        segs.push((a, c));
        queries.push(rect(x - 2.0, y - 2.0, x + 16.0, y + 12.0));
    }
    map.finish();
    (map, boxes, segs, queries)
}

#[test]
fn obstacle_map_detects_box_and_segment_collisions_deterministically() {
    let mut map = ObstacleMap::default();
    map.add_box(Kind::View, rect(10.0, 10.0, 40.0, 30.0));
    map.add_seg(Kind::Frame, P2::new(60.0, 0.0), P2::new(60.0, 50.0));
    map.add_item_as(
        &Item::Sign(Box::new(Sign {
            name: "ARC_FINISH",
            at: P2::new(80.0, 20.0),
            turn: 0.0,
            parts: vec![Item::Stroke(Stroke {
                ink: Ink::Dim,
                path: Path2::Line(P2::new(-3.0, 0.0), P2::new(3.0, 0.0)),
            })],
            tags: Vec::new(),
            leads: Vec::new(),
            code: None,
            grid: None,
            layer: None,
        })),
        None,
    );
    map.add_item_as(
        &Item::Words(Words {
            at: P2::new(100.0, 20.0),
            text: "50".to_owned(),
            height: 3.5,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        }),
        None,
    );
    map.finish();

    assert_eq!(
        map.hits_box(rect(35.0, 25.0, 45.0, 35.0), 0.0),
        Some(Kind::View)
    );
    assert_eq!(
        map.hits_box(rect(55.0, 15.0, 65.0, 25.0), 0.0),
        Some(Kind::Frame)
    );
    assert_eq!(
        map.hits_box(rect(79.0, 19.0, 81.0, 21.0), 0.0),
        Some(Kind::Roughness)
    );
    assert_eq!(
        map.hits_box(rect(99.0, 19.0, 101.0, 23.0), 0.0),
        Some(Kind::Sign)
    );
    assert_eq!(map.hits_box(rect(120.0, 20.0, 130.0, 30.0), 0.0), None);
    assert_eq!(
        map.hits_seg(P2::new(0.0, 20.0), P2::new(50.0, 20.0), 0.0),
        Some(Kind::View)
    );
    assert_eq!(
        map.hits_seg(P2::new(50.0, 25.0), P2::new(70.0, 25.0), 0.0),
        Some(Kind::Frame)
    );
    assert_eq!(
        map.hits_seg(P2::new(120.0, 0.0), P2::new(130.0, 50.0), 0.0),
        None
    );
    assert_eq!(
        map.hits_box_kind(rect(35.0, 25.0, 45.0, 35.0), 0.0, |k| k == Kind::Dim),
        None
    );
    assert_eq!(
        map.hits_box_kind(rect(55.0, 15.0, 65.0, 25.0), 0.0, |k| k == Kind::Frame),
        Some(Kind::Frame)
    );
    assert!(!map.is_empty());
    assert!(map.len() >= 4);
}

#[test]
fn grid_with_borders_matches_brute_force_for_200_random_items() {
    let mut seed = 0xDEAD_BEEF_1234_5678_u64;
    let mut map = ObstacleMap::default();
    let mut boxes = Vec::new();
    let mut segs = borders();
    for &(a, b) in &segs {
        map.add_seg(Kind::Frame, a, b);
    }
    for i in 0..200 {
        let x = lcg(&mut seed) * 1189.0;
        let y = lcg(&mut seed) * 841.0;
        let b = rect(
            x,
            y,
            x + 5.0 + lcg(&mut seed) * 35.0,
            y + 5.0 + lcg(&mut seed) * 30.0,
        );
        let k = match i % 6 {
            0 => Kind::Dim,
            1 => Kind::Sign,
            2 => Kind::Roughness,
            3 => Kind::Balloon,
            4 => Kind::Frame,
            _ => Kind::View,
        };
        map.add_box(k, b);
        boxes.push(b);
        let a = P2::new(lcg(&mut seed) * 1189.0, lcg(&mut seed) * 841.0);
        let c = P2::new(
            a.x + (lcg(&mut seed) - 0.5) * 90.0,
            a.y + (lcg(&mut seed) - 0.5) * 90.0,
        );
        map.add_seg(k, a, c);
        segs.push((a, c));
    }
    map.finish();
    let queries: Vec<Box2> = (0..80)
        .map(|_| {
            let x = lcg(&mut seed) * 1189.0;
            let y = lcg(&mut seed) * 841.0;
            rect(x, y, x + lcg(&mut seed) * 45.0, y + lcg(&mut seed) * 45.0)
        })
        .collect();
    check_parity(&map, &boxes, &segs, &queries);
}

#[test]
fn obstacle_map_lcg_parity_with_borders_and_column() {
    let (map, boxes, segs, queries) = build_scene(64);
    check_parity(&map, &boxes, &segs, &queries);
}

#[test]
#[ignore = "timing benchmark comparing N=256 vs N=512"]
fn obstacle_map_scaling_ratio_under_3x() {
    let (map256, _, _, q256) = build_scene(256);
    let (map512, _, _, q512) = build_scene(512);
    let measure = |map: &ObstacleMap, queries: &[Box2]| {
        let mut sink = 0_usize;
        let start = Instant::now();
        for _ in 0..200_usize {
            for &q in queries {
                map.boxes_in(q, |_, _| {
                    sink += 1;
                    false
                });
                map.segs_in(q, |_, _| {
                    sink += 1;
                    false
                });
            }
        }
        assert!(sink > 0);
        start.elapsed().as_secs_f64()
    };
    let (t256, t512) = (measure(&map256, &q256), measure(&map512, &q512));
    let ratio = t512 / t256.max(1e-9);
    assert!(
        ratio <= 3.0,
        "scaling ratio {ratio:.2} (t256={t256:.4}s, t512={t512:.4}s)"
    );
}

#[test]
fn seg_hits_box_rejects_nan_coordinates() {
    let area = rect(0.0, 0.0, 10.0, 10.0);
    assert!(!super::seg_hits_box(
        P2::new(f64::NAN, 5.0),
        P2::new(5.0, 5.0),
        area
    ));
    assert!(!super::seg_hits_box(
        P2::new(1.0, 1.0),
        P2::new(2.0, 2.0),
        rect(f64::NAN, 0.0, 10.0, 10.0),
    ));
}
