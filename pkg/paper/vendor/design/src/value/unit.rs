use arc_syntax::{DIM_STEP, Dims};

fn rad_mismatch(a: Dims, b: Dims) -> bool {
    let rad2 = [0, 0, 0, 0, 2 * DIM_STEP];
    let rad_neg2 = [0, 0, 0, 0, -2 * DIM_STEP];
    let plain = [0; 5];
    (a == plain && (b == rad2 || b == rad_neg2)) || (b == plain && (a == rad2 || a == rad_neg2))
}

pub(super) fn unit_fix(a: Dims, b: Dims, base: &str) -> String {
    if rad_mismatch(a, b) {
        format!("{base}; torque is power / speed * 1 rad (not / (speed * 1 rad))")
    } else {
        base.to_owned()
    }
}

pub(super) fn round_dim(wide: f64) -> Option<i16> {
    let rounded = wide.round();
    if !(-600.0..=600.0).contains(&rounded) || (rounded - wide).abs() >= 1e-9 {
        return None;
    }
    if rounded.abs() < 0.5 {
        return Some(0);
    }
    let bits = rounded.to_bits();
    let negative = (bits >> 63) != 0;
    let exp = i32::try_from((bits >> 52) & 0x7ff).ok()? - 1023;
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let shift = u32::try_from(52 - exp).ok()?;
    let mag = i16::try_from(mant >> shift).ok()?;
    Some(if negative { -mag } else { mag })
}
