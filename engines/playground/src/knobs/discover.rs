use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use arc_compiler::syntax::{Expr, ItemKind, PartDecl, UnaryOp, UnitExp, UnitExpr, UnitOp, parse};

use crate::error::PlaygroundError;
use crate::json::{JsonVal, encode_json};
use crate::knobs::{KnobDef, MachineKnobSpec, MetricRule, parse_knob_spec};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SpecLoadOutcome {
    Loaded(MachineKnobSpec),
    Broken { from_file: String, error: String },
}

pub(crate) fn discover_specs(
    root_dir: &Path,
    knobs_dir: Option<&Path>,
    target_file: Option<&Path>,
) -> Vec<SpecLoadOutcome> {
    let mut out = Vec::new();
    let mut seen_ids: Vec<String> = Vec::new();
    let mut seen_files: Vec<String> = Vec::new();
    if let Some(dir) = knobs_dir
        && let Ok(entries) = fs::read_dir(dir)
    {
        let mut files: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect();
        files.sort();
        for path in files {
            let label = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("spec.json")
                .to_owned();
            match fs::read_to_string(&path)
                .map_err(PlaygroundError::from)
                .and_then(|txt| parse_knob_spec(&txt, Some(label.clone())))
            {
                Ok(spec) => {
                    seen_ids.push(spec.id.clone());
                    if let Some(ref f) = spec.file {
                        seen_files.push(f.clone());
                    }
                    if let Some(ref g) = spec.glb {
                        seen_files.push(g.clone());
                    }
                    out.push(SpecLoadOutcome::Loaded(spec));
                }
                Err(err) => out.push(SpecLoadOutcome::Broken {
                    from_file: label,
                    error: err.to_string(),
                }),
            }
        }
    }
    if let Some(target) = target_file {
        load_target_spec(root_dir, target, &mut seen_ids, &seen_files, &mut out);
    }
    out
}

fn load_target_spec(
    root_dir: &Path,
    target: &Path,
    seen_ids: &mut Vec<String>,
    seen_files: &[String],
    out: &mut Vec<SpecLoadOutcome>,
) {
    let resolved_target = if target.is_absolute() {
        target.to_path_buf()
    } else {
        root_dir.join(target)
    };
    let rel = relative_string(root_dir, &resolved_target);
    if seen_files.contains(&rel) {
        return;
    }
    let stem = resolved_target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("machine");
    let sidecar = resolved_target
        .parent()
        .unwrap_or(root_dir)
        .join(format!("{stem}.knobs.json"));
    if sidecar.is_file() {
        let label = sidecar
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("knobs.json")
            .to_owned();
        match fs::read_to_string(&sidecar)
            .map_err(PlaygroundError::from)
            .and_then(|txt| parse_knob_spec(&txt, Some(label.clone())))
        {
            Ok(spec) => {
                if !seen_ids.contains(&spec.id) {
                    seen_ids.push(spec.id.clone());
                    out.push(SpecLoadOutcome::Loaded(spec));
                }
                return;
            }
            Err(err) => {
                out.push(SpecLoadOutcome::Broken {
                    from_file: label,
                    error: err.to_string(),
                });
                return;
            }
        }
    }
    let ext = resolved_target
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if ext == "arcl" {
        if let Ok(source) = fs::read_to_string(&resolved_target) {
            let spec = synthesize_spec_from_arcl(stem, &rel, &source);
            if !seen_ids.contains(&spec.id) {
                seen_ids.push(spec.id.clone());
                out.push(SpecLoadOutcome::Loaded(spec));
            }
        }
    } else if ext == "glb" {
        let id = sanitize_id(stem);
        if !seen_ids.contains(&id) {
            seen_ids.push(id.clone());
            out.push(SpecLoadOutcome::Loaded(MachineKnobSpec {
                id,
                name: humanize_name(stem),
                file: None,
                glb: Some(rel),
                holds: None,
                hot: BTreeMap::new(),
                made: BTreeMap::new(),
                knobs: Vec::new(),
                rules: Vec::new(),
                from_file: None,
            }));
        }
    }
}

pub fn synthesize_spec_from_arcl(stem: &str, rel_file: &str, source: &str) -> MachineKnobSpec {
    let parsed = parse(source);
    let root_part = select_root_part(&parsed.file.items);
    let mut knobs = Vec::new();
    let mut name = humanize_name(stem);
    if let Some(part) = root_part {
        name = part.name.clone();
        for param in &part.params {
            let Some(default_expr) = &param.default else {
                continue;
            };
            let Some((at, unit)) = extract_numeric_default(default_expr) else {
                continue;
            };
            let (from, to) = default_range(at);
            let step = nice_step(to - from);
            knobs.push(KnobDef {
                input: param.name.clone(),
                name: humanize_name(&param.name),
                unit,
                from,
                to,
                at,
                step: Some(step),
                turns: false,
            });
        }
    }
    MachineKnobSpec {
        id: sanitize_id(stem),
        name,
        file: Some(rel_file.to_owned()),
        glb: None,
        holds: None,
        hot: BTreeMap::new(),
        made: BTreeMap::new(),
        knobs,
        rules: Vec::new(),
        from_file: None,
    }
}

pub(crate) fn encode_outcomes_json(outcomes: &[SpecLoadOutcome]) -> Result<String, PlaygroundError> {
    let mut items = Vec::with_capacity(outcomes.len());
    for outcome in outcomes {
        match outcome {
            SpecLoadOutcome::Loaded(spec) => items.push(spec_to_json(spec)),
            SpecLoadOutcome::Broken { from_file, error } => {
                let mut map = BTreeMap::new();
                let _ = map.insert("from".to_owned(), JsonVal::Str(from_file.clone()));
                let _ = map.insert("wrong".to_owned(), JsonVal::Str(error.clone()));
                items.push(JsonVal::Obj(map));
            }
        }
    }
    encode_json(&JsonVal::Arr(items))
}

pub(crate) fn unit_expr_text(unit: &UnitExpr) -> String {
    let mut out = String::new();
    for (idx, factor) in unit.factors.iter().enumerate() {
        if idx > 0 {
            match factor.op {
                Some(UnitOp::Div) => out.push('/'),
                Some(UnitOp::Mul) | None => out.push('*'),
            }
        }
        out.push_str(&factor.symbol);
        if let Some(ref exp) = factor.exp {
            match exp {
                UnitExp::Int(n) => {
                    out.push('^');
                    out.push_str(&n.to_string());
                }
                UnitExp::Frac(num, den) => {
                    out.push_str(&format!("^({num}/{den})"));
                }
            }
        }
    }
    out
}

fn spec_to_json(spec: &MachineKnobSpec) -> JsonVal {
    let mut map = BTreeMap::new();
    let _ = map.insert("id".to_owned(), JsonVal::Str(spec.id.clone()));
    let _ = map.insert("name".to_owned(), JsonVal::Str(spec.name.clone()));
    if let Some(ref f) = spec.file {
        let _ = map.insert("file".to_owned(), JsonVal::Str(f.clone()));
    }
    if let Some(ref g) = spec.glb {
        let _ = map.insert("glb".to_owned(), JsonVal::Str(g.clone()));
    }
    if let Some(ref h) = spec.holds {
        let _ = map.insert("holds".to_owned(), JsonVal::Str(h.clone()));
    }
    if !spec.hot.is_empty() {
        let hot_obj = spec
            .hot
            .iter()
            .map(|(k, v)| (k.clone(), JsonVal::Str(v.clone())))
            .collect();
        let _ = map.insert("hot".to_owned(), JsonVal::Obj(hot_obj));
    }
    if !spec.made.is_empty() {
        let made_obj = spec
            .made
            .iter()
            .map(|(k, v)| (k.clone(), JsonVal::Str(v.clone())))
            .collect();
        let _ = map.insert("made".to_owned(), JsonVal::Obj(made_obj));
    }
    let knobs_arr = spec.knobs.iter().map(knob_to_json).collect();
    let _ = map.insert("knobs".to_owned(), JsonVal::Arr(knobs_arr));
    if !spec.rules.is_empty() {
        let rules_arr = spec.rules.iter().map(rule_to_json).collect();
        let _ = map.insert("rules".to_owned(), JsonVal::Arr(rules_arr));
    }
    if let Some(ref ff) = spec.from_file {
        let _ = map.insert("from".to_owned(), JsonVal::Str(ff.clone()));
    }
    JsonVal::Obj(map)
}

fn knob_to_json(k: &KnobDef) -> JsonVal {
    let mut map = BTreeMap::new();
    let _ = map.insert("input".to_owned(), JsonVal::Str(k.input.clone()));
    let _ = map.insert("name".to_owned(), JsonVal::Str(k.name.clone()));
    let _ = map.insert("unit".to_owned(), JsonVal::Str(k.unit.clone()));
    let _ = map.insert("from".to_owned(), JsonVal::Float(k.from));
    let _ = map.insert("to".to_owned(), JsonVal::Float(k.to));
    let _ = map.insert("at".to_owned(), JsonVal::Float(k.at));
    if let Some(step) = k.step {
        let _ = map.insert("step".to_owned(), JsonVal::Float(step));
    }
    if k.turns {
        let _ = map.insert("turns".to_owned(), JsonVal::Bool(true));
    }
    JsonVal::Obj(map)
}

fn rule_to_json(r: &MetricRule) -> JsonVal {
    let mut map = BTreeMap::new();
    let _ = map.insert("input".to_owned(), JsonVal::Str(r.input.clone()));
    let _ = map.insert("name".to_owned(), JsonVal::Str(r.name.clone()));
    let _ = map.insert("at".to_owned(), JsonVal::Float(r.at));
    let _ = map.insert("power".to_owned(), JsonVal::Float(r.power));
    let _ = map.insert("most".to_owned(), JsonVal::Float(r.most));
    let _ = map.insert("unit".to_owned(), JsonVal::Str(r.unit.clone()));
    let _ = map.insert("hot".to_owned(), JsonVal::Str(r.hot.clone()));
    JsonVal::Obj(map)
}

fn select_root_part(items: &[arc_compiler::syntax::Item]) -> Option<&PartDecl> {
    let mut best: Option<(usize, &PartDecl)> = None;
    for item in items {
        let ItemKind::Part(part) = &item.kind else {
            continue;
        };
        let score = part
            .params
            .len()
            .saturating_mul(2)
            .saturating_add(part.members.len());
        let replace = match best {
            None => true,
            Some((prev, _)) => score >= prev,
        };
        if replace {
            best = Some((score, part));
        }
    }
    best.map(|(_, p)| p)
}

fn extract_numeric_default(expr: &Expr) -> Option<(f64, String)> {
    match expr {
        Expr::Quantity { raw, unit, .. } => {
            let val = raw.replace('_', "").parse::<f64>().ok()?;
            val.is_finite().then(|| (val, unit_expr_text(unit)))
        }
        Expr::Int { raw, .. } | Expr::Float { raw, .. } => {
            let val = raw.replace('_', "").parse::<f64>().ok()?;
            val.is_finite().then(|| (val, String::new()))
        }
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => {
            let (val, unit) = extract_numeric_default(inner)?;
            Some((-val, unit))
        }
        _ => None,
    }
}

fn default_range(at: f64) -> (f64, f64) {
    if at > 0.0 {
        (at * 0.5, at * 1.5)
    } else if at < 0.0 {
        (at * 1.5, at * 0.5)
    } else {
        (-100.0, 100.0)
    }
}

fn nice_step(span: f64) -> f64 {
    let raw = (span.abs() / 200.0).max(1e-4);
    if raw >= 10.0 {
        10.0
    } else if raw >= 1.0 {
        1.0
    } else if raw >= 0.5 {
        0.5
    } else if raw >= 0.1 {
        0.1
    } else {
        0.01
    }
}

fn relative_string(root: &Path, target: &Path) -> String {
    if let (Ok(cr), Ok(ct)) = (fs::canonicalize(root), fs::canonicalize(target))
        && let Ok(stripped) = ct.strip_prefix(&cr)
    {
        return stripped.to_string_lossy().replace('\\', "/");
    }
    target
        .strip_prefix(root)
        .unwrap_or(target)
        .to_string_lossy()
        .replace('\\', "/")
}

fn sanitize_id(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "machine".to_owned()
    } else {
        cleaned
    }
}

fn humanize_name(raw: &str) -> String {
    let mut out = String::new();
    for (idx, word) in raw.split(['_', '-']).filter(|w| !w.is_empty()).enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            if idx == 0 {
                for up in first.to_uppercase() {
                    out.push(up);
                }
            } else {
                out.push(first);
            }
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        raw.to_owned()
    } else {
        out
    }
}
