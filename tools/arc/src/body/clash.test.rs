use std::collections::BTreeSet;
use std::time::Instant;

use super::{ALLOWED, broadphase, build_bvh, bvh_pairs, interval, slice_overlap};
use arc_solid::{Body, Box3, Leaf, Outline, Pose, Shape, V3, overlap};

fn next_u32(seed: &mut u64) -> u32 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    u32::try_from(*seed >> 32).unwrap_or(0)
}

fn unit(seed: &mut u64) -> f64 {
    f64::from(next_u32(seed)) / f64::from(u32::MAX)
}

fn box_body(idx: usize, x: f64, y: f64, z: f64, w: f64, h: f64, d: f64) -> Body {
    Body {
        path: format!("b{idx}"),
        leaves: vec![Leaf::new(
            format!("b{idx}.s0"),
            Shape::Extrude {
                outline: Outline::polygon(&[(0.0, 0.0), (h, 0.0), (h, d), (0.0, d)]),
                length: w,
            },
            Pose::shift(V3::new(x, y, z)),
        )],
    }
}

fn brute_force_broadphase(bodies: &[Body], allowed: f64) -> BTreeSet<(usize, usize)> {
    let items: Vec<(usize, Box3, Vec<Box3>)> = bodies
        .iter()
        .enumerate()
        .filter_map(|(idx, body)| {
            let whole = body.bounds()?;
            let solids: Vec<Box3> = body
                .leaves
                .iter()
                .filter(|leaf| !leaf.cut)
                .map(|leaf| leaf.bounds)
                .collect();
            (!solids.is_empty()).then_some((idx, whole, solids))
        })
        .collect();
    let mut expected = BTreeSet::new();
    for (i, a) in items.iter().enumerate() {
        for b in items.iter().skip(i + 1) {
            if interval::candidate(&a.1, &b.1, allowed)
                && a.2.iter().any(|ba| b.2.iter().any(|bb| ba.meets(bb, 0.0)))
            {
                let pair = if a.0 < b.0 { (a.0, b.0) } else { (b.0, a.0) };
                expected.insert(pair);
            }
        }
    }
    expected
}

fn random_box(seed: &mut u64, idx: usize) -> Body {
    let mut leaves = Vec::new();
    let n_solids = 1 + usize::try_from(next_u32(seed) % 3).unwrap_or(0);
    let bx = unit(seed) * 200.0;
    let by = unit(seed) * 200.0;
    let bz = unit(seed) * 200.0;
    for s in 0..n_solids {
        let w = 4.0 + unit(seed) * 35.0;
        let h = 4.0 + unit(seed) * 35.0;
        let d = 4.0 + unit(seed) * 35.0;
        let ox = bx + (unit(seed) - 0.5) * 40.0;
        let oy = by + (unit(seed) - 0.5) * 40.0;
        let oz = bz + (unit(seed) - 0.5) * 40.0;
        let shape = Shape::Extrude {
            outline: Outline::polygon(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]),
            length: d,
        };
        leaves.push(Leaf::new(
            format!("b{idx}.s{s}"),
            shape,
            Pose::shift(V3::new(ox, oy, oz)),
        ));
    }
    Body {
        path: format!("b{idx}"),
        leaves,
    }
}

#[test]
fn bvh_broadphase_is_exact_on_empty_and_singleton_inputs() {
    assert!(broadphase(&[], ALLOWED).is_empty());
    let single = vec![box_body(0, 0.0, 0.0, 0.0, 10.0, 10.0, 10.0)];
    assert!(broadphase(&single, ALLOWED).is_empty());
    let mut cut_leaf = Leaf::new(
        "cut.c0",
        Shape::Extrude {
            outline: Outline::polygon(&[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)]),
            length: 5.0,
        },
        Pose::default(),
    );
    cut_leaf.cut = true;
    let cut_only = vec![Body {
        path: "cut".to_owned(),
        leaves: vec![cut_leaf],
    }];
    assert!(broadphase(&cut_only, ALLOWED).is_empty());
}

#[test]
fn bvh_broadphase_exact_equivalence_random_and_touching() {
    let mut seed = 0xBEEF_5A9E_u64;
    let bodies: Vec<Body> = (0..220).map(|i| random_box(&mut seed, i)).collect();
    let expected = brute_force_broadphase(&bodies, ALLOWED);
    let got_vec = broadphase(&bodies, ALLOWED);
    let got: BTreeSet<(usize, usize)> = got_vec.iter().copied().collect();
    assert_eq!(got_vec.len(), got.len(), "duplicate pairs returned");
    assert_eq!(got, expected, "BVH mismatch against brute force");

    let mut touching = Vec::new();
    for ix in 0_u16..4 {
        for iy in 0_u16..4 {
            for iz in 0_u16..4 {
                let idx = usize::from(ix * 16 + iy * 4 + iz);
                touching.push(box_body(
                    idx,
                    f64::from(ix) * 10.0,
                    f64::from(iy) * 10.0,
                    f64::from(iz) * 10.0,
                    10.0,
                    10.0,
                    10.0,
                ));
            }
        }
    }
    let expected_touch = brute_force_broadphase(&touching, ALLOWED);
    let got_touch: BTreeSet<(usize, usize)> = broadphase(&touching, ALLOWED).into_iter().collect();
    assert_eq!(got_touch, expected_touch);
    let expected_zero = brute_force_broadphase(&touching, 0.0);
    let got_zero: BTreeSet<(usize, usize)> = broadphase(&touching, 0.0).into_iter().collect();
    assert_eq!(got_zero, expected_zero);
}

#[test]
fn bvh_broadphase_exact_equivalence_xyz_stacks() {
    let x_stack: Vec<Body> = (0..64)
        .map(|i| {
            box_body(
                i,
                f64::from(i32::try_from(i).unwrap_or(0)) * 12.0,
                0.0,
                0.0,
                10.0,
                20.0,
                20.0,
            )
        })
        .collect();
    let y_stack: Vec<Body> = (0..64)
        .map(|i| {
            box_body(
                i,
                0.0,
                f64::from(i32::try_from(i).unwrap_or(0)) * 12.0,
                0.0,
                20.0,
                10.0,
                20.0,
            )
        })
        .collect();
    let z_stack: Vec<Body> = (0..64)
        .map(|i| {
            box_body(
                i,
                0.0,
                0.0,
                f64::from(i32::try_from(i).unwrap_or(0)) * 12.0,
                20.0,
                20.0,
                10.0,
            )
        })
        .collect();
    for stack in [&x_stack, &y_stack, &z_stack] {
        let expected = brute_force_broadphase(stack, ALLOWED);
        let got: BTreeSet<(usize, usize)> = broadphase(stack, ALLOWED).into_iter().collect();
        assert_eq!(got, expected);
        assert!(got.is_empty());
    }

    let z_overlap: Vec<Body> = (0..64)
        .map(|i| {
            box_body(
                i,
                0.0,
                0.0,
                f64::from(i32::try_from(i).unwrap_or(0)) * 9.0,
                20.0,
                20.0,
                10.0,
            )
        })
        .collect();
    let expected = brute_force_broadphase(&z_overlap, ALLOWED);
    let got: BTreeSet<(usize, usize)> = broadphase(&z_overlap, ALLOWED).into_iter().collect();
    assert_eq!(got, expected);
    assert_eq!(got.len(), 63);
}

#[test]
fn bvh_broadphase_scales_on_two_thousand_stacked_bodies() {
    let n = 2_048;
    let bodies: Vec<Body> = (0..n)
        .map(|i| {
            let z = f64::from(i32::try_from(i).unwrap_or(0)) * 12.0;
            box_body(i, 0.0, 0.0, z, 20.0, 20.0, 10.0)
        })
        .collect();
    let start = Instant::now();
    let pairs = broadphase(&bodies, ALLOWED);
    let elapsed = start.elapsed();
    assert!(pairs.is_empty());
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "2048 Z-stacked bodies took too long: {elapsed:?}"
    );

    let y_bodies: Vec<Body> = (0..n)
        .map(|i| {
            let y = f64::from(i32::try_from(i).unwrap_or(0)) * 9.5;
            box_body(i, 0.0, y, 0.0, 20.0, 10.0, 20.0)
        })
        .collect();
    let start_y = Instant::now();
    let y_pairs = broadphase(&y_bodies, ALLOWED);
    let elapsed_y = start_y.elapsed();
    assert_eq!(y_pairs.len(), n - 1);
    assert!(
        elapsed_y.as_secs_f64() < 2.0,
        "2048 Y-stacked overlapping bodies took too long: {elapsed_y:?}"
    );
}

#[test]
fn bvh_pairs_matches_brute_force_for_touch_gap_and_leaf_bvh() {
    let mut seed = 0xCAFE_1234_u64;
    let boxes: Vec<Box3> = (0..120)
        .map(|_| {
            let x = unit(&mut seed) * 100.0;
            let y = unit(&mut seed) * 100.0;
            let z = unit(&mut seed) * 100.0;
            Box3 {
                low: V3::new(x, y, z),
                high: V3::new(
                    x + 5.0 + unit(&mut seed) * 15.0,
                    y + 5.0 + unit(&mut seed) * 15.0,
                    z + 5.0 + unit(&mut seed) * 15.0,
                ),
            }
        })
        .collect();
    let bvh = build_bvh(&boxes);
    let mut got = BTreeSet::new();
    bvh_pairs(
        &bvh,
        &boxes,
        |a, b| a.meets(b, 0.2),
        |i, j| {
            let pair = if i < j { (i, j) } else { (j, i) };
            got.insert(pair);
        },
    );
    let mut expected = BTreeSet::new();
    for (i, a) in boxes.iter().enumerate() {
        for (j, b) in boxes.iter().enumerate().skip(i + 1) {
            if a.meets(b, 0.2) {
                expected.insert((i, j));
            }
        }
    }
    assert_eq!(got, expected);

    let make_multi = |idx: usize, ox: f64| -> Body {
        let leaves = (0..24)
            .map(|k| {
                let fy = f64::from(k) * 5.0;
                Leaf::new(
                    format!("m{idx}.l{k}"),
                    Shape::Extrude {
                        outline: Outline::polygon(&[
                            (0.0, 0.0),
                            (2.0, 0.0),
                            (2.0, 2.0),
                            (0.0, 2.0),
                        ]),
                        length: 2.0,
                    },
                    Pose::shift(V3::new(ox, fy, 0.0)),
                )
            })
            .collect();
        Body {
            path: format!("m{idx}"),
            leaves,
        }
    };
    let a = make_multi(0, 0.0);
    let b = make_multi(1, 1.0);
    let c = make_multi(2, 10.0);
    let sa: Vec<Box3> = a.leaves.iter().map(|l| l.bounds).collect();
    let sb: Vec<Box3> = b.leaves.iter().map(|l| l.bounds).collect();
    let sc: Vec<Box3> = c.leaves.iter().map(|l| l.bounds).collect();
    let ba = build_bvh(&sa);
    let bb = build_bvh(&sb);
    let bc = build_bvh(&sc);
    assert!(slice_overlap(&sa, Some(&ba), &sb, Some(&bb)));
    assert!(!slice_overlap(&sa, Some(&ba), &sc, Some(&bc)));
    assert_eq!(broadphase(&[a, b, c], ALLOWED), vec![(0, 1)]);
}

#[test]
fn sweep_and_prune_broadphase_is_sound_against_quadratic_overlap() {
    let mut seed = 0xBEEF_5A9E_u64;
    for _case in 0..32 {
        let n = 4 + usize::try_from(next_u32(&mut seed) % 24).unwrap_or(0);
        let bodies: Vec<Body> = (0..n).map(|i| random_box(&mut seed, i)).collect();
        let got: BTreeSet<(usize, usize)> = broadphase(&bodies, ALLOWED).into_iter().collect();
        let expected = brute_force_broadphase(&bodies, ALLOWED);
        assert_eq!(got, expected);
        for (i, a) in bodies.iter().enumerate() {
            for (j, b) in bodies.iter().enumerate().skip(i + 1) {
                if overlap(a, b, ALLOWED).is_some() {
                    assert!(
                        got.contains(&(i, j)),
                        "broadphase missed overlapping pair ({i}, {j})"
                    );
                }
            }
        }
    }
}

#[test]
fn broadphase_keeps_abutting_solid_leaves_straddled_by_thin_overlap() {
    let a = Body {
        path: "a".to_owned(),
        leaves: vec![
            Leaf::new(
                "a.l1",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (-10.0, 0.0),
                        (0.0, 0.0),
                        (0.0, 10.0),
                        (-10.0, 10.0),
                    ]),
                    length: 10.0,
                },
                Pose::default(),
            ),
            Leaf::new(
                "a.l2",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (0.0, 0.0),
                        (10.0, 0.0),
                        (10.0, 10.0),
                        (0.0, 10.0),
                    ]),
                    length: 10.0,
                },
                Pose::default(),
            ),
        ],
    };
    let b = Body {
        path: "b".to_owned(),
        leaves: vec![Leaf::new(
            "b.s",
            Shape::Extrude {
                outline: Outline::polygon(&[
                    (-0.04, 0.0),
                    (0.04, 0.0),
                    (0.04, 10.0),
                    (-0.04, 10.0),
                ]),
                length: 10.0,
            },
            Pose::default(),
        )],
    };
    assert!(overlap(&a, &b, ALLOWED).is_some());
    assert_eq!(broadphase(&[a, b], ALLOWED), vec![(0, 1)]);
}

#[test]
fn single_element_overlap_suppresses_only_named_clash() {
    let text = "\
arc 0.1.0
part cube {
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}
part tri {
  base = block { length = 100 mm, width = 60 mm, height = 10 mm }
  a = cube {}
  b = cube {}
  c = cube {}
  join b on base.top
  join c on base.top { at = 30 mm }
  join a on base.top { at = 15 mm, overlap = [b] }
}
";
    let lib = arc_design::Library::load("test", &|_| Some(text.to_owned())).expect("load");
    let (design, bodies) = arc_design::design(&lib, None).expect("design");
    let seen = super::look(&design, &bodies);
    let hits: Vec<(&str, &str)> = seen
        .clashes
        .iter()
        .map(|c| (c.a.as_str(), c.b.as_str()))
        .collect();
    assert!(
        !hits.contains(&("tri.a", "tri.b")) && !hits.contains(&("tri.b", "tri.a")),
        "expected a/b clash suppressed, got {hits:?}"
    );
    assert!(
        hits.contains(&("tri.a", "tri.c")) || hits.contains(&("tri.c", "tri.a")),
        "expected a/c clash still reported, got {hits:?}"
    );
}
