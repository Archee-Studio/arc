use std::f64::consts::TAU;

use arc_design::{Design, Node};
use arc_solid::{Body, Leaf, Outline, Pose, Shape};

use super::ClashCache;
use super::PairExec;
use super::pose_clashes;
use super::pose_clashes_cached;

fn rod_at(path: &str, leaf_path: &str, x: f64, r: f64) -> Body {
    let outline = Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, r), (0.0, r)]);
    let shape = Shape::Turn {
        outline,
        sweep: TAU,
    };
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            leaf_path,
            shape,
            Pose::shift(arc_solid::V3::new(x, 0.0, 0.0)),
        )],
    }
}

fn rod(path: &str, leaf_path: &str) -> Body {
    rod_at(path, leaf_path, 0.0, 5.0)
}

fn design(overlaps: Vec<(String, String)>, meets: Vec<Vec<String>>) -> Design {
    Design {
        arc: String::new(),
        file: String::new(),
        root: Node::told("part", "top".to_owned(), Vec::new()),
        checks: Vec::new(),
        overlaps,
        origins: Vec::new(),
        bases: Vec::new(),
        meets,
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    }
}

#[test]
fn pose_clashes_honors_overlaps_and_meets() {
    let bodies = [
        rod("top.spacer", "top.spacer.body"),
        rod("top.rod", "top.rod.body"),
    ];
    assert_eq!(
        pose_clashes(&design(Vec::new(), Vec::new()), &bodies).len(),
        1
    );
    let pair = vec![("top.spacer".to_owned(), "top.rod".to_owned())];
    assert!(pose_clashes(&design(pair, Vec::new()), &bodies).is_empty());
    let list = vec![vec!["top.spacer".to_owned(), "top.rod".to_owned()]];
    assert!(pose_clashes(&design(Vec::new(), list), &bodies).is_empty());
}

#[test]
fn clash_cache_matches_cold_across_repeated_and_moved_poses() {
    let d = design(Vec::new(), Vec::new());
    let cache = ClashCache::default();
    let poses = [0.0, 12.0, 0.0, 5.0, 12.0, 0.0, 9.9];
    for shift in poses {
        let bodies = [
            rod_at("top.a", "top.a.body", 0.0, 5.0),
            rod_at("top.b", "top.b.body", shift, 5.0),
            rod_at("top.c", "top.c.body", 30.0, 5.0),
        ];
        let cold = pose_clashes(&d, &bodies);
        let warm = pose_clashes_cached(&d, &bodies, Some(&cache), PairExec::Serial);
        let par = pose_clashes_cached(&d, &bodies, Some(&cache), PairExec::Parallel);
        assert_eq!(cold.len(), warm.len());
        assert_eq!(cold.len(), par.len());
        for (c, w) in cold.iter().zip(&warm) {
            assert_eq!((&c.a, &c.b, c.at), (&w.a, &w.b, w.at));
        }
        for (c, p) in cold.iter().zip(&par) {
            assert_eq!((&c.a, &c.b, c.at), (&p.a, &p.b, p.at));
        }
    }
}

#[test]
fn body_digest_distinguishes_leaf_path_and_fill() {
    let base = rod("top.a", "top.a.body");
    let renamed_leaf = rod("top.a", "top.a.other");
    assert_ne!(super::body_digest(&base), super::body_digest(&renamed_leaf));

    let mut filled = base.clone();
    if let Some(leaf) = filled.leaves.first_mut() {
        leaf.fill = true;
    }
    assert_ne!(super::body_digest(&base), super::body_digest(&filled));
}
