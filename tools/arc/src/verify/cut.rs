use std::collections::{BTreeMap, HashSet};
use std::f64::consts::TAU;

use arc_design::{Design, Node, Value};
use arc_solid::{Body, Box3, Leaf, Outline, Shape, V3, overlap};

use crate::ask::note::{Note, base_path, node_map, placed};

const EPS: f64 = 0.05;
const AIR_TOL: f64 = 0.05;
const ANGLES: u32 = 8;
const BVH_LEAF: usize = 8;
const SKIN_STEPS: [f64; 6] = [0.15, 0.30, 0.50, 0.70, 0.90, 1.05];
const AIR_FIX: &str = "move the cut into its target face with `join ... in FACE`";
const BURIED_FIX: &str =
    "align the cut flush with an exterior face or remove the thin covering skin";
const ENCLOSED_FIX: &str =
    "open the cavity to an exterior face or mark `cad = { internal = true }`";

#[derive(Clone, Copy)]
struct Sample {
    pt: V3,
    n: V3,
    cap: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Exposure {
    Air,
    Closed,
    Open,
    Reached,
}

struct CutState<'a> {
    leaf: &'a Leaf,
    ci: usize,
    exp: Exposure,
    samples: Vec<Sample>,
    caps: bool,
}

#[derive(Clone, Copy)]
struct Item {
    bb: Box3,
    i: usize,
}

#[derive(Clone, Copy)]
struct BvhNode {
    bb: Box3,
    a: usize,
    b: usize,
    len: usize,
}

struct Bvh {
    nodes: Vec<BvhNode>,
    items: Vec<Item>,
}

struct Sc {
    stk: Vec<usize>,
    hits: Vec<usize>,
    cap: Vec<(f64, f64)>,
    sh: Option<usize>,
    ch: Option<usize>,
}

fn mid_on(b: Box3, axis: u8) -> f64 {
    let m = b.middle();
    match axis {
        0 => m.x,
        1 => m.y,
        _ => m.z,
    }
}

fn split_bounds(items: &[Item]) -> (Box3, u8) {
    let z = V3::new(0.0, 0.0, 0.0);
    let mut bb = items.first().map_or(Box3 { low: z, high: z }, |x| x.bb);
    let (mut clo, mut chi) = (bb.middle(), bb.middle());
    for x in items.iter().skip(1) {
        bb = bb.joined(&x.bb);
        let m = x.bb.middle();
        clo = V3::new(clo.x.min(m.x), clo.y.min(m.y), clo.z.min(m.z));
        chi = V3::new(chi.x.max(m.x), chi.y.max(m.y), chi.z.max(m.z));
    }
    let e = chi - clo;
    let axis = if e.x >= e.y && e.x >= e.z {
        0
    } else if e.y >= e.z {
        1
    } else {
        2
    };
    (bb, axis)
}

impl Bvh {
    fn from_leaves(leaves: &[&Leaf]) -> Self {
        Self::build(
            leaves
                .iter()
                .enumerate()
                .map(|(i, l)| Item { bb: l.bounds, i })
                .collect(),
        )
    }

    fn build(mut items: Vec<Item>) -> Self {
        let mut nodes = Vec::with_capacity(items.len().max(1));
        if !items.is_empty() {
            let n = items.len();
            Self::split(&mut items, &mut nodes, 0, n);
        }
        Self { nodes, items }
    }

    fn split(items: &mut [Item], nodes: &mut Vec<BvhNode>, start: usize, len: usize) -> usize {
        let Some(slice) = items.get_mut(start..start + len) else {
            return 0;
        };
        let (bb, axis) = split_bounds(slice);
        let id = nodes.len();
        if len <= BVH_LEAF {
            nodes.push(BvhNode {
                bb,
                a: start,
                b: 0,
                len,
            });
            return id;
        }
        let mid = len / 2;
        slice.select_nth_unstable_by(mid, |l, r| {
            mid_on(l.bb, axis).total_cmp(&mid_on(r.bb, axis))
        });
        nodes.push(BvhNode {
            bb,
            a: 0,
            b: 0,
            len: 0,
        });
        let a = Self::split(items, nodes, start, mid);
        let b = Self::split(items, nodes, start + mid, len - mid);
        if let Some(node) = nodes.get_mut(id) {
            (node.a, node.b) = (a, b);
        }
        id
    }

    fn walk(
        &self,
        test: impl Fn(Box3) -> bool,
        stk: &mut Vec<usize>,
        mut leaf_fn: impl FnMut(Item) -> bool,
    ) {
        if !self.nodes.first().is_some_and(|r| test(r.bb)) {
            return;
        }
        stk.clear();
        stk.push(0);
        while let Some(id) = stk.pop() {
            let Some(n) = self.nodes.get(id) else {
                continue;
            };
            if n.len > 0 {
                for &it in self.items.get(n.a..n.a + n.len).unwrap_or(&[]) {
                    if test(it.bb) && leaf_fn(it) {
                        return;
                    }
                }
            } else {
                for c in [n.b, n.a] {
                    if self.nodes.get(c).is_some_and(|cn| test(cn.bb)) {
                        stk.push(c);
                    }
                }
            }
        }
    }

    fn hit(
        &self,
        leaves: &[&Leaf],
        p: V3,
        skip: Option<usize>,
        hint: &mut Option<usize>,
        stk: &mut Vec<usize>,
    ) -> bool {
        if let Some(i) = *hint
            && skip != Some(i)
            && leaves
                .get(i)
                .is_some_and(|l| l.bounds.holds(p, 0.0) && l.contains(p))
        {
            return true;
        }
        let mut found = false;
        self.walk(
            |b| b.holds(p, 0.0),
            stk,
            |it| {
                if skip != Some(it.i) && leaves.get(it.i).is_some_and(|l| l.contains(p)) {
                    *hint = Some(it.i);
                    found = true;
                    return true;
                }
                false
            },
        );
        found
    }

    fn query(&self, q: Box3, pad: f64, stk: &mut Vec<usize>, out: &mut Vec<usize>) {
        out.clear();
        self.walk(
            |b| b.meets(&q, pad),
            stk,
            |it| {
                out.push(it.i);
                false
            },
        );
    }
}

fn is_internal(nodes: &BTreeMap<&str, &Node>, path: &str) -> bool {
    let mut key = base_path(path);
    loop {
        if let Some(node) = nodes.get(key)
            && node.hint("cad", "internal").and_then(Value::flag) == Some(true)
        {
            return true;
        }
        let Some((parent, _)) = key.rsplit_once('.') else {
            return false;
        };
        key = parent;
    }
}

fn fill_cap_2d(outline: &Outline, pts: &mut Vec<(f64, f64)>) {
    pts.clear();
    let (sx, sy, n) = outline
        .vertices
        .iter()
        .fold((0.0, 0.0, 0_u32), |(ax, ay, c), v| {
            (ax + v.x, ay + v.y, c + 1)
        });
    if n > 0 {
        let (cx, cy) = (sx / f64::from(n), sy / f64::from(n));
        if outline.contains(cx, cy) {
            pts.push((cx, cy));
        }
    }
    for edge in outline.edges() {
        let len = edge.length();
        if !len.is_finite() || len < 1e-4 {
            continue;
        }
        let (mx, my) = edge.at(0.5);
        let (nx, ny) = edge.normal(0.5);
        let s = if outline.contains(mx + EPS * nx, my + EPS * ny) {
            1.0
        } else if outline.contains(mx - EPS * nx, my - EPS * ny) {
            -1.0
        } else {
            continue;
        };
        let step = (len * 0.25).clamp(EPS * 2.0, 0.5);
        let (px, py) = (mx + s * step * nx, my + s * step * ny);
        if outline.contains(px, py) {
            pts.push((px, py));
        }
    }
}

fn turn_angles(sweep: f64) -> ([f64; 8], usize) {
    let mut out = [0.0_f64; 8];
    let total = f64::from(ANGLES);
    let full = sweep >= TAU - 1e-3;
    let mut count = if full { ANGLES } else { 2_u32 };
    let slice = TAU / total;
    while !full && count < ANGLES && f64::from(count) * slice < sweep {
        count += 1;
    }
    let denom = f64::from(count);
    let len = usize::try_from(count).unwrap_or(out.len());
    for (i, slot) in out.iter_mut().take(len).enumerate() {
        let idx = f64::from(u32::try_from(i).unwrap_or(0));
        *slot = if full {
            TAU * idx / total
        } else {
            sweep * (idx + 0.5) / denom
        };
    }
    (out, len)
}

fn outward_sign(outline: &Outline, x: f64, y: f64, nx: f64, ny: f64) -> Option<f64> {
    if !outline.contains(x + EPS * nx, y + EPS * ny) {
        Some(1.0)
    } else if !outline.contains(x - EPS * nx, y - EPS * ny) {
        Some(-1.0)
    } else {
        None
    }
}

fn sample_pt(leaf: &Leaf, p: V3, n: V3, cap: u8) -> Sample {
    Sample {
        pt: leaf.pose.apply(p + n * EPS),
        n: leaf.pose.turn(n).unit(),
        cap,
    }
}

fn surface_samples(leaf: &Leaf, cap_pts: &mut Vec<(f64, f64)>) -> (Vec<Sample>, bool) {
    let mut out = Vec::new();
    match &leaf.shape {
        Shape::Turn { outline, sweep } => {
            let (low, high) = outline.bounds();
            let mid_x = f64::midpoint(low.0, high.0);
            let (angles, alen) = turn_angles(*sweep);
            let aslice = angles.get(..alen).unwrap_or(&[]);
            for edge in outline.edges() {
                if edge.a.1 <= 1e-6 && edge.b.1 <= 1e-6 && edge.bulge.abs() < 1e-6 {
                    continue;
                }
                let len = edge.length();
                if !len.is_finite() || len < 1e-5 {
                    continue;
                }
                let flat = (edge.a.0 - edge.b.0).abs() < 1e-4 && edge.bulge.abs() < 1e-6;
                let cap = if flat {
                    if edge.a.0 <= mid_x { 0 } else { 1 }
                } else {
                    255
                };
                for t in [0.25, 0.5, 0.75] {
                    let (ex, er) = edge.at(t);
                    if er <= 1e-5 {
                        continue;
                    }
                    let (nx, nr) = edge.normal(t);
                    let Some(s) = outward_sign(outline, ex, er, nx, nr) else {
                        continue;
                    };
                    for &ang in aslice {
                        let (sa, ca) = ang.sin_cos();
                        let p = V3::new(ex, er * ca, er * sa);
                        let n = V3::new(s * nx, s * nr * ca, s * nr * sa).unit();
                        out.push(sample_pt(leaf, p, n, cap));
                    }
                }
            }
            (out, low.1 < 0.05)
        }
        Shape::Extrude { outline, length } => {
            if !length.is_finite() || *length <= 1e-5 {
                return (out, false);
            }
            fill_cap_2d(outline, cap_pts);
            for &(y, z) in cap_pts.iter() {
                out.push(sample_pt(leaf, V3::new(0.0, y, z), -V3::X, 0));
                out.push(sample_pt(leaf, V3::new(*length, y, z), V3::X, 1));
            }
            for edge in outline.edges() {
                let len = edge.length();
                if !len.is_finite() || len < 1e-5 {
                    continue;
                }
                for t in [0.25, 0.5, 0.75] {
                    let (y, z) = edge.at(t);
                    let (ny, nz) = edge.normal(t);
                    let Some(s) = outward_sign(outline, y, z, ny, nz) else {
                        continue;
                    };
                    let n = V3::new(0.0, s * ny, s * nz).unit();
                    let wn = leaf.pose.turn(n).unit();
                    for f in [0.25, 0.5, 0.75] {
                        let pt = leaf.pose.apply(V3::new(length * f, y, z) + n * EPS);
                        out.push(Sample {
                            pt,
                            n: wn,
                            cap: 255,
                        });
                    }
                }
            }
            (out, true)
        }
    }
}

fn interior_hits(leaf: &Leaf, solids: &[&Leaf], bvh: &Bvh, sc: &mut Sc) -> bool {
    let quick = match &leaf.shape {
        Shape::Turn { outline, sweep } => {
            let (lo, hi) = outline.bounds();
            let (s, c) = (sweep * 0.5).sin_cos();
            let r = f64::midpoint(lo.1, hi.1);
            let p = leaf
                .pose
                .apply(V3::new(f64::midpoint(lo.0, hi.0), r * c, r * s));
            leaf.contains(p) && bvh.hit(solids, p, None, &mut sc.sh, &mut sc.stk)
        }
        Shape::Extrude { outline, length } => {
            fill_cap_2d(outline, &mut sc.cap);
            sc.cap.iter().any(|&(y, z)| {
                let p = leaf.pose.apply(V3::new(length * 0.5, y, z));
                leaf.contains(p) && bvh.hit(solids, p, None, &mut sc.sh, &mut sc.stk)
            })
        }
    };
    if quick {
        return true;
    }
    bvh.query(leaf.bounds, AIR_TOL, &mut sc.stk, &mut sc.hits);
    if sc.hits.is_empty() {
        return false;
    }
    let mut tool = leaf.clone();
    tool.cut = false;
    let leaves = sc
        .hits
        .iter()
        .filter_map(|&i| solids.get(i).copied().cloned())
        .collect();
    let a = Body {
        path: leaf.path.clone(),
        leaves: vec![tool],
    };
    let b = Body {
        path: String::new(),
        leaves,
    };
    overlap(&a, &b, AIR_TOL).is_some()
}

#[derive(Default, Clone, Copy)]
struct CapStats {
    cov: usize,
    unc: usize,
    bur: usize,
}

fn thin_skin_buried(
    st: &CutState<'_>,
    solids: &[&Leaf],
    sbvh: &Bvh,
    cuts: &[&Leaf],
    cbvh: &Bvh,
    sc: &mut Sc,
) -> bool {
    let mut caps = [CapStats::default(); 2];
    for s in &st.samples {
        let Some(stat) = caps.get_mut(usize::from(s.cap)) else {
            continue;
        };
        if !sbvh.hit(solids, s.pt, None, &mut sc.sh, &mut sc.stk) {
            return false;
        }
        if cbvh.hit(cuts, s.pt, Some(st.ci), &mut sc.ch, &mut sc.stk) {
            stat.cov += 1;
            continue;
        }
        stat.unc += 1;
        if SKIN_STEPS.iter().any(|&step| {
            let p = s.pt + s.n * (step - EPS);
            !sbvh.hit(solids, p, None, &mut sc.sh, &mut sc.stk)
        }) {
            stat.bur += 1;
        }
    }
    !caps.iter().any(|c| c.cov > 0 && c.unc == 0)
        && caps.iter().any(|c| c.unc > 0 && c.bur * 2 >= c.unc)
}

fn touches(samples: &[Sample], target: &Leaf) -> bool {
    samples
        .iter()
        .any(|s| target.bounds.holds(s.pt, 0.0) && target.contains(s.pt))
}

fn link_and_propagate(states: &mut [CutState<'_>], sc: &mut Sc) {
    let items = states
        .iter()
        .enumerate()
        .filter(|(_, s)| s.exp != Exposure::Air)
        .map(|(i, s)| Item {
            bb: s.leaf.bounds,
            i,
        })
        .collect();
    let cbvh = Bvh::build(items);
    let mut adj: Vec<Vec<usize>> = (0..states.len()).map(|_| Vec::new()).collect();
    for i in 0..states.len() {
        let Some(l) = states.get(i) else { continue };
        if l.exp == Exposure::Air {
            continue;
        }
        cbvh.query(l.leaf.bounds, EPS * 2.0, &mut sc.stk, &mut sc.hits);
        for &j in &sc.hits {
            if j <= i {
                continue;
            }
            let Some(r) = states.get(j) else { continue };
            if l.exp == Exposure::Open && r.exp == Exposure::Open {
                continue;
            }
            if touches(&l.samples, r.leaf) || touches(&r.samples, l.leaf) {
                if let Some(a) = adj.get_mut(i) {
                    a.push(j);
                }
                if let Some(b) = adj.get_mut(j) {
                    b.push(i);
                }
            }
        }
    }
    let mut queue = Vec::with_capacity(states.len());
    for (i, s) in states.iter_mut().enumerate() {
        if s.exp == Exposure::Open {
            s.exp = Exposure::Reached;
            queue.push(i);
        }
    }
    let mut head = 0_usize;
    while let Some(&cur) = queue.get(head) {
        head += 1;
        for &next in adj.get(cur).map_or(&[][..], Vec::as_slice) {
            if let Some(t) = states.get_mut(next)
                && t.exp == Exposure::Closed
            {
                t.exp = Exposure::Reached;
                queue.push(next);
            }
        }
    }
}

fn check_body(
    design: &Design,
    body: &Body,
    nodes: &BTreeMap<&str, &Node>,
    missed: &HashSet<&str>,
    out: &mut Vec<Note>,
) {
    let solids: Vec<&Leaf> = body.leaves.iter().filter(|l| !l.cut && !l.fill).collect();
    let all_cuts: Vec<&Leaf> = body.leaves.iter().filter(|l| l.cut && !l.fill).collect();
    if solids.is_empty() || all_cuts.is_empty() {
        return;
    }
    let sbvh = Bvh::from_leaves(&solids);
    let mut sc = Sc {
        stk: Vec::with_capacity(64),
        hits: Vec::with_capacity(32),
        cap: Vec::with_capacity(16),
        sh: None,
        ch: None,
    };
    let mut states: Vec<CutState<'_>> = Vec::with_capacity(all_cuts.len());
    let mut internal_cuts: Vec<&Leaf> = Vec::new();
    let (mut has_open, mut has_closed) = (false, false);

    for (ci, &leaf) in all_cuts.iter().enumerate() {
        if is_internal(nodes, &leaf.path) {
            internal_cuts.push(leaf);
            continue;
        }
        if !interior_hits(leaf, &solids, &sbvh, &mut sc) {
            if !missed.contains(leaf.path.as_str()) {
                let nearest = solids
                    .iter()
                    .map(|s| {
                        (
                            s.path.as_str(),
                            super::witness::box_gap_and_axis(leaf.bounds, s.bounds),
                        )
                    })
                    .min_by(|a, b| {
                        a.1.0
                            .abs()
                            .total_cmp(&b.1.0.abs())
                            .then_with(|| a.1.0.total_cmp(&b.1.0))
                    });
                let detail = nearest.map_or_else(String::new, |(name, (gap, axis))| {
                    format!("; nearest solid '{name}' is {gap:.1} mm away along {axis}")
                });
                out.push(placed(
                    design,
                    &leaf.path,
                    format!(
                        "{} removes no solid material (floating in air{detail})",
                        leaf.path
                    ),
                    AIR_FIX,
                ));
            }
            states.push(CutState {
                leaf,
                ci,
                exp: Exposure::Air,
                samples: vec![],
                caps: false,
            });
            continue;
        }
        let (samples, caps) = surface_samples(leaf, &mut sc.cap);
        let open = samples
            .iter()
            .any(|s| !sbvh.hit(&solids, s.pt, None, &mut sc.sh, &mut sc.stk));
        let exp = if open {
            has_open = true;
            Exposure::Open
        } else {
            has_closed = true;
            Exposure::Closed
        };
        states.push(CutState {
            leaf,
            ci,
            exp,
            samples,
            caps,
        });
    }
    if states.is_empty() {
        return;
    }
    if !has_closed {
        states
            .iter_mut()
            .filter(|s| s.exp == Exposure::Open)
            .for_each(|s| s.exp = Exposure::Reached);
    } else if has_open {
        link_and_propagate(&mut states, &mut sc);
    }
    let ibvh = (!internal_cuts.is_empty()
        && states
            .iter()
            .any(|s| !matches!(s.exp, Exposure::Air | Exposure::Reached)))
    .then(|| Bvh::from_leaves(&internal_cuts));
    let cbvh = states
        .iter()
        .any(|s| s.exp == Exposure::Reached && s.caps && !s.samples.is_empty())
        .then(|| Bvh::from_leaves(&all_cuts));
    let (mut rb, mut re) = (HashSet::new(), HashSet::new());
    let mut ih = None;
    for st in &states {
        if st.exp == Exposure::Air {
            continue;
        }
        let p = st.leaf.path.as_str();
        if st.exp != Exposure::Reached {
            let hi = ibvh.as_ref().is_some_and(|b| {
                st.samples
                    .iter()
                    .any(|s| b.hit(&internal_cuts, s.pt, None, &mut ih, &mut sc.stk))
            });
            if !hi && re.insert(p) {
                let m = format!(
                    "{p} is completely buried inside solid material with no exterior opening"
                );
                out.push(placed(design, p, m, ENCLOSED_FIX));
            }
            continue;
        }
        if st.caps
            && !st.samples.is_empty()
            && let Some(ref b) = cbvh
            && thin_skin_buried(st, &solids, &sbvh, &all_cuts, b, &mut sc)
            && rb.insert(p)
        {
            let m = format!("{p} has an entry face buried under a thin skin (<= 1.0 mm)");
            out.push(placed(design, p, m, BURIED_FIX));
        }
    }
}

pub(crate) fn check(design: &Design, bodies: &[Body], misses: &[String]) -> Vec<Note> {
    let nodes = node_map(&design.root);
    let missed: HashSet<&str> = misses.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for body in bodies {
        check_body(design, body, &nodes, &missed, &mut out);
    }
    out
}

#[cfg(test)]
#[path = "cut.test.rs"]
mod tests;
