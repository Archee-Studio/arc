use std::collections::BTreeMap;

use crate::error::SolveError;
use crate::sketch2d::eval::{Layout, eval_sys, rows_of};
use crate::sketch2d::gcs::{
    CircleId, ParametricSketch2D, PtId, SketchConstraint, solve_parametric_sketch,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstraintCluster {
    pub cluster_id: usize,
    pub point_ids: Vec<PtId>,
    pub circle_ids: Vec<CircleId>,
    pub constraint_indices: Vec<usize>,
    pub has_anchor: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClusterDecomposition {
    pub clusters: Vec<ConstraintCluster>,
    pub decoupled_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClusterSolveReport {
    pub cluster_count: usize,
    pub all_converged: bool,
    pub max_residual: f64,
    pub total_iterations: usize,
    pub per_cluster_residuals: Vec<f64>,
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(len: usize) -> Self {
        Self { parent: (0..len).collect() }
    }

    fn find(&mut self, mut x: usize) -> usize {
        let mut root = x;
        while let Some(&p) = self.parent.get(root) {
            if p == root {
                break;
            }
            root = p;
        }
        while let Some(&p) = self.parent.get(x) {
            if p == root {
                break;
            }
            if let Some(slot) = self.parent.get_mut(x) {
                *slot = root;
            }
            x = p;
        }
        root
    }

    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return;
        }
        let (keep, drop_id) = if ra < rb { (ra, rb) } else { (rb, ra) };
        if let Some(slot) = self.parent.get_mut(drop_id) {
            *slot = keep;
        }
    }
}

#[derive(Default)]
struct ClusterBuilder {
    point_ids: Vec<PtId>,
    circle_ids: Vec<CircleId>,
    constraint_indices: Vec<usize>,
    has_anchor: bool,
}

fn constraint_incidence(
    sketch: &ParametricSketch2D,
    constraint: &SketchConstraint,
) -> (Vec<PtId>, Vec<CircleId>, bool) {
    use SketchConstraint as C;
    match *constraint {
        C::FixPoint { pt, .. } => (vec![pt], Vec::new(), true),
        C::Coincident { a, b }
        | C::Horizontal { a, b }
        | C::Vertical { a, b }
        | C::Distance { a, b, .. }
        | C::HorizontalDist { a, b, .. }
        | C::VerticalDist { a, b, .. }
        | C::SymmetricX { a, b, .. }
        | C::SymmetricY { a, b, .. } => (vec![a, b], Vec::new(), false),
        C::PointOnLine { pt, line_a, line_b }
        | C::Midpoint { mid: pt, a: line_a, b: line_b } => (vec![pt, line_a, line_b], Vec::new(), false),
        C::Parallel { a0, a1, b0, b1 }
        | C::Perpendicular { a0, a1, b0, b1 }
        | C::EqualLength { a0, a1, b0, b1 } => (vec![a0, a1, b0, b1], Vec::new(), false),
        C::Concentric { c1, c2 } => {
            let pts = [c1, c2]
                .into_iter()
                .filter_map(|c| sketch.circles.get(c.0).map(|cir| cir.center))
                .collect();
            (pts, vec![c1, c2], false)
        }
        C::CircleRadius { c, .. } => {
            let pts = sketch
                .circles
                .get(c.0)
                .map(|cir| cir.center)
                .into_iter()
                .collect();
            (pts, vec![c], false)
        }
    }
}

#[must_use]
pub fn decompose_sketch_clusters(sketch: &ParametricSketch2D) -> ClusterDecomposition {
    let (num_pts, num_circles) = (sketch.points.len(), sketch.circles.len());
    let total_nodes = num_pts.saturating_add(num_circles);
    let mut uf = UnionFind::new(total_nodes);
    let mut used_pt = vec![false; num_pts];
    let mut used_circle = vec![false; num_circles];
    let mut anchor_node = vec![false; total_nodes];
    let mut constraint_rep = Vec::with_capacity(sketch.constraints.len());

    for (ci, constraint) in sketch.constraints.iter().enumerate() {
        let (pts, circles, is_anchor) = constraint_incidence(sketch, constraint);
        let mut nodes = Vec::with_capacity(pts.len().saturating_add(circles.len()));
        for pt in pts {
            if let Some(flag) = used_pt.get_mut(pt.0) {
                *flag = true;
                nodes.push(pt.0);
            }
        }
        for cid in circles {
            if let Some(flag) = used_circle.get_mut(cid.0) {
                *flag = true;
                nodes.push(num_pts.saturating_add(cid.0));
            }
        }
        let Some(&first) = nodes.first() else {
            continue;
        };
        for &node in nodes.iter().skip(1) {
            uf.union(first, node);
        }
        if is_anchor && let Some(flag) = anchor_node.get_mut(first) {
            *flag = true;
        }
        constraint_rep.push((ci, first));
    }

    let mut groups: BTreeMap<usize, ClusterBuilder> = BTreeMap::new();
    for (pi, &used) in used_pt.iter().enumerate() {
        if used {
            let entry = groups.entry(uf.find(pi)).or_default();
            entry.point_ids.push(PtId(pi));
            if anchor_node.get(pi).copied().unwrap_or(false) {
                entry.has_anchor = true;
            }
        }
    }
    for (ci, &used) in used_circle.iter().enumerate() {
        if used {
            let node = num_pts.saturating_add(ci);
            let entry = groups.entry(uf.find(node)).or_default();
            entry.circle_ids.push(CircleId(ci));
            if anchor_node.get(node).copied().unwrap_or(false) {
                entry.has_anchor = true;
            }
        }
    }
    for (constraint_idx, rep) in constraint_rep {
        groups
            .entry(uf.find(rep))
            .or_default()
            .constraint_indices
            .push(constraint_idx);
    }

    let mut raw: Vec<ClusterBuilder> = groups.into_values().collect();
    raw.sort_by_key(|b| {
        (
            !b.has_anchor,
            b.constraint_indices.first().copied().unwrap_or(usize::MAX),
            b.point_ids.first().map_or(usize::MAX, |p| p.0),
            b.circle_ids.first().map_or(usize::MAX, |c| c.0),
        )
    });

    let clusters: Vec<ConstraintCluster> = raw
        .into_iter()
        .enumerate()
        .map(|(cluster_id, b)| ConstraintCluster {
            cluster_id,
            point_ids: b.point_ids,
            circle_ids: b.circle_ids,
            constraint_indices: b.constraint_indices,
            has_anchor: b.has_anchor,
        })
        .collect();
    let decoupled_count = clusters.len().saturating_sub(1);
    ClusterDecomposition { clusters, decoupled_count }
}

fn check_pt(sketch: &ParametricSketch2D, pt: PtId) -> Result<(), SolveError> {
    if pt.0 >= sketch.points.len() {
        Err(SolveError::InvalidPointIndex { index: pt.0 })
    } else {
        Ok(())
    }
}

fn check_circle(sketch: &ParametricSketch2D, cid: CircleId) -> Result<(), SolveError> {
    let circle = sketch
        .circles
        .get(cid.0)
        .ok_or_else(|| SolveError::Codec(format!("invalid circle index {}", cid.0)))?;
    check_pt(sketch, circle.center)
}

fn check_finite(v: f64) -> Result<(), SolveError> {
    if v.is_finite() { Ok(()) } else { Err(SolveError::NonFiniteGcsInput) }
}

fn check_non_neg(v: f64) -> Result<(), SolveError> {
    check_finite(v)?;
    if v < 0.0 { Err(SolveError::NegativeDistance { dist: v }) } else { Ok(()) }
}

fn validate_constraint(sketch: &ParametricSketch2D, c: &SketchConstraint) -> Result<(), SolveError> {
    use SketchConstraint as C;
    let (pts, circles, _) = constraint_incidence(sketch, c);
    for cid in circles {
        check_circle(sketch, cid)?;
    }
    for pt in pts {
        check_pt(sketch, pt)?;
    }
    match *c {
        C::FixPoint { x, y, .. } => {
            check_finite(x)?;
            check_finite(y)
        }
        C::Distance { dist: v, .. } | C::CircleRadius { r: v, .. } => check_non_neg(v),
        C::HorizontalDist { dx: v, .. }
        | C::VerticalDist { dy: v, .. }
        | C::SymmetricX { axis_x: v, .. }
        | C::SymmetricY { axis_y: v, .. } => check_finite(v),
        C::Coincident { .. }
        | C::Horizontal { .. }
        | C::Vertical { .. }
        | C::PointOnLine { .. }
        | C::Parallel { .. }
        | C::Perpendicular { .. }
        | C::EqualLength { .. }
        | C::Midpoint { .. }
        | C::Concentric { .. } => Ok(()),
    }
}

fn map_pt(pt_map: &BTreeMap<PtId, PtId>, pt: PtId) -> Result<PtId, SolveError> {
    pt_map.get(&pt).copied().ok_or(SolveError::InvalidPointIndex { index: pt.0 })
}

fn map_circle(c_map: &BTreeMap<CircleId, CircleId>, cid: CircleId) -> Result<CircleId, SolveError> {
    c_map
        .get(&cid)
        .copied()
        .ok_or_else(|| SolveError::Codec(format!("invalid circle index {}", cid.0)))
}

fn remap_constraint(
    c: &SketchConstraint,
    pm: &BTreeMap<PtId, PtId>,
    cm: &BTreeMap<CircleId, CircleId>,
) -> Result<SketchConstraint, SolveError> {
    use SketchConstraint as C;
    let mp = |p| map_pt(pm, p);
    let mc = |id| map_circle(cm, id);
    Ok(match *c {
        C::FixPoint { pt, x, y } => C::FixPoint { pt: mp(pt)?, x, y },
        C::Coincident { a, b } => C::Coincident { a: mp(a)?, b: mp(b)? },
        C::Horizontal { a, b } => C::Horizontal { a: mp(a)?, b: mp(b)? },
        C::Vertical { a, b } => C::Vertical { a: mp(a)?, b: mp(b)? },
        C::Distance { a, b, dist } => C::Distance { a: mp(a)?, b: mp(b)?, dist },
        C::HorizontalDist { a, b, dx } => C::HorizontalDist { a: mp(a)?, b: mp(b)?, dx },
        C::VerticalDist { a, b, dy } => C::VerticalDist { a: mp(a)?, b: mp(b)?, dy },
        C::PointOnLine { pt, line_a, line_b } => {
            C::PointOnLine { pt: mp(pt)?, line_a: mp(line_a)?, line_b: mp(line_b)? }
        }
        C::Parallel { a0, a1, b0, b1 } => {
            C::Parallel { a0: mp(a0)?, a1: mp(a1)?, b0: mp(b0)?, b1: mp(b1)? }
        }
        C::Perpendicular { a0, a1, b0, b1 } => {
            C::Perpendicular { a0: mp(a0)?, a1: mp(a1)?, b0: mp(b0)?, b1: mp(b1)? }
        }
        C::EqualLength { a0, a1, b0, b1 } => {
            C::EqualLength { a0: mp(a0)?, a1: mp(a1)?, b0: mp(b0)?, b1: mp(b1)? }
        }
        C::Midpoint { mid, a, b } => C::Midpoint { mid: mp(mid)?, a: mp(a)?, b: mp(b)? },
        C::Concentric { c1, c2 } => C::Concentric { c1: mc(c1)?, c2: mc(c2)? },
        C::CircleRadius { c, r } => C::CircleRadius { c: mc(c)?, r },
        C::SymmetricX { a, b, axis_x } => C::SymmetricX { a: mp(a)?, b: mp(b)?, axis_x },
        C::SymmetricY { a, b, axis_y } => C::SymmetricY { a: mp(a)?, b: mp(b)?, axis_y },
    })
}

pub fn solve_decomposed_sketch(
    sketch: &mut ParametricSketch2D,
    max_iters: usize,
    tol: f64,
) -> Result<ClusterSolveReport, SolveError> {
    if !tol.is_finite() || tol <= 0.0 {
        return Err(SolveError::InvalidTolerance { tol });
    }
    if max_iters == 0 {
        return Err(SolveError::InvalidMaxIter);
    }
    if sketch.constraints.is_empty() {
        return Err(SolveError::EmptyGcs);
    }
    for c in &sketch.constraints {
        validate_constraint(sketch, c)?;
    }

    let decomp = decompose_sketch_clusters(sketch);
    let mut all_converged = true;
    let mut total_iterations = 0_usize;
    let mut per_cluster_residuals = Vec::with_capacity(decomp.clusters.len());

    for cluster in &decomp.clusters {
        let mut local = ParametricSketch2D::new();
        let mut pt_map: BTreeMap<PtId, PtId> = BTreeMap::new();
        for &global_pt in &cluster.point_ids {
            let pt = sketch
                .points
                .get(global_pt.0)
                .ok_or(SolveError::InvalidPointIndex { index: global_pt.0 })?;
            pt_map.insert(global_pt, local.add_point(pt.name.as_str(), pt.x, pt.y)?);
        }

        let mut c_map: BTreeMap<CircleId, CircleId> = BTreeMap::new();
        for &global_cid in &cluster.circle_ids {
            let circle = sketch
                .circles
                .get(global_cid.0)
                .ok_or_else(|| SolveError::Codec(format!("invalid circle index {}", global_cid.0)))?;
            let local_center = map_pt(&pt_map, circle.center)?;
            let local_cid = local.add_circle(
                circle.name.as_str(),
                local_center,
                circle.radius,
                circle.radius_fixed,
            )?;
            c_map.insert(global_cid, local_cid);
        }

        for &ci in &cluster.constraint_indices {
            let constraint = sketch
                .constraints
                .get(ci)
                .ok_or_else(|| SolveError::Codec(format!("invalid constraint index {ci}")))?;
            local.add_constraint(remap_constraint(constraint, &pt_map, &c_map)?)?;
        }

        let rep = solve_parametric_sketch(&mut local, max_iters, tol)?;
        all_converged &= rep.converged;
        total_iterations = total_iterations.saturating_add(rep.iterations);
        per_cluster_residuals.push(rep.max_residual);

        for (&global_pt, &local_pt) in &pt_map {
            if let (Some(src), Some(dst)) = (
                local.points.get(local_pt.0),
                sketch.points.get_mut(global_pt.0),
            ) {
                dst.x = src.x;
                dst.y = src.y;
            }
        }
        for (&global_cid, &local_cid) in &c_map {
            if let (Some(src), Some(dst)) = (
                local.circles.get(local_cid.0),
                sketch.circles.get_mut(global_cid.0),
            ) {
                dst.radius = src.radius;
            }
        }
    }

    let lay = Layout::new(sketch);
    let u = lay.pack(sketch);
    let nr = sketch.constraints.iter().map(rows_of).sum::<usize>();
    let global_res = eval_sys(&sketch.constraints, &lay, &u, nr, None)?;
    let max_residual = global_res.iter().fold(0.0_f64, |mx, &r| {
        let mag = r.abs();
        if !mag.is_finite() || mx.is_nan() {
            f64::NAN
        } else {
            mx.max(mag)
        }
    });
    all_converged &= max_residual.is_finite() && max_residual <= tol;

    Ok(ClusterSolveReport {
        cluster_count: decomp.clusters.len(),
        all_converged,
        max_residual,
        total_iterations,
        per_cluster_residuals,
    })
}
