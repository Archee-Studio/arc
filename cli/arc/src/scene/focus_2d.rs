use arc_sdk::drawing_2d::{extract_2d_sheet_from_source, render_2d_sheet_svg};
use arc_paper::Drawing;
use arc_paper::zoom::{ResolvedZoom, ZoomRegion, ZoomRequest, crop_svg_to_zoom, resolve_zoom_region};
use arc_compiler::eval::seat_lower::{extract_seat_assembly, lower_and_solve_seats};
use arc_compiler::eval::{EvalConfig, EvaluatedPart, eval_part};
use arc_kernel::geom::seat_solver::SeatSolution;
use arc_compiler::syntax::{ItemKind, parse};
use arc_sys::fs::Fs;

use crate::args::{Command, next_val};
use crate::error::DriveError;
use crate::scene::svg_zoom::extract_svg_zoom_regions;

pub(crate) const DEFAULT_FOCUS_WIDTH_PX: u32 = 1600;

#[derive(Debug, Clone, Copy)]
pub struct FocusOpts<'a> {
    pub query: Option<&'a str>,
    pub width_px: u32,
}

impl Default for FocusOpts<'_> {
    fn default() -> Self {
        Self {
            query: None,
            width_px: DEFAULT_FOCUS_WIDTH_PX,
        }
    }
}

pub(crate) fn parse_focus_width(raw: &str) -> Result<u32, DriveError> {
    let val = raw
        .parse::<u32>()
        .map_err(|err| DriveError::Usage(format!("invalid --focus-width `{raw}`: {err}")))?;
    if val == 0 {
        return Err(DriveError::Usage("--focus-width must be >= 1".to_owned()));
    }
    Ok(val)
}

pub(crate) fn parse_build(args: &[String]) -> Result<Command, DriveError> {
    let mut path = None;
    let mut emit = Vec::new();
    let mut out_dir = "target/arc".to_owned();
    let mut profile = "dev".to_owned();
    let mut focus = None;
    let mut focus_width = DEFAULT_FOCUS_WIDTH_PX;
    let mut drawing_backend = None;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && arg == "--emit" {
            let list = next_val(args, &mut i, arg)?;
            emit.extend(list.split(',').filter(|s| !s.is_empty()).map(str::to_owned));
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--emit=")
        {
            emit.extend(v.split(',').filter(|s| !s.is_empty()).map(str::to_owned));
        } else if !after_dd && (arg == "-o" || arg == "--out-dir") {
            out_dir = next_val(args, &mut i, arg)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--out-dir=")
        {
            out_dir = v.to_owned();
        } else if !after_dd && arg == "--profile" {
            profile = next_val(args, &mut i, arg)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--profile=")
        {
            profile = v.to_owned();
        } else if !after_dd && arg == "--focus" {
            focus = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--focus=")
        {
            focus = Some(v.to_owned());
        } else if !after_dd && arg == "--focus-width" {
            focus_width = parse_focus_width(&next_val(args, &mut i, arg)?)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--focus-width=")
        {
            focus_width = parse_focus_width(v)?;
        } else if !after_dd && (arg == "--drawing-backend" || arg == "--cad-engine") {
            drawing_backend = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg
                .strip_prefix("--drawing-backend=")
                .or_else(|| arg.strip_prefix("--cad-engine="))
        {
            drawing_backend = Some(v.to_owned());
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `build`")));
        } else if path.is_none() {
            path = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `build`")));
        }
        i = i.saturating_add(1);
    }
    if profile != "dev" && profile != "release" {
        return Err(DriveError::Usage(format!("invalid --profile `{profile}` (dev|release)")));
    }
    if emit.is_empty() {
        emit.push("ir".to_owned());
    }
    Ok(Command::Build { path, emit, out_dir, profile, focus, focus_width, drawing_backend })
}

pub(crate) fn parse_export(args: &[String]) -> Result<Command, DriveError> {
    let mut file = None;
    let mut in_place = false;
    let mut format = None;
    let mut out = None;
    let mut focus = None;
    let mut focus_width = DEFAULT_FOCUS_WIDTH_PX;
    let mut drawing_backend = None;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && arg == "--in-place" {
            in_place = true;
        } else if !after_dd && (arg == "--format" || arg == "--to") {
            format = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--format=")
        {
            format = Some(v.to_owned());
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--to=")
        {
            format = Some(v.to_owned());
        } else if !after_dd && (arg == "-o" || arg == "--out") {
            out = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--out=")
        {
            out = Some(v.to_owned());
        } else if !after_dd && arg == "--focus" {
            focus = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--focus=")
        {
            focus = Some(v.to_owned());
        } else if !after_dd && arg == "--focus-width" {
            focus_width = parse_focus_width(&next_val(args, &mut i, arg)?)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--focus-width=")
        {
            focus_width = parse_focus_width(v)?;
        } else if !after_dd && (arg == "--drawing-backend" || arg == "--cad-engine") {
            drawing_backend = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg
                .strip_prefix("--drawing-backend=")
                .or_else(|| arg.strip_prefix("--cad-engine="))
        {
            drawing_backend = Some(v.to_owned());
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `export`")));
        } else if file.is_none() {
            file = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `export`")));
        }
        i = i.saturating_add(1);
    }
    let Some(file) = file else {
        return Err(DriveError::Usage("`arc export` requires a file path".to_owned()));
    };
    Ok(Command::Export { file, in_place, format, out, focus, focus_width, drawing_backend })
}

pub(crate) fn try_render_2d_svg(source: &str) -> Result<Option<(String, Vec<String>)>, DriveError> {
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
    Ok(Some((svg, notes)))
}

pub(crate) fn render_focused_svg(
    fs: &dyn Fs,
    file: &str,
    source: &str,
    focus: FocusOpts<'_>,
) -> Result<String, DriveError> {
    let (svg, _) = match try_render_2d_svg(source)? {
        Some((svg, _)) => apply_focus_to_svg(&svg, focus)?,
        None => focus_drawing(&crate::sheet::load(fs, file)?.draw(), focus)?,
    };
    Ok(svg)
}

pub(crate) fn focus_drawing(
    drawing: &Drawing,
    focus: FocusOpts<'_>,
) -> Result<(String, Option<ResolvedZoom>), DriveError> {
    let svg = drawing.svg();
    match focus.query.and_then(|query| drawing.region(query)) {
        Some(own) => focus_on(&svg, focus, vec![own]),
        None => apply_focus_to_svg(&svg, focus),
    }
}

pub(crate) fn apply_focus_to_svg(
    svg: &str,
    focus: FocusOpts<'_>,
) -> Result<(String, Option<ResolvedZoom>), DriveError> {
    focus_on(svg, focus, extract_svg_zoom_regions(svg))
}

fn focus_on(
    svg: &str,
    focus: FocusOpts<'_>,
    regions: Vec<ZoomRegion>,
) -> Result<(String, Option<ResolvedZoom>), DriveError> {
    let Some(query) = focus.query else {
        return Ok((svg.to_owned(), None));
    };
    let req = ZoomRequest {
        query: query.to_owned(),
        margin_ratio: 0.2,
        min_margin_mm: 6.0,
        output_width_px: focus.width_px,
    };
    let zoom = resolve_zoom_region(&regions, &req)?;
    let cropped = crop_svg_to_zoom(svg, &zoom)?;
    Ok((cropped, Some(zoom)))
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
