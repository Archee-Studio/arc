use arc_kernel::solid::V3;

use super::coarse::Coarse;
use super::mesh::{Mesh, points};
use crate::calculix::c3d10_elem::{GAUSS_POINTS, LameParams, elem_grads_at, elem_stiffness_blocks};
use crate::error::SimError;

pub(crate) type Block = [[f64; 3]; 3];
const CLOSE: f64 = 1e-7;
const TURNS: usize = 20_000;

pub(crate) struct Stiffness {
    starts: Vec<usize>,
    columns: Vec<usize>,
    blocks: Vec<Block>,
}

fn failed(detail: &str) -> SimError {
    SimError::InvalidOutput { backend: "strength", detail: detail.to_owned() }
}

pub(crate) fn times(block: &Block, v: V3) -> V3 {
    let [a, b, c] = block.map(|[x, y, z]| x.mul_add(v.x, y.mul_add(v.y, z * v.z)));
    V3::new(a, b, c)
}

impl Stiffness {
    pub(crate) fn new(mesh: &Mesh, elastic: LameParams) -> Result<Self, SimError> {
        let mut near: Vec<Vec<usize>> = vec![Vec::new(); mesh.nodes.len()];
        for tet in &mesh.tets {
            for node in tet {
                if let Some(list) = near.get_mut(*node) {
                    list.extend(tet);
                    if list.len() > 400 {
                        list.sort_unstable();
                        list.dedup();
                    }
                }
            }
        }
        let mut starts = vec![0];
        let mut columns = Vec::new();
        for mut list in near {
            list.sort_unstable();
            list.dedup();
            columns.append(&mut list);
            starts.push(columns.len());
        }
        let mut out = Self { blocks: vec![[[0.0; 3]; 3]; columns.len()], starts, columns };
        for tet in &mesh.tets {
            let own = elem_stiffness_blocks(&points(&mesh.nodes, *tet), elastic)?;
            for (row, blocks) in tet.iter().zip(&own) {
                for (column, block) in tet.iter().zip(blocks) {
                    out.add(*row, *column, block);
                }
            }
        }
        Ok(out)
    }

    fn span(&self, row: usize) -> std::ops::Range<usize> {
        let at = |index: usize| self.starts.get(index).copied().unwrap_or_default();
        at(row)..at(row + 1)
    }

    fn add(&mut self, row: usize, column: usize, block: &Block) {
        let span = self.span(row);
        let found = self.columns.get(span.clone()).map(|own| own.binary_search(&column));
        if let Some(Ok(index)) = found
            && let Some(slot) = self.blocks.get_mut(span.start + index)
        {
            for (to, from) in slot.iter_mut().flatten().zip(block.iter().flatten()) {
                *to += from;
            }
        }
    }

    pub(crate) fn each(&self, mut see: impl FnMut(usize, usize, &Block)) {
        for row in 0..self.starts.len() - 1 {
            let span = self.span(row);
            let own = self.columns.get(span.clone()).into_iter().flatten();
            for (column, block) in own.zip(self.blocks.get(span).into_iter().flatten()) {
                see(row, *column, block);
            }
        }
    }

    fn apply(&self, v: &[V3], out: &mut [V3]) {
        for (row, slot) in out.iter_mut().enumerate() {
            let span = self.span(row);
            let own = self.columns.get(span.clone()).into_iter().flatten();
            let blocks = self.blocks.get(span).into_iter().flatten();
            *slot = own.zip(blocks).fold(V3::default(), |sum, (column, block)| {
                sum + times(block, v.get(*column).copied().unwrap_or_default())
            });
        }
    }

    fn beside(&self, row: usize, v: &[V3], below: bool) -> V3 {
        let span = self.span(row);
        let own = self.columns.get(span.clone()).into_iter().flatten();
        let blocks = self.blocks.get(span).into_iter().flatten();
        own.zip(blocks)
            .filter(|(column, _)| if below { **column < row } else { **column > row })
            .fold(V3::default(), |sum, (column, block)| {
                sum + times(block, v.get(*column).copied().unwrap_or_default())
            })
    }

    fn swept(&self, scale: &[Block], r: &[V3]) -> Vec<V3> {
        let mut z = vec![V3::default(); r.len()];
        for (row, (r, block)) in r.iter().zip(scale).enumerate() {
            let next = times(block, *r - self.beside(row, &z, true));
            if let Some(slot) = z.get_mut(row) {
                *slot = next;
            }
        }
        for (row, block) in scale.iter().enumerate().rev() {
            let step = times(block, self.beside(row, &z, false));
            if let Some(slot) = z.get_mut(row) {
                *slot = *slot - step;
            }
        }
        z
    }

    fn inverse(&self) -> Result<Vec<Block>, SimError> {
        (0..self.starts.len() - 1)
            .map(|row| {
                let span = self.span(row);
                let own = self.columns.get(span.clone()).map(|own| own.binary_search(&row));
                let Some(Ok(index)) = own else {
                    return Err(failed("a node of the mesh has no metal"));
                };
                let [a, b, c] = self
                    .blocks
                    .get(span.start + index)
                    .copied()
                    .unwrap_or_default()
                    .map(|[x, y, z]| V3::new(x, y, z));
                let whole = a.dot(b.cross(c));
                if whole.is_nan() || whole <= 0.0 {
                    return Err(failed("a node of the mesh has no stiffness"));
                }
                let [p, q, r] = [b.cross(c), c.cross(a), a.cross(b)].map(|v| v * (1.0 / whole));
                Ok([[p.x, q.x, r.x], [p.y, q.y, r.y], [p.z, q.z, r.z]])
            })
            .collect()
    }
}

pub(crate) fn dot(a: &[V3], b: &[V3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a.dot(*b)).sum()
}

fn push(to: &mut [V3], by: f64, from: &[V3]) {
    for (to, from) in to.iter_mut().zip(from) {
        *to = *to + *from * by;
    }
}

#[derive(Default)]
pub(crate) struct Holds {
    pub normals: Vec<Vec<V3>>,
    rows: Vec<Vec<V3>>,
}

impl Holds {
    pub(crate) fn new(count: usize) -> Self {
        Self { normals: vec![Vec::new(); count], rows: Vec::new() }
    }

    pub(crate) fn stop(&mut self, node: usize, way: V3) {
        if let Some(list) = self.normals.get_mut(node) {
            let free = list.iter().fold(way, |free, known| free - *known * free.dot(*known));
            if free.size() > 1e-4 {
                list.push(free.unit());
            }
        }
    }

    fn slide(&self, v: &mut [V3]) {
        for (v, normals) in v.iter_mut().zip(&self.normals) {
            for normal in normals {
                *v = *v - *normal * v.dot(*normal);
            }
        }
    }

    pub(crate) fn tie(&mut self, mut row: Vec<V3>) {
        let whole = dot(&row, &row).sqrt();
        self.slide(&mut row);
        for _ in 0..2 {
            for known in &self.rows {
                let along = dot(&row, known);
                push(&mut row, -along, known);
            }
        }
        let size = dot(&row, &row).sqrt();
        if size > whole * 1e-6 {
            self.rows.push(row.iter().map(|v| *v * (1.0 / size)).collect());
        }
    }

    fn free(&self, v: &mut [V3]) {
        self.slide(v);
        for row in &self.rows {
            let along = dot(v, row);
            push(v, -along, row);
        }
    }
}

pub(crate) fn solve(
    stiff: &Stiffness,
    holds: &Holds,
    nodes: &[V3],
    load: &[V3],
) -> Result<Vec<V3>, SimError> {
    let scale = stiff.inverse()?;
    let held = |node: usize| holds.normals.get(node).is_some_and(|normals| !normals.is_empty());
    let coarse = Coarse::new(stiff, nodes, held);
    let eased = |r: &[V3]| {
        let mut z = stiff.swept(&scale, r);
        coarse.add(r, &mut z);
        holds.free(&mut z);
        z
    };
    let mut x = vec![V3::default(); load.len()];
    let mut r = load.to_vec();
    holds.free(&mut r);
    let mut z = eased(&r);
    let mut p = z.clone();
    let mut size = dot(&r, &z);
    let goal = size * CLOSE * CLOSE;
    let mut ap = vec![V3::default(); load.len()];
    for _ in 0..TURNS {
        if size <= goal {
            return Ok(x);
        }
        stiff.apply(&p, &mut ap);
        holds.free(&mut ap);
        let bend = dot(&p, &ap);
        if !bend.is_finite() || bend <= 0.0 {
            return Err(failed("the part can still move freely"));
        }
        push(&mut x, size / bend, &p);
        push(&mut r, -size / bend, &ap);
        z = eased(&r);
        let next = dot(&r, &z);
        for (p, z) in p.iter_mut().zip(&z) {
            *p = *z + *p * (next / size);
        }
        size = next;
    }
    Err(failed("the solver did not settle"))
}

pub(crate) fn stresses(mesh: &Mesh, elastic: LameParams, moved: &[V3]) -> Result<Vec<[f64; 6]>, SimError> {
    const OWN: f64 = 1.927_050_983_124_842_3;
    const OTHER: f64 = -0.309_016_994_374_947_4;
    const ENDS: [[usize; 2]; 10] =
        [[0, 0], [1, 1], [2, 2], [3, 3], [0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]];
    let mut sums = vec![([0.0; 6], 0.0); mesh.nodes.len()];
    for tet in &mesh.tets {
        let place = points(&mesh.nodes, *tet);
        let mut at = [[0.0; 6]; 4];
        for (slot, point) in at.iter_mut().zip(GAUSS_POINTS) {
            let (_, grads) = elem_grads_at(&place, point)?;
            let mut strain = [0.0; 6];
            for ([gx, gy, gz], node) in grads.iter().zip(tet) {
                let u = moved.get(*node).copied().unwrap_or_default();
                let part = [
                    gx * u.x,
                    gy * u.y,
                    gz * u.z,
                    gy.mul_add(u.x, gx * u.y),
                    gz.mul_add(u.y, gy * u.z),
                    gz.mul_add(u.x, gx * u.z),
                ];
                for (sum, part) in strain.iter_mut().zip(part) {
                    *sum += part;
                }
            }
            *slot = elastic.stress(strain);
        }
        for (node, corners) in tet.iter().zip(ENDS) {
            let Some((sum, count)) = sums.get_mut(*node) else { continue };
            for corner in corners {
                for (index, stress) in at.iter().enumerate() {
                    let by = if index == corner { OWN } else { OTHER };
                    for (sum, part) in sum.iter_mut().zip(stress) {
                        *sum += by * 0.5 * part;
                    }
                }
            }
            *count += 1.0;
        }
    }
    Ok(sums
        .into_iter()
        .map(|(sum, count)| if count > 0.0 { sum.map(|part| part / count) } else { sum })
        .collect())
}
