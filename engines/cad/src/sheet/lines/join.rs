use std::f64::consts::PI;

use super::COL_NEAR;
use crate::flat::{P2, cell_coord};

const ANG_BINS: i64 = 1024;
const EMPTY_SLOT: u32 = u32::MAX;
const DIRECT_LIMIT: usize = 32;
const MAX_PROBE_CELLS: i64 = 128;
const FX_MUL: u64 = 0x517c_c1b7_2722_0a95;

type WrapRange = ((i64, i64), (i64, i64));

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    Extend,
    Mark,
    Flush,
}

impl End {
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Extend, _) | (_, Self::Extend) => Self::Extend,
            (Self::Mark, _) | (_, Self::Mark) => Self::Mark,
            _ => Self::Flush,
        }
    }
}

pub(super) struct Seg {
    pub(super) a: P2,
    pub(super) b: P2,
    pub(super) ends: (End, End),
}

pub(super) type Span = (f64, f64, End, End);

pub(super) struct Row {
    pub(super) at: P2,
    pub(super) way: P2,
    pub(super) spans: Vec<Span>,
}

struct RowMeta {
    row: Row,
    normal: P2,
}

#[derive(Clone, Copy)]
struct Bucket {
    ka: i64,
    kb: i64,
    head: u32,
    tail: u32,
}

struct RowGrid {
    cx: f64,
    cy: f64,
    ang_step: f64,
    off_step: f64,
    mask: usize,
    table: Vec<Bucket>,
    next: Vec<u32>,
}

fn hash_cell(ka: i64, kb: i64) -> u64 {
    let ha = u64::from_ne_bytes(ka.to_ne_bytes());
    let hb = u64::from_ne_bytes(kb.to_ne_bytes());
    (ha.wrapping_mul(FX_MUL).rotate_left(17) ^ hb).wrapping_mul(FX_MUL)
}

fn row_matches(meta: &RowMeta, a: P2, b: P2) -> bool {
    let oa = P2::new(a.x - meta.row.at.x, a.y - meta.row.at.y)
        .dot(meta.normal)
        .abs();
    let ob = P2::new(b.x - meta.row.at.x, b.y - meta.row.at.y)
        .dot(meta.normal)
        .abs();
    oa < COL_NEAR && ob < COL_NEAR
}

fn canonical_dir(way: P2) -> (f64, P2) {
    let raw = way.y.atan2(way.x);
    let (mut theta, mut normal) = if raw < 0.0 {
        (raw + PI, P2::new(way.y, -way.x))
    } else {
        (raw, way.left())
    };
    if theta >= PI {
        theta = 0.0;
        normal = P2::new(-normal.x, -normal.y);
    }
    (theta, normal)
}

fn quant_angle(theta: f64, ang_step: f64) -> i64 {
    cell_coord(theta, ang_step)
        .unwrap_or(0)
        .clamp(0, ANG_BINS - 1)
}

fn finite_seg(seg: &Seg) -> bool {
    seg.a.x.is_finite() && seg.a.y.is_finite() && seg.b.x.is_finite() && seg.b.y.is_finite()
}

fn push_span(row: &mut Row, seg: &Seg) {
    let along = |p: P2| P2::new(p.x - row.at.x, p.y - row.at.y).dot(row.way);
    let (sa, sb) = (along(seg.a), along(seg.b));
    let span = if sa <= sb {
        (sa, sb, seg.ends.0, seg.ends.1)
    } else {
        (sb, sa, seg.ends.1, seg.ends.0)
    };
    row.spans.push(span);
}

fn finish_rows(rows: Vec<RowMeta>) -> Vec<Seg> {
    let mut out = Vec::with_capacity(rows.len());
    for meta in rows {
        let mut row = meta.row;
        if row.spans.len() > 1 {
            row.spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let mut merged: Vec<Span> = Vec::with_capacity(row.spans.len());
        for (lo, hi, e0, e1) in row.spans {
            match merged.last_mut() {
                Some(last) if lo <= last.1 + COL_NEAR => {
                    let s = if (lo - last.0).abs() < COL_NEAR {
                        last.2.or(e0)
                    } else {
                        last.2
                    };
                    let (end, e) = if hi > last.1 + COL_NEAR {
                        (hi, e1)
                    } else if (hi - last.1).abs() < COL_NEAR {
                        (last.1, last.3.or(e1))
                    } else {
                        (last.1, last.3)
                    };
                    *last = (last.0, end, s, e);
                }
                _ => merged.push((lo, hi, e0, e1)),
            }
        }
        let kept = merged
            .into_iter()
            .filter(|(lo, hi, _, _)| hi - lo > COL_NEAR);
        out.extend(kept.map(|(lo, hi, e0, e1)| Seg {
            a: row.at.along(row.way, lo),
            b: row.at.along(row.way, hi),
            ends: (e0, e1),
        }));
    }
    out
}

impl RowGrid {
    fn new(cx: f64, cy: f64, view_r: f64, seg_count: usize) -> Self {
        let ang_step = PI / 1024.0;
        let off_step = (view_r * ang_step).max(0.25);
        let cap = seg_count.saturating_mul(2).max(64).next_power_of_two();
        Self {
            cx,
            cy,
            ang_step,
            off_step,
            mask: cap - 1,
            table: vec![
                Bucket {
                    ka: 0,
                    kb: 0,
                    head: EMPTY_SLOT,
                    tail: EMPTY_SLOT,
                };
                cap
            ],
            next: Vec::with_capacity(seg_count),
        }
    }

    fn slot_index(&self, ka: i64, kb: i64) -> usize {
        let raw = hash_cell(ka, kb);
        let mask_u64 = u64::try_from(self.mask).unwrap_or(0);
        usize::try_from(raw & mask_u64).unwrap_or(0)
    }

    fn find_head(&self, ka: i64, kb: i64) -> u32 {
        let mut idx = self.slot_index(ka, kb);
        loop {
            let Some(slot) = self.table.get(idx) else {
                return EMPTY_SLOT;
            };
            if slot.head == EMPTY_SLOT {
                return EMPTY_SLOT;
            }
            if slot.ka == ka && slot.kb == kb {
                return slot.head;
            }
            idx = (idx + 1) & self.mask;
        }
    }

    fn insert(&mut self, theta: f64, at: P2, normal: P2, row_idx: usize) {
        let Ok(ri) = u32::try_from(row_idx) else {
            return;
        };
        let ka = quant_angle(theta, self.ang_step);
        let oa = (at.x - self.cx).mul_add(normal.x, (at.y - self.cy) * normal.y);
        let Some(kb) = cell_coord(oa, self.off_step) else {
            return;
        };
        while self.next.len() <= row_idx {
            self.next.push(EMPTY_SLOT);
        }
        let mut idx = self.slot_index(ka, kb);
        loop {
            let Some(slot) = self.table.get(idx).copied() else {
                return;
            };
            if slot.head == EMPTY_SLOT {
                if let Some(dst) = self.table.get_mut(idx) {
                    *dst = Bucket {
                        ka,
                        kb,
                        head: ri,
                        tail: ri,
                    };
                }
                return;
            }
            if slot.ka == ka && slot.kb == kb {
                if let Ok(tail_idx) = usize::try_from(slot.tail)
                    && let Some(link) = self.next.get_mut(tail_idx)
                {
                    *link = ri;
                }
                if let Some(dst) = self.table.get_mut(idx) {
                    dst.tail = ri;
                }
                return;
            }
            idx = (idx + 1) & self.mask;
        }
    }

    fn probe_box(
        &self,
        rows: &[RowMeta],
        seg: &Seg,
        ang_range: (i64, i64),
        off_range: (i64, i64),
        mut best: usize,
    ) -> usize {
        for ab in ang_range.0..=ang_range.1 {
            for ob in off_range.0..=off_range.1 {
                let mut cur = self.find_head(ab, ob);
                while cur != EMPTY_SLOT {
                    let Ok(ci) = usize::try_from(cur) else {
                        break;
                    };
                    if ci >= best {
                        break;
                    }
                    if let Some(meta) = rows.get(ci)
                        && row_matches(meta, seg.a, seg.b)
                    {
                        best = ci;
                        break;
                    }
                    cur = self.next.get(ci).copied().unwrap_or(EMPTY_SLOT);
                }
            }
        }
        best
    }

    fn wrap_range(&self, lo_a: f64, hi_a: f64, om: f64, tol: f64) -> Option<Option<WrapRange>> {
        if lo_a < 0.0 {
            let wo0 = cell_coord(-om - tol, self.off_step)?;
            let wo1 = cell_coord(-om + tol, self.off_step)?;
            let wa0 = quant_angle(PI + lo_a, self.ang_step);
            return Some(Some(((wa0, ANG_BINS - 1), (wo0, wo1))));
        }
        if hi_a >= PI {
            let wo0 = cell_coord(-om - tol, self.off_step)?;
            let wo1 = cell_coord(-om + tol, self.off_step)?;
            let wa1 = quant_angle(hi_a - PI, self.ang_step);
            return Some(Some(((0, wa1), (wo0, wo1))));
        }
        Some(None)
    }

    fn find_match(
        &self,
        rows: &[RowMeta],
        seg: &Seg,
        len: f64,
        theta: f64,
        normal: P2,
    ) -> Option<usize> {
        if rows.is_empty() {
            return None;
        }
        let mx = 0.5 * (seg.a.x + seg.b.x) - self.cx;
        let my = 0.5 * (seg.a.y + seg.b.y) - self.cy;
        let om = mx.mul_add(normal.x, my * normal.y);
        let d_norm = mx.mul_add(mx, my * my).sqrt();
        let dtheta = ((2.0 * COL_NEAR) / len).min(1.0).asin() + 1e-8;
        let tol = d_norm.mul_add(dtheta, COL_NEAR) + 1e-8;
        let (lo_a, hi_a) = (theta - dtheta, theta + dtheta);
        let a0 = quant_angle(lo_a.max(0.0), self.ang_step);
        let a1 = quant_angle(hi_a.min(PI), self.ang_step);
        let (Some(o0), Some(o1), Some(wrap)) = (
            cell_coord(om - tol, self.off_step),
            cell_coord(om + tol, self.off_step),
            self.wrap_range(lo_a, hi_a, om, tol),
        ) else {
            return rows.iter().position(|r| row_matches(r, seg.a, seg.b));
        };
        let mut est = (a1 - a0 + 1).saturating_mul(o1 - o0 + 1);
        if let Some((wa, wo)) = wrap {
            est = est.saturating_add((wa.1 - wa.0 + 1).saturating_mul(wo.1 - wo.0 + 1));
        }
        let rcount = i64::try_from(rows.len()).unwrap_or(i64::MAX);
        if est > MAX_PROBE_CELLS || est.saturating_mul(2) > rcount {
            return rows.iter().position(|r| row_matches(r, seg.a, seg.b));
        }
        let mut best = self.probe_box(rows, seg, (a0, a1), (o0, o1), usize::MAX);
        if let Some((wa, wo)) = wrap {
            best = self.probe_box(rows, seg, wa, wo, best);
        }
        (best != usize::MAX).then_some(best)
    }
}

fn view_bounds(keyed: &[(f64, Seg)]) -> Option<(f64, f64, f64)> {
    let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut any = false;
    for (len, seg) in keyed {
        if *len <= COL_NEAR || !finite_seg(seg) {
            continue;
        }
        min_x = min_x.min(seg.a.x.min(seg.b.x));
        max_x = max_x.max(seg.a.x.max(seg.b.x));
        min_y = min_y.min(seg.a.y.min(seg.b.y));
        max_y = max_y.max(seg.a.y.max(seg.b.y));
        any = true;
    }
    any.then(|| {
        (
            0.5 * (min_x + max_x),
            0.5 * (min_y + max_y),
            (max_x - min_x).max(max_y - min_y) * 0.5,
        )
    })
}

fn merge_direct(keyed: Vec<(f64, Seg)>) -> Vec<Seg> {
    let mut rows: Vec<RowMeta> = Vec::new();
    for (len, seg) in keyed {
        if len <= COL_NEAR {
            continue;
        }
        let hit = rows.iter().position(|meta| row_matches(meta, seg.a, seg.b));
        let index = hit.unwrap_or_else(|| {
            let way = seg.a.way(seg.b);
            rows.push(RowMeta {
                row: Row {
                    at: seg.a,
                    way,
                    spans: Vec::new(),
                },
                normal: way.left(),
            });
            rows.len() - 1
        });
        if let Some(meta) = rows.get_mut(index) {
            push_span(&mut meta.row, &seg);
        }
    }
    finish_rows(rows)
}

pub(super) fn merge_segs(segs: Vec<Seg>) -> Vec<Seg> {
    let mut keyed: Vec<(f64, Seg)> = segs.into_iter().map(|s| (s.a.to(s.b), s)).collect();
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
    if keyed.len() <= DIRECT_LIMIT {
        return merge_direct(keyed);
    }
    let Some((cx, cy, view_r)) = view_bounds(&keyed) else {
        return Vec::new();
    };
    let mut grid = RowGrid::new(cx, cy, view_r, keyed.len());
    let mut rows: Vec<RowMeta> = Vec::new();
    for (len, seg) in keyed {
        if len <= COL_NEAR {
            continue;
        }
        let finite = finite_seg(&seg);
        let way = seg.a.way(seg.b);
        let (theta, normal) = canonical_dir(way);
        let hit = if finite {
            grid.find_match(&rows, &seg, len, theta, normal)
        } else {
            rows.iter().position(|meta| row_matches(meta, seg.a, seg.b))
        };
        let index = hit.unwrap_or_else(|| {
            let idx = rows.len();
            rows.push(RowMeta {
                row: Row {
                    at: seg.a,
                    way,
                    spans: Vec::new(),
                },
                normal: way.left(),
            });
            if finite {
                grid.insert(theta, seg.a, normal, idx);
            }
            idx
        });
        if let Some(meta) = rows.get_mut(index) {
            push_span(&mut meta.row, &seg);
        }
    }
    finish_rows(rows)
}
