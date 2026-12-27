mod eco;
#[cfg(test)]
#[path = "contract.test.rs"]
mod tests;

pub use eco::{
    BoltCircle, CostDelta, EcoClassification, EcoEvaluation, EnvelopeMm, InterfaceContract,
    InterfaceViolation, MassBudgetKg, evaluate_eco_contract,
};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use arc_design::{Design, Node, Quantity, Value};
use arc_syntax::unit;
use serde::Deserialize;

use crate::folder::record::{Cause, Problem};
use eco::SCHEMA_EXAMPLE;

const DESIGN_CONTRACT: &str = "design/contract.json";
const ROOT_CONTRACT: &str = "contract.json";
const DEFAULT_TOL_MM: f64 = 0.05;
const POWER_OVER: f64 = 1.005;
const SUPPORTED_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    datums: Vec<DatumLock>,
    #[serde(default)]
    fits: Vec<FitLock>,
    #[serde(default)]
    sizes: Vec<SizeLock>,
    #[serde(default)]
    power: Vec<PowerStage>,
    #[serde(default)]
    interface: Option<InterfaceContract>,
    #[serde(default)]
    deliverables: Option<DeliverablesLock>,
}

const fn default_version() -> u32 {
    SUPPORTED_VERSION
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeliverablesLock {
    #[serde(default)]
    assembly: Option<bool>,
    #[serde(default)]
    detail_sheets: Vec<DetailSheetLock>,
    #[serde(default)]
    dossier: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetailSheetLock {
    part: String,
    #[serde(default)]
    require_gdt: Option<bool>,
    #[serde(default)]
    require_ra: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DatumLock {
    name: String,
    #[serde(default)]
    part: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FitLock {
    part: String,
    #[serde(default)]
    feature: Option<String>,
    diameter_mm: f64,
    #[serde(default)]
    fit: Option<String>,
    #[serde(default)]
    tol_mm: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeLock {
    name: String,
    target_mm: f64,
    #[serde(default)]
    tol_mm: Option<f64>,
    #[serde(default)]
    part: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PowerStage {
    name: String,
    power_kw: f64,
}

fn find_contract(root: &Path) -> Option<(PathBuf, &'static str)> {
    let nested = root.join(DESIGN_CONTRACT);
    if nested.is_file() {
        return Some((nested, DESIGN_CONTRACT));
    }
    let flat = root.join(ROOT_CONTRACT);
    if flat.is_file() {
        let label = if root.file_name().and_then(|name| name.to_str()) == Some("design") {
            DESIGN_CONTRACT
        } else {
            ROOT_CONTRACT
        };
        return Some((flat, label));
    }
    None
}

pub(super) fn problem(file: &str, at: String, message: String, fix: String) -> Problem {
    Problem {
        cause: Cause::Check,
        file: file.to_owned(),
        line: 1,
        at,
        message,
        fix,
    }
}

fn is_length(qty: &Quantity) -> bool {
    unit("mm").is_some_and(|u| qty.dims == u.dims) && qty.base.is_finite()
}

fn path_matches(path: &str, needle: &str) -> bool {
    path == needle || path.ends_with(&format!(".{needle}"))
}

fn matches_part(node: &Node, part: &str) -> bool {
    node.name == part || path_matches(&node.path, part) || node.of == part
}

fn face_matches_part(face: &str, part: &str) -> bool {
    face == part
        || face.starts_with(&format!("{part}."))
        || face.contains(&format!(".{part}."))
        || face.ends_with(&format!(".{part}"))
}

#[derive(Clone, Copy)]
enum Scope {
    Outside,
    Matched,
}

fn node_scope(node: &Node, part: Option<&str>, ancestor: Scope) -> Scope {
    match part {
        None => Scope::Matched,
        Some(_) if matches!(ancestor, Scope::Matched) => Scope::Matched,
        Some(p) if matches_part(node, p) => Scope::Matched,
        Some(_) => Scope::Outside,
    }
}

struct FoundDatum<'a> {
    label: &'a str,
    path: &'a str,
    scoped: bool,
}

fn collect_datums<'a>(
    node: &'a Node,
    part: Option<&str>,
    ancestor: Scope,
    out: &mut Vec<FoundDatum<'a>>,
) {
    let scope = node_scope(node, part, ancestor);
    if let Some(Value::List(items)) = node.hint("cad", "marks") {
        for item in items {
            if let Some(label) = item.field("datum").and_then(Value::text) {
                let scoped = matches!(scope, Scope::Matched)
                    || part.is_some_and(|p| {
                        item.field("face").and_then(Value::text).is_some_and(|f| {
                            let f = f.trim();
                            face_matches_part(f, p)
                                || face_matches_part(&format!("{}.{f}", node.path), p)
                        })
                    });
                out.push(FoundDatum {
                    label: label.trim(),
                    path: &node.path,
                    scoped,
                });
            }
        }
    }
    for child in &node.nodes {
        collect_datums(child, part, scope, out);
    }
}

struct LengthFact<'a> {
    node: &'a Node,
    name: &'a str,
    qty: &'a Quantity,
}

fn collect_lengths<'a>(
    node: &'a Node,
    part: Option<&str>,
    ancestor: Scope,
    out: &mut Vec<LengthFact<'a>>,
) {
    let scope = node_scope(node, part, ancestor);
    if matches!(scope, Scope::Matched) {
        for fact in &node.facts {
            if let Value::Number(qty) = &fact.value
                && is_length(qty)
            {
                out.push(LengthFact {
                    node,
                    name: &fact.name,
                    qty,
                });
            }
        }
    }
    for child in &node.nodes {
        collect_lengths(child, part, scope, out);
    }
}

fn check_datums(file: &str, locks: &[DatumLock], designs: &[&Design], out: &mut Vec<Problem>) {
    for lock in locks {
        let want = lock.name.trim();
        let part = lock.part.as_deref().map(str::trim);
        let mut found = Vec::new();
        for design in designs {
            collect_datums(&design.root, part, Scope::Outside, &mut found);
        }
        if found.iter().any(|e| e.scoped && e.label == want) {
            continue;
        }
        let mut seen: Vec<String> = found
            .iter()
            .map(|e| format!("{} on {}", e.label, e.path))
            .collect();
        seen.sort();
        seen.dedup();
        let available = match (seen.is_empty(), part) {
            (true, Some(p)) => format!("none on {p}"),
            (true, None) => "none".to_owned(),
            (false, _) => seen.join(", "),
        };
        let (at, scope, target) = match part {
            Some(p) => (
                format!("datum.{p}.{want}"),
                format!(" on part `{p}`"),
                format!("`{p}`"),
            ),
            None => (
                format!("datum.{want}"),
                String::new(),
                "the design".to_owned(),
            ),
        };
        out.push(problem(
            file,
            at,
            format!("missing contract datum `{want}`{scope} (found: {available})"),
            format!("add `{{ datum = \"{want}\", face = \"...\" }}` to `cad.marks` on {target}"),
        ));
    }
}

fn fit_feature_matches(entry: &LengthFact<'_>, feature: Option<&str>) -> bool {
    let Some(feat) = feature else {
        return true;
    };
    entry.name == feat
        || entry.node.name == feat
        || path_matches(&entry.node.path, feat)
        || path_matches(&format!("{}.{}", entry.node.path, entry.name), feat)
}

fn fit_label_matches(actual: Option<&str>, expected: Option<&str>) -> bool {
    match expected.map(str::trim).filter(|s| !s.is_empty()) {
        None => true,
        Some(want) => actual.map(str::trim) == Some(want),
    }
}

fn format_qty(qty: &Quantity) -> String {
    qty.fit.as_deref().map_or_else(
        || format!("{:.3} mm (no fit)", qty.base),
        |f| format!("{:.3} mm {f}", qty.base),
    )
}

fn collect_all_lengths<'a>(designs: &[&'a Design], part: Option<&str>) -> Vec<LengthFact<'a>> {
    let mut facts = Vec::new();
    for design in designs {
        collect_lengths(&design.root, part, Scope::Outside, &mut facts);
    }
    facts
}

fn check_fits(file: &str, locks: &[FitLock], designs: &[&Design], out: &mut Vec<Problem>) {
    for lock in locks {
        let tol = lock.tol_mm.unwrap_or(DEFAULT_TOL_MM).max(0.0);
        let at = lock.feature.as_deref().map_or_else(
            || format!("fit.{}", lock.part),
            |f| format!("fit.{}.{f}", lock.part),
        );
        let want_desc = lock.fit.as_deref().map_or_else(
            || format!("{:.3} mm", lock.diameter_mm),
            |f| format!("{:.3} mm {f}", lock.diameter_mm),
        );
        let facts = collect_all_lengths(designs, Some(&lock.part));
        let candidates: Vec<&LengthFact<'_>> = facts
            .iter()
            .filter(|entry| fit_feature_matches(entry, lock.feature.as_deref()))
            .collect();
        if candidates.is_empty() {
            let scope = match lock.feature.as_deref() {
                Some(feat) => format!("feature `{feat}` on part `{}`", lock.part),
                None => format!("part `{}`", lock.part),
            };
            out.push(problem(
                file,
                at,
                format!("contract fit `{want_desc}` missing: no length facts found for {scope}"),
                format!("define the mating diameter `{want_desc}` on {scope}"),
            ));
            continue;
        }
        let exact = candidates.iter().any(|entry| {
            (entry.qty.base - lock.diameter_mm).abs() <= tol
                && fit_label_matches(entry.qty.fit.as_deref(), lock.fit.as_deref())
        });
        if exact {
            continue;
        }
        let rank = |e: &LengthFact<'_>| {
            let d = (e.qty.base - lock.diameter_mm).abs();
            let miss_fit = !fit_label_matches(e.qty.fit.as_deref(), lock.fit.as_deref());
            (d > tol, miss_fit, e.qty.fit.is_none(), d)
        };
        let Some(best) = candidates.iter().min_by(|a, b| {
            let (ra, rb) = (rank(a), rank(b));
            (ra.0, ra.1, ra.2)
                .cmp(&(rb.0, rb.1, rb.2))
                .then_with(|| ra.3.total_cmp(&rb.3))
        }) else {
            continue;
        };
        let actual = format_qty(best.qty);
        let where_at = format!("{}.{}", best.node.path, best.name);
        let want = lock.fit.as_deref().map_or_else(
            || format!("`{:.3} mm`", lock.diameter_mm),
            |f| format!("`fit({:.3} mm, \"{f}\")`", lock.diameter_mm),
        );
        let fix = format!("set `{where_at}` to {want} (or update `{file}`)");
        out.push(problem(
            file,
            at,
            format!(
                "contract fit mismatch at `{where_at}`: expected {want_desc} (±{tol:.3} mm), got {actual}"
            ),
            fix,
        ));
    }
}

fn size_name_matches(entry: &LengthFact<'_>, needle: &str) -> bool {
    entry.name == needle || path_matches(&format!("{}.{}", entry.node.path, entry.name), needle)
}

fn check_sizes(file: &str, locks: &[SizeLock], designs: &[&Design], out: &mut Vec<Problem>) {
    for lock in locks {
        let tol = lock.tol_mm.unwrap_or(DEFAULT_TOL_MM).max(0.0);
        let at = match lock.part.as_deref() {
            Some(p) => format!("size.{p}.{}", lock.name),
            None => format!("size.{}", lock.name),
        };
        let facts = collect_all_lengths(designs, lock.part.as_deref());
        let candidates: Vec<&LengthFact<'_>> = facts
            .iter()
            .filter(|entry| size_name_matches(entry, &lock.name))
            .collect();
        if candidates.is_empty() {
            let scope = match lock.part.as_deref() {
                Some(p) => format!(" on part `{p}`"),
                None => String::new(),
            };
            out.push(problem(
                file,
                at,
                format!(
                    "contract size `{}` ({:.3} mm ±{tol:.3} mm) not found{scope}",
                    lock.name, lock.target_mm
                ),
                format!(
                    "restore `{}` = `{:.3} mm`{scope} or update `{file}`",
                    lock.name, lock.target_mm
                ),
            ));
            continue;
        }
        if candidates
            .iter()
            .any(|entry| (entry.qty.base - lock.target_mm).abs() <= tol)
        {
            continue;
        }
        let depth = |entry: &LengthFact<'_>| entry.node.path.matches('.').count();
        let Some(best) = candidates.iter().min_by(|a, b| {
            depth(a).cmp(&depth(b)).then_with(|| {
                (a.qty.base - lock.target_mm)
                    .abs()
                    .total_cmp(&(b.qty.base - lock.target_mm).abs())
            })
        }) else {
            continue;
        };
        let delta = best.qty.base - lock.target_mm;
        let where_at = format!("{}.{}", best.node.path, best.name);
        out.push(problem(
            file,
            at,
            format!(
                "contract size `{where_at}` drifted: expected {:.3} mm (±{tol:.3} mm), got {:.3} mm (delta {delta:+.3} mm)",
                lock.target_mm, best.qty.base
            ),
            format!(
                "set `{where_at}` back to `{:.3} mm` (or update `{file}`)",
                lock.target_mm
            ),
        ));
    }
}

fn check_power(file: &str, stages: &[PowerStage], out: &mut Vec<Problem>) {
    for stage in stages {
        if !stage.power_kw.is_finite() || stage.power_kw < 0.0 {
            out.push(problem(
                file,
                format!("power.{}", stage.name),
                format!(
                    "invalid power value at stage `{}`: {}",
                    stage.name, stage.power_kw
                ),
                format!(
                    "set a finite non-negative power_kw for `{}` in `{file}`",
                    stage.name
                ),
            ));
        }
    }
    for pair in stages.windows(2) {
        let [a, b] = pair else { continue };
        if !a.power_kw.is_finite() || !b.power_kw.is_finite() || a.power_kw <= 0.0 {
            continue;
        }
        let limit = a.power_kw * POWER_OVER;
        if b.power_kw <= limit {
            continue;
        }
        out.push(problem(
            file,
            format!("power.{}->{}", a.name, b.name),
            format!(
                "power increases from `{}` ({:.3} kW) to `{}` ({:.3} kW); exceeds {:.3} kW limit",
                a.name, a.power_kw, b.name, b.power_kw, limit
            ),
            crate::train::TABLE_FIX.to_owned(),
        ));
    }
}

fn has_sheet_entry(root: &Node, part: &str) -> bool {
    if let Some(Value::List(items)) = root.hint("cad", "sheets") {
        for item in items {
            if let Some(of) = item.field("of").and_then(Value::text)
                && path_matches(of, part)
            {
                return true;
            }
        }
    }
    false
}

fn marks_in_subtree(node: &Node, part: &str, ancestor: Scope, gdt: &mut bool, ra: &mut bool) {
    let scope = node_scope(node, Some(part), ancestor);
    if let Some(Value::List(items)) = node.hint("cad", "marks") {
        for item in items {
            let scoped = matches!(scope, Scope::Matched)
                || item
                    .field("face")
                    .and_then(Value::text)
                    .is_some_and(|face| face_matches_part(face, part));
            if scoped {
                if item.field("tolerance").and_then(Value::text).is_some() {
                    *gdt = true;
                }
                if item.field("ra").is_some() {
                    *ra = true;
                }
            }
        }
    }
    for child in &node.nodes {
        marks_in_subtree(child, part, scope, gdt, ra);
    }
}

fn node_exists(node: &Node, part: &str) -> bool {
    matches_part(node, part) || node.nodes.iter().any(|child| node_exists(child, part))
}

fn check_deliverables(
    file: &str,
    lock: Option<&DeliverablesLock>,
    designs: &[&Design],
    out: &mut Vec<Problem>,
) {
    let Some(lock) = lock else {
        return;
    };
    let _ = (lock.assembly, lock.dossier);
    for sheet in &lock.detail_sheets {
        let part = sheet.part.trim();
        let exists = designs
            .iter()
            .any(|design| node_exists(&design.root, part) || has_sheet_entry(&design.root, part));
        if !exists {
            out.push(problem(
                file,
                format!("deliverables.detail_sheets.{part}"),
                format!("promised detail sheet part `{part}` not found in design or `cad.sheets`"),
                format!("add part `{part}` or declare `{{ of = \"{part}\" }}` in `cad.sheets`"),
            ));
            continue;
        }
        let (mut has_gdt, mut has_ra) = (false, false);
        for design in designs {
            marks_in_subtree(
                &design.root,
                part,
                Scope::Outside,
                &mut has_gdt,
                &mut has_ra,
            );
        }
        if sheet.require_gdt == Some(true) && !has_gdt {
            out.push(problem(
                file,
                format!("deliverables.detail_sheets.{part}.gdt"),
                format!("detail sheet `{part}` is missing required GD&T `tolerance` mark"),
                format!("add a `{{ tolerance = \"...\", value = ..., face = \"...\" }}` mark to `cad.marks` on `{part}`"),
            ));
        }
        if sheet.require_ra == Some(true) && !has_ra {
            out.push(problem(
                file,
                format!("deliverables.detail_sheets.{part}.ra"),
                format!("detail sheet `{part}` is missing required surface roughness `ra` mark"),
                format!("add a `{{ ra = ..., machined = true, face = \"...\" }}` mark to `cad.marks` on `{part}`"),
            ));
        }
    }
}

fn evaluate(root: &Path, designs: &[&Design]) -> Vec<Problem> {
    let Some((path, rel)) = find_contract(root) else {
        return Vec::new();
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => {
            return vec![problem(
                rel,
                "contract".to_owned(),
                format!("failed to read `{rel}`: {err}"),
                format!("ensure `{rel}` is readable UTF-8 JSON"),
            )];
        }
    };
    let contract: Contract = match serde_json::from_str(&text) {
        Ok(contract) => contract,
        Err(err) => {
            return vec![problem(
                rel,
                "contract".to_owned(),
                format!("malformed contract JSON: {err}"),
                format!("fix `{rel}` schema, e.g. {SCHEMA_EXAMPLE}"),
            )];
        }
    };
    if contract.version != SUPPORTED_VERSION {
        return vec![problem(
            rel,
            "contract".to_owned(),
            format!(
                "unsupported contract version {} (expected {SUPPORTED_VERSION})",
                contract.version
            ),
            format!("set `\"version\": {SUPPORTED_VERSION}` in `{rel}`"),
        )];
    }
    let _ = &contract.revision;
    let mut out = Vec::new();
    check_datums(rel, &contract.datums, designs, &mut out);
    check_fits(rel, &contract.fits, designs, &mut out);
    check_sizes(rel, &contract.sizes, designs, &mut out);
    check_power(rel, &contract.power, &mut out);
    if let Some(iface) = contract.interface.as_ref() {
        eco::validate_interface(rel, iface, &mut out);
    }
    check_deliverables(rel, contract.deliverables.as_ref(), designs, &mut out);
    out
}

pub(crate) fn check_on(root: &Path, design: &Design) -> Vec<Problem> {
    evaluate(root, &[design])
}

pub(crate) fn check_all(root: &Path, designs: &BTreeMap<String, Design>) -> Vec<Problem> {
    let refs: Vec<&Design> = designs.values().collect();
    evaluate(root, &refs)
}
