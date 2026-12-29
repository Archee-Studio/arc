use arc_paper::{Drawing, Lint2dKind, Lint2dPolicy};

pub(crate) fn judge(drawing: &Drawing) -> Vec<String> {
    let lint = drawing.lint_2d(&Lint2dPolicy::default());
    let non_finite = lint
        .findings
        .iter()
        .any(|f| matches!(f.kind, Lint2dKind::NonFiniteGeometry));
    if lint.text_overlaps == 0 && lint.out_of_bounds == 0 && !non_finite {
        return Vec::new();
    }
    lint.findings
        .iter()
        .filter_map(|f| {
            let kind = match f.kind {
                Lint2dKind::TextOverlap => "text overlap",
                Lint2dKind::OutOfSheetBounds => "outside the sheet",
                Lint2dKind::NonFiniteGeometry => "non-finite geometry",
                Lint2dKind::LeaderCrossing | Lint2dKind::DegenerateLeader => return None,
            };
            let [x, y] = f.at_mm;
            Some(format!("{kind} at ({x:.1}, {y:.1}) mm: {}", f.message))
        })
        .collect()
}
