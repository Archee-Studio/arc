const MARK: f64 = 1.5;

pub(crate) fn short_mark(length: f64, dash: &[f64]) -> Option<f64> {
    let period: f64 = dash.iter().sum();
    let chain = dash.len() == 4 && dash.iter().all(|part| part.is_finite() && *part > 0.0);
    (chain && (MARK..period).contains(&length)).then_some(length / period)
}

pub(crate) fn fit_dash(length: f64, dash: &[f64]) -> (Vec<f64>, f64) {
    if dash.is_empty() || !length.is_finite() || length <= 0.0 {
        return (Vec::new(), 0.0);
    }
    let full: Vec<f64> = if dash.len().is_multiple_of(2) {
        dash.to_vec()
    } else {
        dash.iter().chain(dash).copied().collect()
    };
    if !full.iter().all(|part| part.is_finite() && *part > 0.0) {
        return (Vec::new(), 0.0);
    }
    let Some(&first) = full.first() else {
        return (Vec::new(), 0.0);
    };
    let period: f64 = full.iter().sum();
    if let (Some(scale), &[long, gap, dot, last]) = (short_mark(length, dash), full.as_slice()) {
        let arm = long / 2.0;
        let mark = [arm, gap, dot, last, arm, gap];
        return (mark.map(|part| part * scale).to_vec(), 0.0);
    }
    let least = if full.len() == 4 { period } else { 1.5 * first };
    if length < least {
        return (Vec::new(), 0.0);
    }
    let whole = |each: f64| ((length - first) / (each * period)).round().max(1.0) * each;
    let count = if full.len() == 4 && whole(1.0) > 1.0 {
        let raw = (length - first) / (2.0 * period);
        let lo = raw.floor().max(1.0) * 2.0;
        let hi = raw.ceil().max(1.0) * 2.0;
        let s_lo = length / lo.mul_add(period, first);
        let s_hi = length / hi.mul_add(period, first);
        if s_lo.ln().abs() <= s_hi.ln().abs() {
            lo
        } else {
            hi
        }
    } else {
        whole(1.0)
    };
    let scale = length / count.mul_add(period, first);
    (full.into_iter().map(|part| part * scale).collect(), 0.0)
}

#[cfg(test)]
mod tests {
    use super::fit_dash;

    #[test]
    fn a_long_centre_line_has_a_whole_dash_in_its_middle() {
        let dash = [8.0, 1.0, 2.0, 1.0];
        for length in [33.0, 45.0, 57.0, 90.0] {
            let (parts, _) = fit_dash(length, &dash);
            let period: f64 = parts.iter().sum();
            let long = parts.first().copied().unwrap_or_default();
            assert!((length / 2.0).rem_euclid(period) < long, "{length} {parts:?}");
        }
    }

    #[test]
    fn a_long_centre_line_picks_even_count_closest_to_unit_scale() {
        let dash = [8.4, 1.0, 2.1, 1.0];
        let (parts, _) = fit_dash(44.6, &dash);
        let long = parts.first().copied().unwrap_or_default();
        assert!(long < 7.0, "expected tighter 4-cycle chain line, got {parts:?}");
        let period: f64 = parts.iter().sum();
        assert!((22.3_f64).rem_euclid(period) < long, "{parts:?}");
    }

    #[test]
    fn short_centre_marks_emit_symmetric_dash_arrays() {
        let dash = [8.4, 1.0, 2.1, 1.0];
        for length in [1.86, 2.34, 8.27, 11.5] {
            let (parts, offset) = fit_dash(length, &dash);
            assert_eq!(parts.len(), 6, "{length} {parts:?}");
            assert!(offset.abs() < 1e-9);
            assert!(parts.iter().all(|part| *part > 0.0));
            let visible = parts.first().copied().unwrap_or_default()
                + parts.get(1).copied().unwrap_or_default()
                + parts.get(2).copied().unwrap_or_default()
                + parts.get(3).copied().unwrap_or_default()
                + parts.get(4).copied().unwrap_or_default();
            assert!((visible - length).abs() < 1e-9, "{length} {visible} {parts:?}");
        }
    }
}
