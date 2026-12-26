#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

const NS: u32 = u32::MAX;
const AT: f64 = 1e-9;
const NE: f64 = 1e-12;
type Ek = EvolutionKind;
type Ed = (u32, u32, Ek);
type Re<T> = Result<T, TopoNameError>;
type V3a = [f64; 3];
type Tid = TopoId;
type Sc = HistoryScratch;
type Res = Resolution;
type Fb = FallbackStatus;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct FeatureId(pub u32);
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct TopoId(pub u32);
impl TopoId {
    pub const NONE: Self = Self(NS);
    pub const fn is_valid(self) -> bool {
        self.0 != NS
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopoKind {
    Face,
    Edge,
    Vertex,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvolutionKind {
    Modified,
    Generated,
    Merged,
    Split,
    Deleted,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Del {
    No,
    Yes,
}

const fn rk(k: Ek) -> u8 {
    match k {
        Ek::Modified => 0,
        Ek::Generated => 1,
        Ek::Merged => 2,
        Ek::Split => 3,
        Ek::Deleted => 4,
    }
}
const fn ck(a: Ek, b: Ek) -> Ek {
    if rk(a) >= rk(b) { a } else { b }
}
fn uz(v: u32) -> Option<usize> {
    usize::try_from(v).ok()
}
fn u3(v: usize) -> Re<u32> {
    u32::try_from(v).map_err(|_err| TopoNameError::CapacityExceeded)
}
fn po(o: &mut Vec<u32>, n: usize) {
    o.push(u32::try_from(n).unwrap_or(NS));
}
fn single_res(t: TopoId, k: Ek) -> Resolution {
    if k == Ek::Merged {
        Resolution::MergedInto(t)
    } else {
        Resolution::Resolved(t)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum TopoNameError {
    #[error("empty")]
    EmptyTag,
    #[error("prefix")]
    InvalidPrefix,
    #[error("num")]
    InvalidFeatureNumber,
    #[error("segs")]
    InvalidSegmentCount,
    #[error("seg")]
    EmptySegment,
    #[error("cap")]
    CapacityExceeded,
    #[error("node")]
    NodeOutOfRange,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ParsedTag {
    pub feature: FeatureId,
    pub op: String,
    pub role: String,
    pub idx: Option<String>,
}
pub fn parse_tag(tag: &str) -> Re<ParsedTag> {
    if tag.is_empty() {
        return Err(TopoNameError::EmptyTag);
    }
    let mut it = tag.split(':');
    let n = it
        .next()
        .ok_or(TopoNameError::EmptyTag)?
        .strip_prefix('F')
        .ok_or(TopoNameError::InvalidPrefix)?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Err(TopoNameError::InvalidFeatureNumber);
    }
    let f = n
        .parse::<u32>()
        .map_err(|_err| TopoNameError::InvalidFeatureNumber)?;
    let (Some(op), Some(role)) = (it.next(), it.next()) else {
        return Err(TopoNameError::InvalidSegmentCount);
    };
    let idx = it.next();
    if it.next().is_some() {
        return Err(TopoNameError::InvalidSegmentCount);
    }
    if op.is_empty() || role.is_empty() || idx.is_some_and(str::is_empty) {
        return Err(TopoNameError::EmptySegment);
    }
    Ok(ParsedTag {
        feature: FeatureId(f),
        op: op.to_owned(),
        role: role.to_owned(),
        idx: idx.map(str::to_owned),
    })
}
pub fn format_tag_parts(feature: FeatureId, op: &str, role: &str, idx: Option<&str>) -> String {
    match idx {
        Some(s) => format!("F{}:{op}:{role}:{s}", feature.0),
        None => format!("F{}:{op}:{role}", feature.0),
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Ent {
    f: FeatureId,
    k: TopoKind,
    op: u32,
    role: u32,
    idx: u32,
}
#[derive(Clone, Debug, Default)]
pub struct TopoArena {
    segs: Vec<String>,
    smap: HashMap<String, u32>,
    ents: Vec<Ent>,
    owns: Vec<FeatureId>,
    by_e: HashMap<Ent, Tid>,
}
impl TopoArena {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_capacity(entities: usize, segments: usize) -> Self {
        Self {
            segs: Vec::with_capacity(segments),
            smap: HashMap::with_capacity(segments),
            ents: Vec::with_capacity(entities),
            owns: Vec::with_capacity(entities),
            by_e: HashMap::with_capacity(entities),
        }
    }
    pub fn len(&self) -> usize {
        self.ents.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ents.is_empty()
    }
    fn iseg(&mut self, s: &str) -> Re<u32> {
        if let Some(&id) = self.smap.get(s) {
            return Ok(id);
        }
        let id = u3(self.segs.len())?;
        if id == NS {
            return Err(TopoNameError::CapacityExceeded);
        }
        let ow = s.to_owned();
        self.segs.push(ow.clone());
        self.smap.insert(ow, id);
        Ok(id)
    }
    pub fn intern(&mut self, tag: &str, kind: TopoKind) -> Re<Tid> {
        let p = parse_tag(tag)?;
        self.intern_parts(p.feature, &p.op, &p.role, p.idx.as_deref(), kind)
    }
    pub fn intern_parts(
        &mut self,
        f: FeatureId,
        op: &str,
        role: &str,
        idx: Option<&str>,
        k: TopoKind,
    ) -> Re<Tid> {
        if op.is_empty() || role.is_empty() || idx.is_some_and(str::is_empty) {
            return Err(TopoNameError::EmptySegment);
        }
        let (oi, ri) = (self.iseg(op)?, self.iseg(role)?);
        let ii = match idx {
            Some(s) => self.iseg(s)?,
            None => NS,
        };
        let e = Ent {
            f,
            k,
            op: oi,
            role: ri,
            idx: ii,
        };
        if let Some(&id) = self.by_e.get(&e) {
            return Ok(id);
        }
        let r = u3(self.ents.len())?;
        if r == NS {
            return Err(TopoNameError::CapacityExceeded);
        }
        let id = TopoId(r);
        self.ents.push(e);
        self.owns.push(f);
        self.by_e.insert(e, id);
        Ok(id)
    }
    pub fn lookup(&self, tag: &str, kind: TopoKind) -> Option<Tid> {
        let p = parse_tag(tag).ok()?;
        let (op, role) = (*self.smap.get(&p.op)?, *self.smap.get(&p.role)?);
        let idx = match p.idx.as_deref() {
            Some(s) => *self.smap.get(s)?,
            None => NS,
        };
        self.by_e
            .get(&Ent {
                f: p.feature,
                k: kind,
                op,
                role,
                idx,
            })
            .copied()
    }
    pub fn made_by(&self, id: Tid) -> Option<FeatureId> {
        self.owns.get(uz(id.0)?).copied()
    }
    pub fn kind(&self, id: Tid) -> Option<TopoKind> {
        self.ents.get(uz(id.0)?).map(|e| e.k)
    }
    pub fn format_tag(&self, id: Tid) -> Option<String> {
        let e = self.ents.get(uz(id.0)?)?;
        let idx = if e.idx == NS {
            None
        } else {
            Some(self.segs.get(uz(e.idx)?)?.as_str())
        };
        Some(format_tag_parts(
            e.f,
            self.segs.get(uz(e.op)?)?,
            self.segs.get(uz(e.role)?)?,
            idx,
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resolution {
    Resolved(TopoId),
    SplitInto(Vec<TopoId>),
    MergedInto(TopoId),
    Deleted,
}

#[derive(Clone, Debug, Default)]
pub struct HistoryScratch {
    st: Vec<u32>,
    sl: Vec<u32>,
    ep: u32,
}
impl HistoryScratch {
    #[must_use]
    pub fn with_capacity(nodes: usize) -> Self {
        Self {
            st: vec![0; nodes],
            sl: vec![0; nodes],
            ep: 1,
        }
    }
    fn bump(&mut self, n: usize) {
        if self.st.len() < n {
            self.st.resize(n, 0);
            self.sl.resize(n, 0);
        }
        if self.ep == NS {
            self.st.fill(0);
            self.ep = 1;
        } else {
            self.ep += 1;
        }
    }
    fn rec(
        &mut self,
        u: usize,
        t: TopoId,
        k: Ek,
        rs: usize,
        ts: &mut Vec<TopoId>,
        ks: &mut Vec<Ek>,
    ) {
        let Some(sr) = self.st.get_mut(u) else { return };
        if *sr != self.ep {
            *sr = self.ep;
            if let Some(lr) = self.sl.get_mut(u) {
                *lr = u32::try_from(ts.len().saturating_sub(rs)).unwrap_or(0);
            }
            ts.push(t);
            ks.push(k);
        } else if let Some(&rl) = self.sl.get(u)
            && let Some(kr) = uz(rl).and_then(|r| ks.get_mut(rs.saturating_add(r)))
        {
            *kr = ck(*kr, k);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShapeHistoryBuilder {
    n: usize,
    edges: Vec<Ed>,
}
impl ShapeHistoryBuilder {
    #[must_use]
    pub fn new(node_count: usize) -> Self {
        Self {
            n: node_count,
            edges: Vec::new(),
        }
    }
    #[must_use]
    pub fn with_capacity(node_count: usize, cap: usize) -> Self {
        Self {
            n: node_count,
            edges: Vec::with_capacity(cap),
        }
    }
    pub fn record(&mut self, src: TopoId, dst: TopoId, kind: Ek) {
        if !src.is_valid() {
            return;
        }
        let tgt = if kind == Ek::Deleted {
            TopoId::NONE
        } else {
            dst
        };
        if let Some(su) = uz(src.0) {
            self.n = self.n.max(su.saturating_add(1));
        }
        if tgt.is_valid()
            && let Some(du) = uz(tgt.0)
        {
            self.n = self.n.max(du.saturating_add(1));
        }
        self.edges.push((src.0, tgt.0, kind));
    }
    pub fn record_deleted(&mut self, src: TopoId) {
        self.record(src, TopoId::NONE, Ek::Deleted);
    }
    #[must_use]
    pub fn build(mut self) -> ShapeHistoryCsr {
        self.edges
            .sort_unstable_by_key(|&(s, t, k)| (s, t, std::cmp::Reverse(rk(k))));
        let el = self.edges.len();
        let (mut off, mut ts, mut ks) = (
            Vec::with_capacity(self.n + 1),
            Vec::with_capacity(el),
            Vec::with_capacity(el),
        );
        off.push(0);
        let mut c = 0usize;
        for u in 0..self.n {
            let (mut live, mut del, mut lt) = (false, Del::No, NS);
            while let Some(&(s, t, k)) = self.edges.get(c) {
                if uz(s) != Some(u) {
                    break;
                }
                c += 1;
                if k == Ek::Deleted {
                    del = Del::Yes;
                    continue;
                }
                if !live || t != lt {
                    ts.push(TopoId(t));
                    ks.push(k);
                    lt = t;
                    live = true;
                }
            }
            if !live && del == Del::Yes {
                ts.push(TopoId::NONE);
                ks.push(Ek::Deleted);
            }
            po(&mut off, ts.len());
        }
        ShapeHistoryCsr {
            offsets: off,
            targets: ts,
            kinds: ks,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeHistoryCsr {
    offsets: Vec<u32>,
    targets: Vec<TopoId>,
    kinds: Vec<Ek>,
}
impl Default for ShapeHistoryCsr {
    fn default() -> Self {
        Self {
            offsets: vec![0],
            targets: Vec::new(),
            kinds: Vec::new(),
        }
    }
}

fn end_row(rs: usize, del: Del, ts: &mut Vec<TopoId>, ks: &mut Vec<Ek>) {
    let rl = ts.len().saturating_sub(rs);
    if rl == 0 && del == Del::Yes {
        ts.push(TopoId::NONE);
        ks.push(Ek::Deleted);
        return;
    }
    if rl <= 1 {
        return;
    }
    let (Some(a), Some(b)) = (ts.get_mut(rs..), ks.get_mut(rs..)) else {
        return;
    };
    for i in 1..a.len().min(b.len()) {
        let mut j = i;
        while j > 0 && a.get(j - 1).zip(a.get(j)).is_some_and(|(p, c)| p.0 > c.0) {
            a.swap(j - 1, j);
            b.swap(j - 1, j);
            j -= 1;
        }
    }
}

impl ShapeHistoryCsr {
    #[must_use]
    pub fn empty(node_count: usize) -> Self {
        Self {
            offsets: vec![0; node_count + 1],
            targets: Vec::new(),
            kinds: Vec::new(),
        }
    }
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }
    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.targets.len()
    }
    #[must_use]
    pub fn row_range(&self, node: usize) -> (usize, usize) {
        let (Some(&s), Some(&e)) = (
            self.offsets.get(node),
            self.offsets.get(node.saturating_add(1)),
        ) else {
            return (0, 0);
        };
        (uz(s).unwrap_or(0), uz(e).unwrap_or(0))
    }
    fn slices(&self, s: usize, e: usize) -> Option<(&[TopoId], &[Ek])> {
        Some((self.targets.get(s..e)?, self.kinds.get(s..e)?))
    }

    fn comp1(v: TopoId, k1: Ek, nx: &Self, ts: &mut Vec<TopoId>, ks: &mut Vec<Ek>) {
        if k1 == Ek::Deleted || !v.is_valid() {
            ts.push(TopoId::NONE);
            ks.push(Ek::Deleted);
            return;
        }
        let (b0, b1) = nx.row_range(uz(v.0).unwrap_or(usize::MAX));
        if b0 == b1 {
            ts.push(v);
            ks.push(k1);
        } else if b1 - b0 == 1 && nx.kinds.get(b0).copied() == Some(Ek::Deleted) {
            ts.push(TopoId::NONE);
            ks.push(Ek::Deleted);
        } else if let Some((a, b)) = nx.slices(b0, b1) {
            ts.extend_from_slice(a);
            ks.extend(b.iter().map(|&k2| ck(k1, k2)));
        }
    }

    fn compm(
        &self,
        a0: usize,
        a1: usize,
        nx: &Self,
        sc: &mut Sc,
        ts: &mut Vec<Tid>,
        ks: &mut Vec<Ek>,
    ) {
        let rs = ts.len();
        sc.bump(self.node_count().max(nx.node_count()));
        let mut del = Del::No;
        let Some((at, ak)) = self.slices(a0, a1) else {
            return;
        };
        for (&v, &k1) in at.iter().zip(ak) {
            if k1 == Ek::Deleted || !v.is_valid() {
                del = Del::Yes;
                continue;
            }
            let Some(vu) = uz(v.0) else { continue };
            let (b0, b1) = nx.row_range(vu);
            if b0 == b1 {
                sc.rec(vu, v, k1, rs, ts, ks);
                continue;
            }
            let Some((bt, bk)) = nx.slices(b0, b1) else {
                continue;
            };
            for (&w, &k2) in bt.iter().zip(bk) {
                if k2 == Ek::Deleted || !w.is_valid() {
                    del = Del::Yes;
                } else if let Some(wu) = uz(w.0) {
                    sc.rec(wu, w, ck(k1, k2), rs, ts, ks);
                }
            }
        }
        end_row(rs, del, ts, ks);
    }

    pub fn compose_into(&self, next: &Self, out: &mut Self, scratch: &mut Sc) {
        let (n, est) = (
            self.node_count().max(next.node_count()),
            self.targets.len().saturating_add(next.targets.len()),
        );
        out.offsets.clear();
        out.targets.clear();
        out.kinds.clear();
        out.offsets.reserve(n + 1);
        out.targets.reserve(est);
        out.kinds.reserve(est);
        out.offsets.push(0);
        scratch.bump(n);
        for u in 0..n {
            let (a0, a1) = self.row_range(u);
            match a1.saturating_sub(a0) {
                0 => {
                    let (b0, b1) = next.row_range(u);
                    if b0 < b1
                        && let Some((a, b)) = next.slices(b0, b1)
                    {
                        out.targets.extend_from_slice(a);
                        out.kinds.extend_from_slice(b);
                    }
                }
                1 => {
                    if let (Some(&v), Some(&k1)) = (self.targets.get(a0), self.kinds.get(a0)) {
                        Self::comp1(v, k1, next, &mut out.targets, &mut out.kinds);
                    }
                }
                _ => self.compm(a0, a1, next, scratch, &mut out.targets, &mut out.kinds),
            }
            po(&mut out.offsets, out.targets.len());
        }
    }

    #[must_use]
    pub fn compose(&self, next: &Self) -> Self {
        let (mut sc, mut out) = (
            HistoryScratch::with_capacity(self.node_count().max(next.node_count())),
            Self::default(),
        );
        self.compose_into(next, &mut out, &mut sc);
        out
    }

    #[must_use]
    pub fn compose_chain(layers: &[Self]) -> Self {
        let Some(first) = layers.first() else {
            return Self::default();
        };
        let mut sc =
            HistoryScratch::with_capacity(layers.iter().map(Self::node_count).max().unwrap_or(0));
        let (mut acc, mut nxt) = (first.clone(), Self::default());
        for l in layers.iter().skip(1) {
            acc.compose_into(l, &mut nxt, &mut sc);
            std::mem::swap(&mut acc, &mut nxt);
        }
        acc
    }

    fn walk(
        &self,
        start: usize,
        stk: &mut Vec<(TopoId, Ek)>,
        mut cb: impl FnMut(TopoId, Ek),
    ) -> Del {
        let (mut vis, mut del) = (vec![start], Del::No);
        stk.clear();
        let (s0, e0) = self.row_range(start);
        if let Some((a, b)) = self.slices(s0, e0) {
            stk.extend(a.iter().zip(b).map(|(&t, &k)| (t, k)));
        }
        while let Some((cur, k)) = stk.pop() {
            if k == Ek::Deleted || !cur.is_valid() {
                del = Del::Yes;
                continue;
            }
            let Some(cu) = uz(cur.0) else { continue };
            let (s, e) = self.row_range(cu);
            if s == e || vis.contains(&cu) {
                cb(cur, k);
                continue;
            }
            vis.push(cu);
            if let Some((a, b)) = self.slices(s, e) {
                stk.extend(a.iter().zip(b).map(|(&nt, &nk)| (nt, ck(k, nk))));
            }
        }
        del
    }

    #[must_use]
    pub fn compress(&self) -> Self {
        let n = self.node_count();
        let (mut sc, mut stk) = (HistoryScratch::with_capacity(n), Vec::new());
        let mut out = Self {
            offsets: Vec::with_capacity(n + 1),
            targets: Vec::with_capacity(self.targets.len()),
            kinds: Vec::with_capacity(self.kinds.len()),
        };
        out.offsets.push(0);
        for u in 0..n {
            let (s, e) = self.row_range(u);
            if s < e {
                let rs = out.targets.len();
                sc.bump(n);
                let del = self.walk(u, &mut stk, |t, k| {
                    if let Some(tu) = uz(t.0) {
                        sc.rec(tu, t, k, rs, &mut out.targets, &mut out.kinds);
                    }
                });
                end_row(rs, del, &mut out.targets, &mut out.kinds);
            }
            po(&mut out.offsets, out.targets.len());
        }
        out
    }

    #[must_use]
    pub fn resolve_all(&self, source: TopoId) -> Resolution {
        let Some(su) = uz(source.0) else {
            return Resolution::Deleted;
        };
        let (s0, e0) = self.row_range(su);
        if s0 == e0 {
            return Resolution::Resolved(source);
        }
        if e0 - s0 == 1
            && let (Some(&t), Some(&k)) = (self.targets.get(s0), self.kinds.get(s0))
        {
            if k == Ek::Deleted || !t.is_valid() {
                return Resolution::Deleted;
            }
            let (b0, b1) = self.row_range(uz(t.0).unwrap_or(usize::MAX));
            if b0 == b1 {
                return single_res(t, k);
            }
        }
        let (mut lv, mut stk) = (Vec::<(TopoId, Ek)>::new(), Vec::new());
        let del = self.walk(su, &mut stk, |t, k| {
            if let Some((_, p)) = lv.iter_mut().find(|(id, _)| *id == t) {
                *p = ck(*p, k);
            } else {
                lv.push((t, k));
            }
        });
        if lv.is_empty() {
            return if del == Del::Yes {
                Resolution::Deleted
            } else {
                Resolution::Resolved(source)
            };
        }
        lv.sort_unstable_by_key(|&(id, _)| id.0);
        if lv.len() == 1
            && let Some(&(t, k)) = lv.first()
        {
            return single_res(t, k);
        }
        Resolution::SplitInto(lv.into_iter().map(|(id, _)| id).collect())
    }

    #[must_use]
    pub fn resolve_batch(&self, sources: &[TopoId]) -> Vec<Resolution> {
        sources.iter().map(|&id| self.resolve_all(id)).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceForm {
    Planar,
    Curved,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceMeta {
    pub id: Tid,
    pub centroid: V3a,
    pub normal: V3a,
    pub area: f64,
    pub is_planar: FaceForm,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
    Z,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisEnd {
    Min,
    Max,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    Asc,
    Desc,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Selector {
    NormalAligned { dir: V3a, tol_cos: f64 },
    AxisExtremum { axis: Axis, end: AxisEnd },
    AreaRange { min: f64, max: f64 },
    MadeByFeature(FeatureId),
    And(Box<Selector>, Box<Selector>),
    Or(Box<Selector>, Box<Selector>),
    SortByAxis { axis: Axis, order: SortOrder },
}
const fn av(p: V3a, a: Axis) -> f64 {
    match a {
        Axis::X => p[0],
        Axis::Y => p[1],
        Axis::Z => p[2],
    }
}
fn dot(a: V3a, b: V3a) -> f64 {
    a[0].mul_add(b[0], a[1].mul_add(b[1], a[2] * b[2]))
}
fn nrm(a: V3a) -> f64 {
    dot(a, a).sqrt()
}
fn sel_c(cs: &[usize], fs: &[FaceMeta], sel: &Selector, ar: &TopoArena) -> Vec<usize> {
    let keep = |p: &dyn Fn(&FaceMeta) -> bool| {
        cs.iter()
            .copied()
            .filter(|&i| fs.get(i).is_some_and(p))
            .collect()
    };
    match sel {
        Selector::NormalAligned { dir, tol_cos } => {
            let dn = nrm(*dir);
            if !dn.is_finite() || dn <= NE || !tol_cos.is_finite() {
                return Vec::new();
            }
            keep(&|f| {
                let fl = nrm(f.normal);
                fl.is_finite() && fl > NE && dot(f.normal, *dir) / (fl * dn) >= *tol_cos
            })
        }
        Selector::AxisExtremum { axis, end } => {
            let Some(ex) = cs
                .iter()
                .filter_map(|&i| fs.get(i))
                .map(|f| av(f.centroid, *axis))
                .filter(|v| v.is_finite())
                .fold(None, |a: Option<f64>, v| {
                    Some(match (a, end) {
                        (None, _) => v,
                        (Some(c), AxisEnd::Min) => c.min(v),
                        (Some(c), AxisEnd::Max) => c.max(v),
                    })
                })
            else {
                return Vec::new();
            };
            keep(&|f| (av(f.centroid, *axis) - ex).abs() <= AT)
        }
        Selector::AreaRange { min, max } => {
            keep(&|f| f.area.is_finite() && f.area >= *min && f.area <= *max)
        }
        Selector::MadeByFeature(fid) => keep(&|f| ar.made_by(f.id) == Some(*fid)),
        Selector::And(l, r) => sel_c(&sel_c(cs, fs, l, ar), fs, r, ar),
        Selector::Or(l, r) => {
            let mut o = sel_c(cs, fs, l, ar);
            for i in sel_c(cs, fs, r, ar) {
                if !o.contains(&i) {
                    o.push(i);
                }
            }
            o
        }
        Selector::SortByAxis { axis, order } => {
            let mut o = cs.to_vec();
            o.sort_by(|&a, &b| {
                let d = fs
                    .get(a)
                    .map_or(0.0, |f| av(f.centroid, *axis))
                    .total_cmp(&fs.get(b).map_or(0.0, |f| av(f.centroid, *axis)));
                if *order == SortOrder::Asc {
                    d
                } else {
                    d.reverse()
                }
            });
            o
        }
    }
}
pub fn select_faces(faces: &[FaceMeta], selector: &Selector, arena: &TopoArena) -> Vec<Tid> {
    let all: Vec<usize> = (0..faces.len()).collect();
    sel_c(&all, faces, selector, arena)
        .into_iter()
        .filter_map(|i| faces.get(i).map(|f| f.id))
        .collect()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackStatus {
    Exact,
    SplitResolved,
    GeometricFallback,
    Lost,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FallbackResult {
    pub status: Fb,
    pub faces: Vec<Tid>,
}
pub fn resolve_with_fallback(
    id: Tid,
    history: &ShapeHistoryCsr,
    current_faces: &[FaceMeta],
    arena: &TopoArena,
    fallback: &Selector,
) -> FallbackResult {
    let has = |t: Tid| current_faces.iter().any(|f| f.id == t);
    match history.resolve_all(id) {
        Res::Resolved(t) | Res::MergedInto(t) if has(t) => {
            return FallbackResult {
                status: Fb::Exact,
                faces: vec![t],
            };
        }
        Res::SplitInto(ts) => {
            let live: Vec<Tid> = ts.into_iter().filter(|&t| has(t)).collect();
            if !live.is_empty() {
                return FallbackResult {
                    status: Fb::SplitResolved,
                    faces: live,
                };
            }
        }
        Res::Resolved(_) | Res::MergedInto(_) | Res::Deleted => {}
    }
    let found = select_faces(current_faces, fallback, arena);
    let status = if found.is_empty() {
        Fb::Lost
    } else {
        Fb::GeometricFallback
    };
    FallbackResult {
        status,
        faces: found,
    }
}

#[cfg(test)]
#[path = "topo_name.test.rs"]
mod tests;
