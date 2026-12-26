mod trace;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::beside;
use arc_syntax::File;
use serde::{Deserialize, Serialize};

use super::SealError;
use super::hash::{hash_consts, parse_file_named, semantic_hash_part};
use super::impact::{ImpactReport, PartImpact, diff_part, index_parts};
use trace::{
    ImpactCtx, PartIndex, build_cross_file_part_reverse_deps, collect_affected_checks,
    collect_affected_sheets,
};

pub(super) fn idx(id: u32) -> usize {
    usize::try_from(id).unwrap_or(usize::MAX)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectImpactReport {
    pub added_files: Vec<String>,
    pub removed_files: Vec<String>,
    pub modified_files: Vec<String>,
    pub affected_files: Vec<String>,
    pub untouched_files: Vec<String>,
    pub file_dependency_graph: BTreeMap<String, Vec<String>>,
    pub file_reverse_graph: BTreeMap<String, Vec<String>>,
    pub added_parts: Vec<String>,
    pub removed_parts: Vec<String>,
    pub modified_parts: Vec<String>,
    pub affected_parts: Vec<String>,
    pub affected_sheets: Vec<String>,
    pub affected_checks: Vec<String>,
    pub file_reports: BTreeMap<String, ImpactReport>,
    pub part_details: BTreeMap<String, PartImpact>,
}

impl ProjectImpactReport {
    #[must_use]
    pub const fn has_impact(&self) -> bool {
        !self.added_files.is_empty()
            || !self.removed_files.is_empty()
            || !self.modified_files.is_empty()
    }
}

pub(super) struct CsrGraph {
    offsets: Vec<u32>,
    edges: Vec<u32>,
}

impl CsrGraph {
    pub(super) fn from_edges(node_count: usize, mut pairs: Vec<(u32, u32)>) -> Self {
        pairs.sort_unstable();
        pairs.dedup();
        let mut offsets = vec![0u32; node_count + 1];
        for &(u, _) in &pairs {
            if let Some(slot) = offsets.get_mut(idx(u).saturating_add(1)) {
                *slot += 1;
            }
        }
        for i in 0..node_count {
            let prev = offsets.get(i).copied().unwrap_or(0);
            if let Some(curr) = offsets.get_mut(i + 1) {
                *curr += prev;
            }
        }
        let edges = pairs.into_iter().map(|(_, v)| v).collect();
        Self { offsets, edges }
    }

    pub(super) fn neighbors(&self, node: u32) -> &[u32] {
        let i = idx(node);
        match (self.offsets.get(i), self.offsets.get(i + 1)) {
            (Some(&s), Some(&e)) => self.edges.get(idx(s)..idx(e)).unwrap_or(&[]),
            _ => &[],
        }
    }

    pub(super) fn bfs_mark(&self, seeds: &[u32], visited: &mut [u8], queue: &mut Vec<u32>) {
        visited.fill(0);
        queue.clear();
        for &s in seeds {
            if let Some(slot) = visited.get_mut(idx(s))
                && *slot == 0
            {
                *slot = 1;
                queue.push(s);
            }
        }
        let mut head = 0usize;
        while let Some(&u) = queue.get(head) {
            head += 1;
            for &v in self.neighbors(u) {
                if let Some(slot) = visited.get_mut(idx(v))
                    && *slot == 0
                {
                    *slot = 2;
                    queue.push(v);
                }
            }
        }
    }
}

enum ParsedEntry {
    Arc(File),
    Json(serde_json::Value),
    Text(String),
}

struct FileDiff {
    report: ImpactReport,
    file_changed: bool,
    consts_changed: bool,
    added_names: Vec<String>,
    removed_names: Vec<String>,
    modified_names: Vec<String>,
    details_q: BTreeMap<String, PartImpact>,
}

#[derive(Default)]
struct DiffAcc {
    added_files: Vec<String>,
    removed_files: Vec<String>,
    modified_files: Vec<String>,
    direct_file_ids: Vec<u32>,
    const_changed_file_ids: Vec<u32>,
    added_parts: Vec<String>,
    removed_parts: Vec<String>,
    modified_parts: Vec<String>,
    raw_direct_part_ids: Vec<u32>,
    file_reports: BTreeMap<String, ImpactReport>,
    part_details: BTreeMap<String, PartImpact>,
    changed_rule_files: Vec<String>,
    arql_file_ids: Vec<u32>,
}

pub fn semantic_impact_project(
    old_files: &[(&str, &str)],
    new_files: &[(&str, &str)],
) -> Result<ProjectImpactReport, SealError> {
    let old_map = parse_snapshot(old_files)?;
    let new_map = parse_snapshot(new_files)?;
    let paths = merge_sorted_paths(&old_map, &new_map);
    let path_to_id: HashMap<&str, u32> = paths
        .iter()
        .enumerate()
        .filter_map(|(i, p)| u32::try_from(i).ok().map(|id| (p.as_str(), id)))
        .collect();
    let part_idx = PartIndex::build(&paths, &old_map, &new_map);
    let (file_deps, file_rev) = build_file_graphs(paths.len(), &path_to_id, &old_map, &new_map);

    let mut acc = diff_all_files(&paths, &old_map, &new_map, &part_idx);
    acc.added_parts.sort();
    acc.removed_parts.sort();
    acc.modified_parts.sort();

    let mut fvis = vec![0u8; paths.len()];
    let mut fqueue = Vec::with_capacity(paths.len());
    file_rev.bfs_mark(&acc.direct_file_ids, &mut fvis, &mut fqueue);

    let (mut affected_files, mut untouched_files, mut impacted_fids) =
        (Vec::new(), Vec::new(), Vec::new());
    for (idx, path) in paths.iter().enumerate() {
        let state = fvis.get(idx).copied().unwrap_or(0);
        if state == 0 {
            untouched_files.push(path.clone());
        } else {
            if state == 2 {
                affected_files.push(path.clone());
            }
            if let Ok(id) = u32::try_from(idx) {
                impacted_fids.push(id);
            }
        }
    }

    let part_rev =
        build_cross_file_part_reverse_deps(paths.len(), &path_to_id, &part_idx, &old_map, &new_map);
    let prop_ctx = PropagateCtx {
        paths: &paths,
        acc: &acc,
        old_map: &old_map,
        new_map: &new_map,
        file_rev: &file_rev,
        part_rev: &part_rev,
        part_idx: &part_idx,
    };
    let (pvis, affected_parts) = propagate_parts(&prop_ctx, &mut fvis, &mut fqueue);
    let impact_ctx = ImpactCtx {
        paths: &paths,
        old_map: &old_map,
        new_map: &new_map,
        pidx: &part_idx,
        pvis: &pvis,
        impacted_fids: &impacted_fids,
    };
    let affected_sheets = collect_affected_sheets(&impact_ctx);
    let affected_checks =
        collect_affected_checks(&impact_ctx, &acc.arql_file_ids, &acc.changed_rule_files);

    Ok(ProjectImpactReport {
        added_files: acc.added_files,
        removed_files: acc.removed_files,
        modified_files: acc.modified_files,
        affected_files,
        untouched_files,
        file_dependency_graph: to_vec_map(&paths, &file_deps),
        file_reverse_graph: to_vec_map(&paths, &file_rev),
        added_parts: acc.added_parts,
        removed_parts: acc.removed_parts,
        modified_parts: acc.modified_parts,
        affected_parts,
        affected_sheets,
        affected_checks,
        file_reports: acc.file_reports,
        part_details: acc.part_details,
    })
}

fn merge_sorted_paths(
    old_map: &BTreeMap<String, ParsedEntry>,
    new_map: &BTreeMap<String, ParsedEntry>,
) -> Vec<String> {
    let mut out = Vec::with_capacity(old_map.len() + new_map.len());
    let (mut oi, mut ni) = (old_map.keys().peekable(), new_map.keys().peekable());
    while let (Some(&a), Some(&b)) = (oi.peek(), ni.peek()) {
        match a.cmp(b) {
            std::cmp::Ordering::Less => {
                out.push(a.clone());
                oi.next();
            }
            std::cmp::Ordering::Greater => {
                out.push(b.clone());
                ni.next();
            }
            std::cmp::Ordering::Equal => {
                out.push(a.clone());
                oi.next();
                ni.next();
            }
        }
    }
    out.extend(oi.cloned());
    out.extend(ni.cloned());
    out
}

fn diff_all_files(
    paths: &[String],
    old_map: &BTreeMap<String, ParsedEntry>,
    new_map: &BTreeMap<String, ParsedEntry>,
    part_idx: &PartIndex<'_>,
) -> DiffAcc {
    let mut acc = DiffAcc::default();
    for (idx, path) in paths.iter().enumerate() {
        let Ok(fid) = u32::try_from(idx) else {
            continue;
        };
        if is_arql_path(path) {
            acc.arql_file_ids.push(fid);
        }
        match (old_map.get(path), new_map.get(path)) {
            (None, Some(e)) => {
                acc.added_files.push(path.clone());
                acc.direct_file_ids.push(fid);
                record_whole_file(fid, path, e, WholeFileKind::Added, part_idx, &mut acc);
            }
            (Some(e), None) => {
                acc.removed_files.push(path.clone());
                acc.direct_file_ids.push(fid);
                record_whole_file(fid, path, e, WholeFileKind::Removed, part_idx, &mut acc);
            }
            (Some(oe), Some(ne)) => record_pair_diff(fid, path, oe, ne, part_idx, &mut acc),
            (None, None) => {}
        }
    }
    acc
}

fn push_parts(
    fid: u32,
    path: &str,
    names: Vec<String>,
    part_idx: &PartIndex<'_>,
    ids: &mut Vec<u32>,
    out: &mut Vec<String>,
) {
    for name in names {
        if let Some(pid) = part_idx.get(fid, &name) {
            ids.push(pid);
        }
        out.push(qualify(path, &name));
    }
}

fn record_pair_diff(
    fid: u32,
    path: &str,
    old_entry: &ParsedEntry,
    new_entry: &ParsedEntry,
    part_idx: &PartIndex<'_>,
    acc: &mut DiffAcc,
) {
    let diff = match (old_entry, new_entry) {
        (ParsedEntry::Arc(of), ParsedEntry::Arc(nf)) => diff_arc_files(path, of, nf),
        (ParsedEntry::Json(a), ParsedEntry::Json(b)) => plain_diff(if a == b {
            FileChange::Unchanged
        } else {
            FileChange::Changed
        }),
        (ParsedEntry::Text(a), ParsedEntry::Text(b)) => plain_diff(if a == b {
            FileChange::Unchanged
        } else {
            FileChange::Changed
        }),
        _ => plain_diff(FileChange::Changed),
    };
    if diff.file_changed {
        acc.modified_files.push(path.to_owned());
        acc.direct_file_ids.push(fid);
        if is_arql_path(path) {
            acc.changed_rule_files.push(path.to_owned());
        }
    }
    if diff.consts_changed {
        acc.const_changed_file_ids.push(fid);
    }
    let ids = &mut acc.raw_direct_part_ids;
    push_parts(
        fid,
        path,
        diff.added_names,
        part_idx,
        ids,
        &mut acc.added_parts,
    );
    push_parts(
        fid,
        path,
        diff.removed_names,
        part_idx,
        ids,
        &mut acc.removed_parts,
    );
    push_parts(
        fid,
        path,
        diff.modified_names,
        part_idx,
        ids,
        &mut acc.modified_parts,
    );
    acc.part_details.extend(diff.details_q);
    if diff.report.has_impact() {
        acc.file_reports.insert(path.to_owned(), diff.report);
    }
}

struct PropagateCtx<'a, 'b> {
    paths: &'a [String],
    acc: &'a DiffAcc,
    old_map: &'a BTreeMap<String, ParsedEntry>,
    new_map: &'a BTreeMap<String, ParsedEntry>,
    file_rev: &'a CsrGraph,
    part_rev: &'a CsrGraph,
    part_idx: &'a PartIndex<'b>,
}

fn propagate_parts(
    ctx: &PropagateCtx<'_, '_>,
    file_visited: &mut [u8],
    file_queue: &mut Vec<u32>,
) -> (Vec<u8>, Vec<String>) {
    let mut part_visited = vec![0u8; ctx.part_idx.len()];
    for &pid in &ctx.acc.raw_direct_part_ids {
        if let Some(slot) = part_visited.get_mut(idx(pid)) {
            *slot = 1;
        }
    }
    let mut direct_ids = ctx.acc.raw_direct_part_ids.clone();
    let mut const_pids = Vec::new();
    if !ctx.acc.const_changed_file_ids.is_empty() {
        ctx.file_rev
            .bfs_mark(&ctx.acc.const_changed_file_ids, file_visited, file_queue);
        for (pos, path) in ctx.paths.iter().enumerate() {
            if file_visited.get(pos).copied() != Some(2) {
                continue;
            }
            let Ok(fid) = u32::try_from(pos) else {
                continue;
            };
            if let Some(ParsedEntry::Arc(file)) =
                ctx.new_map.get(path).or_else(|| ctx.old_map.get(path))
            {
                for part in &file.parts {
                    if let Some(pid) = ctx.part_idx.get(fid, &part.name.text)
                        && let Some(slot) = part_visited.get_mut(idx(pid))
                        && *slot == 0
                    {
                        *slot = 1;
                        direct_ids.push(pid);
                        const_pids.push(pid);
                    }
                }
            }
        }
    }
    let mut part_queue = Vec::with_capacity(ctx.part_idx.len());
    ctx.part_rev
        .bfs_mark(&direct_ids, &mut part_visited, &mut part_queue);
    let mut affected = Vec::with_capacity(const_pids.len() + part_queue.len());
    for (pos, &state) in part_visited.iter().enumerate() {
        if state == 2
            && let Some((fid, name)) = ctx.part_idx.entry(pos)
            && let Some(path) = ctx.paths.get(idx(fid))
        {
            affected.push(qualify(path, name));
        }
    }
    for pid in const_pids {
        if let Some((fid, name)) = ctx.part_idx.entry(idx(pid))
            && let Some(path) = ctx.paths.get(idx(fid))
        {
            affected.push(qualify(path, name));
        }
    }
    affected.sort();
    (part_visited, affected)
}

enum WholeFileKind {
    Added,
    Removed,
}

fn record_whole_file(
    fid: u32,
    path: &str,
    entry: &ParsedEntry,
    kind: WholeFileKind,
    part_idx: &PartIndex<'_>,
    acc: &mut DiffAcc,
) {
    let ParsedEntry::Arc(file) = entry else {
        return;
    };
    let names: Vec<String> = file.parts.iter().map(|p| p.name.text.clone()).collect();
    let target = match kind {
        WholeFileKind::Added => &mut acc.added_parts,
        WholeFileKind::Removed => &mut acc.removed_parts,
    };
    push_parts(
        fid,
        path,
        names.clone(),
        part_idx,
        &mut acc.raw_direct_part_ids,
        target,
    );
    let report = match kind {
        WholeFileKind::Added => ImpactReport {
            added_parts: names,
            ..ImpactReport::default()
        },
        WholeFileKind::Removed => ImpactReport {
            removed_parts: names,
            ..ImpactReport::default()
        },
    };
    acc.file_reports.insert(path.to_owned(), report);
}

fn normalize_path(raw: &str) -> Cow<'_, str> {
    if !raw.contains('\\') && !raw.starts_with("./") {
        return Cow::Borrowed(raw);
    }
    let mut s = raw.replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_owned();
    }
    Cow::Owned(s)
}

fn qualify(file: &str, part: &str) -> String {
    let mut out = String::with_capacity(file.len() + 2 + part.len());
    out.push_str(file);
    out.push_str("::");
    out.push_str(part);
    out
}

fn has_ext(path: &str, ext: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn is_arql_path(path: &str) -> bool {
    has_ext(path, "arql")
}

fn parse_snapshot(files: &[(&str, &str)]) -> Result<BTreeMap<String, ParsedEntry>, SealError> {
    let mut map = BTreeMap::new();
    for &(raw_path, source) in files {
        let path = normalize_path(raw_path).into_owned();
        let entry = if has_ext(&path, "arcl") {
            ParsedEntry::Arc(parse_file_named(&path, source)?)
        } else if has_ext(&path, "json") {
            let value = serde_json::from_str(source)
                .map_err(|err| SealError::InvalidFormat(format!("{path}: {err}")))?;
            ParsedEntry::Json(value)
        } else {
            let text = source
                .lines()
                .map(str::trim_end)
                .filter(|line| !line.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            ParsedEntry::Text(text)
        };
        map.insert(path, entry);
    }
    Ok(map)
}

fn resolve_use_id(file_path: &str, use_text: &str, path_to_id: &HashMap<&str, u32>) -> Option<u32> {
    let raw = beside(file_path, use_text);
    let via = normalize_path(&raw);
    if let Some(&id) = path_to_id.get(via.as_ref()) {
        return Some(id);
    }
    path_to_id.get(normalize_path(use_text).as_ref()).copied()
}

fn build_file_graphs(
    node_count: usize,
    path_to_id: &HashMap<&str, u32>,
    old_map: &BTreeMap<String, ParsedEntry>,
    new_map: &BTreeMap<String, ParsedEntry>,
) -> (CsrGraph, CsrGraph) {
    let (mut deps, mut revs) = (Vec::new(), Vec::new());
    for snapshot in [old_map, new_map] {
        for (path, entry) in snapshot {
            let ParsedEntry::Arc(file) = entry else {
                continue;
            };
            let Some(&from) = path_to_id.get(path.as_str()) else {
                continue;
            };
            for import in &file.uses {
                if let Some(to) = resolve_use_id(path, &import.text, path_to_id)
                    && to != from
                {
                    deps.push((from, to));
                    revs.push((to, from));
                }
            }
        }
    }
    (
        CsrGraph::from_edges(node_count, deps),
        CsrGraph::from_edges(node_count, revs),
    )
}

enum FileChange {
    Unchanged,
    Changed,
}

fn plain_diff(change: FileChange) -> FileDiff {
    FileDiff {
        report: ImpactReport::default(),
        file_changed: matches!(change, FileChange::Changed),
        consts_changed: false,
        added_names: Vec::new(),
        removed_names: Vec::new(),
        modified_names: Vec::new(),
        details_q: BTreeMap::new(),
    }
}

fn diff_arc_files(path: &str, old_file: &File, new_file: &File) -> FileDiff {
    let (old_parts, new_parts) = (index_parts(old_file), index_parts(new_file));
    let mut names: BTreeSet<&str> = old_parts.keys().copied().collect();
    names.extend(new_parts.keys().copied());

    let (mut added, mut removed, mut modified) = (Vec::new(), Vec::new(), Vec::new());
    let (mut details, mut details_q) = (BTreeMap::new(), BTreeMap::new());
    for name in names {
        match (old_parts.get(name).copied(), new_parts.get(name).copied()) {
            (None, Some(_)) => added.push(name.to_owned()),
            (Some(_), None) => removed.push(name.to_owned()),
            (Some(op), Some(np)) if semantic_hash_part(op) != semantic_hash_part(np) => {
                let info = diff_part(op, np);
                modified.push(name.to_owned());
                details.insert(name.to_owned(), info.clone());
                details_q.insert(qualify(path, name), info);
            }
            _ => {}
        }
    }

    let consts_changed = hash_consts(old_file) != hash_consts(new_file);
    let file_changed =
        !added.is_empty() || !removed.is_empty() || !modified.is_empty() || consts_changed;
    FileDiff {
        report: ImpactReport {
            added_parts: added.clone(),
            removed_parts: removed.clone(),
            modified_parts: modified.clone(),
            affected_transitive: Vec::new(),
            details,
            dependency_graph: BTreeMap::new(),
        },
        file_changed,
        consts_changed,
        added_names: added,
        removed_names: removed,
        modified_names: modified,
        details_q,
    }
}

fn to_vec_map(paths: &[String], csr: &CsrGraph) -> BTreeMap<String, Vec<String>> {
    paths
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let id = u32::try_from(i).ok()?;
            let ns = csr
                .neighbors(id)
                .iter()
                .filter_map(|&v| paths.get(idx(v)).cloned())
                .collect();
            Some((p.clone(), ns))
        })
        .collect()
}
