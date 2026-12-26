use super::{Edge, Outline, Point};
use crate::shade::cell;

const SLACK: f64 = 1e-6;
const BANDS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Side {
    pub(crate) edge: Edge,
    pub(crate) disc: Option<(Point, f64)>,
    pub(crate) long: f64,
    low: Point,
    high: Point,
}

impl Side {
    fn new(edge: Edge) -> Self {
        let (low, high) = edge.area();
        let dx = edge.b.0 - edge.a.0;
        let dy = edge.b.1 - edge.a.1;
        Self {
            disc: edge.disc(),
            long: dx.mul_add(dx, dy * dy).sqrt(),
            edge,
            low: (low.0 - SLACK, low.1 - SLACK),
            high: (high.0 + SLACK, high.1 + SLACK),
        }
    }

    pub(crate) fn holds(&self, x: f64, y: f64) -> bool {
        self.low.0 <= x && x <= self.high.0 && self.low.1 <= y && y <= self.high.1
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Batch {
    middle: Point,
    half: Point,
    start: usize,
    end: usize,
}

impl Batch {
    fn new(start: usize, sides: &[Side]) -> Self {
        let first = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let (x0, y0, x1, y1) = sides.iter().fold(first, |(x0, y0, x1, y1), side| {
            let (low, high) = (side.low, side.high);
            (x0.min(low.0), y0.min(low.1), x1.max(high.0), y1.max(high.1))
        });
        Self {
            middle: (f64::midpoint(x0, x1), f64::midpoint(y0, y1)),
            half: ((x1 - x0).mul_add(0.5, SLACK), (y1 - y0).mul_add(0.5, SLACK)),
            start,
            end: start + sides.len(),
        }
    }

    fn crossed(&self, from: Point, way: Point) -> bool {
        let (x, y) = (self.middle.0 - from.0, self.middle.1 - from.1);
        let off = x.mul_add(way.1, -(y * way.0)).abs();
        off <= self.half.0.mul_add(way.1.abs(), self.half.1 * way.0.abs())
    }
}

pub(crate) fn batch(count: usize) -> usize {
    count.isqrt().max(4)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RingKind {
    Circle { cx: f64, cy: f64, r: f64, r2: f64 },
    Rect { x0: f64, x1: f64, y0: f64, y1: f64 },
    General,
}

fn detect_kind(outline: &Outline) -> RingKind {
    match outline.vertices.as_slice() {
        [a, b] => {
            let pos = (a.bulge - 1.0).abs() < 1e-12 && (b.bulge - 1.0).abs() < 1e-12;
            let neg = (a.bulge + 1.0).abs() < 1e-12 && (b.bulge + 1.0).abs() < 1e-12;
            if pos || neg {
                let cx = f64::midpoint(a.x, b.x);
                let cy = f64::midpoint(a.y, b.y);
                let dx = a.x - cx;
                let dy = a.y - cy;
                let r2 = dx.mul_add(dx, dy * dy);
                if r2 > 1e-18 {
                    return RingKind::Circle {
                        cx,
                        cy,
                        r: r2.sqrt(),
                        r2,
                    };
                }
            }
            RingKind::General
        }
        [v0, v1, v2, v3] => {
            let flat = [v0, v1, v2, v3].into_iter().all(|v| v.bulge.abs() < 1e-12);
            if !flat {
                return RingKind::General;
            }
            let eps = 1e-12;
            let pairs = [(v0, v1), (v1, v2), (v2, v3), (v3, v0)];
            let mut prev_h: Option<bool> = None;
            for (p, q) in pairs {
                let dx = (q.x - p.x).abs();
                let dy = (q.y - p.y).abs();
                let horiz = dy < eps && dx > eps;
                let vert = dx < eps && dy > eps;
                if !horiz && !vert {
                    return RingKind::General;
                }
                if prev_h == Some(horiz) {
                    return RingKind::General;
                }
                prev_h = Some(horiz);
            }
            let x0 = v0.x.min(v1.x).min(v2.x).min(v3.x);
            let x1 = v0.x.max(v1.x).max(v2.x).max(v3.x);
            let y0 = v0.y.min(v1.y).min(v2.y).min(v3.y);
            let y1 = v0.y.max(v1.y).max(v2.y).max(v3.y);
            if x1 > x0 + eps && y1 > y0 + eps {
                return RingKind::Rect { x0, x1, y0, y1 };
            }
            RingKind::General
        }
        _ => RingKind::General,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FlatSeg {
    ax: f64,
    ay: f64,
    by: f64,
    dx: f64,
    dy: f64,
    x_lo: f64,
    x_hi: f64,
    dy_pos: bool,
}

impl FlatSeg {
    const EMPTY: Self = Self {
        ax: 0.0,
        ay: 0.0,
        by: 0.0,
        dx: 0.0,
        dy: 0.0,
        x_lo: 0.0,
        x_hi: 0.0,
        dy_pos: true,
    };

    fn from_side(side: &Side) -> Option<Self> {
        let ((ax, ay), (bx, by)) = (side.edge.a, side.edge.b);
        if (by - ay).abs() == 0.0 {
            return None;
        }
        Some(Self {
            ax,
            ay,
            by,
            dx: bx - ax,
            dy: by - ay,
            x_lo: side.low.0,
            x_hi: side.high.0,
            dy_pos: by > ay,
        })
    }

    #[inline]
    fn flips(self, x: f64, y: f64) -> bool {
        if x > self.x_hi || ((self.ay > y) == (self.by > y)) {
            return false;
        }
        if x < self.x_lo {
            return true;
        }
        let side = self.dx.mul_add(y - self.ay, -(self.dy * (x - self.ax)));
        if self.dy_pos { side > 0.0 } else { side < 0.0 }
    }

    #[inline]
    fn flips4(self, xs: [f64; 4], ys: [f64; 4]) -> [bool; 4] {
        let s0 = (self.ay > ys[0]) ^ (self.by > ys[0]);
        let s1 = (self.ay > ys[1]) ^ (self.by > ys[1]);
        let s2 = (self.ay > ys[2]) ^ (self.by > ys[2]);
        let s3 = (self.ay > ys[3]) ^ (self.by > ys[3]);
        let c0 = self
            .dx
            .mul_add(ys[0] - self.ay, -(self.dy * (xs[0] - self.ax)));
        let c1 = self
            .dx
            .mul_add(ys[1] - self.ay, -(self.dy * (xs[1] - self.ax)));
        let c2 = self
            .dx
            .mul_add(ys[2] - self.ay, -(self.dy * (xs[2] - self.ax)));
        let c3 = self
            .dx
            .mul_add(ys[3] - self.ay, -(self.dy * (xs[3] - self.ax)));
        let r = if self.dy_pos {
            [c0 > 0.0, c1 > 0.0, c2 > 0.0, c3 > 0.0]
        } else {
            [c0 < 0.0, c1 < 0.0, c2 < 0.0, c3 < 0.0]
        };
        [
            s0 & (xs[0] <= self.x_hi) & ((xs[0] < self.x_lo) | r[0]),
            s1 & (xs[1] <= self.x_hi) & ((xs[1] < self.x_lo) | r[1]),
            s2 & (xs[2] <= self.x_hi) & ((xs[2] < self.x_lo) | r[2]),
            s3 & (xs[3] <= self.x_hi) & ((xs[3] < self.x_lo) | r[3]),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ArcSeg {
    ax: f64,
    ay: f64,
    by: f64,
    dx: f64,
    dy: f64,
    cx: f64,
    cy: f64,
    r2: f64,
    x_lo: f64,
    x_hi: f64,
    y_lo: f64,
    y_hi: f64,
    bulge_pos: bool,
    dy_pos: bool,
}

impl ArcSeg {
    const EMPTY: Self = Self {
        ax: 0.0,
        ay: 0.0,
        by: 0.0,
        dx: 0.0,
        dy: 0.0,
        cx: 0.0,
        cy: 0.0,
        r2: 0.0,
        x_lo: 0.0,
        x_hi: 0.0,
        y_lo: 0.0,
        y_hi: 0.0,
        bulge_pos: true,
        dy_pos: true,
    };

    fn from_side(side: &Side, center: Point, radius: f64) -> Self {
        let ((ax, ay), (bx, by)) = (side.edge.a, side.edge.b);
        Self {
            ax,
            ay,
            by,
            dx: bx - ax,
            dy: by - ay,
            cx: center.0,
            cy: center.1,
            r2: radius * radius,
            x_lo: side.low.0,
            x_hi: side.high.0,
            y_lo: side.low.1,
            y_hi: side.high.1,
            bulge_pos: side.edge.bulge > 0.0,
            dy_pos: by > ay,
        }
    }

    #[inline]
    fn flips(self, x: f64, y: f64) -> bool {
        if x > self.x_hi || y < self.y_lo || y > self.y_hi {
            return false;
        }
        if x < self.x_lo {
            return (self.ay > y) != (self.by > y);
        }
        let raw = self.dx.mul_add(y - self.ay, -(self.dy * (x - self.ax)));
        let side = if raw.abs() > 0.0 {
            raw
        } else if self.dy.abs() > 0.0 {
            -self.dy
        } else {
            self.dx
        };
        let crossed = ((self.ay > y) != (self.by > y)) && ((side > 0.0) == self.dy_pos);
        let ddx = x - self.cx;
        let ddy = y - self.cy;
        let bowed = ((side < 0.0) == self.bulge_pos) && (ddx.mul_add(ddx, ddy * ddy) < self.r2);
        crossed != bowed
    }

    #[inline]
    fn flips4(self, xs: [f64; 4], ys: [f64; 4]) -> [bool; 4] {
        [
            self.flips(xs[0], ys[0]),
            self.flips(xs[1], ys[1]),
            self.flips(xs[2], ys[2]),
            self.flips(xs[3], ys[3]),
        ]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ring {
    kind: RingKind,
    sides: Vec<Side>,
    batches: Vec<Batch>,
    x_lo: f64,
    x_hi: f64,
    low: f64,
    high: f64,
    inv_step: f64,
    band_count: usize,
    flat_offsets: Vec<u32>,
    band_flats: Vec<FlatSeg>,
    arc_offsets: Vec<u32>,
    band_arcs: Vec<ArcSeg>,
}

fn build_offsets(counts: &[u32]) -> (Vec<u32>, usize) {
    let mut offsets = Vec::with_capacity(counts.len() + 1);
    let mut total = 0_u32;
    offsets.push(0);
    for &c in counts {
        total = total.saturating_add(c);
        offsets.push(total);
    }
    (offsets, usize::try_from(total).unwrap_or(0))
}

impl Ring {
    pub(crate) fn new(outline: &Outline) -> Self {
        let kind = detect_kind(outline);
        let sides: Vec<Side> = outline.edges().map(Side::new).collect();
        let (x_lo, low, x_hi, high) = sides.iter().fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |(x0, y0, x1, y1), side| {
                (
                    x0.min(side.low.0),
                    y0.min(side.low.1),
                    x1.max(side.high.0),
                    y1.max(side.high.1),
                )
            },
        );
        let count = if kind != RingKind::General {
            0
        } else if sides.len() > 8 {
            sides.len().min(BANDS)
        } else {
            1
        };
        let chunk = batch(sides.len());
        let batches = if kind != RingKind::General {
            Vec::new()
        } else {
            sides
                .chunks(chunk)
                .enumerate()
                .map(|(idx, slice)| Batch::new(idx * chunk, slice))
                .collect()
        };
        let step = (high - low).max(SLACK) / f64::from(u32::try_from(count.max(1)).unwrap_or(1));
        let inv_step = 1.0 / step;
        let mut flat_offsets = Vec::new();
        let mut band_flats = Vec::new();
        let mut arc_offsets = Vec::new();
        let mut band_arcs = Vec::new();
        if count > 0 {
            let mut f_counts = vec![0_u32; count];
            let mut a_counts = vec![0_u32; count];
            for side in &sides {
                let first = cell((side.low.1 - low) * inv_step, count);
                let last = cell((side.high.1 - low) * inv_step, count);
                if side.disc.is_some() {
                    for slot in a_counts.iter_mut().take(last + 1).skip(first) {
                        *slot = slot.saturating_add(1);
                    }
                } else if (side.edge.b.1 - side.edge.a.1).abs() > 0.0 {
                    for slot in f_counts.iter_mut().take(last + 1).skip(first) {
                        *slot = slot.saturating_add(1);
                    }
                }
            }
            let (fo, f_total) = build_offsets(&f_counts);
            let (ao, a_total) = build_offsets(&a_counts);
            let mut f_cur = fo.clone();
            let mut a_cur = ao.clone();
            band_flats = vec![FlatSeg::EMPTY; f_total];
            band_arcs = vec![ArcSeg::EMPTY; a_total];
            for side in &sides {
                let first = cell((side.low.1 - low) * inv_step, count);
                let last = cell((side.high.1 - low) * inv_step, count);
                if let Some((center, radius)) = side.disc {
                    let seg = ArcSeg::from_side(side, center, radius);
                    for cur in a_cur.iter_mut().take(last + 1).skip(first) {
                        if let Ok(pos) = usize::try_from(*cur)
                            && let Some(slot) = band_arcs.get_mut(pos)
                        {
                            *slot = seg;
                        }
                        *cur = cur.saturating_add(1);
                    }
                } else if let Some(seg) = FlatSeg::from_side(side) {
                    for cur in f_cur.iter_mut().take(last + 1).skip(first) {
                        if let Ok(pos) = usize::try_from(*cur)
                            && let Some(slot) = band_flats.get_mut(pos)
                        {
                            *slot = seg;
                        }
                        *cur = cur.saturating_add(1);
                    }
                }
            }
            flat_offsets = fo;
            arc_offsets = ao;
        }
        Self {
            kind,
            sides,
            batches,
            x_lo,
            x_hi,
            low,
            high,
            inv_step,
            band_count: count,
            flat_offsets,
            band_flats,
            arc_offsets,
            band_arcs,
        }
    }

    pub(crate) const fn kind(&self) -> RingKind {
        self.kind
    }

    pub(crate) fn across(&self, from: Point, way: Point) -> impl Iterator<Item = &Side> {
        let sides = &self.sides;
        let full = self.batches.is_empty();
        let direct = full.then_some(sides.as_slice()).into_iter().flatten();
        let batched = self
            .batches
            .iter()
            .filter(move |batch| batch.crossed(from, way))
            .flat_map(move |batch| sides.get(batch.start..batch.end).into_iter().flatten());
        direct.chain(batched)
    }

    #[inline]
    fn band_range(offsets: &[u32], band: usize) -> Option<(usize, usize)> {
        let (&start, &end) = (offsets.get(band)?, offsets.get(band + 1)?);
        Some((usize::try_from(start).ok()?, usize::try_from(end).ok()?))
    }

    #[inline]
    fn contains_in_band(&self, band: usize, x: f64, y: f64) -> bool {
        let mut inside = false;
        if let Some((s, e)) = Self::band_range(&self.flat_offsets, band)
            && let Some(segs) = self.band_flats.get(s..e)
        {
            for &seg in segs {
                inside ^= seg.flips(x, y);
            }
        }
        if let Some((s, e)) = Self::band_range(&self.arc_offsets, band)
            && let Some(segs) = self.band_arcs.get(s..e)
        {
            for &seg in segs {
                inside ^= seg.flips(x, y);
            }
        }
        inside
    }

    pub(crate) fn contains(&self, x: f64, y: f64) -> bool {
        match self.kind {
            RingKind::Circle { cx, cy, r2, .. } => {
                let dx = x - cx;
                let dy = y - cy;
                dx.mul_add(dx, dy * dy) < r2
            }
            RingKind::Rect { x0, x1, y0, y1 } => x >= x0 && x < x1 && y >= y0 && y < y1,
            RingKind::General => {
                if x < self.x_lo || x > self.x_hi || y < self.low || y > self.high {
                    return false;
                }
                let band = cell((y - self.low) * self.inv_step, self.band_count);
                self.contains_in_band(band, x, y)
            }
        }
    }

    pub(crate) fn contains_batch4(&self, xs: [f64; 4], ys: [f64; 4]) -> [bool; 4] {
        match self.kind {
            RingKind::Circle { cx, cy, r2, .. } => [
                (xs[0] - cx).mul_add(xs[0] - cx, (ys[0] - cy) * (ys[0] - cy)) < r2,
                (xs[1] - cx).mul_add(xs[1] - cx, (ys[1] - cy) * (ys[1] - cy)) < r2,
                (xs[2] - cx).mul_add(xs[2] - cx, (ys[2] - cy) * (ys[2] - cy)) < r2,
                (xs[3] - cx).mul_add(xs[3] - cx, (ys[3] - cy) * (ys[3] - cy)) < r2,
            ],
            RingKind::Rect { x0, x1, y0, y1 } => [
                (xs[0] >= x0) & (xs[0] < x1) & (ys[0] >= y0) & (ys[0] < y1),
                (xs[1] >= x0) & (xs[1] < x1) & (ys[1] >= y0) & (ys[1] < y1),
                (xs[2] >= x0) & (xs[2] < x1) & (ys[2] >= y0) & (ys[2] < y1),
                (xs[3] >= x0) & (xs[3] < x1) & (ys[3] >= y0) & (ys[3] < y1),
            ],
            RingKind::General => {
                let in_box = [
                    (xs[0] >= self.x_lo)
                        & (xs[0] <= self.x_hi)
                        & (ys[0] >= self.low)
                        & (ys[0] <= self.high),
                    (xs[1] >= self.x_lo)
                        & (xs[1] <= self.x_hi)
                        & (ys[1] >= self.low)
                        & (ys[1] <= self.high),
                    (xs[2] >= self.x_lo)
                        & (xs[2] <= self.x_hi)
                        & (ys[2] >= self.low)
                        & (ys[2] <= self.high),
                    (xs[3] >= self.x_lo)
                        & (xs[3] <= self.x_hi)
                        & (ys[3] >= self.low)
                        & (ys[3] <= self.high),
                ];
                if !(in_box[0] | in_box[1] | in_box[2] | in_box[3]) {
                    return [false; 4];
                }
                let b0 = cell((ys[0] - self.low) * self.inv_step, self.band_count);
                let b1 = cell((ys[1] - self.low) * self.inv_step, self.band_count);
                let b2 = cell((ys[2] - self.low) * self.inv_step, self.band_count);
                let b3 = cell((ys[3] - self.low) * self.inv_step, self.band_count);
                if b0 == b1 && b1 == b2 && b2 == b3 {
                    let mut inside = [false; 4];
                    if let Some((s, e)) = Self::band_range(&self.flat_offsets, b0)
                        && let Some(segs) = self.band_flats.get(s..e)
                    {
                        for &seg in segs {
                            let f = seg.flips4(xs, ys);
                            inside[0] ^= f[0];
                            inside[1] ^= f[1];
                            inside[2] ^= f[2];
                            inside[3] ^= f[3];
                        }
                    }
                    if let Some((s, e)) = Self::band_range(&self.arc_offsets, b0)
                        && let Some(segs) = self.band_arcs.get(s..e)
                    {
                        for &seg in segs {
                            let f = seg.flips4(xs, ys);
                            inside[0] ^= f[0];
                            inside[1] ^= f[1];
                            inside[2] ^= f[2];
                            inside[3] ^= f[3];
                        }
                    }
                    return [
                        in_box[0] & inside[0],
                        in_box[1] & inside[1],
                        in_box[2] & inside[2],
                        in_box[3] & inside[3],
                    ];
                }
                [
                    in_box[0] && self.contains_in_band(b0, xs[0], ys[0]),
                    in_box[1] && self.contains_in_band(b1, xs[1], ys[1]),
                    in_box[2] && self.contains_in_band(b2, xs[2], ys[2]),
                    in_box[3] && self.contains_in_band(b3, xs[3], ys[3]),
                ]
            }
        }
    }
}

#[cfg(test)]
#[path = "ring.test.rs"]
mod tests;
