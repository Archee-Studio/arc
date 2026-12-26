use crate::flat::{Box2, P2};

pub(super) const CHANNELS: usize = 4;
const MAX_GRID: usize = 128;

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub(super) p: P2,
    pub(super) channel: usize,
    pub(super) weight: f64,
}

pub(super) struct Grid {
    pub(super) low: P2,
    pub(super) cell: f64,
    pub(super) nx: usize,
    pub(super) ny: usize,
    bins: Vec<[f64; CHANNELS]>,
    prefix: Vec<[f64; CHANNELS]>,
}

impl Grid {
    pub(super) fn build(bounds: Box2, cell: f64, samples: &[Sample]) -> Self {
        let span_x = (bounds.high.x - bounds.low.x).max(cell);
        let span_y = (bounds.high.y - bounds.low.y).max(cell);
        let nx = usize_from((span_x / cell).ceil()).clamp(1, MAX_GRID);
        let ny = usize_from((span_y / cell).ceil()).clamp(1, MAX_GRID);
        let cell = (span_x / f64_from_usize(nx))
            .max(span_y / f64_from_usize(ny))
            .max(cell);
        let mut bins = vec![[0.0; CHANNELS]; nx * ny];
        for sample in samples {
            let ix = usize_from(((sample.p.x - bounds.low.x) / cell).floor()).min(nx - 1);
            let iy = usize_from(((sample.p.y - bounds.low.y) / cell).floor()).min(ny - 1);
            if let Some(slot) = bins.get_mut(iy * nx + ix)
                && let Some(val) = slot.get_mut(sample.channel)
            {
                *val += sample.weight;
            }
        }
        let pw = nx + 1;
        let mut prefix = vec![[0.0; CHANNELS]; pw * (ny + 1)];
        for iy in 0..ny {
            for ix in 0..nx {
                let cur = bins.get(iy * nx + ix).copied().unwrap_or([0.0; CHANNELS]);
                let left = prefix
                    .get((iy + 1) * pw + ix)
                    .copied()
                    .unwrap_or([0.0; CHANNELS]);
                let down = prefix
                    .get(iy * pw + (ix + 1))
                    .copied()
                    .unwrap_or([0.0; CHANNELS]);
                let diag = prefix.get(iy * pw + ix).copied().unwrap_or([0.0; CHANNELS]);
                if let Some(out) = prefix.get_mut((iy + 1) * pw + (ix + 1)) {
                    *out = add_sub(cur, left, down, diag);
                }
            }
        }
        Self {
            low: bounds.low,
            cell,
            nx,
            ny,
            bins,
            prefix,
        }
    }

    pub(super) fn window_sum(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> [f64; CHANNELS] {
        let pw = self.nx + 1;
        let a = self
            .prefix
            .get(y1 * pw + x1)
            .copied()
            .unwrap_or([0.0; CHANNELS]);
        let b = self
            .prefix
            .get(y1 * pw + x0)
            .copied()
            .unwrap_or([0.0; CHANNELS]);
        let c = self
            .prefix
            .get(y0 * pw + x1)
            .copied()
            .unwrap_or([0.0; CHANNELS]);
        let d = self
            .prefix
            .get(y0 * pw + x0)
            .copied()
            .unwrap_or([0.0; CHANNELS]);
        let [a0, a1, a2, a3] = a;
        let [b0, b1, b2, b3] = b;
        let [c0, c1, c2, c3] = c;
        let [d0, d1, d2, d3] = d;
        [
            a0 - b0 - c0 + d0,
            a1 - b1 - c1 + d1,
            a2 - b2 - c2 + d2,
            a3 - b3 - c3 + d3,
        ]
    }

    fn cell_total(&self, ix: usize, iy: usize) -> f64 {
        self.bins
            .get(iy * self.nx + ix)
            .map_or(0.0, |&[a, b, c, d]| a + b + c + d)
    }

    fn flood(&self, start: (usize, usize), id: usize, owner: &mut [Option<usize>]) -> Box2 {
        let (mut lo_x, mut hi_x) = (start.0, start.0 + 1);
        let (mut lo_y, mut hi_y) = (start.1, start.1 + 1);
        let mut stack = vec![start];
        if let Some(slot) = owner.get_mut(start.1 * self.nx + start.0) {
            *slot = Some(id);
        }
        while let Some((cx, cy)) = stack.pop() {
            lo_x = lo_x.min(cx);
            hi_x = hi_x.max(cx + 1);
            lo_y = lo_y.min(cy);
            hi_y = hi_y.max(cy + 1);
            for ny in cy.saturating_sub(1)..=(cy + 1).min(self.ny - 1) {
                for nx in cx.saturating_sub(1)..=(cx + 1).min(self.nx - 1) {
                    let idx = ny * self.nx + nx;
                    if self.cell_total(nx, ny) > 0.0 && owner.get(idx).copied().flatten().is_none()
                    {
                        if let Some(slot) = owner.get_mut(idx) {
                            *slot = Some(id);
                        }
                        stack.push((nx, ny));
                    }
                }
            }
        }
        Box2 {
            low: P2::new(
                f64_from_usize(lo_x).mul_add(self.cell, self.low.x),
                f64_from_usize(lo_y).mul_add(self.cell, self.low.y),
            ),
            high: P2::new(
                f64_from_usize(hi_x).mul_add(self.cell, self.low.x),
                f64_from_usize(hi_y).mul_add(self.cell, self.low.y),
            ),
        }
    }

    pub(super) fn components(&self) -> (Vec<Option<usize>>, Vec<Box2>) {
        let mut owner = vec![None; self.nx * self.ny];
        let mut boxes = Vec::new();
        for sy in 0..self.ny {
            for sx in 0..self.nx {
                let start = sy * self.nx + sx;
                if self.cell_total(sx, sy) > 0.0 && owner.get(start).copied().flatten().is_none() {
                    let id = boxes.len();
                    boxes.push(self.flood((sx, sy), id, &mut owner));
                }
            }
        }
        (owner, boxes)
    }

    pub(super) fn peak_component(
        &self,
        owner: &[Option<usize>],
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
    ) -> Option<usize> {
        let mut best: Option<(f64, usize)> = None;
        for iy in y0..y1 {
            for ix in x0..x1 {
                let total = self.cell_total(ix, iy);
                if let Some(id) = owner.get(iy * self.nx + ix).copied().flatten()
                    && best.is_none_or(|(score, _)| total > score)
                {
                    best = Some((total, id));
                }
            }
        }
        best.map(|(_, id)| id)
    }
}

const fn add_sub(
    cur: [f64; CHANNELS],
    left: [f64; CHANNELS],
    down: [f64; CHANNELS],
    diag: [f64; CHANNELS],
) -> [f64; CHANNELS] {
    [
        cur[0] + left[0] + down[0] - diag[0],
        cur[1] + left[1] + down[1] - diag[1],
        cur[2] + left[2] + down[2] - diag[2],
        cur[3] + left[3] + down[3] - diag[3],
    ]
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::as_conversions,
    reason = "clamped non-negative grid coordinate fits in usize"
)]
pub(super) fn usize_from(value: f64) -> usize {
    value.max(0.0) as usize
}

#[expect(
    clippy::cast_precision_loss,
    clippy::as_conversions,
    reason = "grid dimensions are at most 128"
)]
pub(super) const fn f64_from_usize(value: usize) -> f64 {
    value as f64
}
