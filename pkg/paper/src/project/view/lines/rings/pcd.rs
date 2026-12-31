use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, TAU};

use arc_kernel::solid::V3;

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::project::view::lines::Center;
use crate::project::view::lines::rings::{
    Context, END_ON, PLANE_TOL, RAD_TOL, emit_ring, in_view, turn_leaf,
};

const AXIS_TOL: f64 = 1e-3;
const PCD_TOL: f64 = 0.05;
const PCD_MIN_R: f64 = 2.0;
const MIN_RING_COUNT: usize = 3;
const RECT_GAP_RATIO: f64 = 1.03;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FeatureRole {
    Solid,
    Cut,
}

#[derive(Clone, Copy)]
enum ScopeTier {
    Exact,
    Node,
    Parent,
}

struct Feature<'a> {
    body_path: &'a str,
    role: FeatureRole,
    axis: V3,
    span: (f64, f64),
    outer_r: f64,
    center_3d: V3,
}

struct RingGroup<'a> {
    scope: &'a str,
    role: FeatureRole,
    axis: V3,
    span: (f64, f64),
    outer_r: f64,
    centers: Vec<V3>,
    indices: Vec<usize>,
}

fn base_path(path: &str) -> &str {
    path.split_once('#').map_or(path, |(head, _)| head)
}

fn parent_path(path: &str) -> &str {
    let base = base_path(path);
    base.rsplit_once('.').map_or(base, |(parent, _)| parent)
}

fn scope_for(body_path: &str, role: FeatureRole, tier: ScopeTier) -> &str {
    match tier {
        ScopeTier::Exact => match role {
            FeatureRole::Cut => body_path,
            FeatureRole::Solid => {
                if let Some((base, _)) = body_path.split_once('#') {
                    base
                } else {
                    parent_path(body_path)
                }
            }
        },
        ScopeTier::Node => parent_path(body_path),
        ScopeTier::Parent => parent_path(parent_path(body_path)),
    }
}

fn canonical_axis(axis: V3) -> V3 {
    let u = axis.unit();
    let flip = u.x < -1e-6
        || (u.x.abs() <= 1e-6 && u.y < -1e-6)
        || (u.x.abs() <= 1e-6 && u.y.abs() <= 1e-6 && u.z < 0.0);
    if flip { -u } else { u }
}

fn plane_basis(axis: V3) -> (V3, V3) {
    let u = axis.normal();
    let v = axis.cross(u).unit();
    (u, v)
}

fn spans_match(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < PLANE_TOL
        || (a.1 - b.1).abs() < PLANE_TOL
        || a.0.max(b.0) + PLANE_TOL < a.1.min(b.1)
}

fn perp_dist(a: V3, b: V3, axis: V3) -> f64 {
    let delta = a - b;
    (delta - axis * delta.dot(axis)).size()
}

fn fit_circle(points: &[P2]) -> Option<(P2, f64)> {
    if points.len() < MIN_RING_COUNT {
        return None;
    }
    let count = f64::from(u32::try_from(points.len()).ok()?);
    let (mx, my) = points
        .iter()
        .fold((0.0, 0.0), |(sx, sy), p| (sx + p.x, sy + p.y));
    let (mx, my) = (mx / count, my / count);
    let (mut sxx, mut syy, mut sxy, mut sxr, mut syr) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let u = p.x - mx;
        let v = p.y - my;
        let r2 = u.mul_add(u, v * v);
        sxx = u.mul_add(u, sxx);
        syy = v.mul_add(v, syy);
        sxy = u.mul_add(v, sxy);
        sxr = u.mul_add(r2, sxr);
        syr = v.mul_add(r2, syr);
    }
    let scale = sxx + syy;
    let det = sxx.mul_add(syy, -(sxy * sxy));
    if !scale.is_finite() || scale < 1e-9 || det.abs() < 1e-6 * scale * scale {
        return None;
    }
    let uc = 0.5 * syy.mul_add(sxr, -(sxy * syr)) / det;
    let vc = 0.5 * sxx.mul_add(syr, -(sxy * sxr)) / det;
    let center = P2::new(mx + uc, my + vc);
    let radius = points.iter().map(|p| p.to(center)).sum::<f64>() / count;
    if !radius.is_finite() || radius <= PCD_MIN_R {
        return None;
    }
    if points
        .iter()
        .any(|p| (p.to(center) - radius).abs() > PCD_TOL)
    {
        return None;
    }
    let mut angles: Vec<f64> = points
        .iter()
        .map(|p| (p.y - center.y).atan2(p.x - center.x))
        .collect();
    angles.sort_by(f64::total_cmp);
    let mut gaps = Vec::with_capacity(angles.len());
    for pair in angles.windows(2) {
        if let [a, b] = *pair {
            gaps.push(b - a);
        }
    }
    if let (Some(first), Some(last)) = (angles.first(), angles.last()) {
        gaps.push(first + TAU - last);
    }
    let min_gap = gaps.iter().copied().fold(f64::INFINITY, f64::min);
    let max_gap = gaps.iter().copied().fold(0.0_f64, f64::max);
    if TAU - max_gap <= FRAC_PI_3 {
        return None;
    }
    if points.len() == 4
        && let (Some(&g0), Some(&g1), Some(&g2), Some(&g3)) =
            (gaps.first(), gaps.get(1), gaps.get(2), gaps.get(3))
        && (g0 - g2).abs() < 0.05
        && (g1 - g3).abs() < 0.05
        && max_gap > min_gap * RECT_GAP_RATIO
    {
        return None;
    }
    Some((center, radius))
}

fn feature_visible(strokes: &[Stroke], center: P2, outer_r: f64) -> bool {
    let min_r = outer_r * 0.7;
    let max_r = (outer_r * 2.5).max(outer_r + 4.0);
    strokes.iter().any(|stroke| {
        if !matches!(stroke.ink, Ink::Outline | Ink::Thin) {
            return false;
        }
        matches!(
            stroke.path,
            Path2::Arc {
                center: arc_center,
                radius,
                sweep,
                ..
            } if arc_center.to(center) < PLANE_TOL
                && sweep.abs() > FRAC_PI_2
                && radius >= min_r
                && radius <= max_r
        )
    })
}

fn collect_features<'a>(ctx: &Context<'a>) -> Vec<Feature<'a>> {
    let mut features = Vec::new();
    for body in ctx.bodies {
        for leaf in body.leaves.iter().filter(|leaf| !leaf.fill) {
            if !in_view(ctx.held, &leaf.bounds) {
                continue;
            }
            let Some((x0, x1, outer_r)) = turn_leaf(leaf) else {
                continue;
            };
            let axis = canonical_axis(leaf.pose.x);
            if axis.dot(ctx.camera.toward).abs() <= END_ON {
                continue;
            }
            let p0 = leaf.pose.apply(V3::X * x0);
            let p1 = leaf.pose.apply(V3::X * x1);
            let (t0, t1) = (p0.dot(axis), p1.dot(axis));
            let role = if leaf.cut {
                FeatureRole::Cut
            } else {
                FeatureRole::Solid
            };
            features.push(Feature {
                body_path: body.path.as_str(),
                role,
                axis,
                span: (t0.min(t1), t0.max(t1)),
                outer_r,
                center_3d: p0,
            });
        }
    }
    features
}

fn detect_tier(
    features: &[Feature<'_>],
    used: &mut [bool],
    tier: ScopeTier,
    ctx: &Context<'_>,
    seen: &mut Vec<(P2, f64)>,
    out: &mut Vec<Center>,
) {
    let mut groups: Vec<RingGroup<'_>> = Vec::new();
    for (idx, feat) in features.iter().enumerate() {
        if used.get(idx).copied().unwrap_or(false) {
            continue;
        }
        let scope = scope_for(feat.body_path, feat.role, tier);
        let found = groups.iter_mut().find(|group| {
            group.role == feat.role
                && group.scope == scope
                && group.axis.cross(feat.axis).size() < AXIS_TOL
                && (group.outer_r - feat.outer_r).abs() < RAD_TOL
                && spans_match(group.span, feat.span)
        });
        if let Some(group) = found {
            group.indices.push(idx);
            let dup_tol = group.outer_r.max(PLANE_TOL);
            if group
                .centers
                .iter()
                .all(|known| perp_dist(*known, feat.center_3d, group.axis) > dup_tol)
            {
                group.centers.push(feat.center_3d);
            }
        } else {
            groups.push(RingGroup {
                scope,
                role: feat.role,
                axis: feat.axis,
                span: feat.span,
                outer_r: feat.outer_r,
                centers: vec![feat.center_3d],
                indices: vec![idx],
            });
        }
    }
    for group in groups {
        if group.centers.len() < MIN_RING_COUNT {
            continue;
        }
        let Some(&origin) = group.centers.first() else {
            continue;
        };
        let (u, v) = plane_basis(group.axis);
        let projected: Vec<P2> = group
            .centers
            .iter()
            .map(|p| P2::new((*p - origin).dot(u), (*p - origin).dot(v)))
            .collect();
        let Some((c2, pcd_r)) = fit_circle(&projected) else {
            continue;
        };
        let visible: Vec<V3> = match ctx.strokes {
            Some(strokes) => group
                .centers
                .into_iter()
                .filter(|p| feature_visible(strokes, ctx.camera.flat(*p), group.outer_r))
                .collect(),
            None => group.centers,
        };
        if visible.len() < MIN_RING_COUNT {
            continue;
        }
        for idx in group.indices {
            if let Some(slot) = used.get_mut(idx) {
                *slot = true;
            }
        }
        let hub = ctx.camera.flat(origin + u * c2.x + v * c2.y);
        if ctx.arcs {
            for p in visible {
                let at = ctx.camera.flat(p);
                let prev = out.iter_mut().find(|existing| {
                    matches!(
                        existing,
                        Center::Bolt(ep, ehub, _) if ep.to(at) < PLANE_TOL && ehub.to(hub) < PLANE_TOL
                    )
                });
                match prev {
                    Some(Center::Bolt(_, _, er)) => *er = er.max(group.outer_r),
                    _ => out.push(Center::Bolt(at, hub, group.outer_r)),
                }
            }
        } else {
            emit_ring(ctx, seen, hub, pcd_r, &visible, out);
            for p in visible {
                let at = ctx.camera.flat(p);
                let prev = out.iter_mut().find(|existing| {
                    matches!(
                        existing,
                        Center::Radial(ep, ehub, _) if ep.to(at) < PLANE_TOL && ehub.to(hub) < PLANE_TOL
                    )
                });
                match prev {
                    Some(Center::Radial(_, _, er)) => *er = er.max(group.outer_r),
                    _ => out.push(Center::Radial(at, hub, group.outer_r)),
                }
            }
        }
    }
}

pub(crate) fn detect(ctx: &Context<'_>, seen: &mut Vec<(P2, f64)>, out: &mut Vec<Center>) {
    let features = collect_features(ctx);
    let mut used = vec![false; features.len()];
    for tier in [ScopeTier::Exact, ScopeTier::Node, ScopeTier::Parent] {
        detect_tier(&features, &mut used, tier, ctx, seen, out);
    }
}
