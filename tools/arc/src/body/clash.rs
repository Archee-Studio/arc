mod interval;
mod judge;
mod mesh;

use arc_design::Design;
use arc_solid::{Body, Box3, V3, overlap, touch};
use serde::Serialize;

use crate::Problem;
use crate::ask::note::{Note, note};
use crate::body::apart::apart;
use crate::body::bore::bores;
use crate::body::form;
use crate::body::hold;
use crate::body::mate::{Threads, opened};
use crate::body::nut::nuts;
use crate::body::ride::rides;
use crate::gap::unchecked::Unchecked;
use crate::pool::join;
use crate::show::steps::Yard;
use crate::verify::under;
use judge::{Judge, deep};

const ALLOWED: f64 = 0.05;
const TOUCH: f64 = 0.2;
const SHOWN: usize = 4;

#[derive(Clone, Serialize)]
pub(crate) struct Clash {
    pub(crate) a: String,
    pub(crate) b: String,
    pub(crate) at: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) depth_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) escape: Option<String>,
    #[serde(skip)]
    pub(crate) teeth: bool,
}

impl Clash {
    pub(crate) const fn fix(&self) -> &'static str {
        if self.teeth {
            "for teeth in mesh, name both wheels in the join: `overlap = [a, b]`; else move or resize one"
        } else {
            "move or resize one"
        }
    }

    pub(crate) fn escape_hint(&self) -> Option<&str> {
        self.escape.as_deref()
    }
}

pub(crate) struct Seen {
    pub(crate) clashes: Vec<Clash>,
    pub(crate) crossed: Vec<Problem>,
    pub(crate) allowed: usize,
    pub(crate) adrift: usize,
    pub(crate) notes: Vec<Note>,
    pub(crate) open: Vec<Unchecked>,
}

enum Met {
    Hit(V3),
    Clear,
    Missed,
}

fn check_met(a: &Body, b: &Body, threads: &Threads) -> Met {
    let Some(found) = overlap(a, b, ALLOWED) else {
        return Met::Missed;
    };
    let (wide, other) = (opened(a, b, threads), opened(b, a, threads));
    if wide.is_none() && other.is_none() {
        return Met::Hit(found);
    }
    let (a, b) = (wide.as_ref().unwrap_or(a), other.as_ref().unwrap_or(b));
    overlap(a, b, ALLOWED).map_or(Met::Clear, Met::Hit)
}

pub(crate) fn met(a: &Body, b: &Body, threads: &Threads) -> Option<V3> {
    match check_met(a, b, threads) {
        Met::Hit(found) => Some(found),
        Met::Clear | Met::Missed => None,
    }
}

fn without(body: &Body, path: &str) -> Option<Body> {
    let whole = under(&body.path, path);
    let mut rest = body.clone();
    rest.leaves
        .retain(|leaf| leaf.cut || !(whole || under(&leaf.path, path)));
    (rest.leaves.len() < body.leaves.len()).then_some(rest)
}

pub(crate) fn declared(design: &Design, a: &str, b: &str) -> bool {
    design
        .overlaps
        .iter()
        .any(|(one, two)| (under(a, one) && under(b, two)) || (under(a, two) && under(b, one)))
}

pub(crate) fn excused(a: &Body, b: &Body, groups: &[Vec<String>], threads: &Threads) -> bool {
    groups.iter().any(|group| {
        group.iter().enumerate().any(|(index, one)| {
            let Some(left) = without(a, one) else {
                return false;
            };
            let others = group
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index);
            others
                .filter_map(|(_, two)| without(b, two))
                .any(|right| met(&left, b, threads).is_none() && met(a, &right, threads).is_none())
        })
    })
}

struct Pair {
    clash: Clash,
    hidden: Option<f64>,
}

const BVH_LEAF: usize = 4;
const LEAF_BVH_MIN: usize = 16;

struct BvhNode {
    bounds: Box3,
    a: u32,
    b: u32,
    len: u32,
}
struct Bvh {
    nodes: Vec<BvhNode>,
    boxes: Vec<Box3>,
    order: Vec<u32>,
}

fn tag(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}
fn idx(v: u32) -> usize {
    usize::try_from(v).unwrap_or(0)
}
fn box_area(b: &Box3) -> f64 {
    let (dx, dy, dz) = (b.high.x - b.low.x, b.high.y - b.low.y, b.high.z - b.low.z);
    dx.mul_add(dy, dy.mul_add(dz, dz * dx))
}
fn meets_pad(a: &Box3, b: &Box3) -> bool {
    !(b.low.x > a.high.x
        || a.low.x > b.high.x
        || b.low.y > a.high.y
        || a.low.y > b.high.y
        || b.low.z > a.high.z
        || a.low.z > b.high.z)
}
fn axis_at(p: &V3, ax: usize) -> f64 {
    match ax {
        0 => p.x,
        1 => p.y,
        _ => p.z,
    }
}
fn span_axis(s: V3) -> usize {
    if s.y.total_cmp(&s.x).is_gt() && s.y.total_cmp(&s.z).is_ge() {
        1
    } else {
        usize::from(s.z.total_cmp(&s.x).is_gt()) * 2
    }
}
fn build_range(
    nd: &mut Vec<BvhNode>,
    ord: &mut [u32],
    bx: &[Box3],
    ct: &[V3],
    s: usize,
    len: usize,
) -> usize {
    let sl = ord.get_mut(s..s + len).unwrap_or(&mut []);
    let id = nd.len();
    let mut it = sl
        .iter()
        .filter_map(|&o| Some((*bx.get(idx(o))?, *ct.get(idx(o))?)));
    let Some((mut bnd, c0)) = it.next() else {
        let z = V3::new(0.0, 0.0, 0.0);
        nd.push(BvhNode {
            bounds: Box3 { low: z, high: z },
            a: tag(s),
            b: 0,
            len: 0,
        });
        return id;
    };
    let (mut lo, mut hi) = (c0, c0);
    for (b, c) in it {
        bnd = bnd.joined(&b);
        lo = V3::new(lo.x.min(c.x), lo.y.min(c.y), lo.z.min(c.z));
        hi = V3::new(hi.x.max(c.x), hi.y.max(c.y), hi.z.max(c.z));
    }
    if len <= BVH_LEAF {
        nd.push(BvhNode {
            bounds: bnd,
            a: tag(s),
            b: 0,
            len: tag(len),
        });
        return id;
    }
    let (sp, mid) = (hi - lo, len / 2);
    let ax = span_axis(if sp.x > 0.0 || sp.y > 0.0 || sp.z > 0.0 {
        sp
    } else {
        bnd.high - bnd.low
    });
    let k = |o: &u32| ct.get(idx(*o)).map_or(0.0, |c| axis_at(c, ax));
    sl.select_nth_unstable_by(mid, |x, y| k(x).total_cmp(&k(y)));
    nd.push(BvhNode {
        bounds: bnd,
        a: 0,
        b: 0,
        len: 0,
    });
    let (l, r) = (
        build_range(nd, ord, bx, ct, s, mid),
        build_range(nd, ord, bx, ct, s + mid, len - mid),
    );
    if let Some(n) = nd.get_mut(id) {
        n.a = tag(l);
        n.b = tag(r);
    }
    id
}
fn build_bvh(src: &[Box3]) -> Bvh {
    let (n, mut ord) = (src.len(), (0..src.len()).map(tag).collect::<Vec<_>>());
    let mut nodes = Vec::with_capacity((n / BVH_LEAF).saturating_mul(2).max(1));
    if n > 0 {
        let ct: Vec<V3> = src
            .iter()
            .map(|b| {
                let (l, h) = (b.low, b.high);
                V3::new(
                    l.x.mul_add(0.5, h.x * 0.5),
                    l.y.mul_add(0.5, h.y * 0.5),
                    l.z.mul_add(0.5, h.z * 0.5),
                )
            })
            .collect();
        let _ = build_range(&mut nodes, &mut ord, src, &ct, 0, n);
    }
    Bvh {
        nodes,
        boxes: ord
            .iter()
            .filter_map(|&o| src.get(idx(o)).copied())
            .collect(),
        order: ord,
    }
}
fn push_stk<T: Copy, const N: usize>(s: &mut [T; N], sp: &mut usize, ov: &mut Vec<T>, v: T) {
    if let Some(slot) = s.get_mut(*sp) {
        *slot = v;
        *sp += 1;
    } else {
        ov.push(v);
    }
}
fn pop_stk<T: Copy, const N: usize>(s: &[T; N], sp: &mut usize, ov: &mut Vec<T>) -> Option<T> {
    ov.pop().or_else(|| {
        (*sp > 0)
            .then(|| {
                *sp -= 1;
                s.get(*sp).copied()
            })
            .flatten()
    })
}
fn bvh_any_hit(bvh: &Bvh, q: &Box3) -> bool {
    if !bvh.nodes.first().is_some_and(|r| r.bounds.meets(q, 0.0)) {
        return false;
    }
    let (mut stk, mut sp, mut ov, mut cur) = ([0_u32; 64], 0_usize, Vec::new(), 0_u32);
    while let Some(n) = bvh.nodes.get(idx(cur)) {
        if n.len > 0 {
            if bvh
                .boxes
                .get(idx(n.a)..idx(n.a) + idx(n.len))
                .unwrap_or(&[])
                .iter()
                .any(|b| b.meets(q, 0.0))
            {
                return true;
            }
        } else {
            let (h0, h1) = (
                bvh.nodes
                    .get(idx(n.a))
                    .is_some_and(|c| c.bounds.meets(q, 0.0)),
                bvh.nodes
                    .get(idx(n.b))
                    .is_some_and(|c| c.bounds.meets(q, 0.0)),
            );
            if h0 {
                if h1 {
                    push_stk(&mut stk, &mut sp, &mut ov, n.b);
                }
                cur = n.a;
                continue;
            }
            if h1 {
                cur = n.b;
                continue;
            }
        }
        let Some(next) = pop_stk(&stk, &mut sp, &mut ov) else {
            return false;
        };
        cur = next;
    }
    false
}
enum PairMode {
    SameLeaf,
    DistinctLeaves,
}
fn leaf_hits(
    bvh: &Bvh,
    na: &BvhNode,
    nb: &BvhNode,
    mode: PairMode,
    meets: &impl Fn(&Box3, &Box3) -> bool,
    emit: &mut impl FnMut(usize, usize),
) {
    let (ra, rb) = (
        idx(na.a)..idx(na.a) + idx(na.len),
        idx(nb.a)..idx(nb.a) + idx(nb.len),
    );
    let (la, lb, oa, ob) = (
        bvh.boxes.get(ra.clone()).unwrap_or(&[]),
        bvh.boxes.get(rb.clone()).unwrap_or(&[]),
        bvh.order.get(ra).unwrap_or(&[]),
        bvh.order.get(rb).unwrap_or(&[]),
    );
    for (pos, bp) in la.iter().enumerate() {
        let st = match mode {
            PairMode::SameLeaf => pos + 1,
            PairMode::DistinctLeaves => 0,
        };
        let p = idx(oa.get(pos).copied().unwrap_or(0));
        for (off, bq) in lb.iter().skip(st).enumerate() {
            if meets(bp, bq) {
                emit(p, idx(ob.get(st + off).copied().unwrap_or(0)));
            }
        }
    }
}
fn bvh_pairs(
    bvh: &Bvh,
    _boxes: &[Box3],
    meets: impl Fn(&Box3, &Box3) -> bool,
    mut emit: impl FnMut(usize, usize),
) {
    if bvh.nodes.is_empty() {
        return;
    }
    let (mut stk, mut sp, mut ov) = ([(0_u32, 0_u32); 128], 1_usize, Vec::new());
    while let Some((ai, bi)) = pop_stk(&stk, &mut sp, &mut ov) {
        let Some(na) = bvh.nodes.get(idx(ai)) else {
            continue;
        };
        if ai == bi {
            if na.len > 0 {
                leaf_hits(bvh, na, na, PairMode::SameLeaf, &meets, &mut emit);
            } else {
                if let (Some(l), Some(r)) = (bvh.nodes.get(idx(na.a)), bvh.nodes.get(idx(na.b)))
                    && meets(&l.bounds, &r.bounds)
                {
                    push_stk(&mut stk, &mut sp, &mut ov, (na.a, na.b));
                }
                for c in [na.b, na.a] {
                    push_stk(&mut stk, &mut sp, &mut ov, (c, c));
                }
            }
            continue;
        }
        let Some(nb) = bvh.nodes.get(idx(bi)) else {
            continue;
        };
        if na.len > 0 && nb.len > 0 {
            leaf_hits(bvh, na, nb, PairMode::DistinctLeaves, &meets, &mut emit);
        } else if na.len > 0 || (nb.len == 0 && box_area(&na.bounds) < box_area(&nb.bounds)) {
            for c in [nb.b, nb.a] {
                if bvh
                    .nodes
                    .get(idx(c))
                    .is_some_and(|n| meets(&na.bounds, &n.bounds))
                {
                    push_stk(&mut stk, &mut sp, &mut ov, (ai, c));
                }
            }
        } else {
            for c in [na.b, na.a] {
                if bvh
                    .nodes
                    .get(idx(c))
                    .is_some_and(|n| meets(&n.bounds, &nb.bounds))
                {
                    push_stk(&mut stk, &mut sp, &mut ov, (c, bi));
                }
            }
        }
    }
}
fn slice_overlap(a: &[Box3], ab: Option<&Bvh>, b: &[Box3], bb: Option<&Bvh>) -> bool {
    if let Some(h) = bb
        && (a.len() <= b.len() || ab.is_none())
    {
        return a.iter().any(|x| bvh_any_hit(h, x));
    }
    if let Some(h) = ab {
        return b.iter().any(|x| bvh_any_hit(h, x));
    }
    a.iter().any(|x| b.iter().any(|y| x.meets(y, 0.0)))
}
pub(crate) fn broadphase(bodies: &[Body], allowed: f64) -> Vec<(usize, usize)> {
    let (mut all, mut items, mut boxes) = (
        Vec::new(),
        Vec::with_capacity(bodies.len()),
        Vec::with_capacity(bodies.len()),
    );
    for (i, body) in bodies.iter().enumerate() {
        let Some(w) = body.bounds() else { continue };
        let s = all.len();
        all.extend(body.leaves.iter().filter(|l| !l.cut).map(|l| l.bounds));
        let len = all.len() - s;
        if len == 0 {
            continue;
        }
        items.push((
            i,
            s,
            len,
            (len >= LEAF_BVH_MIN).then(|| build_bvh(all.get(s..s + len).unwrap_or(&[]))),
        ));
        boxes.push(Box3 {
            low: w.low,
            high: V3::new(
                interval::upper(w.high.x, allowed),
                interval::upper(w.high.y, allowed),
                interval::upper(w.high.z, allowed),
            ),
        });
    }
    let (bvh, mut out) = (build_bvh(&boxes), Vec::new());
    bvh_pairs(&bvh, &boxes, meets_pad, |i, j| {
        if let (Some(a), Some(b)) = (items.get(i), items.get(j))
            && slice_overlap(
                all.get(a.1..a.1 + a.2).unwrap_or(&[]),
                a.3.as_ref(),
                all.get(b.1..b.1 + b.2).unwrap_or(&[]),
                b.3.as_ref(),
            )
        {
            out.push((a.0.min(b.0), a.0.max(b.0)));
        }
    });
    out.sort_unstable();
    out
}

fn pairs(design: &Design, bodies: &[Body], judge: &Judge) -> Vec<Pair> {
    let jobs: Vec<_> = broadphase(bodies, ALLOWED)
        .into_iter()
        .filter_map(|(ai, bi)| Some(((ai, bodies.get(ai)?), (bi, bodies.get(bi)?))))
        .collect();
    let threads = &Threads::of(design);
    let cache = &mesh::Cache::new(bodies.len());
    let look = |((ai, a), (bi, b)): &((usize, &Body), (usize, &Body))| {
        let is_allowed = declared(design, &a.path, &b.path);
        let at = match check_met(a, b, threads) {
            Met::Hit(at) => at,
            Met::Clear => return None,
            Met::Missed => {
                if is_allowed || excused(a, b, &design.meets, threads) {
                    return None;
                }
                let (wide, other) = (opened(a, b, threads), opened(b, a, threads));
                let source = mesh::Source {
                    left_fresh: wide.is_some(),
                    right_fresh: other.is_some(),
                };
                let (left, right) = (wide.as_ref().unwrap_or(a), other.as_ref().unwrap_or(b));
                mesh::fallback((*ai, left), (*bi, right), cache, ALLOWED, source)?
            }
        };
        let clash = |teeth: bool, depth_mm: Option<f64>, escape: Option<String>| Clash {
            a: a.path.clone(),
            b: b.path.clone(),
            at: [at.x, at.y, at.z],
            depth_mm,
            escape,
            teeth,
        };
        if !is_allowed && !excused(a, b, &design.meets, threads) {
            let esc = arc_cad::Clash::from_bodies_with_margin(a, b, arc_cad::ESCAPE_MARGIN_MM)
                .and_then(|hit| hit.escape);
            let depth_mm = esc.map(|e| e.depth_mm);
            let escape = esc.map(|e| e.hint(&a.path));
            return Some(Pair {
                clash: clash(judge.mesh(a, b, threads), depth_mm, escape),
                hidden: None,
            });
        }
        let depth = deep(a, b);
        (!judge.fits(a, b, (depth, threads))).then(|| Pair {
            clash: clash(false, Some(depth), None),
            hidden: Some(depth),
        })
    };
    crate::pool::map_lpt(
        &jobs,
        |((_, a), (_, b))| a.leaves.len() + b.leaves.len(),
        look,
    )
    .into_iter()
    .flatten()
    .collect()
}

fn dsu_find(parent: &mut [usize], mut x: usize) -> usize {
    while let Some(&p) = parent.get(x)
        && p != x
    {
        let gp = parent.get(p).copied().unwrap_or(p);
        if let Some(slot) = parent.get_mut(x) {
            *slot = gp;
        }
        x = gp;
    }
    x
}

fn dsu_union(parent: &mut [usize], a: usize, b: usize) {
    let ra = dsu_find(parent, a);
    let rb = dsu_find(parent, b);
    if ra == rb {
        return;
    }
    let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
    if let Some(slot) = parent.get_mut(hi) {
        *slot = lo;
    }
}

fn loose(design: &Design, bodies: &[Body]) -> Vec<Note> {
    let items: Vec<_> = bodies
        .iter()
        .enumerate()
        .filter_map(|(idx, body)| Some((idx, body, body.bounds()?)))
        .collect();
    if items.len() <= 1 {
        return Vec::new();
    }
    let boxes: Vec<_> = items
        .iter()
        .map(|(_, _, b)| {
            let h = b.high;
            Box3 {
                low: b.low,
                high: V3::new(h.x + TOUCH, h.y + TOUCH, h.z + TOUCH),
            }
        })
        .collect();
    let bvh = build_bvh(&boxes);
    let mut candidates = Vec::new();
    bvh_pairs(&bvh, &boxes, meets_pad, |i, j| {
        if let (Some(a), Some(b)) = (items.get(i), items.get(j)) {
            candidates.push((a.0, b.0, a.1, b.1));
        }
    });
    let edges: Vec<_> = crate::pool::map_lpt(
        &candidates,
        |(_, _, a, b)| a.leaves.len() + b.leaves.len(),
        |&(ai, bi, a, b)| touch(a, b, TOUCH).then_some((ai, bi)),
    )
    .into_iter()
    .flatten()
    .collect();
    let mut parent: Vec<usize> = (0..bodies.len()).collect();
    for (ai, bi) in edges {
        dsu_union(&mut parent, ai, bi);
    }
    let mut groups: Vec<(_, Vec<_>)> = Vec::new();
    for (idx, body, _) in &items {
        let root = dsu_find(&mut parent, *idx);
        match groups.iter_mut().find(|(r, _)| *r == root) {
            Some((_, group)) => group.push(*body),
            None => groups.push((root, vec![*body])),
        }
    }
    let most = groups.iter().map(|(_, g)| g.len()).max().unwrap_or(0);
    let Some(main) = groups.iter().position(|(_, g)| g.len() == most) else {
        return Vec::new();
    };
    let anchor = groups.remove(main).1;
    let anchor = bodies
        .iter()
        .find(|body| anchor.iter().any(|known| known.path == body.path));
    groups
        .iter()
        .filter_map(|(_, group)| {
            let first = group.first()?;
            let more = match group.len() - 1 {
                0 => String::new(),
                more => format!(" and {more} more with it"),
            };
            Some(note(
                design,
                &first.path,
                format!(
                    "{}{more} touches nothing that reaches {}",
                    first.path,
                    anchor.map_or("", |body| body.path.as_str())
                ),
                "check `at`, `across` and `lift` of its join; parts that float are seldom meant",
            ))
        })
        .collect()
}

fn hidden(design: &Design, found: &[Pair]) -> Vec<Note> {
    let mut kept: Vec<_> = found
        .iter()
        .filter_map(|pair| Some((&pair.clash, pair.hidden?)))
        .collect();
    kept.sort_by(|one, two| two.1.total_cmp(&one.1));
    let more = kept.len().saturating_sub(SHOWN);
    let last = kept.len().min(SHOWN);
    let shown = kept.into_iter().take(SHOWN).enumerate();
    let notes = shown.map(|(index, (clash, depth))| {
        let [x, y, z] = clash.at;
        let rest = if more > 0 && index + 1 == last {
            format!("; {more} more pairs like this are less deep")
        } else {
            String::new()
        };
        note(
            design,
            &clash.a,
            format!(
                "only `overlap` lets {} and {} share space, {depth:.1} mm deep near [{x:.1}, {y:.1}, {z:.1}] mm: they are no teeth in mesh, no thread and no press fit{rest}",
                clash.a, clash.b
            ),
            "move or resize one and take it out of `overlap`; keep it only for a soft part that is squeezed",
        )
    });
    notes.collect()
}

pub(crate) fn look(design: &Design, bodies: &[Body]) -> Seen {
    look_in(design, bodies, &Yard::new(design, bodies))
}

pub(crate) fn look_in(design: &Design, bodies: &[Body], yard: &Yard<'_>) -> Seen {
    let (((mut crossed, mated), (found_a, found_b)), (found_c, (extra_notes, (b_f, bored)))) = join(
        || {
            join(
                || form::faults(design, bodies),
                || {
                    join(
                        || {
                            let (h_f, open) = hold::loose(design, bodies);
                            let (a_f, near) = apart(design, bodies);
                            let (l_f, located) = crate::ask::locate::located(design, bodies);
                            let mut t_f = crate::body::twice::twice(design, bodies);
                            t_f.extend(nuts(design, bodies));
                            let ridden = rides(design, bodies);
                            let located = if ridden.is_empty() {
                                located
                            } else {
                                Vec::new()
                            };
                            t_f.extend(ridden);
                            (h_f, open, a_f, near, l_f, located, t_f)
                        },
                        || {
                            let (r_f, unjudged) = crate::body::reach::reach(design, bodies, yard);
                            let lp_f = crate::body::loops::loops(design, bodies);
                            let (c_f, c_s) = crate::body::cast::cast(design, bodies);
                            let (ch_f, ch_s) = crate::gap::chain::chains(design, bodies);
                            (r_f, unjudged, lp_f, c_f, c_s, ch_f, ch_s)
                        },
                    )
                },
            )
        },
        || {
            join(
                || loose(design, bodies),
                || {
                    (
                        crate::ask::note::notes(design, bodies),
                        bores(design, bodies),
                    )
                },
            )
        },
    );
    let (h_f, open, a_f, near, l_f, located, t_f) = found_a;
    let (r_f, mut unjudged, lp_f, c_f, c_s, ch_f, ch_s) = found_b;
    for f in [h_f, a_f, l_f, t_f, lp_f, c_f, ch_f, r_f, b_f] {
        crossed.extend(f);
    }
    unjudged.extend(c_s);
    unjudged.extend(ch_s);
    let found = pairs(design, bodies, &Judge::new(design, mated));
    let allowed = found.iter().filter(|pair| pair.hidden.is_some()).count();
    let adrift = found_c.len();
    let mut notes = hidden(design, &found);
    for n in [extra_notes, open, near, located, found_c, bored] {
        notes.extend(n);
    }
    let clashes = found.into_iter().filter(|pair| pair.hidden.is_none());
    Seen {
        clashes: clashes.map(|pair| pair.clash).collect(),
        crossed,
        allowed,
        adrift,
        notes,
        open: unjudged,
    }
}

#[cfg(test)]
#[path = "clash.test.rs"]
mod tests;
