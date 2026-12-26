pub(super) fn width(swept: f64, tool: f64) -> f64 {
    swept.max(tool)
}

pub(super) fn fits(low: f64, high: f64, center: f64, radius: f64) -> bool {
    radius > 0.0 && low <= center - radius && center + radius <= high
}
