use arc_sdk::drawing_2d::{extract_2d_sheet_from_source, render_2d_sheet_svg};
use arc_paper::FlatSheet;
use arc_compiler::eval::seat_lower::{extract_seat_assembly, lower_and_solve_seats};
use arc_compiler::eval::{EvalConfig, EvaluatedPart, eval_part};
use arc_kernel::geom::seat_solver::SeatSolution;
use arc_compiler::syntax::{ItemKind, parse};

use crate::error::DriveError;

pub(crate) const DEFAULT_FOCUS_WIDTH_PX: u32 = 1600;

pub(crate) fn parse_focus_width(raw: &str) -> Result<u32, DriveError> {
    let val = raw
        .parse::<u32>()
        .map_err(|err| DriveError::Usage(format!("invalid --focus-width `{raw}`: {err}")))?;
    if val == 0 {
        return Err(DriveError::Usage("--focus-width must be >= 1".to_owned()));
    }
    Ok(val)
}

pub(crate) fn flat_sheet(source: &str) -> Result<Option<FlatSheet>, DriveError> {
    if arc_paper::drawable(source) {
        return Ok(None);
    }
    let spec = extract_2d_sheet_from_source(source)?;
    if spec.has_3d_solid || spec.entities.is_empty() {
        return Ok(None);
    }
    let svg = render_2d_sheet_svg(&spec)?;
    let notes = vec![format!(
        "2d sheet `{}` ({} entity/entities, standard {})",
        spec.title,
        spec.entities.len(),
        spec.standard
    )];
    Ok(Some(FlatSheet { svg, notes }))
}

pub(crate) fn solve_seats_for_source(source: &str) -> Result<Option<SeatSolution>, DriveError> {
    let parsed = parse(source);
    if !parsed.errors.is_empty() {
        return Ok(None);
    }
    let cfg = EvalConfig::default();
    let mut best: Option<(usize, EvaluatedPart)> = None;
    for item in &parsed.file.items {
        let ItemKind::Part(p) = &item.kind else {
            continue;
        };
        if !p.params.iter().all(|param| param.default.is_some()) {
            continue;
        }
        let Ok(evaluated) = eval_part(&parsed.file, &p.name, &[], &cfg) else {
            continue;
        };
        let Ok(lowered) = extract_seat_assembly(&evaluated) else {
            continue;
        };
        let score = lowered.parts.len().saturating_add(lowered.span_checks.len());
        if score == 0 {
            continue;
        }
        let replace = best.as_ref().is_none_or(|(prev, _)| score > *prev);
        if replace {
            best = Some((score, evaluated));
        }
    }
    let Some((_, root)) = best else {
        return Ok(None);
    };
    Ok(Some(lower_and_solve_seats(&root)?))
}
