use std::collections::BTreeMap;
use std::path::PathBuf;

use arc_cad::{audit_m6, compose, prove_bijection};
use arc_design::{
    ContractKind, Design, Node, Value, balloon_fix_from_report, check_uncut_hardware,
};
use arc_dossier::{FormulaClaim, prove_dossier_equality};
use arc_solid::Body;

use super::{GateFinding, StageResult, design_dir};
use crate::folder::find::moves;

const PARITY_REL_TOL: f64 = 0.02;
const DEFAULT_BALLOON_ANCHOR: [f64; 2] = [20.0, 20.0];

#[derive(Clone, Copy)]
enum DossierSource {
    Auto,
    Explicit,
}

fn discover_dossier(path: &str, explicit: Option<&str>) -> Option<(PathBuf, DossierSource)> {
    if let Some(given) = explicit {
        return Some((PathBuf::from(given), DossierSource::Explicit));
    }
    let dir = design_dir(path);
    for name in [
        "dossier.md",
        "report.md",
        "calc.md",
        "dossier.typ",
        "report.typ",
        "dossier.tex",
        "report.tex",
    ] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some((candidate, DossierSource::Auto));
        }
    }
    None
}

fn collect_live_values(node: &Node, out: &mut BTreeMap<String, f64>) {
    for fact in &node.facts {
        if fact.hidden {
            continue;
        }
        if let Value::Number(qty) = &fact.value {
            let (num_str, _) = qty.shown();
            if let Ok(val) = num_str.parse::<f64>()
                && val.is_finite()
            {
                let full = if node.path.is_empty() {
                    fact.name.clone()
                } else {
                    format!("{}.{}", node.path, fact.name)
                };
                out.entry(full).or_insert(val);
                out.entry(fact.name.clone()).or_insert(val);
            }
        }
    }
    for child in &node.nodes {
        collect_live_values(child, out);
    }
}

fn provenance_counts(node: &Node) -> (usize, usize) {
    let mut grounded = 0_usize;
    let mut total = 0_usize;
    for current in node.walk() {
        for fact in &current.facts {
            if !fact.hidden && matches!(fact.value, Value::Number(_)) {
                total += 1;
                if fact.origin.is_some() {
                    grounded += 1;
                }
            }
        }
    }
    (grounded, total)
}

fn is_known_unit(unit: &str) -> bool {
    matches!(
        unit.to_ascii_lowercase().as_str(),
        "mm" | "cm"
            | "m"
            | "kg"
            | "g"
            | "kw"
            | "w"
            | "nm"
            | "n"
            | "rpm"
            | "mpa"
            | "deg"
            | "h"
            | "s"
            | "k"
    )
}

pub(super) fn parse_number_token(raw: &str) -> Option<f64> {
    let normalized = match (raw.rfind(','), raw.rfind('.')) {
        (Some(c), Some(d)) if d > c => raw.replace(',', ""),
        (Some(c), Some(d)) if c > d => raw.replace('.', "").replace(',', "."),
        _ => raw.replace(',', "."),
    };
    let val = normalized.parse::<f64>().ok()?;
    val.is_finite().then_some(val)
}

fn parse_claim_line(
    idx: usize,
    line: &str,
    live: &BTreeMap<String, f64>,
    source: DossierSource,
) -> Option<FormulaClaim> {
    let (lhs, rhs) = line.split_once('=')?;
    let key = lhs
        .trim()
        .trim_start_matches(['-', '*', '#', '|', '`', ' '])
        .trim_end_matches('`')
        .split_whitespace()
        .last()?
        .trim();
    if key.is_empty()
        || !key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.')
    {
        return None;
    }
    let mut parts = rhs
        .trim()
        .trim_matches(['`', ',', ';', '|', ' '])
        .split_whitespace();
    let num_raw = parts.next()?;
    let claimed = parse_number_token(num_raw)?;
    let unit = parts
        .next()
        .map_or("", |u| u.trim_matches(['`', ',', ';', '|', ')', '.']));
    let known = live.contains_key(key);
    let explicit = matches!(source, DossierSource::Explicit);
    if !known && (!explicit || !is_known_unit(unit)) {
        return None;
    }
    Some(FormulaClaim {
        key: key.to_owned(),
        claimed,
        unit: unit.to_owned(),
        location: format!("line {}", idx + 1),
    })
}

fn extract_claims(
    text: &str,
    live: &BTreeMap<String, f64>,
    source: DossierSource,
) -> Vec<FormulaClaim> {
    text.lines()
        .enumerate()
        .filter_map(|(idx, line)| parse_claim_line(idx, line, live, source))
        .collect()
}

fn check_dossier_parity(
    path: &str,
    design: &Design,
    explicit_dossier: Option<&str>,
    findings: &mut Vec<GateFinding>,
) -> String {
    let Some((dossier_path, source)) = discover_dossier(path, explicit_dossier) else {
        return "FV46 no dossier".to_owned();
    };
    let text = match std::fs::read_to_string(&dossier_path) {
        Ok(text) => text,
        Err(err) => {
            findings.push(GateFinding {
                code: "fv46_dossier_unreadable".to_owned(),
                severity: "error",
                part: dossier_path.to_string_lossy().into_owned(),
                message: format!("cannot read dossier `{}`: {err}", dossier_path.display()),
                fix: "ensure dossier file exists and is readable UTF-8".to_owned(),
                machine_fix: None,
            });
            return "FV46 unreadable".to_owned();
        }
    };
    let mut live = BTreeMap::new();
    collect_live_values(&design.root, &mut live);
    let claims = extract_claims(&text, &live, source);
    let eq = prove_dossier_equality(&claims, &live, PARITY_REL_TOL);
    for mismatch in &eq.mismatches {
        findings.push(GateFinding {
            code: "fv46_dossier_mismatch".to_owned(),
            severity: "error",
            part: mismatch.key.clone(),
            message: format!(
                "FV46: `{}` at {} claims {} {} vs live {:?} ({})",
                mismatch.key,
                mismatch.location,
                mismatch.claimed,
                mismatch.unit,
                mismatch.live,
                mismatch.reason
            ),
            fix: format!(
                "regenerate dossier or update `{}` to match solved .arcl value",
                mismatch.key
            ),
            machine_fix: None,
        });
    }
    format!(
        "FV46 {}/{} matched ({})",
        eq.matched,
        eq.total_claims,
        dossier_path.display()
    )
}

pub(super) fn eval_l4(
    path: &str,
    design: &Design,
    bodies: &[Body],
    explicit_dossier: Option<&str>,
) -> StageResult {
    let (sheet, _) = compose(design, bodies, &|| moves(design));
    let m6 = audit_m6(&sheet);
    let mut findings = Vec::new();
    if !m6.is_clean() {
        let patch_report = crate::verify::m6_patch::audit_and_patch(&sheet);
        for patch in patch_report.patches {
            findings.push(GateFinding {
                code: "m6_collision".to_owned(),
                severity: "error",
                part: patch.a.clone(),
                message: format!("M6 {} collision: {} <-> {}", patch.kind, patch.a, patch.b),
                fix: patch.snippet,
                machine_fix: None,
            });
        }
    }
    let bij = prove_bijection(&sheet);
    if !bij.missing.is_empty() {
        let view = design
            .root
            .hint("cad", "views")
            .and_then(|v| match v {
                Value::List(items) => items.first().and_then(Value::text),
                _ => None,
            })
            .unwrap_or("front");
        let missing_fixes =
            balloon_fix_from_report(&bij.missing, path, view, DEFAULT_BALLOON_ANCHOR);
        findings.extend(missing_fixes.into_iter().map(GateFinding::from));
    }
    for &orphan in &bij.unknown {
        findings.push(GateFinding {
            code: ContractKind::BalloonBijection.as_str().to_owned(),
            severity: "error",
            part: format!("balloon_{orphan}"),
            message: format!("FV42: orphan balloon {orphan} has no matching BOM line"),
            fix: format!("remove balloon {orphan} or add item {orphan} to BOM"),
            machine_fix: None,
        });
    }
    findings.extend(
        check_uncut_hardware(design)
            .into_iter()
            .map(GateFinding::from),
    );
    let (grounded, total_facts) = provenance_counts(&design.root);
    let dossier_summary = check_dossier_parity(path, design, explicit_dossier, &mut findings);
    let pass = findings.iter().all(|f| f.severity != "error");
    StageResult {
        level: "L4",
        title: "2D drawing & dossier parity",
        pass,
        summary: format!(
            "M6={}, FV42 missing={} unknown={}, {dossier_summary}, FV47 origin {grounded}/{total_facts}",
            m6.total(),
            bij.missing.len(),
            bij.unknown.len()
        ),
        findings,
    }
}
