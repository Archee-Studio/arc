use crate::paper::STACK;

const GENERAL: &str = include_str!("../data/iso2768.txt");
const KNOWN: &str = "c d e f g h js k m n p r s u, with grades 3 to 14, small for an outer size and capital for a hole";

#[must_use]
pub fn general_limit(class: char, mm: f64) -> Option<f64> {
    if !mm.is_finite() || !(0.5..=4000.0).contains(&mm) {
        return None;
    }
    let key = match class.to_ascii_lowercase() {
        'f' => "f",
        'm' => "m",
        'c' => "c",
        'v' => "v",
        _ => return None,
    };
    let line = |name: &str| {
        GENERAL
            .lines()
            .filter_map(|line| line.split_once(' '))
            .find(|(known, _)| *known == name)
            .map(|(_, values)| values.split(' '))
    };
    let mut ranges = line("size")?;
    let mut values = line(key)?;
    while let (Some(upto), Some(value)) = (ranges.next(), values.next()) {
        let bound: f64 = upto.parse().ok()?;
        if mm <= bound {
            return (value != "-").then(|| value.parse().ok()).flatten();
        }
    }
    None
}

pub(crate) fn limits(size: f64, class: &str) -> Option<(f64, f64)> {
    arc_design::limits_um(size, class)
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

#[cfg(test)]
#[path = "limit.test.rs"]
mod tests;
