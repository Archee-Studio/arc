use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use arc_syntax::{Expr, ExprKind, File, Member, Part, Path, Pattern, RecordItem};

use super::{CsrGraph, ParsedEntry, idx, qualify, resolve_use_id};

pub(super) struct PartIndex<'a> {
    names: Vec<(u32, &'a str)>,
    by_file: Vec<HashMap<&'a str, u32>>,
}

impl<'a> PartIndex<'a> {
    pub(super) fn build(
        paths: &[String],
        old_map: &'a BTreeMap<String, ParsedEntry>,
        new_map: &'a BTreeMap<String, ParsedEntry>,
    ) -> Self {
        let mut names = Vec::new();
        let mut by_file = vec![HashMap::new(); paths.len()];
        for (idx, path) in paths.iter().enumerate() {
            let (Ok(fid), Some(fm)) = (u32::try_from(idx), by_file.get_mut(idx)) else {
                continue;
            };
            for snap in [old_map, new_map] {
                if let Some(ParsedEntry::Arc(file)) = snap.get(path) {
                    for part in &file.parts {
                        let pn = part.name.text.as_str();
                        if !fm.contains_key(pn)
                            && let Ok(pid) = u32::try_from(names.len())
                        {
                            names.push((fid, pn));
                            fm.insert(pn, pid);
                        }
                    }
                }
            }
        }
        Self { names, by_file }
    }

    pub(super) fn len(&self) -> usize {
        self.names.len()
    }

    pub(super) fn get(&self, fid: u32, name: &str) -> Option<u32> {
        self.by_file.get(idx(fid))?.get(name).copied()
    }

    pub(super) fn entry(&self, pid: usize) -> Option<(u32, &'a str)> {
        self.names.get(pid).copied()
    }
}

pub(super) fn build_cross_file_part_reverse_deps(
    file_count: usize,
    path_to_id: &HashMap<&str, u32>,
    pidx: &PartIndex<'_>,
    old_map: &BTreeMap<String, ParsedEntry>,
    new_map: &BTreeMap<String, ParsedEntry>,
) -> CsrGraph {
    let mut rev = Vec::new();
    let mut snap_parts = vec![Vec::new(); file_count];
    let mut present = vec![0u8; pidx.len()];
    let (mut origins, mut aliases) = (HashMap::new(), HashMap::new());
    let (mut known, mut refs) = (HashSet::new(), Vec::new());

    for snap in [old_map, new_map] {
        snap_parts.iter_mut().for_each(Vec::clear);
        present.fill(0);
        for (path, entry) in snap {
            if let ParsedEntry::Arc(file) = entry
                && let Some(&fid) = path_to_id.get(path.as_str())
                && let Some(list) = snap_parts.get_mut(idx(fid))
            {
                for part in &file.parts {
                    if let Some(pid) = pidx.get(fid, &part.name.text) {
                        list.push(pid);
                        if let Some(f) = present.get_mut(idx(pid)) {
                            *f = 1;
                        }
                    }
                }
            }
        }
        let scope_ctx = ScopeCtx {
            path_to_id,
            pidx,
            snap_parts: &snap_parts,
            present: &present,
        };
        for (path, entry) in snap {
            let (ParsedEntry::Arc(file), Some(&fid)) = (entry, path_to_id.get(path.as_str()))
            else {
                continue;
            };
            collect_scope(fid, path, file, &scope_ctx, &mut origins, &mut aliases);
            known.clear();
            known.extend(origins.keys().copied());
            known.extend(aliases.keys().copied());
            for part in &file.parts {
                let Some(sid) = pidx.get(fid, &part.name.text) else {
                    continue;
                };
                refs.clear();
                for m in &part.members {
                    member_refs(m, &part.name.text, &known, &mut refs);
                }
                for &sym in &refs {
                    if let Some(list) = origins.get(sym) {
                        rev.extend(list.iter().filter(|&&o| o != sid).map(|&o| (o, sid)));
                    }
                    if let Some(&tfid) = aliases.get(sym)
                        && let Some(tps) = snap_parts.get(idx(tfid))
                    {
                        rev.extend(tps.iter().filter(|&&o| o != sid).map(|&o| (o, sid)));
                    }
                }
            }
        }
    }
    CsrGraph::from_edges(pidx.len(), rev)
}

struct ScopeCtx<'c, 'a, 'k> {
    path_to_id: &'c HashMap<&'k str, u32>,
    pidx: &'c PartIndex<'a>,
    snap_parts: &'c [Vec<u32>],
    present: &'c [u8],
}

fn collect_scope<'a>(
    fid: u32,
    path: &str,
    file: &'a File,
    ctx: &ScopeCtx<'_, 'a, '_>,
    origins: &mut HashMap<&'a str, Vec<u32>>,
    aliases: &mut HashMap<&'a str, u32>,
) {
    origins.clear();
    aliases.clear();
    if let Some(local) = ctx.snap_parts.get(idx(fid)) {
        for &pid in local {
            if let Some((_, name)) = ctx.pidx.entry(idx(pid)) {
                origins.entry(name).or_default().push(pid);
            }
        }
    }
    for imp in &file.uses {
        let Some(tfid) = resolve_use_id(path, &imp.text, ctx.path_to_id) else {
            continue;
        };
        if let Some(alias) = &imp.alias {
            aliases.insert(alias.text.as_str(), tfid);
        }
        match &imp.items {
            Some(items) => {
                for item in items {
                    if let Some(pid) = ctx.pidx.get(tfid, &item.text)
                        && ctx.present.get(idx(pid)).copied() == Some(1)
                    {
                        origins.entry(item.text.as_str()).or_default().push(pid);
                    }
                }
            }
            None => {
                if let Some(tps) = ctx.snap_parts.get(idx(tfid)) {
                    for &pid in tps {
                        if let Some((_, name)) = ctx.pidx.entry(idx(pid)) {
                            origins.entry(name).or_default().push(pid);
                        }
                    }
                }
            }
        }
    }
}

fn push_ref<'a>(name: &'a str, self_n: &str, known: &HashSet<&str>, out: &mut Vec<&'a str>) {
    if name != self_n && known.contains(name) {
        out.push(name);
    }
}

fn path_ref<'a>(p: &'a Path, self_n: &str, known: &HashSet<&str>, out: &mut Vec<&'a str>) {
    if let Some(first) = p.names.first() {
        push_ref(&first.text, self_n, known, out);
    }
}

fn member_refs<'a>(m: &'a Member, sn: &str, k: &HashSet<&str>, out: &mut Vec<&'a str>) {
    match m {
        Member::In(i) => {
            if let Some(kind) = &i.kind {
                push_ref(&kind.text, sn, k, out);
            }
            if let Some(v) = &i.value {
                expr_refs(v, sn, k, out);
            }
        }
        Member::Let(f) | Member::Seal(f) | Member::Set(f) => expr_refs(&f.value, sn, k, out),
        Member::Check { test, .. } => expr_refs(test, sn, k, out),
        Member::When { cond, members, .. } => {
            expr_refs(cond, sn, k, out);
            for inner in members {
                member_refs(inner, sn, k, out);
            }
        }
        Member::Join(j) => {
            for p in j.chain.iter().chain(&j.also) {
                path_ref(p, sn, k, out);
            }
            if let Some((_, p)) = &j.host {
                path_ref(p, sn, k, out);
            }
            for f in &j.fields {
                expr_refs(&f.value, sn, k, out);
            }
        }
    }
}

fn expr_refs<'a>(e: &'a Expr, sn: &str, k: &HashSet<&str>, out: &mut Vec<&'a str>) {
    match &e.kind {
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Hole => {}
        ExprKind::Path(p) | ExprKind::Anchor(p) => path_ref(p, sn, k, out),
        ExprKind::List(items) => items.iter().for_each(|x| expr_refs(x, sn, k, out)),
        ExprKind::Record { of, fields } => {
            if let Some(n) = of {
                push_ref(&n.text, sn, k, out);
            }
            fields.iter().for_each(|f| expr_refs(&f.value, sn, k, out));
        }
        ExprKind::Spread { of, items } => {
            if let Some(n) = of {
                push_ref(&n.text, sn, k, out);
            }
            for item in items {
                match item {
                    RecordItem::Spread(x) => expr_refs(x, sn, k, out),
                    RecordItem::Field(f) => expr_refs(&f.value, sn, k, out),
                }
            }
        }
        ExprKind::Call { name, args } => {
            push_ref(&name.text, sn, k, out);
            args.iter().for_each(|a| expr_refs(a, sn, k, out));
        }
        ExprKind::Negate(x)
        | ExprKind::Not(x)
        | ExprKind::Convert { value: x, .. }
        | ExprKind::HolePick { domain: x } => expr_refs(x, sn, k, out),
        ExprKind::Binary(_, l, r)
        | ExprKind::In {
            value: l,
            target: r,
        }
        | ExprKind::Coalesce(l, r)
        | ExprKind::With { scope: l, body: r } => {
            expr_refs(l, sn, k, out);
            expr_refs(r, sn, k, out);
        }
        ExprKind::Where { body, bindings } => {
            expr_refs(body, sn, k, out);
            bindings
                .iter()
                .for_each(|f| expr_refs(&f.value, sn, k, out));
        }
        ExprKind::Tolerance {
            nominal: a,
            upper: b,
            lower: c,
            ..
        }
        | ExprKind::Approx {
            left: a,
            right: b,
            tol: c,
            ..
        } => {
            expr_refs(a, sn, k, out);
            expr_refs(b, sn, k, out);
            expr_refs(c, sn, k, out);
        }
        ExprKind::Comp { body, clauses } => {
            expr_refs(body, sn, k, out);
            for cl in clauses {
                expr_refs(&cl.iter, sn, k, out);
                cl.guards.iter().for_each(|g| expr_refs(g, sn, k, out));
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                expr_refs(s, sn, k, out);
            }
            if let Some(x) = end {
                expr_refs(x, sn, k, out);
            }
        }
        ExprKind::Match { value, arms } => {
            expr_refs(value, sn, k, out);
            for arm in arms {
                for pat in &arm.patterns {
                    match pat {
                        Pattern::Wild => {}
                        Pattern::Value(x) => expr_refs(x, sn, k, out),
                        Pattern::Range { start, end, .. } => {
                            if let Some(s) = start {
                                expr_refs(s, sn, k, out);
                            }
                            if let Some(x) = end {
                                expr_refs(x, sn, k, out);
                            }
                        }
                    }
                }
                expr_refs(&arm.body, sn, k, out);
            }
        }
    }
}

fn part_instances(part: &Part) -> HashMap<&str, &str> {
    let mut map = HashMap::new();
    for m in &part.members {
        if let Member::Set(f) = m
            && let ExprKind::Record { of: Some(n), .. } | ExprKind::Spread { of: Some(n), .. } =
                &f.value.kind
        {
            map.insert(f.name.text.as_str(), n.text.as_str());
        }
    }
    map
}

fn cad_sheet_targets(expr: &Expr) -> Vec<&str> {
    let mut out = Vec::new();
    let ExprKind::Record { fields, .. } = &expr.kind else {
        return out;
    };
    for f in fields {
        if f.name.text != "sheets" {
            continue;
        }
        if let ExprKind::List(items) = &f.value.kind {
            for item in items {
                if let ExprKind::Record { fields: sf, .. } = &item.kind {
                    for s in sf {
                        if s.name.text == "of"
                            && let ExprKind::Text(t) = &s.value.kind
                        {
                            out.push(t.as_str());
                        }
                    }
                }
            }
        }
    }
    out
}

fn impacted_part_names<'a>(pidx: &PartIndex<'a>, pvis: &[u8]) -> HashSet<&'a str> {
    pvis.iter()
        .enumerate()
        .filter(|(_, st)| **st != 0)
        .filter_map(|(pid, _)| pidx.entry(pid).map(|(_, name)| name))
        .collect()
}

pub(super) struct ImpactCtx<'a, 'b> {
    pub(super) paths: &'a [String],
    pub(super) old_map: &'a BTreeMap<String, ParsedEntry>,
    pub(super) new_map: &'a BTreeMap<String, ParsedEntry>,
    pub(super) pidx: &'a PartIndex<'b>,
    pub(super) pvis: &'a [u8],
    pub(super) impacted_fids: &'a [u32],
}

pub(super) fn collect_affected_sheets(ctx: &ImpactCtx<'_, '_>) -> Vec<String> {
    let names = impacted_part_names(ctx.pidx, ctx.pvis);
    let mut sheets = BTreeSet::new();
    for &fid in ctx.impacted_fids {
        let Some(path) = ctx.paths.get(idx(fid)) else {
            continue;
        };
        for snap in [ctx.old_map, ctx.new_map] {
            let Some(ParsedEntry::Arc(file)) = snap.get(path) else {
                continue;
            };
            for part in &file.parts {
                let owner_hit = ctx
                    .pidx
                    .get(fid, &part.name.text)
                    .is_some_and(|pid| ctx.pvis.get(idx(pid)).copied().unwrap_or(0) != 0);
                let mut inst: Option<HashMap<&str, &str>> = None;
                for m in &part.members {
                    if let Member::Set(f) = m
                        && f.name.text == "cad"
                    {
                        for tgt in cad_sheet_targets(&f.value) {
                            let self_sheet =
                                tgt.is_empty() || tgt == "self" || tgt == part.name.text;
                            let hit = (owner_hit && self_sheet) || sheet_matches(tgt, &names) || {
                                let map = inst.get_or_insert_with(|| part_instances(part));
                                let first = tgt.split('.').next().unwrap_or(tgt);
                                map.get(first).is_some_and(|p| names.contains(p))
                            };
                            if hit {
                                sheets.insert(format!("{path}::sheet:{tgt}"));
                            }
                        }
                    }
                }
            }
        }
    }
    sheets.into_iter().collect()
}

fn sheet_matches(tgt: &str, names: &HashSet<&str>) -> bool {
    names.contains(tgt)
        || names.iter().any(|&n| {
            tgt.strip_prefix(n).is_some_and(|r| r.starts_with('.'))
                || tgt.strip_suffix(n).is_some_and(|r| r.ends_with('.'))
        })
}

pub(super) fn collect_affected_checks(
    ctx: &ImpactCtx<'_, '_>,
    arql_fids: &[u32],
    changed_rule_files: &[String],
) -> Vec<String> {
    let mut checks: BTreeSet<String> = changed_rule_files.iter().cloned().collect();
    for &fid in ctx.impacted_fids {
        let Some(path) = ctx.paths.get(idx(fid)) else {
            continue;
        };
        for snap in [ctx.old_map, ctx.new_map] {
            let Some(ParsedEntry::Arc(file)) = snap.get(path) else {
                continue;
            };
            for part in &file.parts {
                let hit = ctx
                    .pidx
                    .get(fid, &part.name.text)
                    .is_some_and(|pid| ctx.pvis.get(idx(pid)).copied().unwrap_or(0) != 0);
                if !hit {
                    continue;
                }
                let q = qualify(path, &part.name.text);
                for (i, m) in part.members.iter().enumerate() {
                    if let Member::Check { label, .. } = m {
                        let name = label
                            .as_ref()
                            .map_or_else(|| format!("check#{i}"), |l| l.text.clone());
                        checks.insert(format!("{q}:{name}"));
                    }
                }
            }
        }
    }
    if !arql_fids.is_empty() {
        let names: Vec<&str> = impacted_part_names(ctx.pidx, ctx.pvis)
            .into_iter()
            .collect();
        for &fid in arql_fids {
            let Some(path) = ctx.paths.get(idx(fid)) else {
                continue;
            };
            for snap in [ctx.old_map, ctx.new_map] {
                if let Some(ParsedEntry::Text(text)) = snap.get(path)
                    && names.iter().any(|&n| contains_ident(text, n))
                {
                    checks.insert(path.clone());
                    break;
                }
            }
        }
    }
    checks.into_iter().collect()
}

fn contains_ident(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut off = 0;
    while let Some(pos) = hay.get(off..).and_then(|s| s.find(needle)) {
        let (start, end) = (off + pos, off + pos + needle.len());
        let l = hay
            .get(..start)
            .and_then(|s| s.chars().next_back())
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let r = hay
            .get(end..)
            .and_then(|s| s.chars().next())
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        if l && r {
            return true;
        }
        off = end;
    }
    false
}
