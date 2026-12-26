use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::OnceLock;

use arc_mesh::{Detail, Skin, shared, skin};
use arc_solid::{Body, Box3, Leaf, Shape, V3, leaves_disjoint};

#[derive(Default)]
struct FastHash(u64);

impl Hasher for FastHash {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = h;
    }

    fn write_usize(&mut self, value: usize) {
        let v = u64::try_from(value).unwrap_or(u64::MAX);
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FastSet<T> = HashSet<T, BuildHasherDefault<FastHash>>;

struct LeafSkin {
    skin: Skin,
    bounds: Box3,
    is_cut: bool,
}

pub(super) struct Cache {
    leaves: Vec<OnceLock<Vec<LeafSkin>>>,
}

impl Cache {
    pub(super) fn new(count: usize) -> Self {
        let mut leaves = Vec::with_capacity(count);
        for _ in 0..count {
            leaves.push(OnceLock::new());
        }
        Self { leaves }
    }

    fn get(&self, index: usize, body: &Body) -> Option<&[LeafSkin]> {
        let slot = self.leaves.get(index)?;
        Some(slot.get_or_init(|| build_leaf_skins(body, detail(body))))
    }
}

fn body_reach(body: &Body) -> f64 {
    body.leaves
        .iter()
        .filter_map(|leaf| match &leaf.shape {
            Shape::Turn { outline, .. } => Some(outline.bounds().1.1),
            Shape::Extrude { .. } => None,
        })
        .fold(0.0, f64::max)
}

fn push_leaf_skin(out: &mut Vec<LeafSkin>, leaf: &Leaf, reach: f64, detail: Detail) {
    out.push(LeafSkin {
        skin: skin(leaf, reach, detail),
        bounds: leaf.bounds,
        is_cut: leaf.cut,
    });
    for trim in leaf.shells() {
        out.push(LeafSkin {
            skin: skin(&trim, reach, detail),
            bounds: trim.bounds,
            is_cut: trim.cut,
        });
    }
}

fn build_leaf_skins(body: &Body, detail: Detail) -> Vec<LeafSkin> {
    let reach = body_reach(body);
    let mut out = Vec::with_capacity(body.leaves.len());
    for leaf in &body.leaves {
        push_leaf_skin(&mut out, leaf, reach, detail);
    }
    out
}

fn build_clipped_skins(body: &Body, common: Box3, margin: f64) -> Vec<LeafSkin> {
    let local = clipped(body, common, margin);
    build_leaf_skins(&local, detail(&local))
}

fn detail(body: &Body) -> Detail {
    let span = body.bounds().map_or(1.0, |bounds| bounds.size().size());
    Detail {
        sag: (span * 1e-4).clamp(1e-4, 0.05),
        fair: false,
    }
}

fn pair_detail(a: &Body, b: &Body) -> Detail {
    Detail {
        sag: detail(a).sag.min(detail(b).sag),
        fair: false,
    }
}

fn solids_meet(a: &Body, b: &Body) -> bool {
    let sa: Vec<&Leaf> = a.leaves.iter().filter(|leaf| !leaf.cut).collect();
    let sb: Vec<&Leaf> = b.leaves.iter().filter(|leaf| !leaf.cut).collect();
    sa.iter()
        .any(|la| sb.iter().any(|lb| !leaves_disjoint(la, lb, 0.0)))
}

fn clipped(body: &Body, common: Box3, margin: f64) -> Body {
    let leaves = body
        .leaves
        .iter()
        .filter(|leaf| leaf.bounds.meets(&common, margin))
        .cloned()
        .collect();
    Body {
        path: body.path.clone(),
        leaves,
    }
}

fn deep_in(body: &Body, p: V3, depth: f64) -> bool {
    let near = body.near(p, depth * 1.5);
    if !near.contains(p) {
        return false;
    }
    let xy = near.contains_batch4([
        V3::new(p.x + depth, p.y, p.z),
        V3::new(p.x - depth, p.y, p.z),
        V3::new(p.x, p.y + depth, p.z),
        V3::new(p.x, p.y - depth, p.z),
    ]);
    xy[0]
        && xy[1]
        && xy[2]
        && xy[3]
        && near.contains(V3::new(p.x, p.y, p.z + depth))
        && near.contains(V3::new(p.x, p.y, p.z - depth))
}

fn nudged_deep(a: &Body, b: &Body, p: V3, depth: f64) -> Option<V3> {
    if deep_in(a, p, depth) && deep_in(b, p, depth) {
        return Some(p);
    }
    let step = depth * 1.6;
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                let q = p + V3::new(x * step, y * step, z * step);
                if deep_in(a, q, depth) && deep_in(b, q, depth) {
                    return Some(q);
                }
            }
        }
    }
    None
}

fn cuts_contain(body: &Body, p: V3) -> bool {
    body.leaves.iter().any(|leaf| leaf.cut && leaf.contains(p))
}

#[derive(Clone, Copy)]
enum SourceLeaf {
    Solid,
    SolidWithCuts,
    Cut,
}

fn pair_meets_near(source: &Body, target: &Body, p: V3, depth: f64) -> bool {
    let s = depth * 0.8;
    let s_near = source.near(p, s * 2.0);
    let t_near = target.near(p, s * 2.0);
    if s_near.contains(p) && t_near.contains(p) {
        return true;
    }
    let axes = [
        V3::new(p.x + s, p.y, p.z),
        V3::new(p.x - s, p.y, p.z),
        V3::new(p.x, p.y + s, p.z),
        V3::new(p.x, p.y - s, p.z),
    ];
    let sm = s_near.contains_batch4(axes);
    if sm[0] || sm[1] || sm[2] || sm[3] {
        let tm = t_near.contains_batch4(axes);
        if (sm[0] && tm[0]) || (sm[1] && tm[1]) || (sm[2] && tm[2]) || (sm[3] && tm[3]) {
            return true;
        }
    }
    let z_axes = [
        V3::new(p.x, p.y, p.z + s),
        V3::new(p.x, p.y, p.z - s),
        V3::new(p.x + s, p.y + s, p.z + s),
        V3::new(p.x - s, p.y - s, p.z - s),
    ];
    let sm2 = s_near.contains_batch4(z_axes);
    if sm2[0] || sm2[1] || sm2[2] || sm2[3] {
        let tm2 = t_near.contains_batch4(z_axes);
        if (sm2[0] && tm2[0]) || (sm2[1] && tm2[1]) || (sm2[2] && tm2[2]) || (sm2[3] && tm2[3]) {
            return true;
        }
    }
    for sx in [-s, s] {
        let diag = [
            V3::new(p.x + sx, p.y - s, p.z - s),
            V3::new(p.x + sx, p.y - s, p.z + s),
            V3::new(p.x + sx, p.y + s, p.z - s),
            V3::new(p.x + sx, p.y + s, p.z + s),
        ];
        let sd = s_near.contains_batch4(diag);
        if sd[0] || sd[1] || sd[2] || sd[3] {
            let td = t_near.contains_batch4(diag);
            if (sd[0] && td[0]) || (sd[1] && td[1]) || (sd[2] && td[2]) || (sd[3] && td[3]) {
                return true;
            }
        }
    }
    false
}

fn active_on_source(source: &Body, target: &Body, kind: SourceLeaf, p: V3, depth: f64) -> bool {
    let coarse = match kind {
        SourceLeaf::Solid => true,
        SourceLeaf::SolidWithCuts => !cuts_contain(source, p),
        SourceLeaf::Cut => source
            .leaves
            .iter()
            .any(|leaf| !leaf.cut && leaf.bounds.holds(p, depth * 2.0)),
    };
    coarse && pair_meets_near(source, target, p, depth)
}

fn pierces_leaves(
    leaves: &[LeafSkin],
    source: &Body,
    target: &Body,
    common: Box3,
    allowed: f64,
) -> Option<V3> {
    let depth = allowed * 0.5;
    let has_cuts = source.leaves.iter().any(|leaf| leaf.cut);
    let mut spans = Vec::new();
    let mut seen: FastSet<(usize, usize)> = FastSet::default();
    for leaf in leaves {
        if !leaf.bounds.meets(&common, 0.0) {
            continue;
        }
        let leaf_kind = if leaf.is_cut {
            SourceLeaf::Cut
        } else if has_cuts {
            SourceLeaf::SolidWithCuts
        } else {
            SourceLeaf::Solid
        };
        for &p in &leaf.skin.points {
            if common.holds(p, 0.0)
                && deep_in(target, p, depth)
                && active_on_source(source, target, leaf_kind, p, depth)
            {
                return Some(p);
            }
        }
        seen.clear();
        for &[i, j, k] in &leaf.skin.faces {
            for (u, v) in [(i, j), (j, k), (k, i)] {
                let edge = if u < v { (u, v) } else { (v, u) };
                if !seen.insert(edge) {
                    continue;
                }
                let (Some(&p), Some(&q)) = (leaf.skin.points.get(u), leaf.skin.points.get(v))
                else {
                    continue;
                };
                let Some(seg) = Box3::around([p, q]) else {
                    continue;
                };
                if !seg.meets(&common, 0.0) {
                    continue;
                }
                let way = q - p;
                let len = way.size();
                if len < 1e-9 {
                    continue;
                }
                target.spans_into(p, way, &mut spans);
                for &(t0, t1) in &spans {
                    let lo = t0.max(0.0);
                    let hi = t1.min(1.0);
                    if (hi - lo) * len <= allowed {
                        continue;
                    }
                    let samples = if has_cuts {
                        [
                            f64::midpoint(lo, hi),
                            lo + 0.15 * (hi - lo),
                            hi - 0.15 * (hi - lo),
                        ]
                    } else {
                        [f64::midpoint(lo, hi); 3]
                    };
                    let check_count = if has_cuts { 3 } else { 1 };
                    for &t in samples.iter().take(check_count) {
                        let sample = p + way * t;
                        if common.holds(sample, 0.0)
                            && deep_in(target, sample, depth)
                            && active_on_source(source, target, leaf_kind, sample, depth)
                        {
                            return Some(sample);
                        }
                    }
                }
            }
        }
    }
    None
}

pub(super) struct Source {
    pub(super) left_fresh: bool,
    pub(super) right_fresh: bool,
}

enum SideMode {
    Fresh,
    Cached,
}

fn check_side(
    mode: SideMode,
    index: usize,
    body: &Body,
    target: &Body,
    cache: &Cache,
    common: Box3,
    (margin, allowed): (f64, f64),
) -> Option<V3> {
    match mode {
        SideMode::Fresh => {
            let leaves = build_clipped_skins(body, common, margin);
            pierces_leaves(&leaves, body, target, common, allowed)
        }
        SideMode::Cached => {
            let leaves = cache.get(index, body)?;
            pierces_leaves(leaves, body, target, common, allowed)
        }
    }
}

fn should_clip(body: &Body, common: Box3, margin: f64) -> bool {
    if body.leaves.len() <= 6 {
        return false;
    }
    let near = body
        .leaves
        .iter()
        .filter(|leaf| leaf.bounds.meets(&common, margin))
        .count();
    near * 2 < body.leaves.len()
}

pub(super) fn fallback(
    (ai, a): (usize, &Body),
    (bi, b): (usize, &Body),
    cache: &Cache,
    allowed: f64,
    source: Source,
) -> Option<V3> {
    let (Some(ba), Some(bb)) = (a.bounds(), b.bounds()) else {
        return None;
    };
    if !ba.meets(&bb, -allowed) || !solids_meet(a, b) {
        return None;
    }
    let common = ba.overlap(&bb, 0.0)?;
    let depth = allowed * 0.5;
    let pad = allowed + detail(a).sag.max(detail(b).sag);
    let left_mode = if source.left_fresh || should_clip(a, common, pad) {
        SideMode::Fresh
    } else {
        SideMode::Cached
    };
    let right_mode = if source.right_fresh || should_clip(b, common, pad) {
        SideMode::Fresh
    } else {
        SideMode::Cached
    };
    let witness = check_side(left_mode, ai, a, b, cache, common, (pad, allowed))
        .or_else(|| check_side(right_mode, bi, b, a, cache, common, (pad, allowed)))?;
    let min_vol = allowed.powi(3);
    let la = clipped(a, common, pad);
    let lb = clipped(b, common, pad);
    let origin = la.bounds().map_or(ba.low, |bounds| bounds.low);
    match shared((&la, &[]), (&lb, &[]), pair_detail(&la, &lb)) {
        Ok(weight) => {
            let thickness = 2.0 * weight.volume / weight.area.max(1e-12);
            (weight.volume > min_vol && thickness > depth).then_some(origin + weight.middle)
        }
        Err(_) => nudged_deep(a, b, witness, depth),
    }
}

#[cfg(test)]
#[path = "mesh.test.rs"]
mod tests;
