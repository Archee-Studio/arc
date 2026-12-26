use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use super::page::{Mark, Step};
use crate::flat::P2;

const QUANT: f64 = 100.0;
const THICK_CUT: f64 = 0.35;

#[derive(Default)]
struct DedupHash(u64);

impl Hasher for DedupHash {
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

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    fn write_u8(&mut self, value: u8) {
        self.write_u64(u64::from(value));
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(u64::try_from(value).unwrap_or(u64::MAX));
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<DedupHash>>;

type Pt = (u64, u64);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Loop {
    Open,
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Seg {
    Line(Pt),
    Curve(Pt, Pt, Pt),
}

#[derive(PartialEq, Eq, Hash)]
enum PathKey {
    Pair {
        clip: u32,
        shade: u32,
        a: Pt,
        b: Pt,
    },
    Full {
        clip: u32,
        shade: u32,
        kind: Loop,
        len: usize,
        start: Pt,
        segs: Vec<Seg>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct EdgeKey {
    clip: u32,
    shade: u32,
    a: Pt,
    b: Pt,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    tier: u8,
    weight: u64,
}

#[derive(Clone, Copy)]
struct Owner {
    mark: usize,
    ord: usize,
    rank: Rank,
}

enum Outcome {
    Skip,
    Keep,
    Trim(Vec<Step>),
}

fn order(value: f64) -> Option<u64> {
    if !value.is_finite() {
        return None;
    }
    let bits = value.to_bits();
    Some(if (bits >> 63) != 0 {
        !bits
    } else {
        bits ^ (1_u64 << 63)
    })
}

fn qval(value: f64) -> Option<u64> {
    if !value.is_finite() {
        return None;
    }
    let rounded = (value * QUANT).round();
    order(if rounded.abs() < 0.5 { 0.0 } else { rounded })
}

fn qpt(p: P2) -> Option<Pt> {
    Some((qval(p.x)?, qval(p.y)?))
}

fn edge_key(clip: u32, shade: u32, a: P2, b: P2) -> Option<EdgeKey> {
    let (qa, qb) = (qpt(a)?, qpt(b)?);
    if qa == qb {
        return None;
    }
    let (p0, p1) = if qa <= qb { (qa, qb) } else { (qb, qa) };
    Some(EdgeKey {
        clip,
        shade,
        a: p0,
        b: p1,
    })
}

fn rank_of(width: f64, dash: &[f64]) -> Rank {
    let tier = if dash.is_empty() && width >= THICK_CUT {
        3
    } else if dash.len() == 2 {
        2
    } else if dash.is_empty() {
        1
    } else {
        0
    };
    Rank {
        tier,
        weight: order(width.max(0.0)).unwrap_or(0),
    }
}

fn rotate(ring: &[Pt]) -> Option<(Pt, Vec<Seg>)> {
    let (min_idx, &start) = ring.iter().enumerate().min_by_key(|&(_, pt)| pt)?;
    let segs = ring
        .iter()
        .cycle()
        .skip(min_idx + 1)
        .take(ring.len())
        .map(|&p| Seg::Line(p))
        .collect();
    Some((start, segs))
}

fn reverse(start: Pt, segs: &[Seg]) -> (Pt, Vec<Seg>) {
    let mut ends = Vec::with_capacity(segs.len() + 1);
    ends.push(start);
    for seg in segs {
        ends.push(match *seg {
            Seg::Line(p) | Seg::Curve(_, _, p) => p,
        });
    }
    let head = ends.last().copied().unwrap_or(start);
    let rev = segs
        .iter()
        .zip(ends.iter())
        .rev()
        .map(|(seg, &prev)| match *seg {
            Seg::Line(_) => Seg::Line(prev),
            Seg::Curve(c1, c2, _) => Seg::Curve(c2, c1, prev),
        })
        .collect();
    (head, rev)
}

fn path_key(clip: u32, shade: u32, steps: &[Step]) -> Option<PathKey> {
    if let [Step::Move(first), Step::Line(second)] = *steps {
        let qa = qpt(first)?;
        let qb = qpt(second)?;
        if qa == qb {
            return None;
        }
        let (a, b) = if qa <= qb { (qa, qb) } else { (qb, qa) };
        return Some(PathKey::Pair { clip, shade, a, b });
    }
    let (&Step::Move(first), rest) = steps.split_first()? else {
        return None;
    };
    let start = qpt(first)?;
    let (mut cur, mut kind, mut straight) = (start, Loop::Open, true);
    let mut segs = Vec::with_capacity(rest.len());
    for (idx, step) in rest.iter().enumerate() {
        match *step {
            Step::Move(_) => return None,
            Step::Line(p) => {
                cur = qpt(p)?;
                segs.push(Seg::Line(cur));
            }
            Step::Curve(a, b, p) => {
                cur = qpt(p)?;
                segs.push(Seg::Curve(qpt(a)?, qpt(b)?, cur));
                straight = false;
            }
            Step::Close => {
                if idx + 1 != rest.len() {
                    return None;
                }
                kind = Loop::Closed;
                if cur != start {
                    segs.push(Seg::Line(start));
                }
            }
        }
    }
    if segs.is_empty() || matches!(segs.as_slice(), [Seg::Line(end)] if *end == start) {
        return None;
    }
    let (head, body) = if kind == Loop::Closed && straight {
        let mut ring = Vec::with_capacity(segs.len());
        ring.push(start);
        for seg in &segs {
            if let Seg::Line(p) = *seg {
                ring.push(p);
            }
        }
        if ring.last() == ring.first() {
            ring.pop();
        }
        if ring.len() < 2 {
            return None;
        }
        let fwd = rotate(&ring)?;
        ring.reverse();
        let rev = rotate(&ring)?;
        if fwd <= rev { fwd } else { rev }
    } else {
        let rev = reverse(start, &segs);
        let fwd = (start, segs);
        if fwd <= rev { fwd } else { rev }
    };
    Some(PathKey::Full {
        clip,
        shade,
        kind,
        len: body.len(),
        start: head,
        segs: body,
    })
}

fn straight_finite(steps: &[Step]) -> bool {
    let mut any = false;
    for step in steps {
        match *step {
            Step::Move(p) => {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return false;
                }
            }
            Step::Line(p) => {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return false;
                }
                any = true;
            }
            Step::Close => any = true,
            Step::Curve(_, _, _) => return false,
        }
    }
    any
}

fn walk_edges(steps: &[Step], mut visit: impl FnMut(usize, P2, P2)) {
    let (mut start, mut cur, mut ord) = (None, None, 0_usize);
    for step in steps {
        match *step {
            Step::Move(p) => {
                start = Some(p);
                cur = Some(p);
            }
            Step::Line(p) => {
                if let Some(a) = cur {
                    visit(ord, a, p);
                    ord += 1;
                }
                cur = Some(p);
            }
            Step::Close => {
                if let (Some(a), Some(b)) = (cur, start) {
                    visit(ord, a, b);
                    ord += 1;
                }
                cur = start;
            }
            Step::Curve(_, _, _) => cur = None,
        }
    }
}

fn edge_kept(
    edges: &FastMap<EdgeKey, Owner>,
    (clip, shade): (u32, u32),
    idx: usize,
    ord: usize,
    a: P2,
    b: P2,
) -> bool {
    let Some(key) = edge_key(clip, shade, a, b) else {
        return true;
    };
    matches!(edges.get(&key), Some(o) if o.mark == idx && o.ord == ord)
}

fn trim(steps: &[Step], epoch: (u32, u32), idx: usize, edges: &FastMap<EdgeKey, Owner>) -> Outcome {
    let mut dropped = false;
    walk_edges(steps, |ord, a, b| {
        if !edge_kept(edges, epoch, idx, ord, a, b) {
            dropped = true;
        }
    });
    if !dropped {
        return Outcome::Keep;
    }
    let (mut out, mut cont, mut kept) = (Vec::new(), false, 0_usize);
    walk_edges(steps, |ord, a, b| {
        if edge_kept(edges, epoch, idx, ord, a, b) {
            if !cont {
                out.push(Step::Move(a));
            }
            out.push(Step::Line(b));
            cont = true;
            kept += 1;
        } else {
            cont = false;
        }
    });
    if kept == 0 {
        Outcome::Skip
    } else {
        Outcome::Trim(out)
    }
}

fn resolve(marks: &[Mark]) -> Vec<Outcome> {
    let mut outcomes: Vec<Outcome> = (0..marks.len()).map(|_| Outcome::Keep).collect();
    let mut epochs = vec![(0_u32, 0_u32); marks.len()];
    let mut seen: FastMap<PathKey, (usize, Rank)> =
        FastMap::with_capacity_and_hasher(marks.len(), BuildHasherDefault::default());
    let (mut clips, mut next_clip, mut shade) = (vec![0_u32], 0_u32, 0_u32);
    for (idx, mark) in marks.iter().enumerate() {
        match mark {
            Mark::Clip(_) => {
                next_clip = next_clip.saturating_add(1);
                clips.push(next_clip);
            }
            Mark::Free if clips.len() > 1 => {
                clips.pop();
            }
            Mark::Shade { .. } => shade = shade.saturating_add(1),
            Mark::Line { steps, width, dash } => {
                let clip = clips.last().copied().unwrap_or(0);
                if let Some(slot) = epochs.get_mut(idx) {
                    *slot = (clip, shade);
                }
                let Some(key) = path_key(clip, shade, steps) else {
                    continue;
                };
                let rank = rank_of(*width, dash);
                match seen.get_mut(&key) {
                    Some((prev, best)) if rank > *best => {
                        if let Some(slot) = outcomes.get_mut(*prev) {
                            *slot = Outcome::Skip;
                        }
                        *prev = idx;
                        *best = rank;
                    }
                    Some(_) => {
                        if let Some(slot) = outcomes.get_mut(idx) {
                            *slot = Outcome::Skip;
                        }
                    }
                    None => {
                        seen.insert(key, (idx, rank));
                    }
                }
            }
            _ => {}
        }
    }
    let mut edges: FastMap<EdgeKey, Owner> =
        FastMap::with_capacity_and_hasher(marks.len(), BuildHasherDefault::default());
    for (idx, mark) in marks.iter().enumerate() {
        let Mark::Line { steps, width, dash } = mark else {
            continue;
        };
        if !matches!(outcomes.get(idx), Some(Outcome::Keep)) || !straight_finite(steps) {
            continue;
        }
        let (clip, sh) = epochs.get(idx).copied().unwrap_or((0, 0));
        let rank = rank_of(*width, dash);
        walk_edges(steps, |ord, a, b| {
            let Some(key) = edge_key(clip, sh, a, b) else {
                return;
            };
            let owner = Owner {
                mark: idx,
                ord,
                rank,
            };
            match edges.get_mut(&key) {
                Some(prev) if rank > prev.rank => *prev = owner,
                Some(_) => {}
                None => {
                    edges.insert(key, owner);
                }
            }
        });
    }
    for (idx, mark) in marks.iter().enumerate() {
        let Mark::Line { steps, .. } = mark else {
            continue;
        };
        if !matches!(outcomes.get(idx), Some(Outcome::Keep)) || !straight_finite(steps) {
            continue;
        }
        let epoch = epochs.get(idx).copied().unwrap_or((0, 0));
        if let Some(slot) = outcomes.get_mut(idx) {
            *slot = trim(steps, epoch, idx, &edges);
        }
    }
    outcomes
}

pub(super) struct Plan(Vec<Outcome>);

pub(super) fn plan(marks: &[Mark]) -> Plan {
    Plan(resolve(marks))
}

pub(super) fn each_planned(marks: &[Mark], planned: &Plan, mut visit: impl FnMut(&Mark)) {
    for (mark, outcome) in marks.iter().zip(&planned.0) {
        match outcome {
            Outcome::Skip => {}
            Outcome::Keep => visit(mark),
            Outcome::Trim(steps) => {
                if let Mark::Line { width, dash, .. } = mark {
                    visit(&Mark::Line {
                        steps: steps.clone(),
                        width: *width,
                        dash: dash.clone(),
                    });
                } else {
                    visit(mark);
                }
            }
        }
    }
}

pub(super) fn each(marks: &[Mark], visit: impl FnMut(&Mark)) {
    each_planned(marks, &plan(marks), visit);
}

#[cfg(test)]
#[path = "dedup.test.rs"]
mod tests;
