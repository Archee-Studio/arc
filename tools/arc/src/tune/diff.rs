mod format;
pub(crate) mod pmi;
mod summary;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use arc_design::{Design, FitLimits, Node, Quantity, Value};
use arc_syntax::{DIM_STEP, Lines as _, Source};
use serde::Serialize;

use crate::Outcome;
use crate::ask::needs::{self, NeedEntry, NeedStatus};
use crate::body::clash;
use crate::folder::find;
use crate::folder::project::{FsStore, LoadedProject, SolveMode};
use crate::gap::follow;
use crate::show::weigh;

pub(crate) use format::render_brief;
pub use format::{render_markdown, render_text};
pub(crate) use summary::{BboxDelta, ViewImpact};

const LENGTH_DIMS: [i16; 5] = [DIM_STEP, 0, 0, 0, 0];
const SIZE_EPS_MM: f64 = 1e-6;
const POSE_EPS_MM: f64 = 1e-6;
const MASS_EPS_KG: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiffFormat {
    Text,
    Json,
    Markdown,
    Brief,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FitBound {
    pub lower_mm: f64,
    pub upper_mm: f64,
}

impl From<FitLimits> for FitBound {
    fn from(limits: FitLimits) -> Self {
        Self {
            lower_mm: limits.lower_mm,
            upper_mm: limits.upper_mm,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct MassDelta {
    pub old_kg: f64,
    pub new_kg: f64,
    pub delta_kg: f64,
    pub delta_pct: f64,
    pub cg_delta_mm: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum PartDelta {
    Added {
        path: String,
        of: String,
        material: Option<String>,
    },
    Removed {
        path: String,
        of: String,
        material: Option<String>,
    },
    Modified {
        path: String,
        material_from: Option<String>,
        material_to: Option<String>,
        pose_shift_mm: [f64; 3],
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SizeDelta {
    pub path: String,
    pub field: String,
    pub old_mm: f64,
    pub new_mm: f64,
    pub delta_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FitDelta {
    pub path: String,
    pub field: String,
    pub old_fit: Option<String>,
    pub new_fit: Option<String>,
    pub old_limits: Option<FitBound>,
    pub new_limits: Option<FitBound>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BomDelta {
    pub name: String,
    pub material: Option<String>,
    pub old_qty: usize,
    pub new_qty: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NeedDelta {
    pub id: String,
    pub must: String,
    pub old_status: Option<NeedStatus>,
    pub new_status: Option<NeedStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CheckDelta {
    pub old_clashes: usize,
    pub new_clashes: usize,
    pub old_failed_checks: usize,
    pub new_failed_checks: usize,
    pub need_transitions: Vec<NeedDelta>,
}

impl CheckDelta {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.old_clashes == self.new_clashes
            && self.old_failed_checks == self.new_failed_checks
            && self.need_transitions.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MachineDiff {
    pub mass: Option<MassDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bbox: Option<BboxDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view_impact: Option<ViewImpact>,
    pub parts: Vec<PartDelta>,
    pub sizes: Vec<SizeDelta>,
    pub fits: Vec<FitDelta>,
    pub bom: Vec<BomDelta>,
    pub checks: CheckDelta,
}

impl MachineDiff {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mass.is_none()
            && self.parts.is_empty()
            && self.sizes.is_empty()
            && self.fits.is_empty()
            && self.bom.is_empty()
            && self.checks.is_empty()
    }
}

fn clean_zero(value: f64, eps: f64) -> f64 {
    if value.abs() <= eps { 0.0 } else { value }
}

fn display_path(root: &str, rel: &str) -> String {
    if rel.is_empty() {
        root.to_owned()
    } else {
        format!("{root}.{rel}")
    }
}

fn collect_nodes<'a>(node: &'a Node, rel: &str, out: &mut BTreeMap<String, &'a Node>) {
    out.insert(rel.to_owned(), node);
    for child in &node.nodes {
        let next = if rel.is_empty() {
            child.name.clone()
        } else {
            format!("{rel}.{}", child.name)
        };
        collect_nodes(child, &next, out);
    }
}

fn ancestor_missing(nodes: &BTreeMap<String, &Node>, rel: &str) -> bool {
    let mut cursor = rel;
    while let Some((head, _)) = cursor.rsplit_once('.') {
        if !nodes.contains_key(head) {
            return true;
        }
        cursor = head;
    }
    false
}

fn node_material(node: &Node) -> Option<String> {
    node.fact("material")
        .and_then(Value::text)
        .map(str::to_owned)
}

fn part_material(node: &Node) -> Option<String> {
    if let Some(own) = node_material(node) {
        return Some(own);
    }
    let mut found: Option<String> = None;
    for child in node.nodes.iter().filter(|child| child.solid && !child.cut) {
        let Some(mat) = node_material(child) else {
            continue;
        };
        match &found {
            None => found = Some(mat),
            Some(prev) if prev == &mat => {}
            Some(_) => return None,
        }
    }
    found
}

fn pose_shift(old: &Node, new: &Node) -> [f64; 3] {
    let before = old.poses.first().map(|pose| pose.at).unwrap_or_default();
    let after = new.poses.first().map(|pose| pose.at).unwrap_or_default();
    [
        clean_zero(after.x - before.x, POSE_EPS_MM),
        clean_zero(after.y - before.y, POSE_EPS_MM),
        clean_zero(after.z - before.z, POSE_EPS_MM),
    ]
}

fn has_shift(shift: [f64; 3]) -> bool {
    shift.iter().any(|axis| *axis != 0.0)
}

fn is_length(quantity: &Quantity) -> bool {
    quantity.dims == LENGTH_DIMS
}

fn diff_facts(
    display: &str,
    old_node: &Node,
    new_node: &Node,
    sizes: &mut Vec<SizeDelta>,
    fits: &mut Vec<FitDelta>,
) {
    let old_facts: BTreeMap<&str, &Quantity> = old_node
        .facts
        .iter()
        .filter(|fact| !fact.hidden)
        .filter_map(|fact| Some((fact.name.as_str(), fact.value.number()?)))
        .collect();
    let new_facts: BTreeMap<&str, &Quantity> = new_node
        .facts
        .iter()
        .filter(|fact| !fact.hidden)
        .filter_map(|fact| Some((fact.name.as_str(), fact.value.number()?)))
        .collect();

    for (field, old_q) in old_facts {
        let Some(new_q) = new_facts.get(field).copied() else {
            continue;
        };
        if is_length(old_q) && is_length(new_q) {
            let delta_mm = clean_zero(new_q.base - old_q.base, SIZE_EPS_MM);
            if delta_mm != 0.0 {
                sizes.push(SizeDelta {
                    path: display.to_owned(),
                    field: field.to_owned(),
                    old_mm: old_q.base,
                    new_mm: new_q.base,
                    delta_mm,
                });
            }
        }
        let old_limits = old_q.fit_limits().map(FitBound::from);
        let new_limits = new_q.fit_limits().map(FitBound::from);
        let has_fit = old_q.fit.is_some() || new_q.fit.is_some();
        if old_q.fit != new_q.fit || (has_fit && old_limits != new_limits) {
            fits.push(FitDelta {
                path: display.to_owned(),
                field: field.to_owned(),
                old_fit: old_q.fit.clone(),
                new_fit: new_q.fit.clone(),
                old_limits,
                new_limits,
            });
        }
    }
}

fn collect_bom(
    node: &Node,
    parent_qty: usize,
    out: &mut BTreeMap<(String, Option<String>), usize>,
) {
    for child in &node.nodes {
        let qty = parent_qty.saturating_mul(child.poses.len().max(1));
        if !child.solid && !child.cut {
            let key = (child.of.clone(), part_material(child));
            *out.entry(key).or_insert(0) += qty;
            collect_bom(child, qty, out);
        }
    }
}

fn diff_bom(old: &Design, new: &Design) -> Vec<BomDelta> {
    let mut old_bom = BTreeMap::new();
    let mut new_bom = BTreeMap::new();
    collect_bom(&old.root, 1, &mut old_bom);
    collect_bom(&new.root, 1, &mut new_bom);
    let keys: BTreeSet<(String, Option<String>)> =
        old_bom.keys().chain(new_bom.keys()).cloned().collect();
    let mut out = Vec::new();
    for key in keys {
        let old_qty = old_bom.get(&key).copied().unwrap_or(0);
        let new_qty = new_bom.get(&key).copied().unwrap_or(0);
        if old_qty != new_qty {
            out.push(BomDelta {
                name: key.0,
                material: key.1,
                old_qty,
                new_qty,
            });
        }
    }
    out
}

fn read_com_fact(node: &Node) -> Option<[f64; 3]> {
    let Value::List(items) = node.fact("com")? else {
        return None;
    };
    let [x, y, z] = items.as_slice() else {
        return None;
    };
    Some([x.number()?.base, y.number()?.base, z.number()?.base])
}

fn mass_delta(
    old_kg: Option<f64>,
    new_kg: Option<f64>,
    old_cg: Option<[f64; 3]>,
    new_cg: Option<[f64; 3]>,
) -> Option<MassDelta> {
    let (Some(old_kg), Some(new_kg)) = (old_kg, new_kg) else {
        return None;
    };
    let delta_kg = clean_zero(new_kg - old_kg, MASS_EPS_KG);
    let cg_delta_mm = match (old_cg, new_cg) {
        (Some(a), Some(b)) => [
            clean_zero(b[0] - a[0], POSE_EPS_MM),
            clean_zero(b[1] - a[1], POSE_EPS_MM),
            clean_zero(b[2] - a[2], POSE_EPS_MM),
        ],
        _ => [0.0; 3],
    };
    if delta_kg == 0.0 && !has_shift(cg_delta_mm) {
        return None;
    }
    let delta_pct = if old_kg.abs() > MASS_EPS_KG {
        (new_kg - old_kg) / old_kg * 100.0
    } else {
        0.0
    };
    Some(MassDelta {
        old_kg,
        new_kg,
        delta_kg,
        delta_pct,
        cg_delta_mm,
    })
}

fn failed_checks(design: &Design) -> usize {
    design.checks.iter().filter(|check| !check.pass).count()
}

#[must_use]
pub fn diff_designs(old: &Design, new: &Design) -> MachineDiff {
    let mut old_nodes = BTreeMap::new();
    let mut new_nodes = BTreeMap::new();
    collect_nodes(&old.root, "", &mut old_nodes);
    collect_nodes(&new.root, "", &mut new_nodes);

    let mut parts = Vec::new();
    let mut sizes = Vec::new();
    let mut fits = Vec::new();

    for (rel, old_node) in &old_nodes {
        if !new_nodes.contains_key(rel) && !ancestor_missing(&new_nodes, rel) {
            parts.push(PartDelta::Removed {
                path: display_path(&old.root.name, rel),
                of: old_node.of.clone(),
                material: node_material(old_node),
            });
        }
    }
    for (rel, new_node) in &new_nodes {
        match old_nodes.get(rel) {
            None if !ancestor_missing(&old_nodes, rel) => {
                parts.push(PartDelta::Added {
                    path: display_path(&new.root.name, rel),
                    of: new_node.of.clone(),
                    material: node_material(new_node),
                });
            }
            Some(old_node) => {
                let path = display_path(&new.root.name, rel);
                let material_from = node_material(old_node);
                let material_to = node_material(new_node);
                let pose_shift_mm = pose_shift(old_node, new_node);
                if material_from != material_to || has_shift(pose_shift_mm) {
                    parts.push(PartDelta::Modified {
                        path: path.clone(),
                        material_from,
                        material_to,
                        pose_shift_mm,
                    });
                }
                diff_facts(&path, old_node, new_node, &mut sizes, &mut fits);
            }
            None => {}
        }
    }

    let mass = mass_delta(
        old.root
            .fact("mass")
            .and_then(Value::number)
            .map(|q| q.base),
        new.root
            .fact("mass")
            .and_then(Value::number)
            .map(|q| q.base),
        read_com_fact(&old.root),
        read_com_fact(&new.root),
    );
    let bom = diff_bom(old, new);
    let checks = CheckDelta {
        old_clashes: 0,
        new_clashes: 0,
        old_failed_checks: failed_checks(old),
        new_failed_checks: failed_checks(new),
        need_transitions: Vec::new(),
    };

    let mut result = MachineDiff {
        mass,
        bbox: None,
        view_impact: None,
        parts,
        sizes,
        fits,
        bom,
        checks,
    };
    result.view_impact = Some(summary::compute_view_impact(&result));
    result
}

fn entry_file(project: &LoadedProject, path: &Path) -> Result<String, String> {
    if let Some(manifest) = &project.manifest {
        return Ok(manifest.project.entry.clone());
    }
    project
        .files
        .first()
        .cloned()
        .ok_or_else(|| format!("{}: no .arcl files found\n", path.display()))
}

fn project_needs(
    project: &LoadedProject,
    design: &Design,
) -> Result<BTreeMap<String, NeedEntry>, String> {
    if !project.has_needs() {
        return Ok(BTreeMap::new());
    }
    let sources = project.rule_sources();
    let refs: Vec<&Source> = sources.iter().map(Arc::as_ref).collect();
    let report = needs::check_needs_all(design, &refs).map_err(|reports| find::shown(&reports))?;
    Ok(report
        .needs
        .into_iter()
        .map(|entry| (entry.id.clone(), entry))
        .collect())
}

fn diff_needs(
    old_needs: &BTreeMap<String, NeedEntry>,
    new_needs: &BTreeMap<String, NeedEntry>,
) -> Vec<NeedDelta> {
    let ids: BTreeSet<&str> = old_needs
        .keys()
        .chain(new_needs.keys())
        .map(String::as_str)
        .collect();
    let mut out = Vec::new();
    for id in ids {
        let old_entry = old_needs.get(id);
        let new_entry = new_needs.get(id);
        let old_status = old_entry.map(|entry| entry.status.clone());
        let new_status = new_entry.map(|entry| entry.status.clone());
        if old_status != new_status {
            let must = new_entry
                .or(old_entry)
                .map(|entry| entry.must.clone())
                .unwrap_or_default();
            out.push(NeedDelta {
                id: id.to_owned(),
                must,
                old_status,
                new_status,
            });
        }
    }
    out
}

struct LoadedDesign {
    design: Design,
    mass_kg: Option<f64>,
    cg_mm: Option<[f64; 3]>,
    bbox_mm: Option<[[f64; 3]; 2]>,
    clashes: usize,
    needs: BTreeMap<String, NeedEntry>,
}

fn load_for_diff(path: &Path) -> Result<LoadedDesign, String> {
    let project = LoadedProject::load(path, &[], &FsStore).map_err(|err| err.shown())?;
    let entry = entry_file(&project, path)?;
    let (mut design, bodies) = project
        .solve(&entry, None, &[], SolveMode::Full)
        .map_err(|reports| find::shown(&reports))?;
    follow::followed(&mut design)?;
    let bbox_mm = summary::compute_bbox(&bodies);
    let found = weigh::fill(&mut design, &bodies);
    let mass_kg = weigh::mass(&design, &bodies).or_else(|| {
        design
            .root
            .fact("mass")
            .and_then(Value::number)
            .map(|q| q.base)
    });
    let cg_mm = found
        .com
        .or_else(|| found.middle.map(|point| [point.x, point.y, point.z]));
    let seen = clash::look(&design, &bodies);
    let needs = project_needs(&project, &design)?;
    Ok(LoadedDesign {
        design,
        mass_kg,
        cg_mm,
        bbox_mm,
        clashes: seen.clashes.len(),
        needs,
    })
}

pub fn diff_paths(old: &Path, new: &Path) -> Result<MachineDiff, String> {
    let before = load_for_diff(old)?;
    let after = load_for_diff(new)?;
    let mut result = diff_designs(&before.design, &after.design);
    result.mass = mass_delta(before.mass_kg, after.mass_kg, before.cg_mm, after.cg_mm);
    result.bbox = summary::bbox_delta(before.bbox_mm, after.bbox_mm);
    result.checks.old_clashes = before.clashes;
    result.checks.new_clashes = after.clashes;
    result.checks.need_transitions = diff_needs(&before.needs, &after.needs);
    result.view_impact = Some(summary::compute_view_impact(&result));
    Ok(result)
}

pub(crate) fn command(old: &str, new: &str, output: DiffFormat) -> Outcome {
    let result = diff_paths(Path::new(old), Path::new(new))?;
    let text = match output {
        DiffFormat::Text => render_text(&result),
        DiffFormat::Markdown => render_markdown(&result),
        DiffFormat::Brief => render_brief(&result),
        DiffFormat::Json => {
            let mut body =
                serde_json::to_string_pretty(&result).map_err(|err| format!("{err}\n"))?;
            body.push('\n');
            body
        }
    };
    Ok((text, true))
}

type Known = BTreeMap<String, String>;

fn gather(node: &Node, path: &str, out: &mut Known) {
    let round = |value: f64| (value * 1e6).round() / 1e6 + 0.0;
    let axis = |v: arc_solid::V3| format!("{:?}", [round(v.x), round(v.y), round(v.z)]);
    let listed = |say: &dyn Fn(&arc_solid::Pose) -> String| {
        node.poses.iter().map(say).collect::<Vec<_>>().join(", ")
    };
    out.insert(path.to_owned(), node.of.clone());
    out.insert(format!("{path} at"), listed(&|pose| axis(pose.at)));
    out.insert(
        format!("{path} facing"),
        listed(&|pose| format!("{} {}", axis(pose.x), axis(pose.y))),
    );
    for fact in &node.facts {
        if !matches!(fact.value, Value::Thing { .. }) {
            out.insert(format!("{path}.{}", fact.name), fact.value.to_string());
            if let Some(origin) = &fact.origin {
                let said = format!("{} \"{}\"", origin.basis.text(), origin.reason);
                out.insert(format!("{path}.{} origin", fact.name), said);
            }
        }
    }
    for child in &node.nodes {
        gather(child, &format!("{path}.{}", child.name), out);
    }
}

fn known(file: &str, part: Option<&str>) -> Result<Known, String> {
    let (design, _) = find::build(file, part)?;
    let mut out = Known::new();
    gather(&design.root, &design.root.name, &mut out);
    Ok(out)
}

pub(crate) fn diff(old: &str, new: &str, parts: &[String]) -> Outcome {
    if parts.is_empty() {
        return changed(old, new, None);
    }
    let mut out = String::new();
    for part in parts {
        out.push_str(&changed(old, new, Some(part))?.0);
    }
    Ok((out, true))
}

fn changed(old: &str, new: &str, part: Option<&str>) -> Outcome {
    let (before, after) = (known(old, part)?, known(new, part)?);
    let within = |map: &Known, path: &str| {
        path.match_indices(['.', ' '])
            .any(|(at, _)| path.get(..at).is_some_and(|head| !map.contains_key(head)))
    };
    let mut out = String::new();
    let mut count = 0;
    for (path, value) in &before {
        if !after.contains_key(path) && !within(&after, path) {
            out.line(format_args!("- {path} = {value}"));
            count += 1;
        }
    }
    for (path, value) in &after {
        match before.get(path) {
            None if !within(&before, path) => out.line(format_args!("+ {path} = {value}")),
            Some(was) if was != value => out.line(format_args!("~ {path} = {was} -> {value}")),
            _ => continue,
        }
        count += 1;
    }
    out.line(format_args!("{count} differences"));
    Ok((out, true))
}
