use std::f64::consts::TAU;

use arc_cad::{P2, Path2};

use super::index::{EMPTY, HashList, PointBvh, cell_coord};
use super::{NEAR, area, back, far, piece};

pub(super) struct Net {
    spots: Vec<P2>,
    pub(super) edges: Vec<(usize, usize, Path2)>,
    spot_map: HashList,
    overflow_spots: Vec<usize>,
    edge_map: HashList,
    adj_off: Vec<usize>,
    adj_edge: Vec<usize>,
    adj_rev: Vec<u8>,
}

impl Net {
    fn spot(&mut self, p: P2) -> usize {
        if let (Some(cx), Some(cy)) = (cell_coord(p.x, NEAR), cell_coord(p.y, NEAR)) {
            let mut best = EMPTY;
            for dx in -1_i64..=1 {
                for dy in -1_i64..=1 {
                    let key = (
                        cx.wrapping_add(dx).cast_unsigned(),
                        cy.wrapping_add(dy).cast_unsigned(),
                    );
                    let mut cur = self.spot_map.head(key);
                    while cur != EMPTY {
                        if cur < best && self.spots.get(cur).is_some_and(|known| known.to(p) < NEAR)
                        {
                            best = cur;
                        }
                        cur = self.spot_map.next.get(cur).copied().unwrap_or(EMPTY);
                    }
                }
            }
            for &cur in &self.overflow_spots {
                if cur < best && self.spots.get(cur).is_some_and(|known| known.to(p) < NEAR) {
                    best = cur;
                }
            }
            if best != EMPTY {
                return best;
            }
            let idx = self.spots.len();
            self.spots.push(p);
            self.spot_map
                .push((cx.cast_unsigned(), cy.cast_unsigned()), idx);
            idx
        } else {
            if let Some(found) = self.spots.iter().position(|known| known.to(p) < NEAR) {
                return found;
            }
            let idx = self.spots.len();
            self.spots.push(p);
            self.overflow_spots.push(idx);
            idx
        }
    }

    fn build_csr(&mut self) {
        let v = self.spots.len();
        let e = self.edges.len();
        let mut deg = vec![0_usize; v];
        for (a, b, _) in &self.edges {
            if let Some(d) = deg.get_mut(*a) {
                *d += 1;
            }
            if let Some(d) = deg.get_mut(*b) {
                *d += 1;
            }
        }
        self.adj_off = Vec::with_capacity(v + 1);
        let mut sum = 0_usize;
        for &d in &deg {
            self.adj_off.push(sum);
            sum += d;
        }
        self.adj_off.push(sum);
        let mut cursor = self.adj_off.clone();
        self.adj_edge = vec![0_usize; e.saturating_mul(2)];
        self.adj_rev = vec![0_u8; e.saturating_mul(2)];
        for (ei, (a, b, _)) in self.edges.iter().enumerate() {
            if let Some(pos) = cursor.get_mut(*a) {
                let at = *pos;
                *pos += 1;
                if let (Some(ae), Some(ar)) = (self.adj_edge.get_mut(at), self.adj_rev.get_mut(at))
                {
                    *ae = ei;
                    *ar = 0;
                }
            }
            if let Some(pos) = cursor.get_mut(*b) {
                let at = *pos;
                *pos += 1;
                if let (Some(ae), Some(ar)) = (self.adj_edge.get_mut(at), self.adj_rev.get_mut(at))
                {
                    *ae = ei;
                    *ar = 1;
                }
            }
        }
    }

    pub(super) fn new(paths: &[Path2]) -> Self {
        let cap = paths.len().saturating_mul(2).max(16);
        let mut net = Self {
            spots: Vec::with_capacity(cap),
            edges: Vec::with_capacity(paths.len()),
            spot_map: HashList::with_capacity(cap),
            overflow_spots: Vec::new(),
            edge_map: HashList::with_capacity(cap),
            adj_off: Vec::new(),
            adj_edge: Vec::new(),
            adj_rev: Vec::new(),
        };
        let mut ends = Vec::with_capacity(cap);
        for path in paths {
            ends.push(path.at(0.0));
            ends.push(path.at(1.0));
        }
        let bvh = PointBvh::new(&ends);
        let mut stack = Vec::with_capacity(64);
        let mut cuts = Vec::with_capacity(16);
        for path in paths {
            let room = NEAR / path.length().max(NEAR);
            if let Some(box_area) = area(path) {
                bvh.cuts_for(path, box_area, room, &mut stack, &mut cuts);
            } else {
                cuts.clear();
            }
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() < room);
            let mut prev = 0.0;
            for idx in 0..=cuts.len() {
                let to = cuts.get(idx).copied().unwrap_or(1.0);
                let from = prev;
                prev = to;
                let part = piece(path, from, to);
                let (a, b) = (net.spot(part.at(0.0)), net.spot(part.at(1.0)));
                let middle = part.at(0.5);
                let lo = a.min(b);
                let hi = a.max(b);
                let ekey = (
                    u64::try_from(lo).unwrap_or(0),
                    u64::try_from(hi).unwrap_or(0),
                );
                let mut cur = net.edge_map.head(ekey);
                let mut known = false;
                while cur != EMPTY {
                    if net
                        .edges
                        .get(cur)
                        .is_some_and(|(_, _, other)| far(other, middle) < NEAR)
                    {
                        known = true;
                        break;
                    }
                    cur = net.edge_map.next.get(cur).copied().unwrap_or(EMPTY);
                }
                if !known && (a != b || part.length() > 4.0 * NEAR) {
                    let ei = net.edges.len();
                    net.edges.push((a, b, part));
                    net.edge_map.push(ekey, ei);
                }
            }
        }
        net.build_csr();
        net
    }

    fn adj_range(&self, spot: usize) -> (usize, usize) {
        let start = self.adj_off.get(spot).copied().unwrap_or(0);
        let end = self.adj_off.get(spot + 1).copied().unwrap_or(start);
        (start, end)
    }

    pub(super) fn lot(&self) -> Vec<Vec<usize>> {
        let e = self.edges.len();
        let mut seen = vec![0_u8; e];
        let mut out = Vec::new();
        for start in (0..e).rev() {
            if seen.get(start).copied().unwrap_or(1) != 0 {
                continue;
            }
            if let Some(s) = seen.get_mut(start) {
                *s = 1;
            }
            let mut group = vec![start];
            let mut cursor = 0;
            while let Some(ei) = group.get(cursor).copied() {
                cursor += 1;
                let Some((a, b, _)) = self.edges.get(ei) else {
                    continue;
                };
                for &spot in &[*a, *b] {
                    let (s, t) = self.adj_range(spot);
                    for pos in s..t {
                        let Some(other) = self.adj_edge.get(pos).copied() else {
                            continue;
                        };
                        if let Some(flag) = seen.get_mut(other)
                            && *flag == 0
                        {
                            *flag = 1;
                            group.push(other);
                        }
                    }
                }
            }
            out.push(group);
        }
        out
    }

    fn edge_dir(&self, index: usize, rev: u8) -> Option<Path2> {
        let (_, _, path) = self.edges.get(index)?;
        Some(if rev == 0 { path.clone() } else { back(path) })
    }

    fn next(
        &self,
        spot: usize,
        from: f64,
        came: Option<(usize, u8, f64)>,
    ) -> Option<(usize, u8, Path2)> {
        let here = *self.spots.get(spot)?;
        let (s, t) = self.adj_range(spot);
        let mut reach = came.map_or(f64::MAX, |(_, _, size)| size);
        for pos in s..t {
            if let Some(ei) = self.adj_edge.get(pos).copied()
                && let Some((_, _, path)) = self.edges.get(ei)
            {
                reach = reach.min(path.length());
            }
        }
        reach *= 0.2;
        let mut best_angle = f64::MAX;
        let mut best: Option<(usize, u8)> = None;
        let mut fallback: Option<(usize, u8)> = None;
        for pos in s..t {
            let Some(ei) = self.adj_edge.get(pos).copied() else {
                continue;
            };
            let Some(rev) = self.adj_rev.get(pos).copied() else {
                continue;
            };
            let is_turned = came.is_some_and(|(ci, cr, _)| ei == ci && rev != cr);
            if is_turned {
                if fallback.is_none() {
                    fallback = Some((ei, rev));
                }
                continue;
            }
            let Some((_, _, path)) = self.edges.get(ei) else {
                continue;
            };
            let frac = reach / path.length();
            let p = path.at(if rev == 0 { frac } else { 1.0 - frac });
            let ang = ((p.y - here.y).atan2(p.x - here.x) - from).rem_euclid(TAU);
            if best.is_none() || ang.total_cmp(&best_angle).is_lt() {
                best_angle = ang;
                best = Some((ei, rev));
            }
        }
        let (ei, rev) = best.or(fallback)?;
        Some((ei, rev, self.edge_dir(ei, rev)?))
    }

    fn first(&self, group: &[usize]) -> Option<(usize, u8, Path2)> {
        let mut min_spot = EMPTY;
        let mut low_x = f64::MAX;
        let mut bulge_idx = EMPTY;
        let mut bulge_x = f64::MAX;
        for &ei in group {
            let Some((a, b, path)) = self.edges.get(ei) else {
                continue;
            };
            for &spot in &[*a, *b] {
                if let Some(sx) = self.spots.get(spot).map(|p| p.x)
                    && (min_spot == EMPTY || sx.total_cmp(&low_x).is_lt())
                {
                    min_spot = spot;
                    low_x = sx;
                }
            }
            if let Some(bx) = area(path).map(|ar| ar.low.x)
                && (bulge_idx == EMPTY || bx.total_cmp(&bulge_x).is_lt())
            {
                bulge_idx = ei;
                bulge_x = bx;
            }
        }
        if bulge_idx != EMPTY
            && bulge_x < low_x - NEAR / 2.0
            && let Some((_, _, path @ Path2::Arc { sweep, .. })) = self.edges.get(bulge_idx)
        {
            return Some(if *sweep > 0.0 {
                (bulge_idx, 0, path.clone())
            } else {
                (bulge_idx, 1, back(path))
            });
        }
        if min_spot == EMPTY {
            return None;
        }
        self.next(min_spot, TAU / 2.0, None)
    }

    pub(super) fn outer(&self, group: &[usize]) -> Option<Vec<(usize, Path2)>> {
        let first = self.first(group)?;
        let mut at = (first.0, first.1);
        let mut out = vec![(first.0, first.2)];
        let limit = group.len().saturating_mul(2);
        for _ in 0..limit {
            let (a, b, _) = self.edges.get(at.0)?;
            let spot = if at.1 != 0 { *a } else { *b };
            let here = *self.spots.get(spot)?;
            let last_len = out.last().map(|(_, p)| p.length())?;
            let (s, t) = self.adj_range(spot);
            let mut shortest = last_len;
            for pos in s..t {
                if let Some(ei) = self.adj_edge.get(pos).copied()
                    && let Some((_, _, path)) = self.edges.get(ei)
                {
                    shortest = shortest.min(path.length());
                }
            }
            let p = out.last()?.1.at(1.0 - 0.2 * shortest / last_len);
            let from = (p.y - here.y).atan2(p.x - here.x);
            let (index, side, path) = self.next(spot, from, Some((at.0, at.1, last_len)))?;
            at = (index, side);
            if at == (first.0, first.1) {
                return Some(out);
            }
            out.push((index, path));
        }
        None
    }
}
