use arc_kernel::solid::{Box3, V3};

use super::system::{Block, Stiffness, times};

const BOXES: f64 = 120.0;
const MODES: usize = 6;

pub(crate) struct Coarse {
    home: Vec<Option<usize>>,
    arm: Vec<V3>,
    size: usize,
    lower: Vec<f64>,
}

fn whole(value: f64, most: u32) -> u32 {
    (0..most).rev().find(|step| f64::from(*step) <= value).unwrap_or(0)
}

fn mode(arm: V3, index: usize) -> V3 {
    match index {
        0 => V3::X,
        1 => V3::Y,
        2 => V3::Z,
        3 => V3::X.cross(arm),
        4 => V3::Y.cross(arm),
        _ => V3::Z.cross(arm),
    }
}

fn factor(size: usize, a: &mut [f64]) {
    for row in 0..size {
        let (above, own) = a.split_at_mut(row * size);
        let Some(own) = own.get_mut(..size) else { return };
        let was = own.get(row).copied().unwrap_or_default();
        for (column, before) in above.chunks_exact(size).enumerate() {
            let sum: f64 = own.iter().zip(before).take(column).map(|(x, y)| x * y).sum();
            let pivot = before.get(column).copied().unwrap_or_default();
            if let Some(slot) = own.get_mut(column) {
                *slot = if pivot > 0.0 { (*slot - sum) / pivot } else { 0.0 };
            }
        }
        let left = was - own.iter().take(row).map(|x| x * x).sum::<f64>();
        if let Some(slot) = own.get_mut(row) {
            *slot = if left > was * 1e-9 { left.sqrt() } else { 0.0 };
        }
    }
}

impl Coarse {
    pub(crate) fn new(stiff: &Stiffness, nodes: &[V3], held: impl Fn(usize) -> bool) -> Self {
        let area = Box3::around(nodes.iter().copied())
            .unwrap_or(Box3 { low: V3::default(), high: V3::default() });
        let span = area.size();
        let side = (span.x * span.y * span.z / BOXES).cbrt().max(span.x.max(span.y).max(span.z) / 60.0);
        let shape = [span.x, span.y, span.z].map(|size| whole(size / side, 61) + 1);
        let mut names: Vec<(u32, u32, u32)> = Vec::new();
        let cell = |p: V3| {
            let [nx, ny, nz] = shape;
            let at = |x: f64, low: f64, size: f64, n: u32| {
                whole((x - low) / size.max(1e-12) * f64::from(n), n)
            };
            (
                at(p.x, area.low.x, span.x, nx),
                at(p.y, area.low.y, span.y, ny),
                at(p.z, area.low.z, span.z, nz),
            )
        };
        let cells: Vec<_> = nodes.iter().map(|p| cell(*p)).collect();
        names.extend(&cells);
        names.sort_unstable();
        names.dedup();
        let mut sums = vec![(V3::default(), 0.0); names.len()];
        let mut home: Vec<Option<usize>> = Vec::with_capacity(nodes.len());
        for (index, (p, cell)) in nodes.iter().zip(&cells).enumerate() {
            let own = names.binary_search(cell).ok();
            if let Some((sum, count)) = own.and_then(|own| sums.get_mut(own)) {
                *sum = *sum + *p;
                *count += 1.0;
            }
            home.push(own.filter(|_| !held(index)));
        }
        let arm = nodes
            .iter()
            .zip(&cells)
            .map(|(p, cell)| {
                let own = names.binary_search(cell).ok().and_then(|own| sums.get(own));
                own.map_or(V3::default(), |(sum, count)| (*p - *sum * (1.0 / count)) * (1.0 / side))
            })
            .collect();
        let size = names.len() * MODES;
        let mut out = Self { home, arm, size, lower: vec![0.0; size * size] };
        stiff.each(|row, column, block| out.gather(row, column, block));
        factor(size, &mut out.lower);
        out
    }

    fn place(&self, node: usize) -> Option<(usize, V3)> {
        let home = self.home.get(node).copied().flatten()?;
        Some((home * MODES, self.arm.get(node).copied()?))
    }

    fn gather(&mut self, row: usize, column: usize, block: &Block) {
        let (Some((down, a)), Some((right, b))) = (self.place(row), self.place(column)) else {
            return;
        };
        for across in 0..MODES {
            let pull = times(block, mode(b, across));
            for along in 0..MODES {
                let at = (down + along) * self.size + right + across;
                if let Some(slot) = self.lower.get_mut(at) {
                    *slot += mode(a, along).dot(pull);
                }
            }
        }
    }

    pub(crate) fn add(&self, r: &[V3], z: &mut [V3]) {
        let mut sum = vec![0.0; self.size];
        for (node, r) in r.iter().enumerate() {
            let Some((at, arm)) = self.place(node) else { continue };
            for (index, slot) in sum.iter_mut().skip(at).take(MODES).enumerate() {
                *slot += mode(arm, index).dot(*r);
            }
        }
        for (row, own) in self.lower.chunks_exact(self.size).enumerate() {
            let (done, rest) = sum.split_at_mut(row);
            let known: f64 = own.iter().zip(done.iter()).map(|(x, y)| x * y).sum();
            let pivot = own.get(row).copied().unwrap_or_default();
            if let Some(slot) = rest.first_mut() {
                *slot = if pivot > 0.0 { (*slot - known) / pivot } else { 0.0 };
            }
        }
        for (row, own) in self.lower.chunks_exact(self.size).enumerate().rev() {
            let (done, rest) = sum.split_at_mut(row);
            let pivot = own.get(row).copied().unwrap_or_default();
            let Some(slot) = rest.first_mut() else { continue };
            *slot = if pivot > 0.0 { *slot / pivot } else { 0.0 };
            for (to, by) in done.iter_mut().zip(own) {
                *to -= by * *slot;
            }
        }
        for (node, z) in z.iter_mut().enumerate() {
            let Some((at, arm)) = self.place(node) else { continue };
            for (index, by) in sum.iter().skip(at).take(MODES).enumerate() {
                *z = *z + mode(arm, index) * *by;
            }
        }
    }
}
