use arc_cad::{
    Sheet, SheetFitRequest, diff_sheets, fast_check_design, recommend_sheet_fit, risk_heatmap,
    top_crops, where_drawn,
};
use arc_design::Design;
use arc_solid::{Body, Box3};
use arc_syntax::Lines as _;

use crate::Outcome;
use crate::folder::find;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Output {
    Text,
    Json,
}

fn compose_for(design: &Design, bodies: &[Body]) -> Sheet {
    let laid = crate::folder::cache::laid::compose(design, bodies);
    laid.0.clone()
}

fn assembly_extents(bodies: &[Body]) -> [f64; 3] {
    let Some(bounds) = Box3::around(
        bodies
            .iter()
            .filter_map(Body::bounds)
            .flat_map(|b| [b.low, b.high]),
    ) else {
        return [100.0, 100.0, 100.0];
    };
    [
        (bounds.high.x - bounds.low.x).max(1.0),
        (bounds.high.y - bounds.low.y).max(1.0),
        (bounds.high.z - bounds.low.z).max(1.0),
    ]
}

fn json_out<T: serde::Serialize>(value: &T) -> Result<String, String> {
    let body = serde_json::to_string_pretty(value).map_err(|err| format!("{err}\n"))?;
    Ok(format!("{body}\n"))
}

pub(super) fn crops_report(file: &str, output: Output) -> Outcome {
    let (design, bodies) = find::build(file, None)?;
    let sheet = compose_for(&design, &bodies);
    let crops = top_crops(&sheet);
    if output == Output::Json {
        return Ok((json_out(&crops)?, true));
    }
    let mut out = String::new();
    out.line(format_args!("crops: {} region(s)", crops.len()));
    for crop in &crops {
        out.line(format_args!(
            "  #{} [{:.1}, {:.1}, {:.1}, {:.1}] mm | px [{}, {}, {}, {}] | score {:.2} | {} | {}",
            crop.index,
            crop.rect_mm[0],
            crop.rect_mm[1],
            crop.rect_mm[2],
            crop.rect_mm[3],
            crop.rect_px[0],
            crop.rect_px[1],
            crop.rect_px[2],
            crop.rect_px[3],
            crop.score,
            crop.source,
            crop.reason
        ));
    }
    Ok((out, true))
}

pub(super) fn risk_zones_report(file: &str, output: Output) -> Outcome {
    let (design, bodies) = find::build(file, None)?;
    let sheet = compose_for(&design, &bodies);
    let report = risk_heatmap(&sheet);
    if output == Output::Json {
        return Ok((json_out(&report)?, true));
    }
    let mut out = String::new();
    out.line(format_args!(
        "risk-zones: {:.0}x{:.0} mm | {} us",
        report.sheet_size_mm[0], report.sheet_size_mm[1], report.elapsed_us
    ));
    for zone in &report.quadrants {
        let reasons = if zone.reasons.is_empty() {
            "clear".to_owned()
        } else {
            zone.reasons.join(", ")
        };
        out.line(format_args!(
            "  {} | score {:.2} | stroke {:.3} | text {:.2} | dim {:.2} | hatch {:.2} | {reasons}",
            zone.name,
            zone.score,
            zone.stroke_density,
            zone.text_proximity,
            zone.dim_crowding,
            zone.hatch_overlap
        ));
    }
    Ok((out, true))
}

pub(super) fn where_drawn_report(file: &str, query: &str, output: Output) -> Outcome {
    let (design, bodies) = find::build(file, None)?;
    let sheet = compose_for(&design, &bodies);
    let hits = where_drawn(&sheet, query);
    if output == Output::Json {
        return Ok((json_out(&hits)?, true));
    }
    let mut out = String::new();
    if hits.is_empty() {
        out.line(format_args!("where-drawn: no match for `{query}`"));
        return Ok((out, true));
    }
    for hit in &hits {
        out.line(format_args!(
            "{} | view {} | bbox [{:.1}, {:.1}, {:.1}, {:.1}] mm | strokes {} | axes {} | faces {}",
            hit.part,
            hit.view_name,
            hit.bbox_mm[0],
            hit.bbox_mm[1],
            hit.bbox_mm[2],
            hit.bbox_mm[3],
            hit.visible_stroke_count,
            hit.axis_count,
            hit.face_marker_count
        ));
    }
    Ok((out, true))
}

pub(super) fn sheet_fit_report(file: &str, output: Output) -> Outcome {
    let (_design, bodies) = find::build(file, None)?;
    let extents_mm = assembly_extents(&bodies);
    let has_bom = bodies.len() > 1;
    let rec = recommend_sheet_fit(&SheetFitRequest {
        extents_mm,
        view_count: 3,
        has_bom,
        bom_rows: if has_bom { bodies.len() } else { 0 },
        min_margin_frac: 0.15,
    });
    if output == Output::Json {
        return Ok((json_out(&rec)?, true));
    }
    let mut out = String::new();
    out.line(format_args!(
        "sheet-fit: {} @ {} ({:.0}x{:.0} mm) | margin {:.1}% | legibility {:.1} | extents {:.1}x{:.1}x{:.1} mm",
        rec.sheet,
        rec.scale_label,
        rec.sheet_size_mm[0],
        rec.sheet_size_mm[1],
        rec.margin_fraction * 100.0,
        rec.legibility_score,
        extents_mm[0],
        extents_mm[1],
        extents_mm[2]
    ));
    for alt in &rec.alternatives {
        out.line(format_args!(
            "  alt: {} @ {} | margin {:.1}% | score {:.1}",
            alt.sheet,
            alt.scale_label,
            alt.margin_fraction * 100.0,
            alt.legibility_score
        ));
    }
    Ok((out, true))
}

pub(super) fn fast_check_report(file: &str, output: Output) -> Outcome {
    let (design, bodies) = find::build(file, None)?;
    let report = fast_check_design(&design, &bodies, &|| find::moves(&design));
    if output == Output::Json {
        return Ok((json_out(&report)?, report.passed));
    }
    let status = if report.passed { "pass" } else { "fail" };
    let mut out = String::new();
    out.line(format_args!(
        "fast-check: {status} | {:.1} ms | {} entities | m6={} open={} hatch={} fit={} stage={} layout={}",
        report.elapsed_ms,
        report.entity_count,
        report.m6.total(),
        report.open_issues.len(),
        report.hatch_fixes.len(),
        report.fit_issues.len(),
        report.stage_issues.len(),
        report.layout_collisions.len()
    ));
    for issue in &report.open_issues {
        out.line(format_args!("  open: {}", issue.detail));
    }
    for fix in &report.hatch_fixes {
        out.line(format_args!("  hatch: {}", fix.detail));
    }
    for issue in &report.fit_issues {
        out.line(format_args!("  fit: {}", issue.detail));
    }
    for issue in &report.stage_issues {
        out.line(format_args!("  stage: {}", issue.detail));
    }
    for col in &report.layout_collisions {
        out.line(format_args!("  layout: {}", col.detail));
    }
    Ok((out, report.passed))
}

pub(super) fn overlay_diff_report(old: &str, new: &str, output: Output) -> Outcome {
    let (old_design, old_bodies) = find::build(old, None)?;
    let (new_design, new_bodies) = find::build(new, None)?;
    let old_sheet = compose_for(&old_design, &old_bodies);
    let new_sheet = compose_for(&new_design, &new_bodies);
    let report = diff_sheets(&old_sheet, &new_sheet);
    if output == Output::Json {
        return Ok((json_out(&report)?, true));
    }
    let mut out = String::new();
    out.line(format_args!("overlay: {}", report.summary));
    out.line(format_args!(
        "  strokes +{} -{} ={} | dims +{} -{} ={} | texts +{} -{} ={} | hatches +{} -{} ={} | signs +{} -{} ={}",
        report.strokes.added,
        report.strokes.removed,
        report.strokes.unchanged,
        report.dims.added,
        report.dims.removed,
        report.dims.unchanged,
        report.texts.added,
        report.texts.removed,
        report.texts.unchanged,
        report.hatches.added,
        report.hatches.removed,
        report.hatches.unchanged,
        report.signs.added,
        report.signs.removed,
        report.signs.unchanged
    ));
    for region in &report.changed_regions_mm {
        out.line(format_args!(
            "  changed: [{:.1}, {:.1}, {:.1}, {:.1}] mm",
            region[0], region[1], region[2], region[3]
        ));
    }
    Ok((out, true))
}

#[cfg(test)]
pub(super) fn declutter_sheet(sheet: &mut Sheet) -> arc_cad::DeclutterReport {
    arc_cad::declutter(sheet)
}

#[cfg(test)]
#[path = "visual_tools.test.rs"]
mod tests;
