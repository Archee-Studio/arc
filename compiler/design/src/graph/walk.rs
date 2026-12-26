use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use arc_syntax::{Expr, ExprKind, Field, Join, Member, Pattern, RecordItem};

use super::DepGraph;
use super::csr::{CsrBuilder, build_csr_from_ids};
use crate::library::{Library, beside};

#[derive(Clone, Copy)]
enum PathRole {
    Expr,
    Join,
}

struct GraphBuilders {
    file_builder: CsrBuilder,
    part_builder: CsrBuilder,
    fact_builder: CsrBuilder,
    raw_part_file: Vec<(u32, u32)>,
    raw_part_facts: Vec<(u32, Vec<String>)>,
    buf: String,
}

impl GraphBuilders {
    fn new() -> Self {
        Self {
            file_builder: CsrBuilder::new(),
            part_builder: CsrBuilder::new(),
            fact_builder: CsrBuilder::new(),
            raw_part_file: Vec::new(),
            raw_part_facts: Vec::new(),
            buf: String::new(),
        }
    }

    fn push_part_key(&mut self, file: &str, part: &str) {
        self.buf.clear();
        self.buf.push_str(file);
        self.buf.push_str("::");
        self.buf.push_str(part);
    }

    fn push_fact_key(&mut self, pid: &str, fact: &str) {
        self.buf.clear();
        self.buf.push_str(pid);
        self.buf.push('.');
        self.buf.push_str(fact);
    }

    fn walk_members(&mut self, ctx: &WalkCtx<'_>, members: &[Member], fact: Option<u32>) {
        for member in members {
            match member {
                Member::In(input) => {
                    self.push_fact_key(ctx.pid, &input.name.text);
                    let fid = self.fact_builder.intern(&self.buf);
                    if let Some(expr) = &input.value {
                        self.walk_expr(ctx, expr, Some(fid));
                    }
                }
                Member::Let(f) | Member::Seal(f) | Member::Set(f) => {
                    self.push_fact_key(ctx.pid, &f.name.text);
                    let fid = self.fact_builder.intern(&self.buf);
                    self.walk_expr(ctx, &f.value, Some(fid));
                }
                Member::Join(join) => self.walk_join(ctx, join, fact),
                Member::Check { test, .. } => self.walk_expr(ctx, test, fact),
                Member::When { cond, members, .. } => {
                    self.walk_expr(ctx, cond, fact);
                    self.walk_members(ctx, members, fact);
                }
            }
        }
    }

    fn walk_join(&mut self, ctx: &WalkCtx<'_>, join: &Join, fact: Option<u32>) {
        for path in join
            .chain
            .iter()
            .chain(join.host.iter().map(|(_, p)| p))
            .chain(&join.also)
        {
            self.walk_path(ctx, path, PathRole::Join, fact);
        }
        self.walk_fields(ctx, &join.fields, fact);
        if let Some(when) = &join.when {
            self.walk_expr(ctx, when, fact);
        }
    }

    fn walk_fields(&mut self, ctx: &WalkCtx<'_>, fields: &[Field], fact: Option<u32>) {
        for field in fields {
            self.walk_expr(ctx, &field.value, fact);
        }
    }

    fn walk_expr(&mut self, ctx: &WalkCtx<'_>, expr: &Expr, fact: Option<u32>) {
        match &expr.kind {
            ExprKind::Path(p) | ExprKind::Anchor(p) => self.walk_path(ctx, p, PathRole::Expr, fact),
            ExprKind::Record { of, fields } => {
                if let Some(n) = of {
                    self.link_part(ctx, &n.text);
                }
                self.walk_fields(ctx, fields, fact);
            }
            ExprKind::Spread { of, items } => {
                if let Some(n) = of {
                    self.link_part(ctx, &n.text);
                }
                for item in items {
                    let e = match item {
                        RecordItem::Spread(e) => e,
                        RecordItem::Field(f) => &f.value,
                    };
                    self.walk_expr(ctx, e, fact);
                }
            }
            ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
                items.iter().for_each(|e| self.walk_expr(ctx, e, fact));
            }
            ExprKind::Negate(e)
            | ExprKind::Not(e)
            | ExprKind::Convert { value: e, .. }
            | ExprKind::HolePick { domain: e } => self.walk_expr(ctx, e, fact),
            ExprKind::Binary(_, a, b)
            | ExprKind::In {
                value: a,
                target: b,
            }
            | ExprKind::Coalesce(a, b)
            | ExprKind::With { scope: a, body: b } => {
                self.walk_expr(ctx, a, fact);
                self.walk_expr(ctx, b, fact);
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
                for e in [a, b, c] {
                    self.walk_expr(ctx, e, fact);
                }
            }
            ExprKind::Range { start, end, .. } => {
                start
                    .iter()
                    .chain(end)
                    .for_each(|e| self.walk_expr(ctx, e, fact));
            }
            ExprKind::Comp { body, clauses } => {
                self.walk_expr(ctx, body, fact);
                for c in clauses {
                    self.walk_expr(ctx, &c.iter, fact);
                    c.guards.iter().for_each(|g| self.walk_expr(ctx, g, fact));
                }
            }
            ExprKind::Match { value, arms } => {
                self.walk_expr(ctx, value, fact);
                for arm in arms {
                    for pat in &arm.patterns {
                        match pat {
                            Pattern::Wild => {}
                            Pattern::Value(e) => self.walk_expr(ctx, e, fact),
                            Pattern::Range { start, end, .. } => {
                                start
                                    .iter()
                                    .chain(end)
                                    .for_each(|e| self.walk_expr(ctx, e, fact));
                            }
                        }
                    }
                    self.walk_expr(ctx, &arm.body, fact);
                }
            }
            ExprKind::Where { body, bindings } => {
                self.walk_expr(ctx, body, fact);
                self.walk_fields(ctx, bindings, fact);
            }
            ExprKind::Number { .. }
            | ExprKind::Text(_)
            | ExprKind::Flag(_)
            | ExprKind::None
            | ExprKind::Hole => {}
        }
    }

    fn walk_path(
        &mut self,
        ctx: &WalkCtx<'_>,
        path: &arc_syntax::Path,
        role: PathRole,
        fact: Option<u32>,
    ) {
        let Some(head) = path.names.first().map(|n| n.text.as_str()) else {
            return;
        };
        if let Some(fid) = fact {
            if ctx.local_facts.contains(head) {
                self.push_fact_key(ctx.pid, head);
                let dep = self.fact_builder.intern(&self.buf);
                self.fact_builder.add_edge(fid, dep);
            }
            if path.names.len() > 1
                && let (Some(&target_id), Some(field)) =
                    (ctx.member_parts.get(head), path.names.get(1))
                && let Some(target_pid) = self.part_builder.name_of(target_id)
            {
                self.buf.clear();
                self.buf.push_str(target_pid);
                self.buf.push('.');
                self.buf.push_str(&field.text);
                let dep = self.fact_builder.intern(&self.buf);
                self.fact_builder.add_edge(fid, dep);
            }
        }
        if matches!(role, PathRole::Join) || !ctx.local_facts.contains(head) {
            self.link_part(ctx, head);
        }
    }

    fn link_part(&mut self, ctx: &WalkCtx<'_>, name: &str) {
        let Some((tf, tp)) = ctx.library.find(ctx.file_idx, name) else {
            return;
        };
        let (Some(file), Some(part)) = (ctx.file_names.get(tf), ctx.library.part((tf, tp))) else {
            return;
        };
        self.push_part_key(file, &part.name.text);
        let target_pid = self.part_builder.intern(&self.buf);
        self.part_builder.add_edge(ctx.pid_id, target_pid);
        if file != ctx.file_name {
            let target_fid = self.file_builder.intern(file);
            self.file_builder.add_edge(ctx.file_id, target_fid);
        }
    }
}

struct WalkCtx<'a> {
    library: &'a Library,
    file_idx: usize,
    file_id: u32,
    file_name: &'a str,
    file_names: &'a [String],
    pid_id: u32,
    pid: &'a str,
    local_facts: &'a HashSet<&'a str>,
    member_parts: &'a HashMap<&'a str, u32>,
}

pub(super) fn build_from_library(library: &Library) -> DepGraph {
    let mut files = BTreeSet::new();
    let mut builders = GraphBuilders::new();
    let file_names: Vec<String> = library
        .files
        .iter()
        .map(|loaded| loaded.source.name.clone())
        .collect();
    let mut file_ids = Vec::with_capacity(file_names.len());
    for name in &file_names {
        files.insert(name.clone());
        file_ids.push(builders.file_builder.intern(name));
    }
    for (file_idx, loaded) in library.files.iter().enumerate() {
        let file_name = loaded.source.name.as_str();
        let file_id = file_ids.get(file_idx).copied().unwrap_or(0);
        for import in &loaded.file.uses {
            let target = beside(file_name, &import.text);
            if target != file_name && files.contains(&target) {
                let target_id = builders.file_builder.intern(&target);
                builders.file_builder.add_edge(file_id, target_id);
            }
        }
        for part in &loaded.file.parts {
            builders.push_part_key(file_name, &part.name.text);
            let pid_id = builders.part_builder.intern(&builders.buf);
            builders.raw_part_file.push((pid_id, file_id));
        }
        for part in &loaded.file.parts {
            builders.push_part_key(file_name, &part.name.text);
            let pid_str = builders.buf.clone();
            let pid_id = builders.part_builder.intern(&pid_str);
            let mut local_facts = HashSet::new();
            let mut member_parts = HashMap::new();
            collect_symbols(
                library,
                file_idx,
                &file_names,
                &part.members,
                &mut builders,
                &mut local_facts,
                &mut member_parts,
            );
            let mut sorted_facts: Vec<String> =
                local_facts.iter().copied().map(str::to_owned).collect();
            sorted_facts.sort_unstable();
            for fact in &sorted_facts {
                builders.push_fact_key(&pid_str, fact);
                builders.fact_builder.intern(&builders.buf);
            }
            builders.raw_part_facts.push((pid_id, sorted_facts));
            let ctx = WalkCtx {
                library,
                file_idx,
                file_id,
                file_name,
                file_names: &file_names,
                pid_id,
                pid: &pid_str,
                local_facts: &local_facts,
                member_parts: &member_parts,
            };
            builders.walk_members(&ctx, &part.members, None);
        }
    }
    finalize_graph(files, builders)
}

fn finalize_graph(files: BTreeSet<String>, builders: GraphBuilders) -> DepGraph {
    let (file_graph, file_map) = builders.file_builder.finish_with_map();
    let (part_graph, part_map) = builders.part_builder.finish_with_map();
    let fact_graph = builders.fact_builder.finish();
    let fcount = file_graph.len();
    let pcount = part_graph.len();
    let mut part_file_id = vec![0u32; pcount];
    for (old_pid, old_fid) in builders.raw_part_file {
        let new_pid = usize::try_from(old_pid)
            .ok()
            .and_then(|i| part_map.get(i).copied())
            .unwrap_or(0);
        let new_fid = usize::try_from(old_fid)
            .ok()
            .and_then(|i| file_map.get(i).copied())
            .unwrap_or(0);
        if let Some(slot) = usize::try_from(new_pid)
            .ok()
            .and_then(|i| part_file_id.get_mut(i))
        {
            *slot = new_fid;
        }
    }
    let (file_part_offsets, file_part_ids) = build_csr_from_ids(fcount, &part_file_id);
    let mut part_facts = vec![Vec::new(); pcount];
    for (old_pid, facts) in builders.raw_part_facts {
        let new_pid = usize::try_from(old_pid)
            .ok()
            .and_then(|i| part_map.get(i).copied())
            .unwrap_or(0);
        if let Some(slot) = usize::try_from(new_pid)
            .ok()
            .and_then(|i| part_facts.get_mut(i))
        {
            *slot = facts;
        }
    }
    let mut part_short_index: BTreeMap<String, Option<u32>> = BTreeMap::new();
    for (idx, name) in part_graph.names().iter().enumerate() {
        let Some((_, short)) = name.rsplit_once("::") else {
            continue;
        };
        let Ok(id) = u32::try_from(idx) else {
            continue;
        };
        part_short_index
            .entry(short.to_owned())
            .and_modify(|slot| *slot = None)
            .or_insert(Some(id));
    }
    DepGraph {
        files,
        file_graph,
        part_graph,
        fact_graph,
        part_file_id,
        file_part_offsets,
        file_part_ids,
        part_facts,
        part_short_index,
    }
}

fn collect_symbols<'a>(
    library: &'a Library,
    file_idx: usize,
    file_names: &[String],
    members: &'a [Member],
    builders: &mut GraphBuilders,
    facts: &mut HashSet<&'a str>,
    parts: &mut HashMap<&'a str, u32>,
) {
    for member in members {
        match member {
            Member::In(i) => {
                facts.insert(i.name.text.as_str());
            }
            Member::Let(f) | Member::Seal(f) | Member::Set(f) => {
                facts.insert(f.name.text.as_str());
                let target = match &f.value.kind {
                    ExprKind::Record { of: Some(of), .. }
                    | ExprKind::Spread { of: Some(of), .. } => Some(of.text.as_str()),
                    ExprKind::Path(p) if p.names.len() == 1 => {
                        p.names.first().map(|n| n.text.as_str())
                    }
                    _ => None,
                };
                if let Some(name) = target
                    && let Some((tf, tp)) = library.find(file_idx, name)
                    && let (Some(fname), Some(part)) = (file_names.get(tf), library.part((tf, tp)))
                {
                    builders.push_part_key(fname, &part.name.text);
                    let target_id = builders.part_builder.intern(&builders.buf);
                    parts.insert(f.name.text.as_str(), target_id);
                }
            }
            Member::When { members, .. } => {
                collect_symbols(
                    library, file_idx, file_names, members, builders, facts, parts,
                );
            }
            Member::Join(_) | Member::Check { .. } => {}
        }
    }
}
