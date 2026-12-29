pub(crate) use crate::ink::paper::STACK;

const ISO2768_BOUNDS: [f64; 8] = [3.0, 6.0, 30.0, 120.0, 400.0, 1000.0, 2000.0, 4000.0];
const ISO2768_F: [Option<f64>; 8] = [
    Some(0.05),
    Some(0.05),
    Some(0.1),
    Some(0.15),
    Some(0.2),
    Some(0.3),
    Some(0.5),
    None,
];
const ISO2768_M: [Option<f64>; 8] = [
    Some(0.1),
    Some(0.1),
    Some(0.2),
    Some(0.3),
    Some(0.5),
    Some(0.8),
    Some(1.2),
    Some(2.0),
];
const ISO2768_C: [Option<f64>; 8] = [
    Some(0.2),
    Some(0.3),
    Some(0.5),
    Some(0.8),
    Some(1.2),
    Some(2.0),
    Some(3.0),
    Some(4.0),
];
const ISO2768_V: [Option<f64>; 8] = [
    None,
    Some(0.5),
    Some(1.0),
    Some(1.5),
    Some(2.5),
    Some(4.0),
    Some(6.0),
    Some(8.0),
];
const KNOWN: &str = "c d e f g h js k m n p r s u, with grades 3 to 14, small for an outer size and capital for a hole";

#[must_use]
pub(crate) fn general_limit(class: char, mm: f64) -> Option<f64> {
    if !mm.is_finite() || !(0.5..=4000.0).contains(&mm) {
        return None;
    }
    let table = match class.to_ascii_lowercase() {
        'f' => &ISO2768_F,
        'm' => &ISO2768_M,
        'c' => &ISO2768_C,
        'v' => &ISO2768_V,
        _ => return None,
    };
    ISO2768_BOUNDS
        .iter()
        .zip(table.iter())
        .find(|(bound, _)| mm <= **bound)
        .and_then(|(_, value)| *value)
}

pub(crate) fn limits(size: f64, class: &str) -> Option<(f64, f64)> {
    arc_paper_design::limits_um(size, class)
}

pub(crate) fn pair(upper: f64, lower: f64) -> String {
    let digits = [1e3, 1e4]
        .into_iter()
        .position(|scale: f64| {
            [upper, lower]
                .into_iter()
                .all(|v| (v * scale - (v * scale).round()).abs() < 1e-6)
        })
        .map_or(5, |i| i + 3);
    if (upper + lower).abs() < 1e-9 && upper > 0.0 {
        return format!(" \u{b1}{upper:.digits$}");
    }
    let has_sign = upper.abs() >= 1e-9 || lower.abs() >= 1e-9;
    let sign = |value: f64| {
        if value.abs() < 1e-9 {
            if has_sign { " 0" } else { "0" }.to_owned()
        } else {
            format!("{value:+.digits$}")
        }
    };
    format!(" {STACK}{}{STACK}{}{STACK}", sign(upper), sign(lower))
}

pub(crate) fn spelled(size: f64, (fit, hole): (&str, bool)) -> Result<String, String> {
    let (first, last) = fit.split_once('/').unwrap_or((fit, fit));
    let found = limits(size, if hole { first } else { last });
    let text = found.map(|(upper, lower)| format!("{fit}{}", pair(upper / 1e3, lower / 1e3)));
    text.ok_or_else(|| {
        format!("ISO 286 has no limits here for {size} mm {fit}; it knows {KNOWN}, up to 500 mm")
    })
}
