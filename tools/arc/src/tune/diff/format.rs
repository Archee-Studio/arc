use arc_syntax::Lines as _;

use super::FitBound;
use super::MachineDiff;
use super::PartDelta;
use super::summary::compute_view_impact;
use crate::ask::needs::NeedStatus;

fn fmt_trim(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0 + 0.0;
    if (rounded - rounded.round()).abs() < 1e-6 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

fn fmt_delta_trim(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0 + 0.0;
    if rounded == 0.0 {
        "0".to_owned()
    } else if rounded > 0.0 {
        format!("+{}", fmt_trim(rounded))
    } else {
        fmt_trim(rounded)
    }
}

fn fmt_dims(size: [f64; 3]) -> String {
    format!(
        "{}x{}x{}",
        fmt_trim(size[0]),
        fmt_trim(size[1]),
        fmt_trim(size[2])
    )
}

#[must_use]
pub(crate) fn render_brief(diff: &MachineDiff) -> String {
    let (mut added, mut removed, mut modified) = (0usize, 0usize, 0usize);
    for part in &diff.parts {
        match part {
            PartDelta::Added { .. } => added += 1,
            PartDelta::Removed { .. } => removed += 1,
            PartDelta::Modified { .. } => modified += 1,
        }
    }
    let bbox_text = match diff.bbox {
        Some(bbox) => format!(
            "{} -> {} mm ({},{},{})",
            fmt_dims(bbox.old_size_mm),
            fmt_dims(bbox.new_size_mm),
            fmt_delta_trim(bbox.delta_mm[0]),
            fmt_delta_trim(bbox.delta_mm[1]),
            fmt_delta_trim(bbox.delta_mm[2]),
        ),
        None => "n/a".to_owned(),
    };
    let line1 = format!(
        "parts +{added}/-{removed}/~{modified} | bbox {bbox_text} | sizes {}, fits {}",
        diff.sizes.len(),
        diff.fits.len()
    );
    let mass_text = match diff.mass {
        Some(mass) => {
            let cg = (mass.cg_delta_mm[0].powi(2)
                + mass.cg_delta_mm[1].powi(2)
                + mass.cg_delta_mm[2].powi(2))
            .sqrt();
            format!(
                "mass {:.3} -> {:.3} kg ({}%) | cg {cg:.1} mm",
                mass.old_kg,
                mass.new_kg,
                fmt_signed(mass.delta_pct, 1),
            )
        }
        None => "mass unchanged | cg 0.0 mm".to_owned(),
    };
    let line2 = format!(
        "{mass_text} | clashes {}->{} | checks {}->{}",
        diff.checks.old_clashes,
        diff.checks.new_clashes,
        diff.checks.old_failed_checks,
        diff.checks.new_failed_checks,
    );
    let owned_impact;
    let impact = match &diff.view_impact {
        Some(existing) => existing,
        None => {
            owned_impact = compute_view_impact(diff);
            &owned_impact
        }
    };
    let views = if impact.affected_views.is_empty() {
        "none".to_owned()
    } else {
        impact.affected_views.join(", ")
    };
    let relook = if impact.relook { "yes" } else { "no" };
    let line3 = format!("views: {views} | relook: {relook} ({})", impact.reason);
    format!("{line1}\n{line2}\n{line3}\n")
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn fmt_signed(value: f64, places: usize) -> String {
    if value >= 0.0 {
        format!("+{value:.places$}")
    } else {
        format!("{value:.places$}")
    }
}

fn fmt_vec3(vec: [f64; 3]) -> String {
    format!(
        "[{:.2}, {:.2}, {:.2}]",
        vec[0] + 0.0,
        vec[1] + 0.0,
        vec[2] + 0.0
    )
}

fn fmt_fit(fit: Option<&str>, limits: Option<FitBound>) -> String {
    match (fit, limits) {
        (Some(code), Some(bound)) => format!(
            "{code} [{}, {} mm]",
            fmt_signed(bound.lower_mm, 3),
            fmt_signed(bound.upper_mm, 3)
        ),
        (Some(code), None) => code.to_owned(),
        (None, _) => "none".to_owned(),
    }
}

fn fmt_status(status: Option<&NeedStatus>) -> String {
    status.map_or_else(|| "absent".to_owned(), NeedStatus::label)
}

fn fmt_material(material: Option<&str>) -> String {
    material.map_or_else(|| "-".to_owned(), str::to_owned)
}

#[must_use]
pub fn render_text(diff: &MachineDiff) -> String {
    if diff.is_empty() {
        return "no differences\n".to_owned();
    }
    let mut out = String::new();
    if let Some(mass) = diff.mass {
        out.line(format_args!(
            "mass: {:.3} kg -> {:.3} kg ({} kg, {}%), cg {} mm",
            mass.old_kg,
            mass.new_kg,
            fmt_signed(mass.delta_kg, 3),
            fmt_signed(mass.delta_pct, 1),
            fmt_vec3(mass.cg_delta_mm)
        ));
    }
    if !diff.parts.is_empty() {
        out.line(format_args!("parts:"));
        for part in &diff.parts {
            match part {
                PartDelta::Added { path, of, material } => {
                    let mat = material
                        .as_deref()
                        .map_or_else(String::new, |name| format!(" [{name}]"));
                    out.line(format_args!("  + {path}: {of}{mat}"));
                }
                PartDelta::Removed { path, of, material } => {
                    let mat = material
                        .as_deref()
                        .map_or_else(String::new, |name| format!(" [{name}]"));
                    out.line(format_args!("  - {path}: {of}{mat}"));
                }
                PartDelta::Modified {
                    path,
                    material_from,
                    material_to,
                    pose_shift_mm,
                } => {
                    let mut notes = Vec::new();
                    if material_from != material_to {
                        notes.push(format!(
                            "material {} -> {}",
                            fmt_material(material_from.as_deref()),
                            fmt_material(material_to.as_deref())
                        ));
                    }
                    if pose_shift_mm.iter().any(|axis| *axis != 0.0) {
                        notes.push(format!("moved {} mm", fmt_vec3(*pose_shift_mm)));
                    }
                    out.line(format_args!("  ~ {path} ({})", notes.join(", ")));
                }
            }
        }
    }
    if !diff.sizes.is_empty() {
        out.line(format_args!("sizes:"));
        for size in &diff.sizes {
            out.line(format_args!(
                "  {}.{}: {:.3} mm -> {:.3} mm ({} mm)",
                size.path,
                size.field,
                size.old_mm,
                size.new_mm,
                fmt_signed(size.delta_mm, 3)
            ));
        }
    }
    if !diff.fits.is_empty() {
        out.line(format_args!("fits:"));
        for fit in &diff.fits {
            out.line(format_args!(
                "  {}.{}: {} -> {}",
                fit.path,
                fit.field,
                fmt_fit(fit.old_fit.as_deref(), fit.old_limits),
                fmt_fit(fit.new_fit.as_deref(), fit.new_limits)
            ));
        }
    }
    if !diff.bom.is_empty() {
        out.line(format_args!("bom:"));
        for item in &diff.bom {
            let delta = i128::try_from(item.new_qty).unwrap_or(0)
                - i128::try_from(item.old_qty).unwrap_or(0);
            let mat = item
                .material
                .as_deref()
                .map_or_else(String::new, |name| format!(" ({name})"));
            out.line(format_args!(
                "  {}{mat}: {} -> {} ({delta:+})",
                item.name, item.old_qty, item.new_qty
            ));
        }
    }
    if !diff.checks.is_empty() {
        out.line(format_args!("checks:"));
        if diff.checks.old_clashes != diff.checks.new_clashes {
            out.line(format_args!(
                "  clashes: {} -> {}",
                diff.checks.old_clashes, diff.checks.new_clashes
            ));
        }
        if diff.checks.old_failed_checks != diff.checks.new_failed_checks {
            out.line(format_args!(
                "  failed checks: {} -> {}",
                diff.checks.old_failed_checks, diff.checks.new_failed_checks
            ));
        }
        for need in &diff.checks.need_transitions {
            out.line(format_args!(
                "  need {}: {} -> {} ({})",
                need.id,
                fmt_status(need.old_status.as_ref()),
                fmt_status(need.new_status.as_ref()),
                need.must
            ));
        }
    }
    out
}

#[must_use]
pub fn render_markdown(diff: &MachineDiff) -> String {
    if diff.is_empty() {
        return "### Hardware Diff\n\nNo semantic differences.\n".to_owned();
    }
    let mut out = String::from("### Hardware Diff\n");
    if let Some(mass) = diff.mass {
        out.push_str("\n#### Mass & CG\n\n");
        out.push_str("| Old (kg) | New (kg) | Delta (kg) | Delta (%) | CG shift (mm) |\n");
        out.push_str("| --- | --- | --- | --- | --- |\n");
        out.line(format_args!(
            "| {:.3} | {:.3} | {} | {}% | {} |",
            mass.old_kg,
            mass.new_kg,
            fmt_signed(mass.delta_kg, 3),
            fmt_signed(mass.delta_pct, 1),
            fmt_vec3(mass.cg_delta_mm)
        ));
    }
    if !diff.parts.is_empty() {
        out.push_str("\n#### Parts\n\n");
        for part in &diff.parts {
            match part {
                PartDelta::Added { path, of, material } => {
                    out.line(format_args!(
                        "- **+** `{}` ({}, material: {})",
                        cell(path),
                        cell(of),
                        cell(&fmt_material(material.as_deref()))
                    ));
                }
                PartDelta::Removed { path, of, material } => {
                    out.line(format_args!(
                        "- **-** `{}` ({}, material: {})",
                        cell(path),
                        cell(of),
                        cell(&fmt_material(material.as_deref()))
                    ));
                }
                PartDelta::Modified {
                    path,
                    material_from,
                    material_to,
                    pose_shift_mm,
                } => {
                    let mut notes = Vec::new();
                    if material_from != material_to {
                        notes.push(format!(
                            "material: {} -> {}",
                            cell(&fmt_material(material_from.as_deref())),
                            cell(&fmt_material(material_to.as_deref()))
                        ));
                    }
                    if pose_shift_mm.iter().any(|axis| *axis != 0.0) {
                        notes.push(format!("moved {} mm", fmt_vec3(*pose_shift_mm)));
                    }
                    out.line(format_args!(
                        "- **~** `{}` ({})",
                        cell(path),
                        notes.join(", ")
                    ));
                }
            }
        }
    }
    if !diff.sizes.is_empty() {
        out.push_str("\n#### Sizes\n\n");
        out.push_str("| Parameter | Old (mm) | New (mm) | Delta (mm) |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for size in &diff.sizes {
            out.line(format_args!(
                "| `{}.{}` | {:.3} | {:.3} | {} |",
                cell(&size.path),
                cell(&size.field),
                size.old_mm,
                size.new_mm,
                fmt_signed(size.delta_mm, 3)
            ));
        }
    }
    if !diff.fits.is_empty() {
        out.push_str("\n#### Fits\n\n");
        out.push_str("| Parameter | Old | New |\n");
        out.push_str("| --- | --- | --- |\n");
        for fit in &diff.fits {
            out.line(format_args!(
                "| `{}.{}` | {} | {} |",
                cell(&fit.path),
                cell(&fit.field),
                cell(&fmt_fit(fit.old_fit.as_deref(), fit.old_limits)),
                cell(&fmt_fit(fit.new_fit.as_deref(), fit.new_limits))
            ));
        }
    }
    if !diff.bom.is_empty() {
        out.push_str("\n#### BOM\n\n");
        out.push_str("| Part | Material | Old qty | New qty |\n");
        out.push_str("| --- | --- | --- | --- |\n");
        for item in &diff.bom {
            out.line(format_args!(
                "| {} | {} | {} | {} |",
                cell(&item.name),
                cell(&fmt_material(item.material.as_deref())),
                item.old_qty,
                item.new_qty
            ));
        }
    }
    if !diff.checks.is_empty() {
        out.push_str("\n#### Checks & Specs\n\n");
        if diff.checks.old_clashes != diff.checks.new_clashes {
            out.line(format_args!(
                "- Clashes: {} -> {}",
                diff.checks.old_clashes, diff.checks.new_clashes
            ));
        }
        if diff.checks.old_failed_checks != diff.checks.new_failed_checks {
            out.line(format_args!(
                "- Failed checks: {} -> {}",
                diff.checks.old_failed_checks, diff.checks.new_failed_checks
            ));
        }
        for need in &diff.checks.need_transitions {
            out.line(format_args!(
                "- Need **{}**: {} -> {} ({})",
                cell(&need.id),
                cell(&fmt_status(need.old_status.as_ref())),
                cell(&fmt_status(need.new_status.as_ref())),
                cell(&need.must)
            ));
        }
    }
    out
}
