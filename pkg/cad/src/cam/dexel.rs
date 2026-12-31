use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::mesh::TriMesh;

use crate::cam::error::CamError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub a: f32,
    pub b: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DexelAxis {
    pub origin: [f32; 2],
    pub step: f32,
    pub nu: usize,
    pub nv: usize,
    pub offsets: Vec<u32>,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TriDexel {
    pub x: DexelAxis,
    pub y: DexelAxis,
    pub z: DexelAxis,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CutterShape {
    Flat { radius_mm: f64, height_mm: f64 },
    Ball { radius_mm: f64, height_mm: f64 },
    Torus { radius_mm: f64, corner_radius_mm: f64, height_mm: f64 },
}

impl CutterShape {
    #[must_use]
    pub fn radius(self) -> f64 {
        match self {
            Self::Flat { radius_mm, .. }
            | Self::Ball { radius_mm, .. }
            | Self::Torus { radius_mm, .. } => radius_mm,
        }
    }

    #[must_use]
    pub fn height(self) -> f64 {
        match self {
            Self::Flat { height_mm, .. }
            | Self::Ball { height_mm, .. }
            | Self::Torus { height_mm, .. } => height_mm,
        }
    }

    #[must_use]
    pub fn z_span_at_radial(self, d: f64, tip_z: f64) -> Option<(f64, f64)> {
        let r = self.radius();
        if d > r + 1e-6 {
            return None;
        }
        let h = self.height();
        let low = match self {
            Self::Flat { .. } => tip_z,
            Self::Ball { radius_mm, .. } => {
                let drop = (radius_mm * radius_mm - d * d).max(0.0).sqrt();
                tip_z + radius_mm - drop
            }
            Self::Torus { radius_mm, corner_radius_mm, .. } => {
                let rc = corner_radius_mm.clamp(0.0, radius_mm);
                let rm = radius_mm - rc;
                if d <= rm {
                    tip_z
                } else {
                    let dr = d - rm;
                    tip_z + rc - (rc * rc - dr * dr).max(0.0).sqrt()
                }
            }
        };
        let high = tip_z + h;
        (high > low).then_some((low, high))
    }

    #[must_use]
    pub fn half_chord_at_z(self, z_local: f64) -> Option<f64> {
        let h = self.height();
        if z_local < -1e-6 || z_local > h + 1e-6 {
            return None;
        }
        let r = self.radius();
        let c = match self {
            Self::Flat { .. } => r,
            Self::Ball { radius_mm, .. } => {
                if z_local >= radius_mm {
                    radius_mm
                } else {
                    let dz = radius_mm - z_local;
                    (radius_mm * radius_mm - dz * dz).max(0.0).sqrt()
                }
            }
            Self::Torus { radius_mm, corner_radius_mm, .. } => {
                let rc = corner_radius_mm.clamp(0.0, radius_mm);
                let rm = radius_mm - rc;
                if z_local >= rc {
                    radius_mm
                } else {
                    let mut lo = rm;
                    let mut hi = radius_mm;
                    for _ in 0..8 {
                        let mid = f64::midpoint(lo, hi);
                        let dr = mid - rm;
                        let z_at = rc - (rc * rc - dr * dr).max(0.0).sqrt();
                        if z_at < z_local { lo = mid } else { hi = mid }
                    }
                    f64::midpoint(lo, hi)
                }
            }
        };
        (c > 1e-6).then_some(c)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DexelGrid {
    pub origin: [f64; 2],
    pub step: f64,
    pub nu: usize,
    pub nv: usize,
    pub cols: Vec<Vec<Span>>,
}

#[derive(Debug, Clone)]
pub struct MutableTriDexel {
    pub(crate) x: DexelGrid,
    pub(crate) y: DexelGrid,
    pub(crate) z: DexelGrid,
}

fn to_f32(v: f64) -> f32 {
    format!("{v:.5}").parse::<f32>().unwrap_or(0.0)
}

fn count_cells(lo: f64, hi: f64, step: f64) -> usize {
    let raw = ((hi - lo) / step).ceil().clamp(1.0, 256.0);
    let mut n = 1_usize;
    while n < 256 && f64::from(u32::try_from(n).unwrap_or(256)) < raw {
        n = n.saturating_add(1);
    }
    n
}

pub(crate) fn merge_spans(spans: &mut Vec<Span>) {
    if spans.len() < 2 {
        spans.retain(|s| s.b - s.a > 1e-5);
        return;
    }
    spans.sort_by(|p, q| p.a.total_cmp(&q.a));
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    for s in spans.drain(..) {
        if s.b - s.a <= 1e-5 {
            continue;
        }
        if let Some(last) = out.last_mut()
            && s.a <= last.b + 1e-5
        {
            last.b = last.b.max(s.b);
        } else {
            out.push(s);
        }
    }
    *spans = out;
}

pub(crate) fn subtract_span(spans: &mut Vec<Span>, cut_a: f32, cut_b: f32) -> f64 {
    if cut_b <= cut_a || spans.is_empty() {
        return 0.0;
    }
    let mut removed = 0.0_f64;
    let mut out = Vec::with_capacity(spans.len() + 1);
    for &s in spans.iter() {
        if cut_b <= s.a || cut_a >= s.b {
            out.push(s);
            continue;
        }
        let ov_a = s.a.max(cut_a);
        let ov_b = s.b.min(cut_b);
        if ov_b > ov_a {
            removed += f64::from(ov_b - ov_a);
        }
        if s.a < cut_a - 1e-5 {
            out.push(Span { a: s.a, b: cut_a });
        }
        if s.b > cut_b + 1e-5 {
            out.push(Span { a: cut_b, b: s.b });
        }
    }
    *spans = out;
    removed
}

pub(crate) fn overlap_depth(spans: &[Span], a: f32, b: f32) -> f32 {
    if b <= a {
        return 0.0;
    }
    let mut best = 0.0_f32;
    for s in spans {
        let ov = s.b.min(b) - s.a.max(a);
        if ov > best {
            best = ov;
        }
    }
    best
}

pub(crate) fn axis_diff_max(a: &DexelAxis, b: &DexelAxis) -> f64 {
    let mut max_len = 0.0_f64;
    let n = a.nu.saturating_mul(a.nv).min(b.nu.saturating_mul(b.nv));
    for idx in 0..n {
        let Some((&a0, &a1)) = a.offsets.get(idx).zip(a.offsets.get(idx + 1)) else { break };
        let Some((&b0, &b1)) = b.offsets.get(idx).zip(b.offsets.get(idx + 1)) else { break };
        let a_slice = a.spans.get(usize::try_from(a0).unwrap_or(0)..usize::try_from(a1).unwrap_or(0)).unwrap_or(&[]);
        let b_slice = b.spans.get(usize::try_from(b0).unwrap_or(0)..usize::try_from(b1).unwrap_or(0)).unwrap_or(&[]);
        let mut rem = a_slice.to_vec();
        for bs in b_slice {
            let _r = subtract_span(&mut rem, bs.a, bs.b);
        }
        for rs in rem {
            max_len = max_len.max(f64::from(rs.b - rs.a));
        }
    }
    max_len
}

impl DexelAxis {
    #[must_use]
    pub fn volume_mm3(&self) -> f64 {
        let area = f64::from(self.step) * f64::from(self.step);
        let len_sum: f64 = self.spans.iter().map(|s| f64::from((s.b - s.a).max(0.0))).sum();
        len_sum * area
    }
}

impl TriDexel {
    #[must_use]
    pub fn volume_mm3(&self) -> f64 {
        (self.x.volume_mm3() + self.y.volume_mm3() + self.z.volume_mm3()) / 3.0
    }

    pub fn from_mesh(mesh: &TriMesh, bounds: Aabb3, step: f64) -> Result<Self, CamError> {
        let s = step.max(0.15);
        let mut tri = MutableTriDexel::empty(bounds, s);
        tri.rasterize_mesh(mesh)?;
        Ok(tri.snapshot())
    }
}

impl DexelGrid {
    fn filled(origin: [f64; 2], step: f64, nu: usize, nv: usize, span: Span) -> Self {
        Self { origin, step, nu, nv, cols: vec![vec![span]; nu.saturating_mul(nv)] }
    }

    fn empty(origin: [f64; 2], step: f64, nu: usize, nv: usize) -> Self {
        Self { origin, step, nu, nv, cols: vec![Vec::new(); nu.saturating_mul(nv)] }
    }

    fn idx(&self, iu: usize, iv: usize) -> usize {
        iv.saturating_mul(self.nu).saturating_add(iu)
    }

    fn coord(&self, iu: usize, iv: usize) -> (f64, f64) {
        let u = self.origin[0] + (f64::from(u32::try_from(iu).unwrap_or(0)) + 0.5) * self.step;
        let v = self.origin[1] + (f64::from(u32::try_from(iv).unwrap_or(0)) + 0.5) * self.step;
        (u, v)
    }

    fn range_for(&self, lo: f64, hi: f64, axis_idx: usize) -> (usize, usize) {
        let (n, o) = if axis_idx == 0 {
            (self.nu, self.origin[0])
        } else {
            (self.nv, self.origin[1])
        };
        let to_idx = |val: f64| -> usize {
            let raw = ((val - o) / self.step).floor();
            if !raw.is_finite() || raw <= 0.0 {
                return 0;
            }
            let mut k = 0_usize;
            while k < n && f64::from(u32::try_from(k).unwrap_or(u32::MAX)) < raw {
                k = k.saturating_add(1);
            }
            k.min(n)
        };
        let i0 = to_idx(lo);
        let i1 = to_idx(hi).saturating_add(1).min(n);
        (i0, i1)
    }

    fn to_axis(&self) -> DexelAxis {
        let mut offsets = Vec::with_capacity(self.cols.len() + 1);
        let mut spans = Vec::new();
        for col in &self.cols {
            offsets.push(u32::try_from(spans.len()).unwrap_or(u32::MAX));
            spans.extend_from_slice(col);
        }
        offsets.push(u32::try_from(spans.len()).unwrap_or(u32::MAX));
        DexelAxis {
            origin: [to_f32(self.origin[0]), to_f32(self.origin[1])],
            step: to_f32(self.step),
            nu: self.nu,
            nv: self.nv,
            offsets,
            spans,
        }
    }
}

fn ray_hit_2d_tri(p0: f64, p1: f64, a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Option<f32> {
    let e1u = b[0] - a[0];
    let e1v = b[1] - a[1];
    let e2u = c[0] - a[0];
    let e2v = c[1] - a[1];
    let det = e1u * e2v - e1v * e2u;
    if det.abs() <= 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let du = p0 - a[0];
    let dv = p1 - a[1];
    let u = (du * e2v - dv * e2u) * inv;
    let v = (e1u * dv - e1v * du) * inv;
    if u >= -1e-7 && v >= -1e-7 && u + v <= 1.0 + 1e-7 {
        let t = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
        Some(to_f32(t))
    } else {
        None
    }
}

fn raster_axis(grid: &mut DexelGrid, mesh: &TriMesh, permute: impl Fn(Vec3) -> [f64; 3]) -> Result<(), CamError> {
    let mut hits: Vec<Vec<f32>> = vec![Vec::new(); grid.cols.len()];
    for tri_idx in 0..mesh.triangle_count() {
        let (tri, _tag) = mesh.triangle(tri_idx)?;
        let a = permute(tri[0]);
        let b = permute(tri[1]);
        let c = permute(tri[2]);
        let (u0, u1) = (a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]));
        let (v0, v1) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        let (iu0, iu1) = grid.range_for(u0, u1, 0);
        let (iv0, iv1) = grid.range_for(v0, v1, 1);
        for iv in iv0..iv1 {
            for iu in iu0..iu1 {
                let (pu, pv) = grid.coord(iu, iv);
                if let Some(t) = ray_hit_2d_tri(pu, pv, a, b, c)
                    && let Some(bucket) = hits.get_mut(grid.idx(iu, iv))
                {
                    bucket.push(t);
                }
            }
        }
    }
    for (col, bucket) in grid.cols.iter_mut().zip(hits.iter_mut()) {
        bucket.sort_by(f32::total_cmp);
        bucket.dedup_by(|p, q| (*p - *q).abs() < 1e-4);
        let mut i = 0_usize;
        while i + 1 < bucket.len() {
            if let (Some(&ta), Some(&tb)) = (bucket.get(i), bucket.get(i + 1))
                && tb - ta > 1e-4
            {
                col.push(Span { a: ta, b: tb });
            }
            i += 2;
        }
        merge_spans(col);
    }
    Ok(())
}

impl MutableTriDexel {
    pub fn from_box(bounds: Aabb3, step: f64) -> Self {
        let nx = count_cells(bounds.min.x, bounds.max.x, step);
        let ny = count_cells(bounds.min.y, bounds.max.y, step);
        let nz = count_cells(bounds.min.z, bounds.max.z, step);
        let x = DexelGrid::filled([bounds.min.y, bounds.min.z], step, ny, nz, Span { a: to_f32(bounds.min.x), b: to_f32(bounds.max.x) });
        let y = DexelGrid::filled([bounds.min.x, bounds.min.z], step, nx, nz, Span { a: to_f32(bounds.min.y), b: to_f32(bounds.max.y) });
        let z = DexelGrid::filled([bounds.min.x, bounds.min.y], step, nx, ny, Span { a: to_f32(bounds.min.z), b: to_f32(bounds.max.z) });
        Self { x, y, z }
    }

    pub fn empty(bounds: Aabb3, step: f64) -> Self {
        let nx = count_cells(bounds.min.x, bounds.max.x, step);
        let ny = count_cells(bounds.min.y, bounds.max.y, step);
        let nz = count_cells(bounds.min.z, bounds.max.z, step);
        let x = DexelGrid::empty([bounds.min.y, bounds.min.z], step, ny, nz);
        let y = DexelGrid::empty([bounds.min.x, bounds.min.z], step, nx, nz);
        let z = DexelGrid::empty([bounds.min.x, bounds.min.y], step, nx, ny);
        Self { x, y, z }
    }

    pub fn rasterize_mesh(&mut self, mesh: &TriMesh) -> Result<(), CamError> {
        raster_axis(&mut self.x, mesh, |p| [p.y, p.z, p.x])?;
        raster_axis(&mut self.y, mesh, |p| [p.x, p.z, p.y])?;
        raster_axis(&mut self.z, mesh, |p| [p.x, p.y, p.z])?;
        Ok(())
    }

    pub fn probe_overlap(&self, tip: Vec3, cutter: CutterShape) -> f64 {
        let r = cutter.radius();
        let h = cutter.height();
        let (ix0, ix1) = self.z.range_for(tip.x - r, tip.x + r, 0);
        let (iy0, iy1) = self.z.range_for(tip.y - r, tip.y + r, 1);
        let mut worst = 0.0_f64;
        for iy in iy0..iy1 {
            for ix in ix0..ix1 {
                let (px, py) = self.z.coord(ix, iy);
                let d = (px - tip.x).hypot(py - tip.y);
                let Some((lo, hi)) = cutter.z_span_at_radial(d, tip.z) else { continue };
                if let Some(col) = self.z.cols.get(self.z.idx(ix, iy)) {
                    let ov = f64::from(overlap_depth(col, to_f32(lo), to_f32(hi.min(tip.z + h))));
                    if ov > worst {
                        worst = ov;
                    }
                }
            }
        }
        worst
    }

    pub fn subtract_cutter(&mut self, tip: Vec3, cutter: CutterShape) -> f64 {
        let r = cutter.radius();
        let h = cutter.height();
        let mut vol_z = 0.0_f64;
        let (ix0, ix1) = self.z.range_for(tip.x - r, tip.x + r, 0);
        let (iy0, iy1) = self.z.range_for(tip.y - r, tip.y + r, 1);
        let area = self.z.step * self.z.step;
        for iy in iy0..iy1 {
            for ix in ix0..ix1 {
                let (px, py) = self.z.coord(ix, iy);
                let d = (px - tip.x).hypot(py - tip.y);
                let Some((lo, hi)) = cutter.z_span_at_radial(d, tip.z) else { continue };
                let idx = self.z.idx(ix, iy);
                if let Some(col) = self.z.cols.get_mut(idx) {
                    vol_z += subtract_span(col, to_f32(lo), to_f32(hi)) * area;
                }
            }
        }
        let (yy0, yy1) = self.x.range_for(tip.y - r, tip.y + r, 0);
        let (yz0, yz1) = self.x.range_for(tip.z, tip.z + h, 1);
        for iz in yz0..yz1 {
            for iy in yy0..yy1 {
                let (py, pz) = self.x.coord(iy, iz);
                let Some(cr) = cutter.half_chord_at_z(pz - tip.z) else { continue };
                let dy = (py - tip.y).abs();
                if dy <= cr {
                    let dx = (cr * cr - dy * dy).max(0.0).sqrt();
                    let idx = self.x.idx(iy, iz);
                    if let Some(col) = self.x.cols.get_mut(idx) {
                        let _rm = subtract_span(col, to_f32(tip.x - dx), to_f32(tip.x + dx));
                    }
                }
            }
        }
        let (xx0, xx1) = self.y.range_for(tip.x - r, tip.x + r, 0);
        let (xz0, xz1) = self.y.range_for(tip.z, tip.z + h, 1);
        for iz in xz0..xz1 {
            for ix in xx0..xx1 {
                let (px, pz) = self.y.coord(ix, iz);
                let Some(cr) = cutter.half_chord_at_z(pz - tip.z) else { continue };
                let dx = (px - tip.x).abs();
                if dx <= cr {
                    let dy = (cr * cr - dx * dx).max(0.0).sqrt();
                    let idx = self.y.idx(ix, iz);
                    if let Some(col) = self.y.cols.get_mut(idx) {
                        let _rm = subtract_span(col, to_f32(tip.y - dy), to_f32(tip.y + dy));
                    }
                }
            }
        }
        vol_z
    }

    pub fn snapshot(&self) -> TriDexel {
        TriDexel { x: self.x.to_axis(), y: self.y.to_axis(), z: self.z.to_axis() }
    }
}
