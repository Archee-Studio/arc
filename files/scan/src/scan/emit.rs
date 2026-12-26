use std::fmt::Write as _;

use super::analyze::Analysis;
use super::intent::{ChamferEnd, CounterboreSpec, EndChamfer, PatternSpec};
use super::{ScanHole, ScanKind, ScanStep};

pub(super) fn sanitize_part_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_owned();
    if trimmed.is_empty() {
        "scanned_part".to_owned()
    } else if trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        trimmed
    } else {
        format!("part_{trimmed}")
    }
}

pub(super) fn fmt_mm(v: f64) -> String {
    let clean = if v.abs() < 1e-6 { 0.0 } else { v };
    let text = format!("{clean:.2}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0 mm".to_owned()
    } else {
        format!("{trimmed} mm")
    }
}

fn fmt_deg(v: f64) -> String {
    let clean = if v.abs() < 1e-6 { 0.0 } else { v };
    let text = format!("{clean:.2}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0 deg".to_owned()
    } else {
        format!("{trimmed} deg")
    }
}

fn uniform_through_bore(steps: &[ScanStep]) -> Option<f64> {
    let first = steps.first()?.bore_diameter_mm?;
    let all_same = steps
        .iter()
        .all(|s| s.bore_diameter_mm.is_some_and(|b| (b - first).abs() < 0.25));
    all_same.then_some(first)
}

fn chamfer_for(chamfers: &[EndChamfer], end: ChamferEnd) -> Option<f64> {
    chamfers.iter().find(|c| c.end == end).map(|c| c.size_mm)
}

fn emit_turned(name: &str, steps: &[ScanStep], chamfers: &[EndChamfer]) -> String {
    let mut out = String::new();
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    let _w = writeln!(out, "part {name} {{");
    let single = steps.len() == 1;
    let through_bore = uniform_through_bore(steps);
    let start_ch = chamfer_for(chamfers, ChamferEnd::Start);
    let end_ch = chamfer_for(chamfers, ChamferEnd::End);
    if single {
        if let Some(step) = steps.first() {
            let _w = writeln!(out, "  in d = {}", fmt_mm(step.diameter_mm));
            let _w = writeln!(out, "  in length = {}", fmt_mm(step.length_mm));
            if let Some(bore_d) = through_bore {
                let _w = writeln!(out, "  in bore_d = {}", fmt_mm(bore_d));
            }
        }
    } else {
        for (idx, step) in steps.iter().enumerate() {
            let n = idx + 1;
            let _w = writeln!(out, "  in d{n} = {}", fmt_mm(step.diameter_mm));
            let _w = writeln!(out, "  in l{n} = {}", fmt_mm(step.length_mm));
        }
        if let Some(bore_d) = through_bore {
            let _w = writeln!(out, "  in bore_d = {}", fmt_mm(bore_d));
        } else {
            for (idx, step) in steps.iter().enumerate() {
                if let Some(bore_d) = step.bore_diameter_mm {
                    let n = idx + 1;
                    let _w = writeln!(out, "  in bore{n}_d = {}", fmt_mm(bore_d));
                }
            }
        }
    }
    if let Some(c) = start_ch {
        let _w = writeln!(out, "  in start_chamfer = {}", fmt_mm(c));
    }
    if let Some(c) = end_ch {
        let _w = writeln!(out, "  in end_chamfer = {}", fmt_mm(c));
    }
    let _w = writeln!(out);
    let _w = writeln!(out, "  cad = {{ turn = -90 deg }}");
    let _w = writeln!(out);
    if single {
        let mut extra = String::new();
        if start_ch.is_some() {
            extra.push_str(", start_chamfer = start_chamfer");
        }
        if end_ch.is_some() {
            extra.push_str(", end_chamfer = end_chamfer");
        }
        let _w = writeln!(out, "  body = cylinder {{ d = d, length = length{extra} }}");
        if through_bore.is_some() {
            let _w = writeln!(out);
            let _w = writeln!(
                out,
                "  bore = cylinder {{ d = bore_d, length = length, cut = true }}"
            );
            let _w = writeln!(out, "  join bore on body");
        }
    } else {
        let mut names = Vec::with_capacity(steps.len());
        let mut len_exprs = Vec::with_capacity(steps.len());
        for idx in 0..steps.len() {
            let n = idx + 1;
            let step_name = format!("step{n}");
            let mut extra = String::new();
            if idx == 0 && start_ch.is_some() {
                extra.push_str(", start_chamfer = start_chamfer");
            }
            if idx + 1 == steps.len() && end_ch.is_some() {
                extra.push_str(", end_chamfer = end_chamfer");
            }
            let _w = writeln!(
                out,
                "  {step_name} = cylinder {{ d = d{n}, length = l{n}{extra} }}"
            );
            names.push(step_name);
            len_exprs.push(format!("l{n}"));
        }
        let _w = writeln!(out, "  join {}", names.join(", "));
        if through_bore.is_some() {
            let _w = writeln!(out);
            let _w = writeln!(
                out,
                "  bore = cylinder {{ d = bore_d, length = {}, cut = true }}",
                len_exprs.join(" + ")
            );
            let _w = writeln!(out, "  join bore on step1");
        } else {
            let mut wrote_blank = false;
            for (idx, step) in steps.iter().enumerate() {
                if step.bore_diameter_mm.is_none() {
                    continue;
                }
                if !wrote_blank {
                    let _w = writeln!(out);
                    wrote_blank = true;
                }
                let n = idx + 1;
                let _w = writeln!(
                    out,
                    "  bore{n} = cylinder {{ d = bore{n}_d, length = l{n}, cut = true }}"
                );
                let _w = writeln!(out, "  join bore{n} on step{n}");
            }
        }
    }
    let _w = writeln!(out, "}}");
    out
}

fn hole_join_clause(x_mm: f64, y_mm: f64) -> String {
    let mut fields = Vec::new();
    if x_mm.abs() >= 1e-4 {
        fields.push(format!("at = {}", fmt_mm(x_mm)));
    }
    if y_mm.abs() >= 1e-4 {
        fields.push(format!("across = {}", fmt_mm(y_mm)));
    }
    if fields.is_empty() {
        String::new()
    } else {
        format!(" {{ {} }}", fields.join(", "))
    }
}

fn match_counterbore<'a>(
    hole: &ScanHole,
    counterbores: &'a [CounterboreSpec],
) -> Option<&'a CounterboreSpec> {
    counterbores
        .iter()
        .find(|cb| (cb.x_mm - hole.x_mm).hypot(cb.y_mm - hole.y_mm) < 0.75)
}

fn hole_in_pattern(hole: &ScanHole, pat: &PatternSpec) -> bool {
    match pat {
        PatternSpec::Circular {
            center_u,
            center_v,
            pcd_mm,
            hole_d_mm,
            ..
        } => {
            let r = (hole.x_mm - *center_u).hypot(hole.y_mm - *center_v);
            (r - 0.5 * *pcd_mm).abs() <= 0.8 && (hole.diameter_mm - *hole_d_mm).abs() <= 0.6
        }
        PatternSpec::Grid {
            origin_u,
            origin_v,
            nx,
            ny,
            dx_mm,
            dy_mm,
            hole_d_mm,
        } => {
            if (hole.diameter_mm - *hole_d_mm).abs() > 0.6 {
                return false;
            }
            for ix in 0..*nx {
                for iy in 0..*ny {
                    let fx = *origin_u + f64::from(u32::try_from(ix).unwrap_or(0)) * *dx_mm;
                    let fy = *origin_v + f64::from(u32::try_from(iy).unwrap_or(0)) * *dy_mm;
                    if (hole.x_mm - fx).hypot(hole.y_mm - fy) <= 0.8 {
                        return true;
                    }
                }
            }
            false
        }
    }
}

fn emit_prismatic(
    name: &str,
    width_mm: f64,
    height_mm: f64,
    depth_mm: f64,
    holes: &[ScanHole],
    patterns: &[PatternSpec],
    counterbores: &[CounterboreSpec],
) -> String {
    let mut out = String::new();
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    if !holes.is_empty() || !patterns.is_empty() {
        let _w = writeln!(out, "use std/hole\n");
    }
    let _w = writeln!(out, "part {name} {{");
    let _w = writeln!(out, "  in width = {}", fmt_mm(width_mm));
    let _w = writeln!(out, "  in height = {}", fmt_mm(height_mm));
    let _w = writeln!(out, "  in depth = {}", fmt_mm(depth_mm));
    let mut active_patterns = Vec::new();
    for pat in patterns {
        let has_cb = holes
            .iter()
            .filter(|h| hole_in_pattern(h, pat))
            .any(|h| match_counterbore(h, counterbores).is_some());
        if !has_cb {
            active_patterns.push(pat);
        }
    }
    let loose_holes: Vec<&ScanHole> = holes
        .iter()
        .filter(|h| !active_patterns.iter().any(|p| hole_in_pattern(h, p)))
        .collect();
    for (idx, pat) in active_patterns.iter().enumerate() {
        let n = idx + 1;
        match pat {
            PatternSpec::Circular {
                pcd_mm, hole_d_mm, ..
            } => {
                let _w = writeln!(out, "  in pat{n}_pcd = {}", fmt_mm(*pcd_mm));
                let _w = writeln!(out, "  in pat{n}_hole_d = {}", fmt_mm(*hole_d_mm));
            }
            PatternSpec::Grid { hole_d_mm, .. } => {
                let _w = writeln!(out, "  in pat{n}_hole_d = {}", fmt_mm(*hole_d_mm));
            }
        }
    }
    for (idx, hole) in loose_holes.iter().enumerate() {
        let n = idx + 1;
        let _w = writeln!(out, "  in hole{n}_d = {}", fmt_mm(hole.diameter_mm));
        if let Some(cb) = match_counterbore(hole, counterbores) {
            let _w = writeln!(out, "  in hole{n}_head_d = {}", fmt_mm(cb.head_d_mm));
            let _w = writeln!(
                out,
                "  in hole{n}_head_depth = {}",
                fmt_mm(cb.head_depth_mm)
            );
        }
    }
    let _w = writeln!(out);
    let _w = writeln!(out, "  body = extrude {{");
    let _w = writeln!(out, "    length = depth");
    let _w = writeln!(out, "    outline = [");
    let _w = writeln!(out, "      [-width / 2, -height / 2],");
    let _w = writeln!(out, "      [width / 2, -height / 2],");
    let _w = writeln!(out, "      [width / 2, height / 2],");
    let _w = writeln!(out, "      [-width / 2, height / 2]");
    let _w = writeln!(out, "    ]");
    let _w = writeln!(out, "  }}");
    if !active_patterns.is_empty() || !loose_holes.is_empty() {
        let _w = writeln!(out);
    }
    for (idx, pat) in active_patterns.iter().enumerate() {
        let n = idx + 1;
        let _w = writeln!(
            out,
            "  pat{n} = hole {{ d = pat{n}_hole_d, depth = depth }}"
        );
        match pat {
            PatternSpec::Circular {
                center_u,
                center_v,
                count,
                start_deg,
                ..
            } => {
                let mut fields = Vec::new();
                if center_u.hypot(*center_v) >= 0.05 {
                    fields.push(format!(
                        "centre = [{}, {}]",
                        fmt_mm(*center_u),
                        fmt_mm(*center_v)
                    ));
                }
                fields.push(format!("across = pat{n}_pcd / 2"));
                if start_deg.abs() >= 0.05 {
                    fields.push(format!("around = {}", fmt_deg(*start_deg)));
                }
                fields.push(format!("count = {count}"));
                let _w = writeln!(out, "  join pat{n} in body.end {{ {} }}", fields.join(", "));
            }
            PatternSpec::Grid {
                origin_u,
                origin_v,
                nx,
                ny,
                dx_mm,
                dy_mm,
                ..
            } => {
                let xs: Vec<String> = (0..*nx)
                    .map(|i| fmt_mm(*origin_u + f64::from(u32::try_from(i).unwrap_or(0)) * *dx_mm))
                    .collect();
                let ys: Vec<String> = (0..*ny)
                    .map(|i| fmt_mm(*origin_v + f64::from(u32::try_from(i).unwrap_or(0)) * *dy_mm))
                    .collect();
                let at_field = if xs.len() == 1 {
                    format!("at = {}", xs.first().map_or("0 mm", String::as_str))
                } else {
                    format!("at = [{}]", xs.join(", "))
                };
                let across_field = if ys.len() == 1 {
                    format!("across = {}", ys.first().map_or("0 mm", String::as_str))
                } else {
                    format!("across = [{}]", ys.join(", "))
                };
                let _w = writeln!(
                    out,
                    "  join pat{n} in body.end {{ {at_field}, {across_field} }}"
                );
            }
        }
    }
    for (idx, hole) in loose_holes.iter().enumerate() {
        let n = idx + 1;
        let clause = hole_join_clause(hole.x_mm, hole.y_mm);
        if match_counterbore(hole, counterbores).is_some() {
            let _w = writeln!(
                out,
                "  hole{n} = counterbore {{ d = hole{n}_d, depth = depth, head_d = hole{n}_head_d, head_depth = hole{n}_head_depth }}"
            );
        } else {
            let _w = writeln!(out, "  hole{n} = hole {{ d = hole{n}_d, depth = depth }}");
        }
        let _w = writeln!(out, "  join hole{n} in body.end{clause}");
    }
    let _w = writeln!(out, "}}");
    out
}

pub(super) fn emit_arcl(
    raw_name: &str,
    analysis: &Analysis,
    patterns: &[PatternSpec],
    counterbores: &[CounterboreSpec],
    chamfers: &[EndChamfer],
) -> String {
    let name = sanitize_part_name(raw_name);
    match analysis.kind {
        ScanKind::Turned => emit_turned(&name, &analysis.steps, chamfers),
        ScanKind::Prismatic => emit_prismatic(
            &name,
            analysis.width_mm.unwrap_or(10.0),
            analysis.height_mm.unwrap_or(10.0),
            analysis.depth_mm.unwrap_or(10.0),
            &analysis.holes,
            patterns,
            counterbores,
        ),
    }
}
