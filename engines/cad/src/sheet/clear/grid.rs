use crate::check::crossing;
use crate::clash::map::BoxGrid;
use crate::flat::{Box2, P2, wide_cell};

const MIN_CELL: f64 = 16.0;
const MAX_CELL: f64 = 128.0;
const DEFAULT_CELL: f64 = 32.0;
const MAX_ENTRY_CELLS: i64 = 16;
const MAX_DENSE_CELLS: usize = 65_536;
const NONE_IDX: u32 = u32::MAX;
const MIN_FOR_GRID: usize = 16;

pub(super) type Line = (P2, P2);

#[inline]
pub(super) fn finite_box(b: Box2) -> bool {
    b.low.x.is_finite()
        && b.low.y.is_finite()
        && b.high.x.is_finite()
        && b.high.y.is_finite()
        && b.low.x <= b.high.x
        && b.low.y <= b.high.y
}

#[inline]
pub(super) fn overlaps(a: Box2, b: Box2) -> bool {
    a.high.x >= b.low.x && a.low.x <= b.high.x && a.high.y >= b.low.y && a.low.y <= b.high.y
}

#[inline]
fn cell_span(area: Box2, inv_size: f64) -> Option<(i32, i32, i32, i32)> {
    Some((
        wide_cell(area.low.x, inv_size)?,
        wide_cell(area.high.x, inv_size)?,
        wide_cell(area.low.y, inv_size)?,
        wide_cell(area.high.y, inv_size)?,
    ))
}

fn pick_cell_size(boxes: &[Box2]) -> f64 {
    let mut spans: Vec<f64> = boxes
        .iter()
        .filter(|b| finite_box(**b))
        .map(|b| (b.high.x - b.low.x).max(b.high.y - b.low.y))
        .filter(|s| s.is_finite() && *s > 0.0)
        .collect();
    if spans.is_empty() {
        return DEFAULT_CELL;
    }
    let mid = spans.len() / 2;
    let (_, median, _) = spans.select_nth_unstable_by(mid, f64::total_cmp);
    median.clamp(MIN_CELL, MAX_CELL)
}

#[derive(Clone, Copy)]
pub(super) struct SegRec {
    pub(super) owner: usize,
    pub(super) a: P2,
    pub(super) b: P2,
    pub(super) is_foot: u8,
}

#[derive(Default)]
pub(super) struct SegIndex {
    segs: Vec<SegRec>,
    grid: Option<BoxGrid>,
}

impl SegIndex {
    pub(super) fn build(segs: Vec<SegRec>) -> Self {
        let grid = (segs.len() >= MIN_FOR_GRID)
            .then(|| BoxGrid::build(segs.iter().map(|s| Box2::segment(s.a, s.b)).collect()));
        Self { segs, grid }
    }

    fn visit(&self, area: Box2, mut f: impl FnMut(&SegRec)) {
        if let Some(grid) = &self.grid {
            grid.query(area, |idx| {
                if let Some(s) = self.segs.get(idx) {
                    f(s);
                }
                false
            });
        } else {
            for s in &self.segs {
                if overlaps(Box2::segment(s.a, s.b), area) {
                    f(s);
                }
            }
        }
    }

    pub(super) fn count_crossings(&self, line: Line) -> f64 {
        let mut count = 0.0;
        self.visit(Box2::segment(line.0, line.1), |s| {
            if crossing(&line, &(s.a, s.b)).is_some() {
                count += 1.0;
            }
        });
        count
    }

    pub(super) fn count_drawn_crosses(
        &self,
        lines: &[Line],
        stamps: &mut [u32],
        epoch: u32,
    ) -> f64 {
        let mut count = 0.0;
        for (li, &line) in lines.iter().enumerate() {
            let is_foot = u8::from(li > 0);
            self.visit(Box2::segment(line.0, line.1), |s| {
                if let Some(stamp) = stamps.get_mut(s.owner)
                    && *stamp != epoch
                    && !(is_foot != 0 && s.is_foot != 0)
                    && crossing(&line, &(s.a, s.b)).is_some()
                {
                    *stamp = epoch;
                    count += 1.0;
                }
            });
        }
        count
    }
}

#[derive(Clone, Copy)]
struct DynNode {
    owner: u32,
    cell: u32,
    prev: u32,
    next: u32,
}

pub(super) struct DynDimGrid {
    inv_cell: f64,
    ox: i32,
    oy: i32,
    cols: i32,
    rows: i32,
    heads: Vec<u32>,
    nodes: Vec<DynNode>,
    free_list: Vec<u32>,
    node_count: Vec<u8>,
    nodes_buf: Vec<u32>,
    in_large: Vec<u8>,
    large_pos: Vec<u32>,
    large_owners: Vec<u32>,
}

fn choose_domain(boxes: &[(Box2, u8)], area: Box2) -> (f64, i32, i32, i32, i32) {
    let mut domain = area;
    let mut spans = Vec::with_capacity(boxes.len());
    for &(b, large) in boxes {
        if large == 0 && finite_box(b) {
            domain = domain.joined(b);
            spans.push(b);
        }
    }
    domain = domain.padded(80.0);
    let mut cell = pick_cell_size(&spans);
    loop {
        let inv = 1.0 / cell;
        let Some((c0, c1, r0, r1)) = cell_span(domain, inv) else {
            return (inv, 0, 0, 1, 1);
        };
        let w = (i64::from(c1) - i64::from(c0) + 1).max(1);
        let h = (i64::from(r1) - i64::from(r0) + 1).max(1);
        if let (Ok(cw), Ok(rh)) = (usize::try_from(w), usize::try_from(h))
            && cw.checked_mul(rh).is_some_and(|n| n <= MAX_DENSE_CELLS)
            && let (Ok(ci), Ok(ri)) = (i32::try_from(w), i32::try_from(h))
        {
            return (inv, c0, r0, ci, ri);
        }
        if cell >= 4096.0 {
            return (inv, 0, 0, 1, 1);
        }
        cell *= 2.0;
    }
}

impl DynDimGrid {
    pub(super) fn new(boxes: &[(Box2, u8)], area: Box2) -> Self {
        let (inv_cell, ox, oy, cols, rows) = choose_domain(boxes, area);
        let n = boxes.len();
        let ncells = usize::try_from(i64::from(cols) * i64::from(rows)).unwrap_or(1);
        let mut grid = Self {
            inv_cell,
            ox,
            oy,
            cols,
            rows,
            heads: vec![NONE_IDX; ncells],
            nodes: Vec::with_capacity(n * 4),
            free_list: Vec::new(),
            node_count: vec![0; n],
            nodes_buf: vec![NONE_IDX; n * 16],
            in_large: vec![0; n],
            large_pos: vec![0; n],
            large_owners: Vec::new(),
        };
        for (i, &(b, large)) in boxes.iter().enumerate() {
            grid.insert(i, b, large);
        }
        grid
    }

    fn push_large(&mut self, owner: usize, owner_u32: u32) {
        if let Some(flag) = self.in_large.get_mut(owner) {
            *flag = 1;
        }
        if let (Some(pos), Ok(len)) = (
            self.large_pos.get_mut(owner),
            u32::try_from(self.large_owners.len()),
        ) {
            *pos = len;
            self.large_owners.push(owner_u32);
        }
    }

    fn alloc_node(&mut self, node: DynNode) -> Option<u32> {
        if let Some(id) = self.free_list.pop() {
            if let Ok(idu) = usize::try_from(id)
                && let Some(nd) = self.nodes.get_mut(idu)
            {
                *nd = node;
            }
            return Some(id);
        }
        let id = u32::try_from(self.nodes.len()).ok()?;
        self.nodes.push(node);
        Some(id)
    }

    fn push_cell(&mut self, owner_u32: u32, cell_idx: usize) -> Option<u32> {
        let (Ok(cell_u32), Some(&old_head)) = (u32::try_from(cell_idx), self.heads.get(cell_idx))
        else {
            return None;
        };
        let nid = self.alloc_node(DynNode {
            owner: owner_u32,
            cell: cell_u32,
            prev: NONE_IDX,
            next: old_head,
        })?;
        if old_head != NONE_IDX
            && let Ok(oh) = usize::try_from(old_head)
            && let Some(old_n) = self.nodes.get_mut(oh)
        {
            old_n.prev = nid;
        }
        if let Some(h) = self.heads.get_mut(cell_idx) {
            *h = nid;
        }
        Some(nid)
    }

    fn unlink_node(&mut self, nid: u32) {
        let Some(&n) = usize::try_from(nid).ok().and_then(|u| self.nodes.get(u)) else {
            return;
        };
        if n.prev == NONE_IDX {
            if let Ok(cu) = usize::try_from(n.cell)
                && let Some(h) = self.heads.get_mut(cu)
            {
                *h = n.next;
            }
        } else if let Ok(pu) = usize::try_from(n.prev)
            && let Some(pn) = self.nodes.get_mut(pu)
        {
            pn.next = n.next;
        }
        if n.next != NONE_IDX
            && let Ok(nxu) = usize::try_from(n.next)
            && let Some(nxn) = self.nodes.get_mut(nxu)
        {
            nxn.prev = n.prev;
        }
        self.free_list.push(nid);
    }

    fn remove_large(&mut self, owner: usize) {
        let pos = usize::try_from(self.large_pos.get(owner).copied().unwrap_or(0)).unwrap_or(0);
        if let Some(last) = self.large_owners.pop()
            && pos < self.large_owners.len()
        {
            if let Some(dst) = self.large_owners.get_mut(pos) {
                *dst = last;
            }
            if let (Ok(lo), Ok(p32)) = (usize::try_from(last), u32::try_from(pos))
                && let Some(lp) = self.large_pos.get_mut(lo)
            {
                *lp = p32;
            }
        }
        if let Some(flag) = self.in_large.get_mut(owner) {
            *flag = 0;
        }
    }

    fn visit_cell(
        &self,
        cell_idx: usize,
        skip: usize,
        stamps: &mut [u32],
        epoch: u32,
        visit: &mut impl FnMut(usize),
    ) {
        let mut nid = self.heads.get(cell_idx).copied().unwrap_or(NONE_IDX);
        while nid != NONE_IDX {
            let Some(&nd) = usize::try_from(nid).ok().and_then(|u| self.nodes.get(u)) else {
                break;
            };
            if let Ok(oi) = usize::try_from(nd.owner)
                && oi != skip
                && let Some(st) = stamps.get_mut(oi)
                && *st != epoch
            {
                *st = epoch;
                visit(oi);
            }
            nid = nd.next;
        }
    }

    pub(super) fn insert(&mut self, owner: usize, bounds: Box2, force_large: u8) {
        let Ok(owner_u32) = u32::try_from(owner) else {
            return;
        };
        let span = (force_large == 0 && finite_box(bounds))
            .then(|| cell_span(bounds, self.inv_cell))
            .flatten();
        let inside = span.filter(|&(cx0, cx1, cy0, cy1)| {
            let w = i64::from(cx1) - i64::from(cx0) + 1;
            let h = i64::from(cy1) - i64::from(cy0) + 1;
            w.saturating_mul(h) <= MAX_ENTRY_CELLS
                && cx0 >= self.ox
                && cx1 < self.ox.saturating_add(self.cols)
                && cy0 >= self.oy
                && cy1 < self.oy.saturating_add(self.rows)
        });
        let Some((cx0, cx1, cy0, cy1)) = inside else {
            self.push_large(owner, owner_u32);
            return;
        };
        let base = owner * 16;
        let mut cnt = 0_usize;
        let cols_i = i64::from(self.cols);
        for cy in cy0..=cy1 {
            let r = (i64::from(cy) - i64::from(self.oy)) * cols_i;
            for cx in cx0..=cx1 {
                let Ok(cell_idx) = usize::try_from(r + (i64::from(cx) - i64::from(self.ox))) else {
                    continue;
                };
                if let Some(nid) = self.push_cell(owner_u32, cell_idx) {
                    if let Some(dst) = self.nodes_buf.get_mut(base + cnt) {
                        *dst = nid;
                    }
                    cnt += 1;
                }
            }
        }
        if let (Some(slot), Ok(c)) = (self.node_count.get_mut(owner), u8::try_from(cnt)) {
            *slot = c;
        }
    }

    pub(super) fn remove(&mut self, owner: usize) {
        if self.in_large.get(owner).copied().unwrap_or(0) != 0 {
            self.remove_large(owner);
            return;
        }
        let base = owner * 16;
        let cnt = usize::from(self.node_count.get(owner).copied().unwrap_or(0));
        for k in 0..cnt {
            if let Some(&nid) = self.nodes_buf.get(base + k) {
                self.unlink_node(nid);
            }
        }
        if let Some(slot) = self.node_count.get_mut(owner) {
            *slot = 0;
        }
    }

    pub(super) fn query(
        &self,
        area: Box2,
        skip: usize,
        stamps: &mut [u32],
        epoch: u32,
        mut visit: impl FnMut(usize),
    ) {
        for &o in &self.large_owners {
            if let Ok(oi) = usize::try_from(o)
                && oi != skip
                && let Some(st) = stamps.get_mut(oi)
                && *st != epoch
            {
                *st = epoch;
                visit(oi);
            }
        }
        if !finite_box(area) {
            return;
        }
        let Some((qx0, qx1, qy0, qy1)) = cell_span(area, self.inv_cell) else {
            return;
        };
        let lx0 = qx0.max(self.ox);
        let lx1 = qx1.min(self.ox.saturating_add(self.cols).saturating_sub(1));
        let ly0 = qy0.max(self.oy);
        let ly1 = qy1.min(self.oy.saturating_add(self.rows).saturating_sub(1));
        if lx0 > lx1 || ly0 > ly1 {
            return;
        }
        let cols_i = i64::from(self.cols);
        for cy in ly0..=ly1 {
            let r = (i64::from(cy) - i64::from(self.oy)) * cols_i;
            for cx in lx0..=lx1 {
                if let Ok(cell_idx) = usize::try_from(r + (i64::from(cx) - i64::from(self.ox))) {
                    self.visit_cell(cell_idx, skip, stamps, epoch, &mut visit);
                }
            }
        }
    }
}
