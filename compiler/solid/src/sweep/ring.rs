use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::{FILLET_STEPS, as_f64};

pub(super) fn signed_area_2d(pts: &[[f64; 2]]) -> f64 {
    let next = pts.iter().cycle().skip(1);
    pts.iter()
        .zip(next)
        .map(|(a, b)| a[0].mul_add(b[1], -(b[0] * a[1])))
        .sum::<f64>()
        * 0.5
}

pub(super) fn rounded_rect(width: f64, height: f64, fillet_r: f64) -> Vec<[f64; 2]> {
    let (hw, hh) = (width * 0.5, height * 0.5);
    if fillet_r < 1e-9 {
        return vec![[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]];
    }
    let corners = [
        ([hw - fillet_r, -hh + fillet_r], -FRAC_PI_2),
        ([hw - fillet_r, hh - fillet_r], 0.0),
        ([-hw + fillet_r, hh - fillet_r], FRAC_PI_2),
        ([-hw + fillet_r, -hh + fillet_r], PI),
    ];
    let mut out = Vec::with_capacity(corners.len() * (FILLET_STEPS + 1));
    for (center, start_angle) in corners {
        for idx in 0..=FILLET_STEPS {
            let (sin, cos) =
                (start_angle + FRAC_PI_2 * (as_f64(idx) / as_f64(FILLET_STEPS))).sin_cos();
            let pt = [
                fillet_r.mul_add(cos, center[0]),
                fillet_r.mul_add(sin, center[1]),
            ];
            if out
                .last()
                .is_none_or(|prev: &[f64; 2]| (pt[0] - prev[0]).hypot(pt[1] - prev[1]) > 1e-9)
            {
                out.push(pt);
            }
        }
    }
    if out.len() > 1
        && let (Some(first), Some(last)) = (out.first(), out.last())
        && (first[0] - last[0]).hypot(first[1] - last[1]) <= 1e-9
    {
        out.pop();
    }
    out
}

pub(super) fn circle_ring(radius: f64, sides: usize) -> Vec<[f64; 2]> {
    let denom = as_f64(sides);
    (0..sides)
        .map(|idx| {
            let (sin, cos) = (TAU * as_f64(idx) / denom).sin_cos();
            [radius * cos, radius * sin]
        })
        .collect()
}
