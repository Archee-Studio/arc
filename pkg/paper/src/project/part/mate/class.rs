use arc_kernel::solid::V3;

use crate::layout::marks::Size;
use crate::project::part::mate::{NEAR, PARALLEL};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FitLabel<'a> {
    Combined {
        nominal: &'a str,
        hole: &'a str,
        pin: &'a str,
    },
    Single {
        nominal: &'a str,
        class: &'a str,
    },
}

pub(crate) fn is_fit_class(token: &str) -> bool {
    let Some(at) = token.find(|c: char| c.is_ascii_digit()) else {
        return false;
    };
    let (letters, digits) = token.split_at(at);
    if letters.is_empty() || !letters.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    let all_lower = letters.bytes().all(|b| b.is_ascii_lowercase());
    let all_upper = letters.bytes().all(|b| b.is_ascii_uppercase());
    if !(all_lower || all_upper) {
        return false;
    }
    let low = letters.to_ascii_lowercase();
    let known = matches!(
        low.as_str(),
        "a" | "b"
            | "c"
            | "cd"
            | "d"
            | "e"
            | "ef"
            | "f"
            | "fg"
            | "g"
            | "h"
            | "j"
            | "js"
            | "k"
            | "m"
            | "n"
            | "p"
            | "r"
            | "s"
            | "t"
            | "u"
            | "v"
            | "x"
            | "y"
            | "z"
            | "za"
            | "zb"
            | "zc"
    );
    let grade = digits
        .parse::<u32>()
        .ok()
        .is_some_and(|g| (1..=18).contains(&g));
    known && grade
}

pub(crate) fn parse_fit_label(label: &str) -> Option<FitLabel<'_>> {
    let rest = label.trim().strip_prefix('\u{2300}')?;
    let mut parts = rest.split_whitespace();
    let nominal = parts.next()?;
    let fit = parts.next()?;
    if parts.next().is_some()
        || nominal.is_empty()
        || !nominal.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        return None;
    }
    if let Some((hole, pin)) = fit.split_once('/') {
        if !pin.contains('/') && is_fit_class(hole) && is_fit_class(pin) {
            Some(FitLabel::Combined { nominal, hole, pin })
        } else {
            None
        }
    } else if !fit.starts_with('M') && is_fit_class(fit) {
        Some(FitLabel::Single {
            nominal,
            class: fit,
        })
    } else {
        None
    }
}

pub(crate) fn fit_covers(combined: &str, single: &str) -> bool {
    let Some(FitLabel::Combined {
        nominal: c_nom,
        hole,
        pin,
    }) = parse_fit_label(combined)
    else {
        return false;
    };
    let Some(FitLabel::Single {
        nominal: s_nom,
        class,
    }) = parse_fit_label(single)
    else {
        return false;
    };
    c_nom == s_nom && (class == hole || class == pin)
}

const COVER_GAP_RATIO: f64 = 0.10;
const COVER_GAP_MAX: f64 = 15.0;

pub(crate) fn coaxial_within(
    (af, at): (V3, V3),
    (bf, bt): (V3, V3),
    (parallel, near): (f64, f64),
    axial_gap: f64,
) -> bool {
    let raw_a = at - af;
    let raw_b = bt - bf;
    if raw_a.size() < 1e-6 || raw_b.size() < 1e-6 {
        return false;
    }
    let wa = raw_a.unit();
    let wb = raw_b.unit();
    if wa.cross(wb).size() >= parallel {
        return false;
    }
    let delta = bf - af;
    let off = delta - wa * wa.dot(delta);
    if off.size() >= near {
        return false;
    }
    let a_long = raw_a.dot(wa);
    let (a_lo, a_hi) = (a_long.min(0.0), a_long.max(0.0));
    let b0 = delta.dot(wa);
    let b1 = (bt - af).dot(wa);
    let (b_lo, b_hi) = (b0.min(b1), b0.max(b1));
    a_lo <= b_hi + axial_gap && b_lo <= a_hi + axial_gap
}

pub(crate) fn coaxial_overlap(a: (V3, V3), b: (V3, V3), tol: (f64, f64)) -> bool {
    coaxial_within(a, b, tol, tol.1)
}

pub(crate) fn coaxial_covered(a: (V3, V3), b: (V3, V3), r: f64) -> bool {
    let axial_gap = (2.0 * r * COVER_GAP_RATIO).clamp(NEAR, COVER_GAP_MAX);
    coaxial_within(a, b, (PARALLEL, NEAR), axial_gap)
}

pub(crate) fn prune_covered_rounds(sizes: &mut Vec<Size>) {
    let combined: Vec<(V3, V3, f64, String)> = sizes
        .iter()
        .filter_map(|size| match size {
            Size::Round {
                from, to, r, label, ..
            } if matches!(parse_fit_label(label), Some(FitLabel::Combined { .. })) => {
                Some((*from, *to, *r, label.clone()))
            }
            _ => None,
        })
        .collect();
    if combined.is_empty() {
        return;
    }
    sizes.retain(|size| {
        let Size::Round {
            from,
            to,
            r,
            label,
            kind: (_, false),
            ..
        } = size
        else {
            return true;
        };
        if !matches!(parse_fit_label(label), Some(FitLabel::Single { .. })) {
            return true;
        }
        !combined.iter().any(|(cf, ct, cr, clabel)| {
            (*cr - *r).abs() < NEAR
                && fit_covers(clabel, label)
                && coaxial_covered((*cf, *ct), (*from, *to), *r)
        })
    });
}
