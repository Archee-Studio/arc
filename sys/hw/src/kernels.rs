use crate::error::HwError;

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct SoaVec3Ref<'a> {
    pub x: &'a [f64],
    pub y: &'a [f64],
    pub z: &'a [f64],
}

impl<'a> SoaVec3Ref<'a> {
    #[must_use]
    pub const fn new(x: &'a [f64], y: &'a [f64], z: &'a [f64]) -> Self {
        Self { x, y, z }
    }

    pub fn checked_len(self) -> Result<usize, HwError> {
        let len = self.x.len();
        if self.y.len() != len {
            return Err(HwError::LengthMismatch {
                expected: len,
                found: self.y.len(),
            });
        }
        if self.z.len() != len {
            return Err(HwError::LengthMismatch {
                expected: len,
                found: self.z.len(),
            });
        }
        Ok(len)
    }
}

#[derive(Debug)]
pub struct SoaVec3Mut<'a> {
    pub x: &'a mut [f64],
    pub y: &'a mut [f64],
    pub z: &'a mut [f64],
}

impl<'a> SoaVec3Mut<'a> {
    #[must_use]
    pub const fn new(x: &'a mut [f64], y: &'a mut [f64], z: &'a mut [f64]) -> Self {
        Self { x, y, z }
    }

    pub fn checked_len(&self) -> Result<usize, HwError> {
        let len = self.x.len();
        if self.y.len() != len {
            return Err(HwError::LengthMismatch {
                expected: len,
                found: self.y.len(),
            });
        }
        if self.z.len() != len {
            return Err(HwError::LengthMismatch {
                expected: len,
                found: self.z.len(),
            });
        }
        Ok(len)
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Aabb3 {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

pub fn dot_soa(a: SoaVec3Ref<'_>, b: SoaVec3Ref<'_>, out: &mut [f64]) -> Result<(), HwError> {
    let len = a.checked_len()?;
    let b_len = b.checked_len()?;
    if b_len != len {
        return Err(HwError::LengthMismatch {
            expected: len,
            found: b_len,
        });
    }
    if out.len() != len {
        return Err(HwError::LengthMismatch {
            expected: len,
            found: out.len(),
        });
    }

    let (ax_chunks, ax_rem) = a.x.as_chunks::<4>();
    let (ay_chunks, ay_rem) = a.y.as_chunks::<4>();
    let (az_chunks, az_rem) = a.z.as_chunks::<4>();
    let (bx_chunks, bx_rem) = b.x.as_chunks::<4>();
    let (by_chunks, by_rem) = b.y.as_chunks::<4>();
    let (bz_chunks, bz_rem) = b.z.as_chunks::<4>();
    let (out_chunks, out_rem) = out.as_chunks_mut::<4>();

    let iter_a = ax_chunks.iter().zip(ay_chunks).zip(az_chunks);
    let iter_b = bx_chunks.iter().zip(by_chunks).zip(bz_chunks);

    for ((oc, ((ax, ay), az)), ((bx, by), bz)) in out_chunks.iter_mut().zip(iter_a).zip(iter_b) {
        for (((((o, x1), y1), z1), x2), (y2, z2)) in oc
            .iter_mut()
            .zip(ax)
            .zip(ay)
            .zip(az)
            .zip(bx)
            .zip(by.iter().zip(bz))
        {
            *o = (*x1 * *x2) + (*y1 * *y2) + (*z1 * *z2);
        }
    }

    for (((((o, x1), y1), z1), x2), (y2, z2)) in out_rem
        .iter_mut()
        .zip(ax_rem)
        .zip(ay_rem)
        .zip(az_rem)
        .zip(bx_rem)
        .zip(by_rem.iter().zip(bz_rem))
    {
        *o = (*x1 * *x2) + (*y1 * *y2) + (*z1 * *z2);
    }

    Ok(())
}

pub fn add_scaled_soa(
    dst: SoaVec3Mut<'_>,
    src: SoaVec3Ref<'_>,
    scale: f64,
) -> Result<(), HwError> {
    let len = dst.checked_len()?;
    let src_len = src.checked_len()?;
    if src_len != len {
        return Err(HwError::LengthMismatch {
            expected: len,
            found: src_len,
        });
    }

    add_scaled_axis(dst.x, src.x, scale);
    add_scaled_axis(dst.y, src.y, scale);
    add_scaled_axis(dst.z, src.z, scale);
    Ok(())
}

fn add_scaled_axis(dst: &mut [f64], src: &[f64], scale: f64) {
    let (dst_chunks, dst_rem) = dst.as_chunks_mut::<4>();
    let (src_chunks, src_rem) = src.as_chunks::<4>();

    for (dc, sc) in dst_chunks.iter_mut().zip(src_chunks) {
        for (d, s) in dc.iter_mut().zip(sc) {
            *d += *s * scale;
        }
    }
    for (d, s) in dst_rem.iter_mut().zip(src_rem) {
        *d += *s * scale;
    }
}

pub fn aabb_min_max_soa(points: SoaVec3Ref<'_>) -> Result<Aabb3, HwError> {
    let len = points.checked_len()?;
    if len == 0 {
        return Err(HwError::EmptyInput);
    }
    let Some((&x0, &y0, &z0)) = points
        .x
        .first()
        .zip(points.y.first())
        .and_then(|(x, y)| points.z.first().map(|z| (x, y, z)))
    else {
        return Err(HwError::EmptyInput);
    };

    let (min_x, max_x) = min_max_axis(points.x, x0);
    let (min_y, max_y) = min_max_axis(points.y, y0);
    let (min_z, max_z) = min_max_axis(points.z, z0);

    Ok(Aabb3 {
        min: [min_x, min_y, min_z],
        max: [max_x, max_y, max_z],
    })
}

fn min_max_axis(values: &[f64], seed: f64) -> (f64, f64) {
    let mut min_lanes = [seed; 4];
    let mut max_lanes = [seed; 4];
    let (chunks, rem) = values.as_chunks::<4>();

    for chunk in chunks {
        for ((lo, hi), &v) in min_lanes.iter_mut().zip(max_lanes.iter_mut()).zip(chunk) {
            *lo = lo.min(v);
            *hi = hi.max(v);
        }
    }

    let mut lo = seed;
    let mut hi = seed;
    for &lane_lo in &min_lanes {
        lo = lo.min(lane_lo);
    }
    for &lane_hi in &max_lanes {
        hi = hi.max(lane_hi);
    }
    for &v in rem {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    (lo, hi)
}
