use super::board::Board;
use super::grid::Grid;
use crate::ring::Ring;

const ADDS: usize = 10;
const CUTS: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    Add,
    Cut,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cover {
    Whole,
    Bare,
}

#[derive(Clone, Debug)]
pub(super) struct Prism {
    pub(super) axis: usize,
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) cut: bool,
    pub(super) ring: Ring,
    cells: Vec<usize>,
    atoms: Vec<usize>,
}

#[derive(Clone, Debug)]
pub(super) struct Plan {
    pub(super) adds: Vec<Prism>,
    pub(super) cuts: Vec<Prism>,
}

impl Plan {
    pub(super) fn cost(&self) -> (usize, usize) {
        let all = self.adds.iter().chain(&self.cuts);
        (
            self.adds.len() + self.cuts.len(),
            all.map(|prism| prism.ring.paths.len()).sum(),
        )
    }
}

#[derive(Debug)]
pub(super) struct Carver<'c> {
    boards: &'c [Board],
    solid: &'c [bool],
    sizes: &'c [f64],
}

struct Lot {
    board: usize,
    from: usize,
    to: usize,
    cells: Vec<usize>,
}

fn held(flags: &[bool], at: usize) -> bool {
    flags.get(at).copied().unwrap_or(false)
}

fn raise(flags: &mut [bool], at: usize) {
    if let Some(slot) = flags.get_mut(at) {
        *slot = true;
    }
}

pub(super) fn sizes(grid: &Grid) -> Vec<f64> {
    let depth = grid.slabs(0);
    grid.faces
        .iter()
        .flat_map(|face| (0..depth).map(|slab| face.size * grid.gap(0, slab)))
        .collect()
}

impl<'c> Carver<'c> {
    pub(super) const fn new(boards: &'c [Board], solid: &'c [bool], sizes: &'c [f64]) -> Self {
        Self {
            boards,
            solid,
            sizes,
        }
    }

    fn reach(&self, lot: &Lot) -> Vec<usize> {
        let Some(board) = self.boards.get(lot.board) else {
            return Vec::new();
        };
        let slabs = lot.from..=lot.to;
        let rows = slabs.flat_map(|slab| lot.cells.iter().map(move |cell| (*cell, slab)));
        rows.flat_map(|(cell, slab)| board.atoms(cell, slab).iter().copied())
            .collect()
    }

    fn made(&self, lot: &Lot, act: Act) -> Option<Prism> {
        let board = self.boards.get(lot.board)?;
        Some(Prism {
            axis: board.axis,
            from: lot.from,
            to: lot.to,
            cut: act == Act::Cut,
            ring: board.ring(&lot.cells)?,
            atoms: self.reach(lot),
            cells: lot.cells.clone(),
        })
    }

    fn gain(&self, atoms: &[usize], wanted: &[bool]) -> f64 {
        let own = atoms.iter().filter(|atom| held(wanted, **atom));
        own.filter_map(|atom| self.sizes.get(*atom)).sum()
    }

    fn lots(&self, good: &dyn Fn(&[usize]) -> bool, cover: Cover) -> Vec<Lot> {
        let mut out: Vec<Lot> = Vec::new();
        for (index, board) in self.boards.iter().enumerate() {
            for from in 0..board.slabs {
                let mut open = vec![true; board.cells];
                for to in from..board.slabs {
                    for (cell, slot) in open.iter_mut().enumerate() {
                        *slot = *slot && good(board.atoms(cell, to));
                    }
                    if !open.contains(&true) {
                        break;
                    }
                    for group in board.groups(&open) {
                        let cells = if cover == Cover::Whole {
                            board.filled(&group)
                        } else {
                            group
                        };
                        out.push(Lot {
                            board: index,
                            from,
                            to,
                            cells,
                        });
                    }
                }
            }
        }
        out
    }

    fn best(&self, lots: &[Lot], wanted: &[bool], act: Act) -> Option<Prism> {
        let mut ranked: Vec<(f64, usize, &Lot)> = lots
            .iter()
            .map(|lot| {
                let atoms = self.reach(lot);
                (self.gain(&atoms, wanted), atoms.len(), lot)
            })
            .filter(|(gain, ..)| *gain > 1e-9)
            .collect();
        sort_ranked(&mut ranked);
        let &(top_gain, _, _) = ranked.first()?;
        let mut best: Option<(f64, usize, Prism)> = None;
        for (gain, size, lot) in ranked {
            if (top_gain - gain).abs() >= 1e-6 * top_gain {
                break;
            }
            if best.as_ref().is_some_and(|old| size != old.1) {
                break;
            }
            let Some(prism) = self.made(lot, act) else {
                continue;
            };
            let rank = |prism: &Prism| (!prism.ring.bent(), prism.ring.paths.len());
            if best.as_ref().is_none_or(|old| rank(&prism) < rank(&old.2)) {
                best = Some((gain, size, prism));
            }
        }
        best.map(|(_, _, prism)| prism)
    }

    fn finish(&self, adds: Vec<Prism>) -> Option<Plan> {
        let mut gone = vec![false; self.solid.len()];
        for atom in adds.iter().flat_map(|prism| &prism.atoms) {
            if !held(self.solid, *atom) {
                raise(&mut gone, *atom);
            }
        }
        let mut cuts = Vec::new();
        if gone.contains(&true) {
            let first = gone.clone();
            let good = |atoms: &[usize]| {
                !atoms.is_empty()
                    && atoms.iter().all(|atom| !held(self.solid, *atom))
                    && atoms.iter().any(|atom| held(&first, *atom))
            };
            let lots = self.lots(&good, Cover::Bare);
            while gone.contains(&true) && cuts.len() < CUTS {
                let prism = self.best(&lots, &gone, Act::Cut)?;
                for atom in &prism.atoms {
                    if let Some(slot) = gone.get_mut(*atom) {
                        *slot = false;
                    }
                }
                cuts.push(prism);
            }
        }
        let mut plan = Plan { adds, cuts };
        self.lean(&mut plan);
        self.right(&plan).then_some(plan)
    }

    fn right(&self, plan: &Plan) -> bool {
        let mut made = vec![false; self.solid.len()];
        for atom in plan.adds.iter().flat_map(|prism| &prism.atoms) {
            raise(&mut made, *atom);
        }
        for atom in plan.cuts.iter().flat_map(|prism| &prism.atoms) {
            if let Some(slot) = made.get_mut(*atom) {
                *slot = false;
            }
        }
        made == self.solid
    }

    fn lean(&self, plan: &mut Plan) {
        for index in (0..plan.cuts.len()).rev() {
            let mut less = plan.clone();
            less.cuts.remove(index);
            if self.right(&less) {
                *plan = less;
            }
        }
        for index in (1..plan.adds.len()).rev() {
            let mut less = plan.clone();
            less.adds.remove(index);
            if self.right(&less) {
                *plan = less;
            }
        }
    }

    fn silhouette(&self, index: usize) -> Option<Prism> {
        let board = self.boards.get(index)?;
        let full = |slab: usize, cell: usize| {
            let atoms = board.atoms(cell, slab);
            atoms.iter().any(|atom| held(self.solid, *atom))
        };
        let cells: Vec<bool> = (0..board.cells)
            .map(|cell| (0..board.slabs).any(|slab| full(slab, cell)))
            .collect();
        let groups = board.groups(&cells);
        let [one] = groups.as_slice() else {
            return None;
        };
        let used = (0..board.slabs).filter(|slab| (0..board.cells).any(|cell| full(*slab, cell)));
        let used: Vec<usize> = used.collect();
        let lot = Lot {
            board: index,
            from: *used.first()?,
            to: *used.last()?,
            cells: board.filled(one),
        };
        self.made(&lot, Act::Add)
    }

    fn stacked(&self, first: usize, lots: &[Lot]) -> Option<Vec<Prism>> {
        let mut left = self.solid.to_vec();
        let mut out: Vec<Prism> = Vec::new();
        while left.contains(&true) {
            if out.len() == ADDS {
                return None;
            }
            let prism = if out.is_empty() {
                let own: Vec<Lot> = lots
                    .iter()
                    .filter(|lot| lot.board == first)
                    .map(|lot| Lot {
                        cells: lot.cells.clone(),
                        ..*lot
                    })
                    .collect();
                self.best(&own, &left, Act::Add)?
            } else {
                self.best(lots, &left, Act::Add)?
            };
            for atom in &prism.atoms {
                if let Some(slot) = left.get_mut(*atom) {
                    *slot = false;
                }
            }
            let prism = self.slim(prism, &out);
            out.push(prism);
        }
        Some(out)
    }

    fn slim(&self, prism: Prism, before: &[Prism]) -> Prism {
        let mut known = vec![false; self.solid.len()];
        for atom in before.iter().flat_map(|prism| &prism.atoms) {
            raise(&mut known, *atom);
        }
        let Some((index, board)) = self
            .boards
            .iter()
            .enumerate()
            .find(|(_, board)| board.axis == prism.axis)
        else {
            return prism;
        };
        let cells: Vec<usize> = prism
            .cells
            .iter()
            .copied()
            .filter(|cell| {
                (prism.from..=prism.to).any(|slab| {
                    let mut atoms = board.atoms(*cell, slab).iter();
                    atoms.any(|atom| !held(&known, *atom))
                })
            })
            .collect();
        let lot = Lot {
            board: index,
            from: prism.from,
            to: prism.to,
            cells,
        };
        match self.made(&lot, Act::Add) {
            Some(less) if less.ring.paths.len() <= prism.ring.paths.len() => less,
            _ => prism,
        }
    }

    pub(super) fn plans(&self) -> Vec<Plan> {
        let mut out: Vec<Plan> = (0..self.boards.len())
            .filter_map(|index| self.finish(vec![self.silhouette(index)?]))
            .collect();
        let good =
            |atoms: &[usize]| !atoms.is_empty() && atoms.iter().all(|atom| held(self.solid, *atom));
        let lots = self.lots(&good, Cover::Whole);
        for first in 0..self.boards.len() {
            out.extend(
                self.stacked(first, &lots)
                    .and_then(|adds| self.finish(adds)),
            );
        }
        out.sort_by_key(Plan::cost);
        out
    }
}

pub(super) fn sound(grid: &Grid, solid: &[bool], near: &[(usize, usize)]) -> bool {
    let depth = grid.slabs(0);
    let count = solid.len();
    let mut links: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut link = |a: usize, b: usize| {
        if held(solid, a) == held(solid, b) {
            for (from, to) in [(a, b), (b, a)] {
                if let Some(row) = links.get_mut(from) {
                    row.push(to);
                }
            }
        }
    };
    for (a, b) in near {
        for slab in 0..depth {
            link(a * depth + slab, b * depth + slab);
        }
    }
    for face in 0..grid.faces.len() {
        for slab in 1..depth {
            link(face * depth + slab - 1, face * depth + slab);
        }
    }
    let mut open: Vec<bool> = (0..count)
        .map(|atom| depth > 0 && (atom % depth == 0 || atom % depth == depth - 1))
        .collect();
    for edge in &grid.edges {
        if let [Some(face), None] | [None, Some(face)] = edge.faces {
            for slab in 0..depth {
                raise(&mut open, face * depth + slab);
            }
        }
    }
    let mut seen = vec![false; count];
    let mut bodies = 0;
    for first in 0..count {
        if held(&seen, first) {
            continue;
        }
        let mut group = vec![first];
        raise(&mut seen, first);
        let mut at = 0;
        let mut aired = false;
        while let Some(atom) = group.get(at).copied() {
            at += 1;
            aired |= held(&open, atom);
            for next in links.get(atom).into_iter().flatten() {
                if !held(&seen, *next) {
                    raise(&mut seen, *next);
                    group.push(*next);
                }
            }
        }
        if held(solid, first) {
            bodies += 1;
        } else if !aired {
            return false;
        }
    }
    bodies == 1
}

fn sort_ranked<T>(ranked: &mut [(f64, usize, T)]) {
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_ranked_handles_close_gains_with_total_order() {
        let mut ranked = vec![
            (1.0_f64, 5_usize, "a"),
            (1.000_000_8, 10, "b"),
            (1.000_001_6, 15, "c"),
        ];
        sort_ranked(&mut ranked);
        let labels: Vec<&str> = ranked.iter().map(|r| r.2).collect();
        assert_eq!(labels, vec!["c", "b", "a"]);
    }
}
