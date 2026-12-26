use std::collections::{BinaryHeap, HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_4, FRAC_PI_6, PI};

use super::group::{pitch_rank, push_unique_row};

pub(super) const ANGLES: [f64; 6] = [
    FRAC_PI_4, -FRAC_PI_4, FRAC_PI_6, -FRAC_PI_6, FRAC_PI_3, -FRAC_PI_3,
];
pub(super) const SCALES: [f64; 4] = [1.0, 0.72, 1.38, 1.72];
pub(super) const PHASES: [f64; 3] = [0.0, 0.5, 0.25];
pub(in crate::sheet::hatch) const TONE_COUNT: usize = ANGLES.len() * SCALES.len() * PHASES.len();

const ANGLE_TOL: f64 = 2.0 * PI / 180.0;
const CLOSE_ANGLE_TOL: f64 = 25.0 * PI / 180.0;
const PITCH_TOL: f64 = 0.085;
const BASE_TOUCH_EPS: f64 = 1.3;
const MAX_TOUCH_EPS: f64 = 8.0;
const MAX_CACHED_FINES: usize = 32;

pub(super) fn touch_eps(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        (BASE_TOUCH_EPS / scale).clamp(BASE_TOUCH_EPS * 0.5, MAX_TOUCH_EPS)
    } else {
        BASE_TOUCH_EPS
    }
}

pub(super) fn tone_indices(step: usize) -> (usize, usize, usize) {
    let slot = step % TONE_COUNT;
    (
        slot % ANGLES.len(),
        (slot / ANGLES.len()) % SCALES.len(),
        (slot / (ANGLES.len() * SCALES.len())) % PHASES.len(),
    )
}

pub(in crate::sheet) fn palette(step: usize) -> (f64, f64, f64) {
    let (ai, si, pi) = tone_indices(step);
    (
        ANGLES.get(ai).copied().unwrap_or(FRAC_PI_4),
        SCALES.get(si).copied().unwrap_or(1.0),
        PHASES.get(pi).copied().unwrap_or(0.0),
    )
}

pub(super) fn same_angle(a: f64, b: f64) -> bool {
    let diff = (a - b).rem_euclid(PI);
    diff.min(PI - diff) < ANGLE_TOL
}

pub(super) fn same_pitch(a: f64, b: f64) -> bool {
    let hi = a.max(b);
    hi > 0.0 && (a - b).abs() <= PITCH_TOL * hi
}

#[derive(Clone, Copy, Debug)]
struct HatchDir {
    angle: f64,
    cross: bool,
}

fn angle_clash(a: HatchDir, b: HatchDir) -> bool {
    same_angle(a.angle, b.angle)
        || (a.cross && same_angle(a.angle + FRAC_PI_2, b.angle))
        || (b.cross && same_angle(a.angle, b.angle + FRAC_PI_2))
}

pub(super) struct GroupMeta {
    pub(super) pitches: Vec<[f64; 4]>,
    pub(super) area: f64,
    pub(super) min_body: usize,
    pub(super) is_ring: bool,
    pub(super) cross: bool,
}

fn pitches_of(meta: Option<&GroupMeta>) -> &[[f64; 4]] {
    match meta.map(|m| m.pitches.as_slice()) {
        Some(pitches) if !pitches.is_empty() => pitches,
        _ => &SCALES_ROW,
    }
}

const SCALES_ROW: [[f64; 4]; 1] = [SCALES];

fn pitch_at(row: &[f64; 4], idx: usize) -> f64 {
    row.get(idx).copied().unwrap_or(1.0)
}

pub(super) fn push_pitches(dst: &mut Vec<[f64; 4]>, rows: &[[f64; 4]]) {
    for row in rows {
        push_unique_row(dst, *row);
    }
}

fn angle_sep(a: f64, b: f64) -> f64 {
    let diff = (a - b).rem_euclid(PI);
    diff.min(PI - diff)
}

fn close_angle_clash(a: HatchDir, b: HatchDir) -> bool {
    angle_sep(a.angle, b.angle) < CLOSE_ANGLE_TOL
        || (a.cross && angle_sep(a.angle + FRAC_PI_2, b.angle) < CLOSE_ANGLE_TOL)
        || (b.cross && angle_sep(a.angle, b.angle + FRAC_PI_2) < CLOSE_ANGLE_TOL)
}

fn better_conflict(next: (usize, usize, usize, f64), cur: (usize, usize, usize, f64)) -> bool {
    (next.0, next.1, next.2)
        .cmp(&(cur.0, cur.1, cur.2))
        .then_with(|| next.3.total_cmp(&cur.3))
        .is_lt()
}

fn tz_u8(x: u8) -> usize {
    match x.trailing_zeros() {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 5,
        6 => 6,
        _ => 7,
    }
}

fn f64_key(x: f64) -> u64 {
    let bits = x.to_bits();
    let mask = if (bits >> 63) != 0 {
        u64::MAX
    } else {
        1_u64 << 63
    };
    bits ^ mask
}

fn bump(slice: &mut [usize], idx: usize) {
    if let Some(s) = slice.get_mut(idx) {
        *s += 1;
    }
}

fn add_w(slice: &mut [f64], idx: usize, w: f64) {
    if let Some(s) = slice.get_mut(idx) {
        *s += w;
    }
}

struct ClashTables {
    angle: [u8; 24],
    close: [u8; 24],
    fine_id: Vec<usize>,
    nf: usize,
    pitch: Vec<u8>,
}

impl ClashTables {
    fn build(meta: &[GroupMeta]) -> Self {
        let mut angle = [0_u8; 24];
        let mut close = [0_u8; 24];
        for (idx, (am_slot, cm_slot)) in angle.iter_mut().zip(close.iter_mut()).enumerate() {
            let (oc, nc, na) = ((idx / 12) == 1, ((idx / 6) % 2) == 1, idx % 6);
            let nb = HatchDir {
                angle: ANGLES.get(na).copied().unwrap_or(FRAC_PI_4),
                cross: nc,
            };
            for (ca, &cand) in ANGLES.iter().enumerate() {
                let cd = HatchDir {
                    angle: cand,
                    cross: oc,
                };
                if angle_clash(cd, nb) {
                    *am_slot |= 1_u8 << ca;
                }
                if close_angle_clash(cd, nb) {
                    *cm_slot |= 1_u8 << ca;
                }
            }
        }
        let mut fmap: HashMap<[u64; 4], usize> = HashMap::new();
        let mut fvals: Vec<[f64; 4]> = Vec::new();
        let mut fine_id = vec![usize::MAX; meta.len()];
        for (m, slot) in meta.iter().zip(fine_id.iter_mut()) {
            if let [only] = *pitches_of(Some(m)) {
                let key = only.map(f64::to_bits);
                *slot = *fmap.entry(key).or_insert_with(|| {
                    let n = fvals.len();
                    fvals.push(only);
                    n
                });
            }
        }
        let nf = fvals.len();
        let mut pitch = Vec::new();
        if nf <= MAX_CACHED_FINES {
            pitch.resize(nf * nf * 4, 0);
            for (i, pa) in fvals.iter().enumerate() {
                for (j, pb) in fvals.iter().enumerate() {
                    let base = (i * nf + j) * 4;
                    for ns in 0..4 {
                        let gb = pitch_at(pb, ns);
                        let mut pm = 0_u8;
                        for cs in 0..4 {
                            if same_pitch(pitch_at(pa, cs), gb) {
                                pm |= 1_u8 << cs;
                            }
                        }
                        if let Some(s) = pitch.get_mut(base + ns) {
                            *s = pm;
                        }
                    }
                }
            }
        }
        Self {
            angle,
            close,
            fine_id,
            nf,
            pitch,
        }
    }

    fn ang(&self, oc: usize, nc: usize, na: usize) -> u8 {
        self.angle.get((oc * 2 + nc) * 6 + na).copied().unwrap_or(0)
    }

    fn cls(&self, oc: usize, nc: usize, na: usize) -> u8 {
        self.close.get((oc * 2 + nc) * 6 + na).copied().unwrap_or(0)
    }

    fn pit(&self, gid: usize, nb: usize, meta: &[GroupMeta], ns: usize) -> u8 {
        if self.nf <= MAX_CACHED_FINES
            && let (Some(&fi), Some(&fj)) = (self.fine_id.get(gid), self.fine_id.get(nb))
            && fi != usize::MAX
            && fj != usize::MAX
        {
            return self
                .pitch
                .get((fi * self.nf + fj) * 4 + ns)
                .copied()
                .unwrap_or(0);
        }
        let (pa, pb) = (pitches_of(meta.get(gid)), pitches_of(meta.get(nb)));
        let mut pm = 0_u8;
        for cs in 0..4 {
            if pa.iter().any(|x| {
                pb.iter()
                    .any(|y| same_pitch(pitch_at(x, cs), pitch_at(y, ns)))
            }) {
                pm |= 1_u8 << cs;
            }
        }
        pm
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct SatKey {
    sat_a: u32,
    sat_p: usize,
    deg: usize,
    area: u64,
    rev_body: usize,
    gid: usize,
}

enum PairTracker {
    Bit64(Vec<u64>),
    Sets(Vec<HashSet<usize>>),
}

impl PairTracker {
    fn new(n: usize, nb: usize) -> Self {
        if nb.saturating_mul(6) <= 64 {
            Self::Bit64(vec![0_u64; n])
        } else {
            Self::Sets(vec![HashSet::new(); n])
        }
    }

    fn insert(&mut self, node: usize, key: usize) -> usize {
        match self {
            Self::Bit64(masks) => {
                if key < 64
                    && let Some(m) = masks.get_mut(node)
                    && (*m & (1_u64 << key)) == 0
                {
                    *m |= 1_u64 << key;
                    return 1;
                }
                0
            }
            Self::Sets(sets) => sets.get_mut(node).map_or(0, |s| usize::from(s.insert(key))),
        }
    }
}

struct PairBuckets {
    offs: Vec<usize>,
    ids: Vec<usize>,
    count: usize,
}

impl PairBuckets {
    fn build(meta: &[GroupMeta]) -> Self {
        let mut map: HashMap<u64, usize> = HashMap::new();
        let mut offs = Vec::with_capacity(meta.len() * 4 + 1);
        let mut ids = Vec::with_capacity(meta.len() * 4);
        for m in meta {
            for sc_i in 0..4 {
                offs.push(ids.len());
                for row in pitches_of(Some(m)) {
                    let bits = (pitch_at(row, sc_i) * 100.0).round().to_bits();
                    let next = map.len();
                    ids.push(*map.entry(bits).or_insert(next));
                }
            }
        }
        offs.push(ids.len());
        Self {
            offs,
            ids,
            count: map.len(),
        }
    }

    fn slice(&self, gid: usize, si: usize) -> &[usize] {
        let i = gid * 4 + si;
        match (self.offs.get(i), self.offs.get(i + 1)) {
            (Some(&a), Some(&b)) => self.ids.get(a..b).unwrap_or(&[]),
            _ => &[],
        }
    }
}

type Conflict = (usize, usize, usize, f64);

struct EvalOut {
    best_tone: usize,
    best_c: Conflict,
    cur_c: Conflict,
}

struct Tallies {
    same_ang: [usize; 6],
    ang_w: [f64; 6],
    close_w: [f64; 6],
    same_pit: [usize; 4],
    same_pair: [usize; 24],
    pair_w: [f64; 24],
    same_tup: [usize; 72],
}

impl Tallies {
    const fn new() -> Self {
        Self {
            same_ang: [0; 6],
            ang_w: [0.0; 6],
            close_w: [0.0; 6],
            same_pit: [0; 4],
            same_pair: [0; 24],
            pair_w: [0.0; 24],
            same_tup: [0; 72],
        }
    }
    fn record(&mut self, am: u8, cm: u8, pm: u8, w: f64, nb_p: usize) {
        let mut ma = am;
        while ma != 0 {
            let a = tz_u8(ma);
            ma &= ma - 1;
            bump(&mut self.same_ang, a);
            add_w(&mut self.ang_w, a, w);
            let mut mp = pm;
            while mp != 0 {
                let s = tz_u8(mp);
                mp &= mp - 1;
                let i24 = a * 4 + s;
                bump(&mut self.same_pair, i24);
                add_w(&mut self.pair_w, i24, w);
                bump(&mut self.same_tup, i24 * 3 + nb_p);
            }
        }
        let mut mc = cm & 0b11_1100;
        while mc != 0 {
            let a = tz_u8(mc);
            mc &= mc - 1;
            add_w(&mut self.close_w, a, w);
        }
        let mut mp = pm;
        while mp != 0 {
            let s = tz_u8(mp);
            mp &= mp - 1;
            bump(&mut self.same_pit, s);
        }
    }

    fn finish(&self, cur_tone: usize, ring_flag: usize) -> EvalOut {
        let mut best_tone = 0_usize;
        let mut best_key = (
            (usize::MAX, usize::MAX, usize::MAX),
            (u64::MAX, u64::MAX, usize::MAX, u64::MAX),
            (usize::MAX, usize::MAX, usize::MAX, usize::MAX, usize::MAX),
        );
        let mut best_c = (usize::MAX, usize::MAX, usize::MAX, f64::MAX);
        for tone in 0..TONE_COUNT {
            let (a, s, p) = tone_indices(tone);
            let i24 = a * 4 + s;
            let sp = self.same_pair.get(i24).copied().unwrap_or(0);
            let sa = self.same_ang.get(a).copied().unwrap_or(0);
            let fb = usize::from(a >= 2);
            let cw = if fb > 0 {
                self.close_w.get(a).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            let want_phase = usize::from(fb > 0 && s != 0);
            let key = (
                (sa, sp, self.same_tup.get(i24 * 3 + p).copied().unwrap_or(0)),
                (
                    f64_key(self.ang_w.get(a).copied().unwrap_or(0.0)),
                    f64_key(self.pair_w.get(i24).copied().unwrap_or(0.0)),
                    fb,
                    f64_key(cw),
                ),
                (
                    self.same_pit.get(s).copied().unwrap_or(0),
                    usize::from(s >= 3),
                    usize::from(p != want_phase),
                    if ring_flag == 1 { pitch_rank(s) } else { 0 },
                    tone,
                ),
            );
            if tone == 0 || key < best_key {
                best_key = key;
                best_tone = tone;
                best_c = (sa, sp, fb, cw);
            }
        }
        let (ca, cs, _) = tone_indices(cur_tone);
        let cfb = usize::from(ca >= 2);
        let cur_c = (
            self.same_ang.get(ca).copied().unwrap_or(0),
            self.same_pair.get(ca * 4 + cs).copied().unwrap_or(0),
            cfb,
            if cfb > 0 {
                self.close_w.get(ca).copied().unwrap_or(0.0)
            } else {
                0.0
            },
        );
        EvalOut {
            best_tone,
            best_c,
            cur_c,
        }
    }
}

fn eval_node(
    gid: usize,
    cur_tone: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &[Option<usize>],
    tables: &ClashTables,
) -> EvalOut {
    let own = meta.get(gid);
    let oc = usize::from(own.is_some_and(|m| m.cross));
    let ring = usize::from(own.is_some_and(|m| m.is_ring));
    let mut tallies = Tallies::new();
    for &nb in group_adj.get(gid).into_iter().flatten() {
        let Some(seen) = assigned.get(nb).copied().flatten() else {
            continue;
        };
        let nb_m = meta.get(nb);
        let nc = usize::from(nb_m.is_some_and(|m| m.cross));
        let (na, ns, np) = tone_indices(seen);
        let w = nb_m.map_or(1.0, |m| m.area.max(1.0));
        tallies.record(
            tables.ang(oc, nc, na),
            tables.cls(oc, nc, na),
            tables.pit(gid, nb, meta, ns),
            w,
            np,
        );
    }
    tallies.finish(cur_tone, ring)
}

fn repair_pair(
    gid: usize,
    cur_tone: usize,
    meta: &[GroupMeta],
    group_adj: &[Vec<usize>],
    assigned: &mut [Option<usize>],
    tables: &ClashTables,
) -> bool {
    let len = group_adj.get(gid).map_or(0, Vec::len);
    let oc = usize::from(meta.get(gid).is_some_and(|m| m.cross));
    let (ca, _, _) = tone_indices(cur_tone);
    for idx in 0..len {
        let Some(&nb) = group_adj.get(gid).and_then(|r| r.get(idx)) else {
            continue;
        };
        if nb == gid {
            continue;
        }
        let Some(nt) = assigned.get(nb).copied().flatten() else {
            continue;
        };
        let nc = usize::from(meta.get(nb).is_some_and(|m| m.cross));
        let (na, _, _) = tone_indices(nt);
        if (tables.ang(oc, nc, na) & (1_u8 << ca)) == 0 {
            continue;
        }
        let nev = eval_node(nb, nt, meta, group_adj, assigned, tables);
        if nev.best_tone == nt {
            continue;
        }
        if let Some(s) = assigned.get_mut(nb) {
            *s = Some(nev.best_tone);
        }
        let gev = eval_node(gid, cur_tone, meta, group_adj, assigned, tables);
        let (oa, na_c) = (nev.cur_c.0 + gev.cur_c.0, nev.best_c.0 + gev.best_c.0);
        let (op, np) = (nev.cur_c.1 + gev.cur_c.1, nev.best_c.1 + gev.best_c.1);
        if na_c < oa || (na_c == oa && np < op) {
            if let Some(s) = assigned.get_mut(gid) {
                *s = Some(gev.best_tone);
            }
            return true;
        }
        if let Some(s) = assigned.get_mut(nb) {
            *s = Some(nt);
        }
    }
    false
}

pub(super) fn solve_groups(meta: &[GroupMeta], group_adj: &[Vec<usize>]) -> Vec<Option<usize>> {
    let count = meta.len();
    let mut assigned: Vec<Option<usize>> = vec![None; count];
    if count == 0 {
        return assigned;
    }
    let tables = ClashTables::build(meta);
    let buckets = PairBuckets::build(meta);
    let mut pairs = PairTracker::new(count, buckets.count);
    let mut sat_mask = vec![0_u8; count];
    let mut sat_a = vec![0_u32; count];
    let mut sat_p = vec![0_usize; count];
    let mut heap = BinaryHeap::with_capacity(count.saturating_mul(2));
    for (gid, m) in meta.iter().enumerate() {
        heap.push(SatKey {
            sat_a: 0,
            sat_p: 0,
            deg: group_adj.get(gid).map_or(0, Vec::len),
            area: f64_key(m.area),
            rev_body: usize::MAX - m.min_body,
            gid,
        });
    }
    while let Some(top) = heap.pop() {
        let gid = top.gid;
        if assigned.get(gid).copied().flatten().is_some() {
            continue;
        }
        let choice = eval_node(gid, 0, meta, group_adj, &assigned, &tables).best_tone;
        if let Some(s) = assigned.get_mut(gid) {
            *s = Some(choice);
        }
        let (ca, cs, _) = tone_indices(choice);
        let oc = usize::from(meta.get(gid).is_some_and(|m| m.cross));
        let pids = buckets.slice(gid, cs);
        let base = ca.saturating_mul(buckets.count);
        for &nb in group_adj.get(gid).into_iter().flatten() {
            if nb >= count || assigned.get(nb).copied().flatten().is_some() {
                continue;
            }
            let Some(nb_m) = meta.get(nb) else {
                continue;
            };
            let nc = usize::from(nb_m.cross);
            let old_a = sat_a.get(nb).copied().unwrap_or(0);
            let old_p = sat_p.get(nb).copied().unwrap_or(0);
            let mut new_a = old_a;
            if let Some(mask) = sat_mask.get_mut(nb) {
                *mask |= tables.ang(nc, oc, ca);
                new_a = mask.count_ones();
            }
            if let Some(s) = sat_a.get_mut(nb) {
                *s = new_a;
            }
            let added: usize = pids.iter().map(|&bid| pairs.insert(nb, base + bid)).sum();
            let new_p = old_p + added;
            if let Some(s) = sat_p.get_mut(nb) {
                *s = new_p;
            }
            if new_a > old_a || new_p > old_p {
                heap.push(SatKey {
                    sat_a: new_a,
                    sat_p: new_p,
                    deg: group_adj.get(nb).map_or(0, Vec::len),
                    area: f64_key(nb_m.area),
                    rev_body: usize::MAX - nb_m.min_body,
                    gid: nb,
                });
            }
        }
    }
    for _ in 0..16 {
        let mut improved = false;
        for gid in 0..count {
            let Some(cur) = assigned.get(gid).copied().flatten() else {
                continue;
            };
            let ev = eval_node(gid, cur, meta, group_adj, &assigned, &tables);
            if (ev.cur_c.0, ev.cur_c.1, ev.cur_c.2) == (0, 0, 0) {
                continue;
            }
            if better_conflict(ev.best_c, ev.cur_c) {
                if let Some(s) = assigned.get_mut(gid) {
                    *s = Some(ev.best_tone);
                }
                improved = true;
            } else if ev.cur_c.0 > 0
                && repair_pair(gid, cur, meta, group_adj, &mut assigned, &tables)
            {
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
    assigned
}

#[cfg(test)]
#[path = "solve.test.rs"]
mod tests;
