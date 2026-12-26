use arc_cad::{P2, Path2};

use super::grid::Grid;
use super::trace::{Corner, TIE, arced};
use crate::ring::{Ring, fused, shapes};

#[derive(Debug)]
pub(super) struct Board {
    pub(super) axis: usize,
    pub(super) cells: usize,
    pub(super) slabs: usize,
    atoms: Vec<Vec<usize>>,
    sides: Vec<([Option<usize>; 2], Path2)>,
    near: Vec<Vec<usize>>,
    rim: Vec<bool>,
    pub(super) corners: Vec<Corner>,
}

impl Board {
    pub(super) fn new(grid: &Grid, axis: usize, corners: Vec<Corner>) -> Self {
        let depth = grid.slabs(0);
        let slabs = grid.slabs(axis);
        let (cells, sides) = if axis == 0 {
            let edges = grid.edges.iter();
            let sides = edges.map(|edge| (edge.faces, edge.path.clone()));
            (grid.faces.len(), sides.collect())
        } else {
            let other = 3 - axis;
            (depth * grid.slabs(other), Self::rows(grid, other))
        };
        let mut atoms = vec![Vec::new(); cells * slabs];
        for (index, face) in grid.faces.iter().enumerate() {
            let (j, k) = face.cell;
            for slab in 0..depth {
                let (cell, level) = match axis {
                    0 => (index, slab),
                    1 => (slab * grid.slabs(2) + k, j),
                    _ => (slab * grid.slabs(1) + j, k),
                };
                if let Some(row) = atoms.get_mut(cell * slabs + level) {
                    row.push(index * depth + slab);
                }
            }
        }
        let mut near = vec![Vec::new(); cells];
        let mut rim = vec![false; cells];
        for (pair, _) in &sides {
            match *pair {
                [Some(a), Some(b)] if a != b => {
                    for (from, to) in [(a, b), (b, a)] {
                        if let Some(row) = near.get_mut(from) {
                            row.push(to);
                        }
                    }
                }
                [Some(one), None] | [None, Some(one)] => {
                    if let Some(slot) = rim.get_mut(one) {
                        *slot = true;
                    }
                }
                _ => {}
            }
        }
        Self {
            axis,
            cells,
            slabs,
            atoms,
            sides,
            near,
            rim,
            corners,
        }
    }

    fn rows(grid: &Grid, other: usize) -> Vec<([Option<usize>; 2], Path2)> {
        let (wide, high) = (grid.slabs(0), grid.slabs(other));
        let cell = |i: Option<usize>, k: Option<usize>| {
            let (i, k) = i.zip(k)?;
            (i < wide && k < high).then_some(i * high + k)
        };
        let at = |axis: usize, index: usize| grid.line(axis).get(index).copied().unwrap_or(0.0);
        let mut out = Vec::new();
        for i in 0..=wide {
            for k in 0..=high {
                let p = P2::new(at(0, i), at(other, k));
                if k < high {
                    let q = P2::new(p.x, at(other, k + 1));
                    let pair = [cell(i.checked_sub(1), Some(k)), cell(Some(i), Some(k))];
                    out.push((pair, Path2::Line(p, q)));
                }
                if i < wide {
                    let q = P2::new(at(0, i + 1), p.y);
                    let pair = [cell(Some(i), k.checked_sub(1)), cell(Some(i), Some(k))];
                    out.push((pair, Path2::Line(p, q)));
                }
            }
        }
        out
    }

    pub(super) fn atoms(&self, cell: usize, slab: usize) -> &[usize] {
        self.atoms
            .get(cell * self.slabs + slab)
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn groups(&self, held: &[bool]) -> Vec<Vec<usize>> {
        let mut left = held.to_vec();
        let mut out = Vec::new();
        for first in 0..self.cells {
            if !left.get(first).copied().unwrap_or(false) {
                continue;
            }
            let mut group = vec![first];
            if let Some(slot) = left.get_mut(first) {
                *slot = false;
            }
            let mut at = 0;
            while let Some(cell) = group.get(at).copied() {
                at += 1;
                for next in self.near.get(cell).into_iter().flatten() {
                    if let Some(slot) = left.get_mut(*next)
                        && *slot
                    {
                        *slot = false;
                        group.push(*next);
                    }
                }
            }
            out.push(group);
        }
        out
    }

    pub(super) fn filled(&self, group: &[usize]) -> Vec<usize> {
        let mut free = vec![true; self.cells];
        for cell in group {
            if let Some(slot) = free.get_mut(*cell) {
                *slot = false;
            }
        }
        let mut out = group.to_vec();
        for hole in self.groups(&free) {
            let open = hole
                .iter()
                .any(|cell| self.rim.get(*cell).copied().unwrap_or(false));
            if !open {
                out.extend(hole);
            }
        }
        out
    }

    pub(super) fn ring(&self, group: &[usize]) -> Option<Ring> {
        let mut held = vec![false; self.cells];
        for cell in group {
            if let Some(slot) = held.get_mut(*cell) {
                *slot = true;
            }
        }
        let inside =
            |cell: Option<usize>| cell.is_some_and(|cell| held.get(cell).copied().unwrap_or(false));
        let border: Vec<Path2> = self
            .sides
            .iter()
            .filter(|([a, b], _)| inside(*a) != inside(*b))
            .map(|(_, path)| path.clone())
            .collect();
        let found = shapes(&border);
        match found.rings.as_slice() {
            [one] if one.plain && found.loose.is_empty() => Some(self.rounded(one)),
            _ => None,
        }
    }

    fn rounded(&self, ring: &Ring) -> Ring {
        let mut paths = ring.paths.clone();
        for corner in &self.corners {
            let count = paths.len();
            let spot = (0..count).find_map(|index| {
                let next = (index + 1) % count;
                let (Path2::Line(a, tip), Path2::Line(other, b)) =
                    (paths.get(index)?, paths.get(next)?)
                else {
                    return None;
                };
                if tip.to(corner.tip) > TIE || other.to(corner.tip) > TIE {
                    return None;
                }
                let (from, to) = (
                    tip.along(tip.way(*a), corner.r),
                    tip.along(tip.way(*b), corner.r),
                );
                let long = a.to(*tip) > corner.r - TIE && b.to(*tip) > corner.r - TIE;
                let touching = |p: P2| (p.to(corner.center) - corner.r).abs() < TIE;
                (long && touching(from) && touching(to)).then(|| {
                    let bend = arced(corner.center, corner.r, from, to);
                    (
                        index,
                        next,
                        Path2::Line(*a, from),
                        bend,
                        Path2::Line(to, *b),
                    )
                })
            });
            let Some((index, next, before, bend, after)) = spot else {
                continue;
            };
            if let Some(slot) = paths.get_mut(index) {
                *slot = before;
            }
            if let Some(slot) = paths.get_mut(next) {
                *slot = after;
            }
            paths.insert(index + 1, bend);
            paths.retain(|path| path.length() > TIE / 2.0);
        }
        Ring {
            paths: fused(paths),
            plain: true,
        }
    }
}
