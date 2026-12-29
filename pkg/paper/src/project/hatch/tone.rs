mod group;
mod solve;
mod thin;

use std::collections::HashMap;

use arc_kernel::solid::Body;
use arc_machine::Node;

pub(crate) use crate::ink::flat::{Box2, P2, Path2, bows};
pub(crate) use crate::ink::norm::{SOFT_SOLID, SOLID};
use crate::layout::sheet::View;
use crate::project::hatch::{Tone, fine_factor, is_soft_material};
pub(crate) use crate::project::view::section::Loop;

pub(crate) use crate::project::hatch::tone::solve::palette;
pub(crate) use crate::project::hatch::tone::thin::{
    HatchKind, ThinRule, group_gaps, longest_patch, split_thin,
};

pub(crate) fn loop_metrics(points: &Loop) -> (f64, f64) {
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

fn poly_touches(a: &[P2], b: &[P2], eps: f64) -> bool {
    let eps_sq = eps * eps;
    for (p0, p1) in a.iter().zip(a.iter().cycle().skip(1)) {
        let box_a = Box2::spanned(*p0, *p1);
        for (q0, q1) in b.iter().zip(b.iter().cycle().skip(1)) {
            if overlaps(box_a, Box2::spanned(*q0, *q1), eps)
                && seg_dist_sq(*p0, *p1, *q0, *q1) <= eps_sq
            {
                return true;
            }
        }
    }
    false
}

fn regions_touch(a: &Region, b: &Region, eps: f64) -> bool {
    let (Some(box_a), Some(box_b)) = (a.box2, b.box2) else {
        return false;
    };
    if !overlaps(box_a, box_b, eps) {
        return false;
    }
    a.loops.iter().any(|la| {
        let Some(ba) = la.box2 else { return false };
        b.loops.iter().any(|lb| {
            lb.box2
                .is_some_and(|bb| overlaps(ba, bb, eps) && poly_touches(&la.poly, &lb.poly, eps))
        })
    })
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

fn add_gear_edges(regions: &[Region], adj: &mut [Vec<usize>], reaches: &[f64]) {
    let gears: Vec<(usize, f64, Box2)> = regions
        .iter()
        .enumerate()
        .filter_map(|(idx, region)| {
            let reach = reaches.get(region.body).copied().unwrap_or(0.0);
            let box2 = region.box2?;
            (reach > 0.0).then_some((idx, reach, box2))
        })
        .collect();
    for (pos, &(i, ri, ba)) in gears.iter().enumerate() {
        let Some(reg_i) = regions.get(i) else {
            continue;
        };
        for &(j, rj, bb) in gears.iter().skip(pos + 1) {
            let tol = ri + rj;
            if !overlaps(ba, bb, tol) {
                continue;
            }
            let Some(reg_j) = regions.get(j) else {
                continue;
            };
            if regions_touch(reg_i, reg_j, tol) {
                if let Some(row) = adj.get_mut(i)
                    && !row.contains(&j)
                {
                    row.push(j);
                }
                if let Some(row) = adj.get_mut(j)
                    && !row.contains(&i)
                {
                    row.push(i);
                }
            }
        }
    }
}

fn color_cut_styled(
    entries: &[(usize, Vec<Loop>)],
    rings: &[Option<usize>],
    styles: &HashMap<usize, BodyStyle>,
    scale: f64,
    reaches: &[f64],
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
    let mut raw_adj = adjacency(&regions, solve::touch_eps(scale));
    add_gear_edges(&regions, &mut raw_adj, reaches);
    let adj = bridge_solid(&raw_adj, &solid_flags);
    let bodies: Vec<usize> = regions.iter().map(|r| r.body).collect();
    let (group_of, groups, group_ring) = group::build_groups(&bodies, rings);
    let group_adj = group::group_adjacency(&adj, &group_of, &groups);
    let meta: Vec<solve::GroupMeta> = groups
        .iter()
        .enumerate()
        .map(|(gid, members)| {
            let mut group_fines = Vec::new();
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
                if !group_fines
                    .iter()
                    .any(|seen: &f64| (*seen - style.fine).abs() < 1e-6)
                {
                    group_fines.push(style.fine);
                }
                cross |= style.cross;
                area += region.area;
                min_body = min_body.min(region.body);
            }
            if group_fines.is_empty() {
                group_fines.push(1.0);
            }
            let is_ring = group_ring.get(gid).copied().flatten().is_some();
            solve::GroupMeta {
                fines: group_fines,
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

pub(crate) fn color_views(root: &Node, bodies: &[Body], views: &mut [View]) {
    let rings = group::body_rings(root, bodies);
    let reaches = group::body_gear_reach(root, bodies);
    let parts: Vec<(f64, bool)> = bodies
        .iter()
        .map(|body| {
            let size = body.bounds().map(|bounds| bounds.size());
            let wide = size.map_or(f64::MAX, |size| size.x.max(size.y).max(size.z));
            (wide, is_soft_material(root, body))
        })
        .collect();
    for view in views {
        if view.cut.is_empty() {
            continue;
        }
        let scale = view.scale.unwrap_or(1.0);
        let grouped: Vec<(usize, Vec<Loop>)> = view
            .cut
            .drain(..)
            .map(|(tone, loops)| (tone.body, loops))
            .collect();
        let styles: HashMap<usize, BodyStyle> = grouped
            .iter()
            .map(|(body_idx, loops)| {
                let (wide, cross) = parts.get(*body_idx).copied().unwrap_or((f64::MAX, false));
                let ring = rings.get(*body_idx).copied().flatten().is_some();
                (
                    *body_idx,
                    BodyStyle {
                        fine: fine_factor(loops, (wide, scale), ring, cross),
                        cross,
                    },
                )
            })
            .collect();
        let color_map: HashMap<usize, usize> =
            color_cut_styled(&grouped, &rings, &styles, scale, &reaches)
                .into_iter()
                .collect();
        for (body_idx, loops) in grouped {
            let BodyStyle { fine, cross } = styles.get(&body_idx).copied().unwrap_or(BodyStyle {
                fine: 1.0,
                cross: false,
            });
            let ring = rings.get(body_idx).copied().flatten();
            let gear_reach = reaches.get(body_idx).copied().unwrap_or(0.0);
            let step = color_map.get(&body_idx).copied().unwrap_or(0);
            let tone = Tone {
                body: body_idx,
                step,
                fine,
                wide: parts.get(body_idx).map_or(f64::MAX, |own| own.0),
                cross,
                ring,
                gear_reach,
            };
            view.cut.push((tone, loops));
        }
    }
}

pub(crate) fn recolor(cut: &[(Tone, Vec<Loop>)], scale: f64) -> Vec<Tone> {
    if cut.is_empty() {
        return Vec::new();
    }
    let max_body = cut.iter().map(|(tone, _)| tone.body).max().unwrap_or(0);
    let mut rings = vec![None; max_body.saturating_add(1)];
    let mut reaches = vec![0.0; max_body.saturating_add(1)];
    let mut styles: HashMap<usize, BodyStyle> = HashMap::new();
    let entries: Vec<(usize, Vec<Loop>)> = cut
        .iter()
        .map(|(tone, loops)| {
            if let Some(slot) = rings.get_mut(tone.body) {
                *slot = tone.ring;
            }
            if let Some(slot) = reaches.get_mut(tone.body) {
                *slot = tone.gear_reach;
            }
            styles.insert(
                tone.body,
                BodyStyle {
                    fine: fine_factor(loops, (tone.wide, scale), tone.ring.is_some(), tone.cross),
                    cross: tone.cross,
                },
            );
            (tone.body, loops.clone())
        })
        .collect();
    let color_map: HashMap<usize, usize> =
        color_cut_styled(&entries, &rings, &styles, scale, &reaches)
            .into_iter()
            .collect();
    cut.iter()
        .map(|(tone, _)| Tone {
            step: color_map.get(&tone.body).copied().unwrap_or(tone.step),
            fine: styles.get(&tone.body).map_or(tone.fine, |own| own.fine),
            ..*tone
        })
        .collect()
}
