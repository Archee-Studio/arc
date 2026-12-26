use std::collections::{BTreeMap, BTreeSet, VecDeque};

use arc_syntax::{Expr, ExprKind, File, Join, Member, Part, Path, Pattern, RecordItem};
use serde::{Deserialize, Serialize};

use super::SealError;
use super::hash::{canonical_member_hash, parse_file, semantic_hash_part};
use super::merge::render_member;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartImpact {
    pub part: String,
    pub changed_inputs: Vec<String>,
    pub changed_fields: Vec<String>,
    pub added_fields: Vec<String>,
    pub removed_fields: Vec<String>,
    pub joins_changed: bool,
    pub checks_added: Vec<String>,
    pub checks_removed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactReport {
    pub added_parts: Vec<String>,
    pub removed_parts: Vec<String>,
    pub modified_parts: Vec<String>,
    pub affected_transitive: Vec<String>,
    pub details: BTreeMap<String, PartImpact>,
    pub dependency_graph: BTreeMap<String, Vec<String>>,
}

impl ImpactReport {
    #[must_use]
    pub const fn has_impact(&self) -> bool {
        !self.added_parts.is_empty()
            || !self.removed_parts.is_empty()
            || !self.modified_parts.is_empty()
    }
}

pub fn semantic_impact(old: &str, new: &str) -> Result<ImpactReport, SealError> {
    let old_file = parse_file(old)?;
    let new_file = parse_file(new)?;

    let old_parts = index_parts(&old_file);
    let new_parts = index_parts(&new_file);

    let mut known_names: BTreeSet<&str> = BTreeSet::new();
    known_names.extend(old_parts.keys().copied());
    known_names.extend(new_parts.keys().copied());

    let mut dep_sets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for &name in &known_names {
        dep_sets.insert(name.to_owned(), BTreeSet::new());
    }
    collect_file_deps(&old_file, &known_names, &mut dep_sets);
    collect_file_deps(&new_file, &known_names, &mut dep_sets);

    let mut reverse_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut dependency_graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (part, deps) in dep_sets {
        for dep in &deps {
            reverse_deps
                .entry(dep.clone())
                .or_default()
                .insert(part.clone());
        }
        dependency_graph.insert(part, deps.into_iter().collect());
    }

    let mut added_parts = Vec::new();
    let mut removed_parts = Vec::new();
    let mut modified_parts = Vec::new();
    let mut details = BTreeMap::new();

    for &name in &known_names {
        match (old_parts.get(name).copied(), new_parts.get(name).copied()) {
            (None, Some(_)) => added_parts.push(name.to_owned()),
            (Some(_), None) => removed_parts.push(name.to_owned()),
            (Some(op), Some(np)) => {
                if semantic_hash_part(op) != semantic_hash_part(np) {
                    modified_parts.push(name.to_owned());
                    details.insert(name.to_owned(), diff_part(op, np));
                }
            }
            (None, None) => {}
        }
    }

    let mut direct: BTreeSet<String> = BTreeSet::new();
    direct.extend(added_parts.iter().cloned());
    direct.extend(removed_parts.iter().cloned());
    direct.extend(modified_parts.iter().cloned());

    let affected_transitive = compute_transitive(&direct, &reverse_deps);

    Ok(ImpactReport {
        added_parts,
        removed_parts,
        modified_parts,
        affected_transitive,
        details,
        dependency_graph,
    })
}

pub(crate) fn index_parts(file: &File) -> BTreeMap<&str, &Part> {
    let mut map = BTreeMap::new();
    for part in &file.parts {
        map.insert(part.name.text.as_str(), part);
    }
    map
}

pub(crate) fn compute_transitive(
    direct: &BTreeSet<String>,
    reverse_deps: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let mut queue: VecDeque<String> = direct.iter().cloned().collect();
    let mut visited: BTreeSet<String> = direct.clone();
    let mut transitive: BTreeSet<String> = BTreeSet::new();
    while let Some(current) = queue.pop_front() {
        let Some(dependents) = reverse_deps.get(&current) else {
            continue;
        };
        for dep in dependents {
            if visited.insert(dep.clone()) {
                transitive.insert(dep.clone());
                queue.push_back(dep.clone());
            }
        }
    }
    transitive.into_iter().collect()
}

pub(crate) fn diff_part(old: &Part, new: &Part) -> PartImpact {
    let mut old_named: BTreeMap<&str, &Member> = BTreeMap::new();
    let mut new_named: BTreeMap<&str, &Member> = BTreeMap::new();
    for member in &old.members {
        if let Some(name) = member.name() {
            old_named.insert(name.text.as_str(), member);
        }
    }
    for member in &new.members {
        if let Some(name) = member.name() {
            new_named.insert(name.text.as_str(), member);
        }
    }

    let mut changed_inputs = Vec::new();
    let mut changed_fields = Vec::new();
    let mut added_fields = Vec::new();
    let mut removed_fields = Vec::new();

    let mut all_keys: BTreeSet<&str> = BTreeSet::new();
    all_keys.extend(old_named.keys().copied());
    all_keys.extend(new_named.keys().copied());

    for key in all_keys {
        match (old_named.get(key).copied(), new_named.get(key).copied()) {
            (None, Some(_)) => added_fields.push(key.to_owned()),
            (Some(_), None) => removed_fields.push(key.to_owned()),
            (Some(om), Some(nm)) => {
                if canonical_member_hash(om) != canonical_member_hash(nm) {
                    if matches!(om, Member::In(_)) || matches!(nm, Member::In(_)) {
                        changed_inputs.push(key.to_owned());
                    } else {
                        changed_fields.push(key.to_owned());
                    }
                }
            }
            (None, None) => {}
        }
    }

    let old_joins = join_hashes(old);
    let new_joins = join_hashes(new);
    let joins_changed = old_joins != new_joins;

    let old_checks = check_map(old);
    let new_checks = check_map(new);
    let mut checks_added: Vec<String> = new_checks
        .iter()
        .filter(|(h, _)| !old_checks.contains_key(*h))
        .map(|(_, text)| text.clone())
        .collect();
    let mut checks_removed: Vec<String> = old_checks
        .iter()
        .filter(|(h, _)| !new_checks.contains_key(*h))
        .map(|(_, text)| text.clone())
        .collect();
    checks_added.sort();
    checks_removed.sort();

    PartImpact {
        part: new.name.text.clone(),
        changed_inputs,
        changed_fields,
        added_fields,
        removed_fields,
        joins_changed,
        checks_added,
        checks_removed,
    }
}

fn join_hashes(part: &Part) -> Vec<String> {
    let mut hashes: Vec<String> = part
        .members
        .iter()
        .filter(|m| matches!(m, Member::Join(_)))
        .map(canonical_member_hash)
        .collect();
    hashes.sort();
    hashes
}

fn check_map(part: &Part) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for member in &part.members {
        if matches!(member, Member::Check { .. }) {
            map.insert(canonical_member_hash(member), render_member(member));
        }
    }
    map
}

fn collect_file_deps(
    file: &File,
    known: &BTreeSet<&str>,
    deps: &mut BTreeMap<String, BTreeSet<String>>,
) {
    for part in &file.parts {
        let self_name = part.name.text.as_str();
        let entry = deps.entry(self_name.to_owned()).or_default();
        for member in &part.members {
            collect_member_deps(member, self_name, known, entry);
        }
    }
}

fn record_ref(name: &str, self_name: &str, known: &BTreeSet<&str>, out: &mut BTreeSet<String>) {
    if name != self_name && known.contains(name) {
        out.insert(name.to_owned());
    }
}

fn collect_path_deps(
    path: &Path,
    self_name: &str,
    known: &BTreeSet<&str>,
    out: &mut BTreeSet<String>,
) {
    if let Some(first) = path.names.first() {
        record_ref(&first.text, self_name, known, out);
    }
}

pub(crate) fn collect_member_deps(
    member: &Member,
    self_name: &str,
    known: &BTreeSet<&str>,
    out: &mut BTreeSet<String>,
) {
    match member {
        Member::In(input) => {
            if let Some(kind) = &input.kind {
                record_ref(&kind.text, self_name, known, out);
            }
            if let Some(val) = &input.value {
                collect_expr_deps(val, self_name, known, out);
            }
        }
        Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
            collect_expr_deps(&field.value, self_name, known, out);
        }
        Member::Join(join) => collect_join_deps(join, self_name, known, out),
        Member::Check { test, .. } => collect_expr_deps(test, self_name, known, out),
        Member::When { cond, members, .. } => {
            collect_expr_deps(cond, self_name, known, out);
            for inner in members {
                collect_member_deps(inner, self_name, known, out);
            }
        }
    }
}

fn collect_join_deps(
    join: &Join,
    self_name: &str,
    known: &BTreeSet<&str>,
    out: &mut BTreeSet<String>,
) {
    for path in &join.chain {
        collect_path_deps(path, self_name, known, out);
    }
    if let Some((_, path)) = &join.host {
        collect_path_deps(path, self_name, known, out);
    }
    for path in &join.also {
        collect_path_deps(path, self_name, known, out);
    }
    for field in &join.fields {
        collect_expr_deps(&field.value, self_name, known, out);
    }
}

fn collect_expr_deps(
    expr: &Expr,
    self_name: &str,
    known: &BTreeSet<&str>,
    out: &mut BTreeSet<String>,
) {
    match &expr.kind {
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Hole => {}
        ExprKind::Path(path) => collect_path_deps(path, self_name, known, out),
        ExprKind::List(items) => {
            for item in items {
                collect_expr_deps(item, self_name, known, out);
            }
        }
        ExprKind::Record { of, fields } => {
            if let Some(name) = of {
                record_ref(&name.text, self_name, known, out);
            }
            for field in fields {
                collect_expr_deps(&field.value, self_name, known, out);
            }
        }
        ExprKind::Spread { of, items } => {
            if let Some(name) = of {
                record_ref(&name.text, self_name, known, out);
            }
            for item in items {
                match item {
                    RecordItem::Spread(e) => collect_expr_deps(e, self_name, known, out),
                    RecordItem::Field(f) => collect_expr_deps(&f.value, self_name, known, out),
                }
            }
        }
        ExprKind::Call { name, args } => {
            record_ref(&name.text, self_name, known, out);
            for arg in args {
                collect_expr_deps(arg, self_name, known, out);
            }
        }
        ExprKind::Negate(e)
        | ExprKind::Not(e)
        | ExprKind::Convert { value: e, .. }
        | ExprKind::HolePick { domain: e } => collect_expr_deps(e, self_name, known, out),
        ExprKind::Binary(_, l, r)
        | ExprKind::In {
            value: l,
            target: r,
        }
        | ExprKind::Coalesce(l, r)
        | ExprKind::With { scope: l, body: r } => {
            collect_expr_deps(l, self_name, known, out);
            collect_expr_deps(r, self_name, known, out);
        }
        ExprKind::Anchor(path) => collect_path_deps(path, self_name, known, out),
        ExprKind::Where { body, bindings } => {
            collect_expr_deps(body, self_name, known, out);
            for field in bindings {
                collect_expr_deps(&field.value, self_name, known, out);
            }
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            ..
        } => {
            collect_expr_deps(nominal, self_name, known, out);
            collect_expr_deps(upper, self_name, known, out);
            collect_expr_deps(lower, self_name, known, out);
        }
        ExprKind::Comp { body, clauses } => {
            collect_expr_deps(body, self_name, known, out);
            for clause in clauses {
                collect_expr_deps(&clause.iter, self_name, known, out);
                for guard in &clause.guards {
                    collect_expr_deps(guard, self_name, known, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_expr_deps(s, self_name, known, out);
            }
            if let Some(e) = end {
                collect_expr_deps(e, self_name, known, out);
            }
        }
        ExprKind::Match { value, arms } => {
            collect_expr_deps(value, self_name, known, out);
            for arm in arms {
                for pat in &arm.patterns {
                    collect_pattern_deps(pat, self_name, known, out);
                }
                collect_expr_deps(&arm.body, self_name, known, out);
            }
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            collect_expr_deps(left, self_name, known, out);
            collect_expr_deps(right, self_name, known, out);
            collect_expr_deps(tol, self_name, known, out);
        }
    }
}

fn collect_pattern_deps(
    pat: &Pattern,
    self_name: &str,
    known: &BTreeSet<&str>,
    out: &mut BTreeSet<String>,
) {
    match pat {
        Pattern::Wild => {}
        Pattern::Value(e) => collect_expr_deps(e, self_name, known, out),
        Pattern::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_expr_deps(s, self_name, known, out);
            }
            if let Some(e) = end {
                collect_expr_deps(e, self_name, known, out);
            }
        }
    }
}
