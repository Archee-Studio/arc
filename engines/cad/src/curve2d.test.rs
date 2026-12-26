use std::f64::consts::{FRAC_PI_2, PI};

use super::{
    Arc2, Circle2, Curve2, JoinStyle, Seg2, SnapPoint, SnapRTree2d, SnapTarget, intersect_arc_arc,
    intersect_circle_circle, intersect_curves, intersect_seg_arc, intersect_seg_circle,
    intersect_seg_seg, mine_closed_curves, mine_closed_loops, offset_polygon, signed_area,
};

fn d2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_f64(&mut self) -> f64 {
        let v = self.next_u64() >> 11;
        f64::from(u32::try_from(v & 0xffff_ffff).unwrap_or(0)) / 4_294_967_296.0
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64()
    }
}

#[test]
fn seg_seg_proper_disjoint_and_collinear() {
    let a = Seg2 {
        a: [0.0, 0.0],
        b: [4.0, 4.0],
    };
    let b = Seg2 {
        a: [0.0, 4.0],
        b: [4.0, 0.0],
    };
    let hits = intersect_seg_seg(a, b, 1e-12);
    assert_eq!(hits.len(), 1);
    if let Some(h) = hits.first() {
        assert!(d2(h.pt, [2.0, 2.0]) < 1e-12);
        assert!(h.residual < 1e-12);
    }
    let miss = intersect_seg_seg(
        Seg2 {
            a: [0.0, 0.0],
            b: [1.0, 0.0],
        },
        Seg2 {
            a: [2.0, 0.0],
            b: [3.0, 0.0],
        },
        1e-12,
    );
    assert!(miss.is_empty());
    let ov = intersect_seg_seg(
        Seg2 {
            a: [0.0, 0.0],
            b: [5.0, 0.0],
        },
        Seg2 {
            a: [2.0, 0.0],
            b: [8.0, 0.0],
        },
        1e-12,
    );
    assert_eq!(ov.len(), 2);
    for h in ov {
        assert!(h.residual < 1e-12);
    }
}

#[test]
fn seg_arc_circle_and_tangent_certified() {
    let s = Seg2 {
        a: [-5.0, 0.0],
        b: [5.0, 0.0],
    };
    let a = Arc2 {
        center: [0.0, 0.0],
        radius: 2.0,
        start: 0.0,
        sweep: PI,
    };
    let hits = intersect_seg_arc(s, a, 1e-12);
    assert_eq!(hits.len(), 2);
    for h in &hits {
        assert!(h.residual < 1e-12);
        assert!(d2(a.eval(h.t_b), s.eval(h.t_a)) < 1e-12);
    }
    let tan_s = Seg2 {
        a: [-5.0, 2.0],
        b: [5.0, 2.0],
    };
    let c = Circle2 {
        center: [0.0, 0.0],
        radius: 2.0,
    };
    let th = intersect_seg_circle(tan_s, c, 1e-12);
    assert_eq!(th.len(), 1);
    if let Some(h) = th.first() {
        assert!(d2(h.pt, [0.0, 2.0]) < 1e-12);
        assert!(h.residual < 1e-12);
    }
    let miss = intersect_seg_circle(
        Seg2 {
            a: [-5.0, 3.0],
            b: [5.0, 3.0],
        },
        c,
        1e-12,
    );
    assert!(miss.is_empty());
}

#[test]
fn circle_circle_and_arc_arc_certified() {
    let c1 = Circle2 {
        center: [0.0, 0.0],
        radius: 2.0,
    };
    let c2 = Circle2 {
        center: [2.0, 0.0],
        radius: 2.0,
    };
    let hits = intersect_circle_circle(c1, c2, 1e-12);
    assert_eq!(hits.len(), 2);
    for h in &hits {
        assert!(h.residual < 1e-12);
        assert!((h.pt[0] - 1.0).abs() < 1e-12);
        assert!((h.pt[1].abs() - 3.0f64.sqrt()).abs() < 1e-12);
    }
    let ct = Circle2 {
        center: [4.0, 0.0],
        radius: 2.0,
    };
    let th = intersect_circle_circle(c1, ct, 1e-12);
    assert_eq!(th.len(), 1);
    if let Some(h) = th.first() {
        assert!(d2(h.pt, [2.0, 0.0]) < 1e-12);
        assert!(h.residual < 1e-12);
    }
    let cd = Circle2 {
        center: [10.0, 0.0],
        radius: 2.0,
    };
    assert!(intersect_circle_circle(c1, cd, 1e-12).is_empty());
    let a1 = Arc2 {
        center: [0.0, 0.0],
        radius: 2.0,
        start: 0.0,
        sweep: PI,
    };
    let a2 = Arc2 {
        center: [2.0, 0.0],
        radius: 2.0,
        start: 0.0,
        sweep: PI,
    };
    let ah = intersect_arc_arc(a1, a2, 1e-12);
    assert_eq!(ah.len(), 1);
    if let Some(h) = ah.first() {
        assert!(h.residual < 1e-12);
        assert!(h.pt[1] > 1.7);
    }
    let ch = intersect_curves(Curve2::Arc(a1), Curve2::Circle(c2), 1e-12);
    assert_eq!(ch.len(), 1);
    let ch2 = intersect_curves(Curve2::Circle(c2), Curve2::Arc(a1), 1e-12);
    assert_eq!(ch2.len(), 1);
    if let (Some(h1), Some(h2)) = (ch.first(), ch2.first()) {
        assert!((h1.t_a - h2.t_b).abs() < 1e-12);
        assert!((h1.t_b - h2.t_a).abs() < 1e-12);
    }
}

#[test]
fn offset_square_and_concave_l_shape() {
    let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let out = offset_polygon(&sq, 2.0, JoinStyle::Miter { limit: 4.0 }, 1e-6);
    assert_eq!(out.len(), 1);
    if let Some(r) = out.first() {
        assert!((signed_area(r) - 196.0).abs() < 1e-6);
    }
    let inn = offset_polygon(&sq, -2.0, JoinStyle::Miter { limit: 4.0 }, 1e-6);
    assert_eq!(inn.len(), 1);
    if let Some(r) = inn.first() {
        assert!((signed_area(r) - 36.0).abs() < 1e-6);
    }
    let collapsed = offset_polygon(&sq, -6.0, JoinStyle::Miter { limit: 4.0 }, 1e-6);
    assert!(collapsed.is_empty());
    let l_shape = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 4.0],
        [4.0, 4.0],
        [4.0, 10.0],
        [0.0, 10.0],
    ];
    let l_in = offset_polygon(&l_shape, -1.0, JoinStyle::Miter { limit: 4.0 }, 1e-6);
    assert_eq!(l_in.len(), 1);
    if let Some(r) = l_in.first() {
        let area = signed_area(r);
        assert!((area - 28.0).abs() < 1e-5, "l_in area={area}");
        assert!(no_self_intersection(r, 1e-7));
    }
    let notch = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [5.5, 10.0],
        [5.5, 6.0],
        [4.5, 6.0],
        [4.5, 10.0],
        [0.0, 10.0],
    ];
    let n_in = offset_polygon(&notch, -1.2, JoinStyle::Miter { limit: 4.0 }, 1e-6);
    assert_eq!(n_in.len(), 1);
    if let Some(r) = n_in.first() {
        let area = signed_area(r);
        assert!(
            area > 0.0 && (area - 44.16).abs() < 1e-4,
            "notch area={area}"
        );
        assert!(no_self_intersection(r, 1e-6));
    }
    let bevel = offset_polygon(&sq, 1.0, JoinStyle::Bevel, 1e-6);
    assert_eq!(bevel.len(), 1);
    if let Some(r) = bevel.first() {
        assert!((signed_area(r) - 142.0).abs() < 1e-5);
    }
    let rnd = offset_polygon(&sq, 1.0, JoinStyle::Round { chord_tol: 0.01 }, 1e-6);
    assert_eq!(rnd.len(), 1);
    if let Some(r) = rnd.first() {
        assert!((signed_area(r) - (140.0 + PI)).abs() < 0.15);
    }
}

fn no_self_intersection(ring: &[[f64; 2]], tol: f64) -> bool {
    let n = ring.len();
    for i in 0..n {
        let (Some(&a0), Some(&a1)) = (ring.get(i), ring.get((i + 1) % n)) else {
            return false;
        };
        let si = Seg2 { a: a0, b: a1 };
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (Some(&b0), Some(&b1)) = (ring.get(j), ring.get((j + 1) % n)) else {
                return false;
            };
            if !intersect_seg_seg(si, Seg2 { a: b0, b: b1 }, tol).is_empty() {
                return false;
            }
        }
    }
    true
}

#[test]
fn edgeminer_outer_hole_and_dangling_chains() {
    let mut soup = vec![
        Seg2 {
            a: [0.0, 0.0],
            b: [5.0, 0.0],
        },
        Seg2 {
            a: [5.0, 0.0],
            b: [10.0, 0.0],
        },
        Seg2 {
            a: [10.0, 0.0],
            b: [10.0, 5.0],
        },
        Seg2 {
            a: [10.0, 5.0],
            b: [10.0, 10.0],
        },
        Seg2 {
            a: [10.0, 10.0],
            b: [5.0, 10.0],
        },
        Seg2 {
            a: [5.0, 10.0],
            b: [0.0, 10.0],
        },
        Seg2 {
            a: [0.0, 10.0],
            b: [0.0, 5.0],
        },
        Seg2 {
            a: [0.0, 5.0],
            b: [0.0, 0.0],
        },
        Seg2 {
            a: [2.0, 2.0],
            b: [5.0, 2.0],
        },
        Seg2 {
            a: [5.0, 2.0],
            b: [8.0, 2.0],
        },
        Seg2 {
            a: [8.0, 2.0],
            b: [8.0, 5.0],
        },
        Seg2 {
            a: [8.0, 5.0],
            b: [8.0, 8.0],
        },
        Seg2 {
            a: [8.0, 8.0],
            b: [5.0, 8.0],
        },
        Seg2 {
            a: [5.0, 8.0],
            b: [2.0, 8.0],
        },
        Seg2 {
            a: [2.0, 8.0],
            b: [2.0, 5.0],
        },
        Seg2 {
            a: [2.0, 5.0],
            b: [2.0, 2.0],
        },
        Seg2 {
            a: [20.0, 0.0],
            b: [25.0, 0.0],
        },
        Seg2 {
            a: [25.0, 0.0],
            b: [25.0, 4.0],
        },
        Seg2 {
            a: [30.0, 1.0],
            b: [34.0, 3.0],
        },
        Seg2 {
            a: [34.0, 3.0],
            b: [38.0, 1.0],
        },
    ];
    assert_eq!(soup.len(), 20);
    let mut rng = Rng(0x5eed_cafe_1234_5678);
    for i in (1..soup.len()).rev() {
        let j = usize::try_from(rng.next_u64() % u64::try_from(i + 1).unwrap_or(1)).unwrap_or(0);
        soup.swap(i, j);
    }
    for (i, s) in soup.iter_mut().enumerate() {
        if i % 2 == 1 {
            core::mem::swap(&mut s.a, &mut s.b);
        }
    }
    let mined = mine_closed_loops(&soup, 1e-6);
    assert_eq!(mined.outer.len(), 1);
    assert_eq!(mined.holes.len(), 1);
    assert_eq!(mined.open_chains.len(), 2);
    if let Some(o) = mined.outer.first() {
        assert!((signed_area(o) - 100.0).abs() < 1e-6);
    }
    if let Some(h) = mined.holes.first() {
        assert!((signed_area(h) + 36.0).abs() < 1e-6);
    }
    let c_mined = mine_closed_curves(
        &[Curve2::Circle(Circle2 {
            center: [0.0, 0.0],
            radius: 5.0,
        })],
        1e-6,
        0.02,
    );
    assert_eq!(c_mined.outer.len(), 1);
    assert!(c_mined.holes.is_empty());
    assert!(c_mined.open_chains.is_empty());
}

fn brute_nearest(pts: &[SnapPoint], cursor: [f64; 2], max_dist: f64) -> Option<(SnapPoint, f64)> {
    let mut best_d2 = max_dist * max_dist;
    let mut best: Option<SnapPoint> = None;
    for &p in pts {
        let dx = p.pt[0] - cursor[0];
        let dy = p.pt[1] - cursor[1];
        let d2 = dx * dx + dy * dy;
        let better = match best {
            None => d2 <= best_d2,
            Some(b) => {
                d2 < best_d2 || (d2 <= best_d2 && (p.prim_id, p.target) < (b.prim_id, b.target))
            }
        };
        if better {
            best_d2 = d2;
            best = Some(p);
        }
    }
    best.map(|b| (b, best_d2.sqrt()))
}

#[test]
fn snap_rtree_exact_parity_with_oracle() {
    let mut rng = Rng(0xc0de_babe_9999_1111);
    let mut curves = Vec::with_capacity(2000);
    for i in 0..2000 {
        let cx = rng.range(-1000.0, 1000.0);
        let cy = rng.range(-1000.0, 1000.0);
        match i % 3 {
            0 => curves.push(Curve2::Seg(Seg2 {
                a: [cx, cy],
                b: [cx + rng.range(-40.0, 40.0), cy + rng.range(-40.0, 40.0)],
            })),
            1 => curves.push(Curve2::Arc(Arc2 {
                center: [cx, cy],
                radius: rng.range(1.0, 30.0),
                start: rng.range(0.0, 6.0),
                sweep: rng.range(0.3, FRAC_PI_2 * 3.0),
            })),
            _ => curves.push(Curve2::Circle(Circle2 {
                center: [cx, cy],
                radius: rng.range(1.0, 30.0),
            })),
        }
    }
    let tree = SnapRTree2d::from_curves(&curves);
    assert!(tree.len() >= 6000);
    let oracle_pts = tree.query_box([-2000.0, -2000.0], [2000.0, 2000.0]);
    assert_eq!(oracle_pts.len(), tree.len());
    for _ in 0..200 {
        let q = [rng.range(-1050.0, 1050.0), rng.range(-1050.0, 1050.0)];
        let max_d = rng.range(5.0, 80.0);
        let got = tree.nearest_snap(q, max_d);
        let exp = brute_nearest(&oracle_pts, q, max_d);
        match (got, exp) {
            (None, None) => {}
            (Some(g), Some((ep, ed))) => {
                assert_eq!(g.point.prim_id, ep.prim_id);
                assert_eq!(g.point.target, ep.target);
                assert!((g.dist - ed).abs() < 1e-12);
            }
            _ => assert_eq!(got.is_some(), exp.is_some()),
        }
    }
    for _ in 0..50 {
        let x0 = rng.range(-1000.0, 800.0);
        let y0 = rng.range(-1000.0, 800.0);
        let x1 = x0 + rng.range(20.0, 300.0);
        let y1 = y0 + rng.range(20.0, 300.0);
        let mut got: Vec<(usize, SnapTarget)> = tree
            .query_box([x0, y0], [x1, y1])
            .into_iter()
            .map(|p| (p.prim_id, p.target))
            .collect();
        let mut exp: Vec<(usize, SnapTarget)> = oracle_pts
            .iter()
            .filter(|p| p.pt[0] >= x0 && p.pt[0] <= x1 && p.pt[1] >= y0 && p.pt[1] <= y1)
            .map(|p| (p.prim_id, p.target))
            .collect();
        got.sort();
        exp.sort();
        assert_eq!(got, exp);
    }
}
