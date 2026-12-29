mod dedup;
mod font;
pub(crate) mod page;
mod pdf;
pub(crate) mod png;

pub(crate) use crate::codec::print::font::subset::subset;
pub(crate) use crate::codec::print::font::{Font, TALL};
pub(crate) use crate::codec::print::pdf::pdf;
pub(crate) use crate::codec::print::png::png;

pub(super) fn f64_to_f32(value: f64) -> f32 {
    if !value.is_finite() || value == 0.0 {
        return 0.0;
    }
    let bits = value.to_bits();
    let sign = u32::from((bits >> 63) != 0) << 31;
    let exp = i32::try_from((bits >> 52) & 0x7ff).unwrap_or(0) - 1023;
    let frac = bits & 0x000f_ffff_ffff_ffff;
    if exp > 127 {
        return f32::from_bits(sign | 0x7f7f_ffff);
    }
    if exp < -149 {
        return 0.0;
    }
    if exp < -126 {
        let shift = u32::try_from(-126 - exp).unwrap_or(32);
        let mant = (frac | (1_u64 << 52)) >> (29_u32.saturating_add(shift));
        return f32::from_bits(sign | u32::try_from(mant).unwrap_or(0));
    }
    let rounded = frac.saturating_add(1_u64 << 28);
    let (mut out_exp, mant) = if (rounded >> 52) != 0 {
        (exp + 128, 0_u64)
    } else {
        (exp + 127, rounded >> 29)
    };
    if out_exp >= 255 {
        return f32::from_bits(sign | 0x7f7f_ffff);
    }
    if out_exp < 0 {
        out_exp = 0;
    }
    let exp_bits = u32::try_from(out_exp).unwrap_or(0) << 23;
    let mant_bits = u32::try_from(mant & 0x007f_ffff).unwrap_or(0);
    f32::from_bits(sign | exp_bits | mant_bits)
}
