use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::body::{Body, Leaf};
use crate::outline::{Edge, Outline};
use crate::shape::Shape;
use crate::vector::{Box3, Pose, V3};

const EPS: f64 = 1e-9;
const SWEEP_TOL: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManifoldIssue {
    EmptyBody,
    NoSolidLeaf,
    NonFiniteCoord,
    InvalidPose,
    InvalidBounds,
    OpenOutline,
    DegenerateEdge,
    InvalidSweep,
    NegativeTurnRadius,
    NonPositiveVolume,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManifoldReport {
    pub passed: bool,
    pub leaf_count: usize,
    pub solid_leaf_count: usize,
    pub cut_leaf_count: usize,
    pub non_finite_count: usize,
    pub watertight: bool,
    pub solid_volume: f64,
    pub cut_volume: f64,
    pub bounds: Option<Box3>,
    pub issues: Vec<ManifoldIssue>,
}

fn push_unique(issues: &mut Vec<ManifoldIssue>, issue: ManifoldIssue) {
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

fn vec_finite(v: V3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn box_finite(b: Box3) -> bool {
    vec_finite(b.low) && vec_finite(b.high)
}

fn box_positive(b: Box3) -> bool {
    let size = b.size();
    size.x > EPS && size.y > EPS && size.z > EPS
}

fn pose_valid(pose: &Pose) -> (bool, bool) {
    let finite =
        vec_finite(pose.at) && vec_finite(pose.x) && vec_finite(pose.y) && vec_finite(pose.z);
    if !finite {
        return (false, false);
    }
    let det = pose.x.dot(pose.y.cross(pose.z));
    let non_degenerate = det.is_finite()
        && det.abs() > EPS
        && pose.x.size() > EPS
        && pose.y.size() > EPS
        && pose.z.size() > EPS;
    (true, non_degenerate)
}

fn edge_arc_area(edge: &Edge) -> f64 {
    let Some(round) = edge.round() else {
        return 0.0;
    };
    let theta = round.sweep;
    if !round.radius.is_finite() || !theta.is_finite() {
        return f64::NAN;
    }
    0.5 * round.radius * round.radius * (theta - theta.sin())
}

fn edge_turn_volume_term(edge: &Edge) -> f64 {
    let (x0, r0) = edge.a;
    let (x1, r1) = edge.b;
    let chord_term = (r0 + r1) * x0.mul_add(r1, -(x1 * r0)) / 6.0;
    let Some(round) = edge.round() else {
        return chord_term;
    };
    let theta = round.sweep;
    let seg_area = 0.5 * round.radius * round.radius * (theta - theta.sin());
    let mid_angle = (0.5 * theta).mul_add(1.0, round.from);
    let abs_theta = theta.abs();
    let dist = if abs_theta < 1e-2 {
        round.radius * (1.0 - 0.075 * abs_theta * abs_theta)
    } else {
        let half = 0.5 * abs_theta;
        let denom = 3.0 * (abs_theta - abs_theta.sin());
        if denom > EPS {
            4.0 * round.radius * half.sin().powi(3) / denom
        } else {
            round.radius
        }
    };
    let centroid_r = dist.mul_add(mid_angle.sin(), round.center.1);
    chord_term + seg_area * centroid_r
}

#[derive(Clone, Copy)]
enum OutlineMode {
    Extrude,
    Turn,
}

fn check_outline(
    outline: &Outline,
    mode: OutlineMode,
    non_finite_count: &mut usize,
    issues: &mut Vec<ManifoldIssue>,
) -> (bool, f64, f64) {
    let has_bulge = outline.vertices.iter().any(|v| v.bulge.abs() > EPS);
    let closed_count = outline.vertices.len() >= 3 || (outline.vertices.len() >= 2 && has_bulge);
    if !closed_count {
        push_unique(issues, ManifoldIssue::OpenOutline);
    }

    for v in &outline.vertices {
        if !v.x.is_finite() || !v.y.is_finite() || !v.bulge.is_finite() {
            *non_finite_count += 1;
            push_unique(issues, ManifoldIssue::NonFiniteCoord);
            return (false, 0.0, 0.0);
        }
    }

    let mut signed_area = 0.0;
    let mut turn_integral = 0.0;
    let mut watertight = closed_count;

    for edge in outline.edges() {
        let chord_len = (edge.b.0 - edge.a.0).hypot(edge.b.1 - edge.a.1);
        if !chord_len.is_finite() {
            *non_finite_count += 1;
            push_unique(issues, ManifoldIssue::NonFiniteCoord);
            return (false, 0.0, 0.0);
        }
        if chord_len <= EPS {
            watertight = false;
            push_unique(issues, ManifoldIssue::DegenerateEdge);
        }
        signed_area += 0.5 * edge.a.0.mul_add(edge.b.1, -(edge.b.0 * edge.a.1));
        let arc_area = edge_arc_area(&edge);
        if !arc_area.is_finite() {
            *non_finite_count += 1;
            push_unique(issues, ManifoldIssue::NonFiniteCoord);
            return (false, 0.0, 0.0);
        }
        signed_area += arc_area;

        if matches!(mode, OutlineMode::Turn) {
            let neg_end = edge.a.1 < -EPS || edge.b.1 < -EPS;
            let neg_arc = !neg_end
                && edge.bulge.abs() > EPS
                && edge
                    .facing((0.0, 1.0))
                    .into_iter()
                    .any(|s| s > 0.0 && s < 1.0 && edge.at(s).1 < -EPS);
            if neg_end || neg_arc {
                watertight = false;
                push_unique(issues, ManifoldIssue::NegativeTurnRadius);
            }
            let term = edge_turn_volume_term(&edge);
            if !term.is_finite() {
                *non_finite_count += 1;
                push_unique(issues, ManifoldIssue::NonFiniteCoord);
                return (false, 0.0, 0.0);
            }
            turn_integral += term;
        }
    }

    (watertight, signed_area.abs(), turn_integral.abs())
}

fn check_leaf(
    leaf: &Leaf,
    non_finite_count: &mut usize,
    issues: &mut Vec<ManifoldIssue>,
) -> (bool, f64) {
    let (pose_fin, pose_ok) = pose_valid(&leaf.pose);
    let (back_fin, back_ok) = pose_valid(&leaf.back);
    if !pose_fin || !back_fin {
        *non_finite_count += 1;
        push_unique(issues, ManifoldIssue::NonFiniteCoord);
    }
    if !pose_ok || !back_ok {
        push_unique(issues, ManifoldIssue::InvalidPose);
    }

    let mut watertight = pose_fin && pose_ok && back_fin && back_ok;
    if !box_finite(leaf.bounds) {
        *non_finite_count += 1;
        watertight = false;
        push_unique(issues, ManifoldIssue::NonFiniteCoord);
    } else if !box_positive(leaf.bounds) {
        watertight = false;
        push_unique(issues, ManifoldIssue::InvalidBounds);
    }

    let volume = match &leaf.shape {
        Shape::Extrude { outline, length } => {
            if !length.is_finite() {
                *non_finite_count += 1;
                watertight = false;
                push_unique(issues, ManifoldIssue::NonFiniteCoord);
                0.0
            } else if *length <= EPS {
                watertight = false;
                push_unique(issues, ManifoldIssue::NonPositiveVolume);
                0.0
            } else {
                let (ok, area, _) =
                    check_outline(outline, OutlineMode::Extrude, non_finite_count, issues);
                watertight &= ok;
                area * *length
            }
        }
        Shape::Turn { outline, sweep } => {
            if !sweep.is_finite() {
                *non_finite_count += 1;
                watertight = false;
                push_unique(issues, ManifoldIssue::NonFiniteCoord);
                0.0
            } else if *sweep <= EPS || *sweep > TAU + SWEEP_TOL {
                watertight = false;
                push_unique(issues, ManifoldIssue::InvalidSweep);
                0.0
            } else {
                let (ok, area, turn_integral) =
                    check_outline(outline, OutlineMode::Turn, non_finite_count, issues);
                watertight &= ok;
                if area <= EPS {
                    watertight = false;
                    push_unique(issues, ManifoldIssue::NonPositiveVolume);
                    0.0
                } else {
                    turn_integral * *sweep
                }
            }
        }
    };

    if !volume.is_finite() {
        *non_finite_count += 1;
        watertight = false;
        push_unique(issues, ManifoldIssue::NonFiniteCoord);
    } else if volume <= EPS {
        watertight = false;
        push_unique(issues, ManifoldIssue::NonPositiveVolume);
    }

    for trim in &leaf.trims {
        let (trim_ok, _) = check_leaf(trim, non_finite_count, issues);
        watertight &= trim_ok;
    }

    (watertight, if volume.is_finite() { volume } else { 0.0 })
}

#[must_use]
pub fn prove_manifold(body: &Body) -> ManifoldReport {
    let mut issues = Vec::new();
    let mut non_finite_count = 0_usize;
    let mut solid_leaf_count = 0_usize;
    let mut cut_leaf_count = 0_usize;
    let mut solid_volume = 0.0;
    let mut cut_volume = 0.0;
    let mut watertight = true;

    if body.leaves.is_empty() {
        push_unique(&mut issues, ManifoldIssue::EmptyBody);
        return ManifoldReport {
            passed: false,
            leaf_count: 0,
            solid_leaf_count: 0,
            cut_leaf_count: 0,
            non_finite_count: 0,
            watertight: false,
            solid_volume: 0.0,
            cut_volume: 0.0,
            bounds: None,
            issues,
        };
    }

    for leaf in &body.leaves {
        let (leaf_ok, vol) = check_leaf(leaf, &mut non_finite_count, &mut issues);
        watertight &= leaf_ok;
        if leaf.cut {
            cut_leaf_count += 1;
            cut_volume += vol;
        } else {
            solid_leaf_count += 1;
            solid_volume += vol;
        }
    }

    if solid_leaf_count == 0 {
        watertight = false;
        push_unique(&mut issues, ManifoldIssue::NoSolidLeaf);
    }

    let bounds = body.bounds();
    match bounds {
        None => {
            watertight = false;
            push_unique(&mut issues, ManifoldIssue::InvalidBounds);
        }
        Some(b) => {
            if !box_finite(b) {
                non_finite_count += 1;
                watertight = false;
                push_unique(&mut issues, ManifoldIssue::NonFiniteCoord);
            } else if !box_positive(b) {
                watertight = false;
                push_unique(&mut issues, ManifoldIssue::InvalidBounds);
            }
        }
    }

    if solid_volume <= EPS {
        watertight = false;
        push_unique(&mut issues, ManifoldIssue::NonPositiveVolume);
    }

    ManifoldReport {
        passed: issues.is_empty(),
        leaf_count: body.leaves.len(),
        solid_leaf_count,
        cut_leaf_count,
        non_finite_count,
        watertight,
        solid_volume,
        cut_volume,
        bounds,
        issues,
    }
}
