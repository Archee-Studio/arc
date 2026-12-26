mod group;
mod solve;
mod thin;
mod touch;

use std::collections::HashMap;

use arc_design::Node;
use arc_solid::Body;

use super::super::View;
use super::{Tone, fine_factor, is_soft_material};
use crate::flat::{Box2, P2, Path2, bows};
use crate::norm::{HATCH, SOFT_SOLID, SOLID};
use crate::section::Loop;

#[cfg(test)]
pub(super) use solve::TONE_COUNT;
pub(in crate::sheet) use solve::palette;
pub(super) use thin::{HatchKind, ThinRule, group_gaps, split_thin};

pub(super) fn loop_metrics(points: &Loop) -> (f64, f64) {
    let ends = points.iter().zip(points.iter().cycle().skip(1));
    ends.fold((0.0, 0.0), |(area, around), ((a, bulge), (b, _))| {
        let flat = a.x.mul_add(b.y, -(a.y * b.x)) / 2.0;
        let chord = a.to(*b);
        let turn = 4.0 * bulge.atan();
        let denom = (turn / 2.0).sin().abs();
        if turn.abs() < 1e-9 || !denom.is_finite() || denom < 1e-9 {
            return (area + flat, around + chord);
        }
        let r = chord / (2.0 * denom);
        let bow = r * r * (turn - turn.sin()) / 2.0;
        (area + flat + bow, r.mul_add(turn.abs(), around))
    })
}

fn sample(points: &Loop) -> Vec<P2> {
    let mut ring = points.clone();
    if let Some(first) = points.first().copied() {
        ring.push(first);
    }
    let mut out = Vec::new();
    for bow in bows(&ring) {
        let count: u32 = match bow {
            Path2::Line(..) => 1,
            _ => 24,
        };
        out.extend((0..count).map(|index| bow.at(f64::from(index) / f64::from(count))));
    }
    out
}

fn inside_poly(p: P2, poly: &[P2]) -> bool {
    let mut hit = false;
    for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x) {
            hit = !hit;
        }
    }
    hit
}

fn overlaps(a: Box2, b: Box2, eps: f64) -> bool {
    a.low.x <= b.high.x + eps
        && b.low.x <= a.high.x + eps
        && a.low.y <= b.high.y + eps
        && b.low.y <= a.high.y + eps
}

fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b.x - a.x).mul_add(c.y - a.y, -((b.y - a.y) * (c.x - a.x)))
}

fn point_seg_sq(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len_sq = dx.mul_add(dx, dy * dy);
    if len_sq <= 1e-18 {
        return (p.x - a.x).mul_add(p.x - a.x, (p.y - a.y) * (p.y - a.y));
    }
    let t = ((p.x - a.x).mul_add(dx, (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    let (qx, qy) = (t.mul_add(dx, a.x), t.mul_add(dy, a.y));
    (p.x - qx).mul_add(p.x - qx, (p.y - qy) * (p.y - qy))
}

fn seg_dist_sq(a: P2, b: P2, c: P2, d: P2) -> f64 {
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    if (o1 > 0.0) != (o2 > 0.0) && (o3 > 0.0) != (o4 > 0.0) {
        return 0.0;
    }
    point_seg_sq(a, c, d)
        .min(point_seg_sq(b, c, d))
        .min(point_seg_sq(c, a, b))
        .min(point_seg_sq(d, a, b))
}

struct LoopInfo {
    poly: Vec<P2>,
    box2: Option<Box2>,
    area: f64,
    perim: f64,
    depth: usize,
    parent: Option<usize>,
}

fn on_poly_edge(p: P2, poly: &[P2]) -> bool {
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .any(|(a, b)| point_seg_sq(p, *a, *b) <= 1e-12)
}

fn interior_probe(inner: &[P2], outer: &[P2]) -> Option<P2> {
    if inner.is_empty() {
        return None;
    }
    if let Some(vertex) = inner.iter().copied().find(|p| !on_poly_edge(*p, outer)) {
        return Some(vertex);
    }
    if let Some(mid) = inner
        .iter()
        .zip(inner.iter().cycle().skip(1))
        .map(|(a, b)| P2::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y)))
        .find(|p| !on_poly_edge(*p, outer))
    {
        return Some(mid);
    }
    let count = f64::from(u32::try_from(inner.len()).ok()?);
    let (sx, sy) = inner
        .iter()
        .fold((0.0, 0.0), |(sx, sy), p| (sx + p.x, sy + p.y));
    Some(P2::new(sx / count, sy / count))
}

fn holds_loop(outer: &LoopInfo, inner: &LoopInfo) -> bool {
    let (Some(inner_box), Some(outer_box)) = (inner.box2, outer.box2) else {
        return false;
    };
    if outer.area <= inner.area + 1e-9 || !overlaps(inner_box, outer_box, 1e-6) {
        return false;
    }
    let Some(probe) = interior_probe(&inner.poly, &outer.poly) else {
        return false;
    };
    inside_poly(probe, &outer.poly)
}

fn inspect_refs<'a>(loops: impl IntoIterator<Item = &'a Loop>) -> Vec<LoopInfo> {
    let mut infos: Vec<LoopInfo> = loops
        .into_iter()
        .map(|points| {
            let poly = sample(points);
            let box2 = Box2::around(poly.iter().copied());
            let (signed, perim) = loop_metrics(points);
            LoopInfo {
                poly,
                box2,
                area: signed.abs(),
                perim,
                depth: 0,
                parent: None,
            }
        })
        .collect();
    let containers: Vec<Vec<usize>> = infos
        .iter()
        .enumerate()
        .map(|(inner, inner_info)| {
            infos
                .iter()
                .enumerate()
                .filter(|(outer, outer_info)| *outer != inner && holds_loop(outer_info, inner_info))
                .map(|(outer, _)| outer)
                .collect()
        })
        .collect();
    let depths: Vec<usize> = containers.iter().map(Vec::len).collect();
    let areas: Vec<f64> = infos.iter().map(|info| info.area).collect();
    for ((info, depth), held) in infos.iter_mut().zip(&depths).zip(&containers) {
        info.depth = *depth;
        if !depth.is_multiple_of(2) {
            info.parent = held
                .iter()
                .copied()
                .filter(|outer| depths.get(*outer).is_some_and(|d| d + 1 == *depth))
                .min_by(|a, b| {
                    let aa = areas.get(*a).copied().unwrap_or(f64::MAX);
                    let ab = areas.get(*b).copied().unwrap_or(f64::MAX);
                    aa.total_cmp(&ab)
                });
        }
    }
    infos
}

fn inspect(loops: &[Loop]) -> Vec<LoopInfo> {
    inspect_refs(loops.iter())
}

fn net_area(infos: &[LoopInfo]) -> f64 {
    infos
        .iter()
        .fold(0.0, |sum, info| {
            if info.depth.is_multiple_of(2) {
                sum + info.area
            } else {
                sum - info.area
            }
        })
        .max(0.0)
}

fn island_indices(infos: &[LoopInfo]) -> Vec<Vec<usize>> {
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); infos.len()];
    for (child, info) in infos.iter().enumerate() {
        if let Some(parent) = info.parent
            && parent != child
            && let Some(bucket) = children.get_mut(parent)
        {
            bucket.push(child);
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (outer, info) in infos.iter().enumerate() {
        if !info.depth.is_multiple_of(2) && info.parent.is_some() {
            continue;
        }
        let mut group = vec![outer];
        if let Some(kids) = children.get_mut(outer) {
            group.append(kids);
        }
        groups.push(group);
    }
    groups
}

struct Region {
    body: usize,
    area: f64,
    box2: Option<Box2>,
    loops: Vec<LoopInfo>,
}

fn point_in_region(p: P2, region: &Region) -> bool {
    let mut hit = false;
    for loop_info in &region.loops {
        if inside_poly(p, &loop_info.poly) {
            hit = !hit;
        }
    }
    hit
}

fn region_contains(outer: &Region, inner: &Region) -> bool {
    let Some(outer_box) = outer.box2 else {
        return false;
    };
    inner.loops.iter().any(|li| {
        li.depth.is_multiple_of(2)
            && li.box2.is_some_and(|bb| overlaps(outer_box, bb, 0.0))
            && li
                .poly
                .first()
                .copied()
                .is_some_and(|pt| point_in_region(pt, outer))
    })
}

fn regions_touch(a: &Region, b: &Region, eps: f64) -> bool {
    let (Some(box_a), Some(box_b)) = (a.box2, b.box2) else {
        return false;
    };
    if !overlaps(box_a, box_b, eps) {
        return false;
    }
    let edge_hit = a.loops.iter().any(|la| {
        let Some(ba) = la.box2.filter(|&ba| overlaps(ba, box_b, eps)) else {
            return false;
        };
        b.loops.iter().any(|lb| {
            lb.box2.is_some_and(|bb| {
                overlaps(ba, bb, eps) && touch::poly_touches_boxed(&la.poly, ba, &lb.poly, bb, eps)
            })
        })
    });
    edge_hit || region_contains(a, b) || region_contains(b, a)
}

fn build_regions(entries: &[(usize, Vec<Loop>)]) -> Vec<Region> {
    let mut index_by_body: HashMap<usize, usize> = HashMap::new();
    let mut buckets: Vec<(usize, Vec<&Loop>)> = Vec::new();
    for (body, loops) in entries {
        let slot = *index_by_body.entry(*body).or_insert_with(|| {
            let idx = buckets.len();
            buckets.push((*body, Vec::new()));
            idx
        });
        if let Some((_, list)) = buckets.get_mut(slot) {
            list.extend(loops.iter());
        }
    }
    buckets.sort_unstable_by_key(|(body, _)| *body);
    buckets
        .into_iter()
        .map(|(body, raw)| {
            let loops = inspect_refs(raw);
            let area = net_area(&loops);
            let box2 = loops
                .iter()
                .filter_map(|info| info.box2)
                .reduce(Box2::joined);
            Region {
                body,
                area,
                box2,
                loops,
            }
        })
        .collect()
}

fn adjacency(regions: &[Region], eps: f64) -> Vec<Vec<usize>> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); regions.len()];
    let mut indexed: Vec<(usize, Box2)> = regions
        .iter()
        .enumerate()
        .filter_map(|(i, region)| region.box2.map(|box2| (i, box2)))
        .collect();
    indexed.sort_by(|a, b| a.1.low.x.total_cmp(&b.1.low.x).then_with(|| a.0.cmp(&b.0)));
    for (pos, &(i, ba)) in indexed.iter().enumerate() {
        let max_x = ba.high.x + eps;
        let max_y = ba.high.y + eps;
        let Some(ri) = regions.get(i) else {
            continue;
        };
        for &(j, bb) in indexed.iter().skip(pos + 1) {
            if bb.low.x > max_x {
                break;
            }
            if bb.low.y > max_y || ba.low.y > bb.high.y + eps {
                continue;
            }
            let Some(rj) = regions.get(j) else {
                continue;
            };
            if regions_touch(ri, rj, eps) {
                if let Some(row) = adj.get_mut(i) {
                    row.push(j);
                }
                if let Some(row) = adj.get_mut(j) {
                    row.push(i);
                }
            }
        }
    }
    adj
}

#[derive(Clone, Copy, Debug)]
struct BodyStyle {
    fine: f64,
    cross: bool,
}

fn bridge_solid(raw_adj: &[Vec<usize>], solid_flags: &[bool]) -> Vec<Vec<usize>> {
    let n = raw_adj.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        if solid_flags.get(i).copied().unwrap_or(false) {
            continue;
        }
        let mut visited = vec![false; n];
        if let Some(slot) = visited.get_mut(i) {
            *slot = true;
        }
        let mut stack = vec![i];
        while let Some(cur) = stack.pop() {
            for &nb in raw_adj.get(cur).into_iter().flatten() {
                let Some(seen) = visited.get_mut(nb) else {
                    continue;
                };
                if *seen {
                    continue;
                }
                *seen = true;
                if solid_flags.get(nb).copied().unwrap_or(false) {
                    stack.push(nb);
                } else if let Some(row) = adj.get_mut(i) {
                    row.push(nb);
                }
            }
        }
    }
    adj
}

fn color_cut_styled(
    entries: &[(usize, Vec<Loop>)],
    rings: &[Option<usize>],
    styles: &HashMap<usize, BodyStyle>,
    scale: f64,
) -> Vec<(usize, usize)> {
    let regions = build_regions(entries);
    let solid_flags: Vec<bool> = regions
        .iter()
        .map(|region| {
            let kind = if styles.get(&region.body).is_some_and(|s| s.cross) {
                HatchKind::Soft
            } else {
                HatchKind::Metal
            };
            thin::is_solid_region(&region.loops, kind, scale, SOLID, SOFT_SOLID)
        })
        .collect();
    let raw_adj = adjacency(&regions, solve::touch_eps(scale));
    let adj = bridge_solid(&raw_adj, &solid_flags);
    let bodies: Vec<usize> = regions.iter().map(|r| r.body).collect();
    let (group_of, groups, group_ring) = group::build_groups(&bodies, rings);
    let group_adj = group::group_adjacency(&adj, &group_of, &groups);
    let meta: Vec<solve::GroupMeta> = groups
        .iter()
        .enumerate()
        .map(|(gid, members)| {
            let mut pitches = Vec::new();
            let mut area = 0.0;
            let mut min_body = usize::MAX;
            let mut cross = false;
            for &idx in members {
                let Some(region) = regions.get(idx) else {
                    continue;
                };
                let style = styles.get(&region.body).copied().unwrap_or(BodyStyle {
                    fine: 1.0,
                    cross: false,
                });
                let kind = if style.cross {
                    HatchKind::Soft
                } else {
                    HatchKind::Metal
                };
                let rows = thin::resolved_pitches(
                    &region.loops,
                    style.fine,
                    kind,
                    scale,
                    HATCH.0,
                    &solve::SCALES,
                    (SOLID, SOFT_SOLID),
                );
                solve::push_pitches(&mut pitches, &rows);
                cross |= style.cross;
                area += region.area;
                min_body = min_body.min(region.body);
            }
            if pitches.is_empty() {
                pitches.push(solve::SCALES);
            }
            let is_ring = group_ring.get(gid).copied().flatten().is_some();
            solve::GroupMeta {
                pitches,
                area,
                min_body,
                is_ring,
                cross,
            }
        })
        .collect();
    let assigned = solve::solve_groups(&meta, &group_adj);
    regions
        .iter()
        .enumerate()
        .map(|(idx, region)| {
            let color = group_of
                .get(idx)
                .and_then(|gid| assigned.get(*gid))
                .copied()
                .flatten()
                .unwrap_or(0);
            (region.body, color)
        })
        .collect()
}

#[cfg(test)]
fn color_cut_scaled(
    entries: &[(usize, Vec<Loop>)],
    rings: &[Option<usize>],
    fines: &HashMap<usize, f64>,
    scale: f64,
) -> Vec<(usize, usize)> {
    let styles: HashMap<usize, BodyStyle> = fines
        .iter()
        .map(|(&body, &fine)| (body, BodyStyle { fine, cross: false }))
        .collect();
    color_cut_styled(entries, rings, &styles, scale)
}

#[cfg(test)]
pub(super) fn color_cut_grouped(
    entries: &[(usize, Vec<Loop>)],
    rings: &[Option<usize>],
) -> Vec<(usize, usize)> {
    color_cut_styled(entries, rings, &HashMap::new(), 1.0)
}

#[cfg(test)]
pub(super) fn color_cut(entries: &[(usize, Vec<Loop>)]) -> Vec<(usize, usize)> {
    color_cut_grouped(entries, &[])
}

fn effective_sheet_scale(root: &Node, bodies: &[Body], view_count: usize) -> f64 {
    if let Some(asked) = root
        .hint("cad", "scale")
        .and_then(arc_design::Value::number)
        .map(|q| q.base)
        .filter(|s| s.is_finite() && *s > 0.0)
    {
        return asked;
    }
    let bounds = bodies
        .iter()
        .filter_map(Body::bounds)
        .reduce(|a, b| a.joined(&b));
    let Some(bounds) = bounds else {
        return 1.0;
    };
    let size = bounds.size();
    let max_dim = size.x.max(size.y).max(size.z);
    if !max_dim.is_finite() || max_dim <= 1e-6 {
        return 1.0;
    }
    let (pw, ph) = crate::wrap::sheet_hint(root, "sheet")
        .and_then(arc_design::Value::text)
        .and_then(crate::sheet::plan::paper)
        .map(|(_, w, h)| (w, h))
        .unwrap_or_else(|| {
            if max_dim > 600.0 {
                (1189.0, 841.0)
            } else if max_dim > 300.0 {
                (594.0, 420.0)
            } else {
                (420.0, 297.0)
            }
        });
    let factor = if view_count > 1 { 1.5 } else { 1.0 };
    let usable_w = (pw - 25.0).max(50.0) * 0.85;
    let usable_h = (ph - 15.0).max(50.0) * 0.85;
    let need = max_dim * factor;
    let fit = (usable_w / need).min(usable_h / max_dim);
    crate::sheet::plan::SCALES
        .into_iter()
        .find(|&s| s <= fit + 1e-9)
        .unwrap_or(0.005)
}

pub(in crate::sheet) fn color_views(root: &Node, bodies: &[Body], views: &mut [View]) {
    let slim = |body: &Body| {
        let size = body.bounds().map(|bounds| bounds.size());
        size.map_or(0.0, |size| size.x.min(size.y).min(size.z))
    };
    let rings = group::body_rings(root, bodies);
    let meta: Vec<(f64, bool)> = bodies
        .iter()
        .map(|body| (slim(body), is_soft_material(root, body)))
        .collect();
    let fallback_scale = effective_sheet_scale(root, bodies, views.len());
    for view in views {
        if view.cut.is_empty() {
            continue;
        }
        let scale = view
            .scale
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(fallback_scale);
        let grouped: Vec<(usize, Vec<Loop>)> = view
            .cut
            .drain(..)
            .map(|(tone, loops)| (tone.body, loops))
            .collect();
        let styles: HashMap<usize, BodyStyle> = grouped
            .iter()
            .map(|(body_idx, _)| {
                let (body_slim, cross) = meta.get(*body_idx).copied().unwrap_or((0.0, false));
                (
                    *body_idx,
                    BodyStyle {
                        fine: fine_factor(body_slim, scale),
                        cross,
                    },
                )
            })
            .collect();
        let color_map: HashMap<usize, usize> = color_cut_styled(&grouped, &rings, &styles, scale)
            .into_iter()
            .collect();
        for (body_idx, loops) in grouped {
            let (body_slim, cross) = meta.get(body_idx).copied().unwrap_or((0.0, false));
            let ring = rings.get(body_idx).copied().flatten();
            let step = color_map.get(&body_idx).copied().unwrap_or(0);
            let tone = Tone {
                body: body_idx,
                step,
                slim: body_slim,
                cross,
                ring,
            };
            view.cut.push((tone, loops));
        }
    }
}

pub(in crate::sheet) fn recolor(cut: &[(Tone, Vec<Loop>)], scale: f64) -> Vec<Tone> {
    if cut.is_empty() {
        return Vec::new();
    }
    let max_body = cut.iter().map(|(tone, _)| tone.body).max().unwrap_or(0);
    let mut rings = vec![None; max_body.saturating_add(1)];
    let mut styles: HashMap<usize, BodyStyle> = HashMap::new();
    let entries: Vec<(usize, Vec<Loop>)> = cut
        .iter()
        .map(|(tone, loops)| {
            if let Some(slot) = rings.get_mut(tone.body) {
                *slot = tone.ring;
            }
            styles.insert(
                tone.body,
                BodyStyle {
                    fine: fine_factor(tone.slim, scale),
                    cross: tone.cross,
                },
            );
            (tone.body, loops.clone())
        })
        .collect();
    let color_map: HashMap<usize, usize> = color_cut_styled(&entries, &rings, &styles, scale)
        .into_iter()
        .collect();
    cut.iter()
        .map(|(tone, _)| Tone {
            step: color_map.get(&tone.body).copied().unwrap_or(tone.step),
            ..*tone
        })
        .collect()
}

#[cfg(test)]
#[path = "tone.test.rs"]
mod tests;
