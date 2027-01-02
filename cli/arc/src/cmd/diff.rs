use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use arc_compiler::eval::{EvalConfig, EvaluatedPart, Value, eval_program, extract_solid_scene, limits_um};
use arc_kernel::geom::{TopoId, Vec3};
use arc_cad::mcad::BomLine;
use arc_cad::mcad::pmi_diff::{DiffSeverity, PmiChange, diff_bom_entries, diff_tolerance_maps};
use arc_compiler::syntax::{ItemKind, PartDecl, parse};
use arc_sys::fs::Fs;
use arc_kernel::units::Dims;

use crate::args::{Command, GlobalOpts, next_val, parse_usize_opt, push_csv};
use crate::cmd::diff_geom::{
    diff_spatial, format_spatial_json, format_spatial_text, spatial_changes,
};
use crate::diff_ast::{collect_ast_part, first_per_ref};
use crate::error::{DriveError, EXIT_CONFLICT, EXIT_OK};
use crate::files::{read_source_with_embedded, read_utf8};
use crate::render::{
    CliOutput, OutputFormat, envelope_json, json_escape, paginate, revision_of, toon_kv, toon_table,
};

pub const EXIT_BREAKING: i32 = EXIT_CONFLICT;

#[derive(Clone, Copy, Debug)]
pub struct DiffOpts<'a> {
    pub strict: bool,
    pub with: &'a [String],
    pub fields: Option<&'a str>,
    pub limit: Option<usize>,
    pub offset: usize,
    pub count_only: bool,
}

struct ModelSnapshot {
    bom: Vec<BomLine>,
    tolerances: BTreeMap<String, (f64, f64)>,
}

pub(crate) fn parse_diff(args: &[String]) -> Result<Command, DriveError> {
    let mut strict = false;
    let mut with = Vec::new();
    let mut fields = None;
    let mut limit = None;
    let mut offset = 0_usize;
    let mut count_only = false;
    let mut after_dd = false;
    let mut pos = Vec::new();
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && arg == "--strict" {
            strict = true;
        } else if !after_dd && arg == "--count-only" {
            count_only = true;
        } else if !after_dd && arg == "--with" {
            push_csv(&mut with, &next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--with=")
        {
            push_csv(&mut with, v);
        } else if !after_dd && arg == "--fields" {
            fields = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--fields=")
        {
            fields = Some(v.to_owned());
        } else if !after_dd && arg == "--limit" {
            limit = Some(parse_usize_opt("--limit", &next_val(args, &mut i, arg)?)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--limit=")
        {
            limit = Some(parse_usize_opt("--limit", v)?);
        } else if !after_dd && arg == "--offset" {
            offset = parse_usize_opt("--offset", &next_val(args, &mut i, arg)?)?;
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--offset=")
        {
            offset = parse_usize_opt("--offset", v)?;
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!(
                "unknown flag `{arg}` for `diff`"
            )));
        } else {
            pos.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    let Some(before) = pos.first().cloned() else {
        return Err(DriveError::Usage(
            "`arc diff` requires <BEFORE.arcl> <AFTER.arcl>".to_owned(),
        ));
    };
    let Some(after) = pos.get(1).cloned() else {
        return Err(DriveError::Usage(
            "`arc diff` requires <BEFORE.arcl> <AFTER.arcl>".to_owned(),
        ));
    };
    if pos.len() > 2 {
        let extra = pos.get(2).map(String::as_str).unwrap_or("");
        return Err(DriveError::Usage(format!(
            "unexpected positional `{extra}` for `diff`"
        )));
    }
    Ok(Command::Diff {
        before,
        after,
        strict,
        with,
        fields,
        limit,
        offset,
        count_only,
    })
}

pub fn cmd_diff(
    fs: &dyn Fs,
    before: &str,
    after: &str,
    opts: DiffOpts<'_>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let DiffOpts { strict, with: _, fields: _, limit, offset, count_only } = opts;
    let before_src = read_utf8(fs, before)?;
    let after_src = read_utf8(fs, after)?;
    let after_rev = revision_of(after_src.as_bytes());
    let before_snap = extract_snapshot(fs, before, &before_src)?;
    let after_snap = extract_snapshot(fs, after, &after_src)?;

    let bom_report = diff_bom_entries(&before_snap.bom, &after_snap.bom);
    let tol_report = diff_tolerance_maps(&before_snap.tolerances, &after_snap.tolerances);
    let spatial = diff_spatial(fs, before, after);

    let mut changes = bom_report.changes;
    changes.extend(tol_report.changes);
    if let Some(ref sp) = spatial {
        changes.extend(spatial_changes(sp));
    }
    changes.sort_by(|a, b| b.severity.cmp(&a.severity).then_with(|| a.key.cmp(&b.key)));

    let mut breaking_count = 0_usize;
    let mut additive_count = 0_usize;
    let mut info_count = 0_usize;
    let mut added = 0_usize;
    let mut removed = 0_usize;
    let mut changed = 0_usize;
    for ch in &changes {
        match ch.severity {
            DiffSeverity::Breaking => breaking_count = breaking_count.saturating_add(1),
            DiffSeverity::Additive => additive_count = additive_count.saturating_add(1),
            DiffSeverity::Info => info_count = info_count.saturating_add(1),
        }
        match (ch.before.is_some(), ch.after.is_some()) {
            (false, true) => added = added.saturating_add(1),
            (true, false) => removed = removed.saturating_add(1),
            _ => changed = changed.saturating_add(1),
        }
    }
    let identical = changes.is_empty();
    let exit_code = if strict && breaking_count > 0 {
        EXIT_BREAKING
    } else {
        EXIT_OK
    };
    let (page, truncated) = paginate(&changes, offset, if count_only { Some(0) } else { limit });

    if global.format == OutputFormat::Json {
        let items: Vec<String> = page.iter().map(format_change_json).collect();
        let spatial_j = format_spatial_json(spatial.as_ref());
        let summary = format!("{{\"added\":{added},\"removed\":{removed},\"changed\":{changed}}}");
        let data = format!(
            "{{\"strict\":{strict},\"before\":{},\"after\":{},\"identical\":{identical},\"summary\":{summary},\"breaking_count\":{breaking_count},\"additive_count\":{additive_count},\"info_count\":{info_count},\"truncated\":{truncated},\"changes\":[{}],{spatial_j}}}",
            json_escape(before),
            json_escape(after),
            items.join(",")
        );
        let extra = format!(
            "\"strict\":{strict},\"before\":{},\"after\":{},\"identical\":{identical},\"summary\":{summary},\"breaking_count\":{breaking_count},\"additive_count\":{additive_count},\"info_count\":{info_count},\"truncated\":{truncated},\"changes\":[{}],{spatial_j}",
            json_escape(before),
            json_escape(after),
            items.join(",")
        );
        let errs: Vec<String> = if exit_code == EXIT_BREAKING {
            vec![format!("breaking delta: {breaking_count} breaking change(s)")]
        } else {
            Vec::new()
        };
        return Ok(CliOutput::fail(
            exit_code,
            envelope_json(exit_code == EXIT_OK, "diff", Some(&after_rev), &data, &[], &errs, &extra),
            String::new(),
        ));
    }

    if global.format == OutputFormat::Toon {
        let mut toon = toon_kv(&[
            ("verb", "diff".to_owned()),
            ("delta", format!("{added}/{removed}/{changed}")),
            ("breaking", breaking_count.to_string()),
            ("identical", identical.to_string()),
        ]);
        if !count_only && !page.is_empty() {
            let rows: Vec<Vec<String>> = page
                .iter()
                .map(|c| {
                    vec![
                        severity_label(c.severity).to_owned(),
                        c.key.clone(),
                        c.reason.clone(),
                    ]
                })
                .collect();
            toon.push_str(&toon_table(&["severity", "key", "reason"], &rows));
        }
        return Ok(CliOutput::fail(exit_code, toon, String::new()));
    }

    let mut out = format!(
        "diff {before} -> {after}: {added}/{removed}/{changed} ({} change(s): {breaking_count} BREAKING, {additive_count} ADDITIVE, {info_count} INFO)\n",
        changes.len()
    );
    if identical {
        out.push_str("  no engineering changes\n");
    } else if !count_only {
        for ch in page {
            let sev = severity_label(ch.severity);
            let detail = match (ch.before.as_deref(), ch.after.as_deref()) {
                (Some(b), Some(a)) => format!("{b} -> {a}"),
                (Some(b), None) => format!("removed {b}"),
                (None, Some(a)) => format!("added {a}"),
                (None, None) => String::new(),
            };
            if detail.is_empty() {
                let _w = writeln!(&mut out, "  [{sev}] {}: {}", ch.key, ch.reason);
            } else {
                let _w = writeln!(&mut out, "  [{sev}] {}: {} ({detail})", ch.key, ch.reason);
            }
        }
    }
    if let Some(ref sp) = spatial {
        format_spatial_text(sp, &mut out);
    }
    let stderr = if exit_code == EXIT_BREAKING {
        format!("diff failed under --strict: {breaking_count} breaking change(s)\n")
    } else {
        String::new()
    };
    Ok(CliOutput::fail(exit_code, out, stderr))
}

fn severity_label(sev: DiffSeverity) -> &'static str {
    match sev {
        DiffSeverity::Breaking => "BREAKING",
        DiffSeverity::Additive => "ADDITIVE",
        DiffSeverity::Info => "INFO",
    }
}

fn format_change_json(ch: &PmiChange) -> String {
    let before_j = ch
        .before
        .as_deref()
        .map_or_else(|| "null".to_owned(), json_escape);
    let after_j = ch
        .after
        .as_deref()
        .map_or_else(|| "null".to_owned(), json_escape);
    format!(
        "{{\"severity\":{},\"key\":{},\"before\":{before_j},\"after\":{after_j},\"reason\":{}}}",
        json_escape(severity_label(ch.severity)),
        json_escape(&ch.key),
        json_escape(&ch.reason)
    )
}

fn extract_snapshot(fs: &dyn Fs, path: &str, source: &str) -> Result<ModelSnapshot, DriveError> {
    let parsed = parse(source);
    if let Some(first) = parsed.errors.first() {
        let (line, col) = first.span.line_col(source);
        return Err(DriveError::Syntax(format!(
            "{path}:{line}:{col}: {}",
            first.message
        )));
    }
    let file = &parsed.file;
    let read = |p: &str| read_source_with_embedded(fs, p);
    let cfg = EvalConfig {
        fail_on_invariant: false,
        ..EvalConfig::default()
    };
    let mut part_decls: Vec<&PartDecl> = Vec::new();
    let mut decl_map: BTreeMap<&str, &PartDecl> = BTreeMap::new();
    for item in &file.items {
        if let ItemKind::Part(p) = &item.kind {
            part_decls.push(p);
            let _ = decl_map.insert(p.name.as_str(), p);
        }
    }

    let mut evaluated: BTreeMap<String, EvaluatedPart> = BTreeMap::new();
    let mut child_names: BTreeSet<String> = BTreeSet::new();
    for decl in &part_decls {
        if let Ok(part) = eval_program(path, &decl.name, &[], &read, &cfg) {
            mark_children(&part, &mut child_names);
            let _ = evaluated.insert(decl.name.clone(), part);
        }
    }

    let mut bom_map: BTreeMap<String, BomLine> = BTreeMap::new();
    let mut tolerances: BTreeMap<String, (f64, f64)> = BTreeMap::new();

    for decl in &part_decls {
        if child_names.contains(&decl.name) {
            continue;
        }
        if let Some(part) = evaluated.get(&decl.name) {
            collect_eval_part(part, &decl_map, &mut bom_map, &mut tolerances)?;
        } else {
            collect_ast_part(decl, &mut bom_map, &mut tolerances)?;
        }
        if let Ok(scene) = extract_solid_scene(file, &decl.name, &[], &cfg) {
            for body in scene.bodies {
                let code = format!("{}::{}", decl.name, body.name);
                let mat = body.material.unwrap_or_else(|| "unspecified".to_owned());
                let topo = TopoId::derive(&code, body.op_kind.as_str(), "body")?;
                record_bom_line(&mut bom_map, &code, &body.name, &mat, None, 0.0, topo);
            }
        }
    }

    Ok(ModelSnapshot {
        bom: bom_map.into_values().collect(),
        tolerances,
    })
}

fn mark_children(part: &EvaluatedPart, out: &mut BTreeSet<String>) {
    for child in part.children.values() {
        let _ = out.insert(child.part_name.clone());
        mark_children(child, out);
    }
}

fn collect_eval_part(
    part: &EvaluatedPart,
    decls: &BTreeMap<&str, &PartDecl>,
    bom_map: &mut BTreeMap<String, BomLine>,
    tolerances: &mut BTreeMap<String, (f64, f64)>,
) -> Result<(), DriveError> {
    let decl = decls.get(part.part_name.as_str()).copied();
    let material = part
        .fields
        .get("material")
        .and_then(|v| match v {
            Value::Text(s) | Value::Variant(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap_or_else(|| "unspecified".to_owned());
    let spec_ref = part
        .fields
        .get("spec")
        .and_then(|v| match v {
            Value::Text(s) => Some(s.clone()),
            _ => None,
        })
        .or_else(|| decl.and_then(first_per_ref));
    let mass_kg = part
        .fields
        .get("mass")
        .and_then(|v| match v {
            Value::Qty(q) | Value::Fitted { size: q, .. } if q.dims == Dims::MASS && q.base.is_finite() => Some(q.base),
            _ => None,
        })
        .unwrap_or(0.0);

    record_bom_line(
        bom_map,
        &part.part_name,
        &part.part_name,
        &material,
        spec_ref,
        mass_kg,
        part.topo_id,
    );

    own_sizes(part, tolerances);
    for child in part.children.values() {
        collect_eval_part(child, decls, bom_map, tolerances)?;
    }
    Ok(())
}

fn own_sizes(part: &EvaluatedPart, out: &mut BTreeMap<String, (f64, f64)>) {
    for (name, val) in &part.fields {
        if let Some(pair) = value_to_interval(val) {
            let _ = out.insert(format!("{}.{name}", part.path), pair);
        }
    }
}

pub(crate) fn sizes(part: &EvaluatedPart, out: &mut BTreeMap<String, (f64, f64)>) {
    own_sizes(part, out);
    for child in part.children.values() {
        sizes(child, out);
    }
}

pub(crate) fn fit_limits_m(base_m: f64, hole: &str, shaft: &str) -> Option<(f64, f64)> {
    if !shaft.is_empty() || !base_m.is_finite() {
        return None;
    }
    let (hi_um, lo_um) = limits_um(base_m * 1e3, hole)?;
    let (lo, hi) = (base_m + lo_um * 1e-6, base_m + hi_um * 1e-6);
    (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
}

fn value_to_interval(val: &Value) -> Option<(f64, f64)> {
    match val {
        Value::Interval(iv) if iv.lo().is_finite() && iv.hi().is_finite() => {
            Some((iv.lo(), iv.hi()))
        }
        Value::Range { lo, hi, .. } if lo.is_finite() && hi.is_finite() => Some((*lo, *hi)),
        Value::Fitted { size, hole, shaft } if size.dims == Dims::LENGTH && size.base.is_finite() => {
            Some(fit_limits_m(size.base, hole, shaft).unwrap_or((size.base, size.base)))
        }
        Value::Qty(q) | Value::Fitted { size: q, .. } if q.base.is_finite() => Some((q.base, q.base)),
        Value::Int(n) => i64_to_f64(*n).map(|v| (v, v)),
        Value::Rational { num, den } if *den != 0 => {
            let ratio = i64_to_f64(*num)? / u64_to_f64(*den)?;
            ratio.is_finite().then_some((ratio, ratio))
        }
        _ => None,
    }
}

fn i64_to_f64(value: i64) -> Option<f64> {
    if let Ok(small) = i32::try_from(value) {
        return Some(f64::from(small));
    }
    value
        .to_string()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn u64_to_f64(value: u64) -> Option<f64> {
    if let Ok(small) = u32::try_from(value) {
        return Some(f64::from(small));
    }
    value
        .to_string()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

pub(crate) fn record_bom_line(
    map: &mut BTreeMap<String, BomLine>,
    part_number: &str,
    name: &str,
    material_name: &str,
    spec_ref: Option<String>,
    unit_mass_kg: f64,
    topo_id: TopoId,
) {
    if let Some(existing) = map.get_mut(part_number) {
        existing.quantity = existing.quantity.saturating_add(1);
        let qty_f = u64_to_f64(existing.quantity).unwrap_or(1.0);
        existing.total_mass_kg = existing.unit_mass_kg * qty_f;
        existing.topo_ids.push(topo_id);
        return;
    }
    let _ = map.insert(
        part_number.to_owned(),
        BomLine {
            part_number: part_number.to_owned(),
            name: name.to_owned(),
            revision: "0.1.0".to_owned(),
            quantity: 1,
            material_name: material_name.to_owned(),
            spec_ref,
            density_kg_m3: 0.0,
            unit_volume_m3: 0.0,
            unit_mass_kg,
            total_mass_kg: unit_mass_kg,
            surface_area_m2: 0.0,
            centroid_m: Vec3::ZERO,
            principal_inertia_kg_m2: Vec3::ZERO,
            topo_ids: vec![topo_id],
        },
    );
}
