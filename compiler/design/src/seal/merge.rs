mod render;

use std::collections::{BTreeMap, BTreeSet};

use arc_syntax::{ArcVersion, File, Join, Member, Part, Place};
use serde::{Deserialize, Serialize};

use super::SealError;
use super::hash::{canonical_member_hash, parse_file, semantic_hash_part_body};
use render::{render_file, render_part_members};

pub(crate) use render::{render_expr, render_member};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeConflict {
    pub part: String,
    pub field: String,
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeOutcome {
    pub merged: String,
    pub conflicts: Vec<MergeConflict>,
    pub renames: BTreeMap<String, String>,
}

impl MergeOutcome {
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.conflicts.is_empty()
    }
}

pub fn semantic_merge(base: &str, ours: &str, theirs: &str) -> Result<MergeOutcome, SealError> {
    let base_file = parse_file(base)?;
    let ours_file = parse_file(ours)?;
    let theirs_file = parse_file(theirs)?;

    let version = pick_version(&base_file, &ours_file, &theirs_file);
    let uses = merge_uses(&base_file, &ours_file, &theirs_file);

    let base_map = index_parts(&base_file);
    let ours_map = index_parts(&ours_file);
    let theirs_map = index_parts(&theirs_file);

    let (ours_renames, ours_consumed) = detect_renames(&base_map, &ours_map);
    let (theirs_renames, theirs_consumed) = detect_renames(&base_map, &theirs_map);

    let mut conflicts = Vec::new();
    let mut renames = BTreeMap::new();
    let mut rendered_parts: Vec<(String, Vec<String>)> = Vec::new();

    for (&base_name, &bp) in &base_map {
        let o_rename = ours_renames.get(base_name).copied();
        let t_rename = theirs_renames.get(base_name).copied();
        let o_part = o_rename
            .and_then(|n| ours_map.get(n).copied())
            .or_else(|| ours_map.get(base_name).copied());
        let t_part = t_rename
            .and_then(|n| theirs_map.get(n).copied())
            .or_else(|| theirs_map.get(base_name).copied());
        let base_body = semantic_hash_part_body(bp);

        let target_name = resolve_target_name(
            base_name,
            o_rename,
            t_rename,
            o_part,
            t_part,
            &mut conflicts,
            &mut renames,
        );

        match (o_part, t_part) {
            (None, None) => {}
            (None, Some(tp)) => {
                if semantic_hash_part_body(tp) != base_body {
                    conflicts.push(MergeConflict {
                        part: target_name.clone(),
                        field: "<part>".to_owned(),
                        base: Some(base_name.to_owned()),
                        ours: None,
                        theirs: Some(tp.name.text.clone()),
                    });
                    rendered_parts.push((target_name, render_part_members(tp)));
                }
            }
            (Some(op), None) => {
                if semantic_hash_part_body(op) != base_body {
                    conflicts.push(MergeConflict {
                        part: target_name.clone(),
                        field: "<part>".to_owned(),
                        base: Some(base_name.to_owned()),
                        ours: Some(op.name.text.clone()),
                        theirs: None,
                    });
                    rendered_parts.push((target_name, render_part_members(op)));
                }
            }
            (Some(op), Some(tp)) => {
                let members = merge_members(&target_name, Some(bp), op, tp, &mut conflicts);
                rendered_parts.push((target_name, members));
            }
        }
    }

    merge_added_parts(
        &base_map,
        &ours_map,
        &theirs_map,
        &ours_consumed,
        &theirs_consumed,
        &mut conflicts,
        &mut rendered_parts,
    );

    rendered_parts.sort_by(|a, b| a.0.cmp(&b.0));
    let merged = render_file(version, &uses, &rendered_parts);
    Ok(MergeOutcome {
        merged,
        conflicts,
        renames,
    })
}

fn merge_added_parts(
    base_map: &BTreeMap<&str, &Part>,
    ours_map: &BTreeMap<&str, &Part>,
    theirs_map: &BTreeMap<&str, &Part>,
    ours_consumed: &BTreeSet<&str>,
    theirs_consumed: &BTreeSet<&str>,
    conflicts: &mut Vec<MergeConflict>,
    rendered_parts: &mut Vec<(String, Vec<String>)>,
) {
    let added_ours: BTreeMap<&str, &Part> = ours_map
        .iter()
        .filter(|(k, _)| !base_map.contains_key(*k) && !ours_consumed.contains(*k))
        .map(|(&k, &v)| (k, v))
        .collect();
    let added_theirs: BTreeMap<&str, &Part> = theirs_map
        .iter()
        .filter(|(k, _)| !base_map.contains_key(*k) && !theirs_consumed.contains(*k))
        .map(|(&k, &v)| (k, v))
        .collect();

    let mut added_names: BTreeSet<&str> = BTreeSet::new();
    added_names.extend(added_ours.keys().copied());
    added_names.extend(added_theirs.keys().copied());

    for name in added_names {
        match (
            added_ours.get(name).copied(),
            added_theirs.get(name).copied(),
        ) {
            (Some(op), None) => rendered_parts.push((name.to_owned(), render_part_members(op))),
            (None, Some(tp)) => rendered_parts.push((name.to_owned(), render_part_members(tp))),
            (Some(op), Some(tp)) => {
                if semantic_hash_part_body(op) == semantic_hash_part_body(tp) {
                    rendered_parts.push((name.to_owned(), render_part_members(op)));
                } else {
                    let members = merge_members(name, None, op, tp, conflicts);
                    rendered_parts.push((name.to_owned(), members));
                }
            }
            (None, None) => {}
        }
    }
}

fn index_parts(file: &File) -> BTreeMap<&str, &Part> {
    let mut map = BTreeMap::new();
    for part in &file.parts {
        map.insert(part.name.text.as_str(), part);
    }
    map
}

fn detect_renames<'a>(
    base: &BTreeMap<&'a str, &'a Part>,
    side: &BTreeMap<&'a str, &'a Part>,
) -> (BTreeMap<&'a str, &'a str>, BTreeSet<&'a str>) {
    let mut removed_by_body: BTreeMap<String, Vec<&'a str>> = BTreeMap::new();
    for (&name, &part) in base {
        if !side.contains_key(name) {
            removed_by_body
                .entry(semantic_hash_part_body(part))
                .or_default()
                .push(name);
        }
    }
    let mut added_by_body: BTreeMap<String, Vec<&'a str>> = BTreeMap::new();
    for (&name, &part) in side {
        if !base.contains_key(name) {
            added_by_body
                .entry(semantic_hash_part_body(part))
                .or_default()
                .push(name);
        }
    }
    let mut renames = BTreeMap::new();
    let mut consumed = BTreeSet::new();
    for (body, old_names) in removed_by_body {
        if let [old_name] = old_names.as_slice()
            && let Some(new_names) = added_by_body.get(&body)
            && let [new_name] = new_names.as_slice()
        {
            renames.insert(*old_name, *new_name);
            consumed.insert(*new_name);
        }
    }
    (renames, consumed)
}

fn resolve_target_name(
    base_name: &str,
    o_rename: Option<&str>,
    t_rename: Option<&str>,
    o_part: Option<&Part>,
    t_part: Option<&Part>,
    conflicts: &mut Vec<MergeConflict>,
    renames: &mut BTreeMap<String, String>,
) -> String {
    match (o_rename, t_rename) {
        (Some(on), Some(tn)) if on == tn => {
            renames.insert(base_name.to_owned(), on.to_owned());
            on.to_owned()
        }
        (Some(on), Some(tn)) => {
            conflicts.push(MergeConflict {
                part: base_name.to_owned(),
                field: "<part_name>".to_owned(),
                base: Some(base_name.to_owned()),
                ours: Some(on.to_owned()),
                theirs: Some(tn.to_owned()),
            });
            renames.insert(base_name.to_owned(), on.to_owned());
            on.to_owned()
        }
        (Some(on), None) => {
            if t_part.is_some() {
                renames.insert(base_name.to_owned(), on.to_owned());
            }
            on.to_owned()
        }
        (None, Some(tn)) => {
            if o_part.is_some() {
                renames.insert(base_name.to_owned(), tn.to_owned());
            }
            tn.to_owned()
        }
        (None, None) => base_name.to_owned(),
    }
}

fn pick_version(base: &File, ours: &File, theirs: &File) -> Option<ArcVersion> {
    if ours.version == theirs.version {
        return ours.version;
    }
    if ours.version == base.version {
        return theirs.version;
    }
    ours.version.or(theirs.version)
}

fn merge_uses(base: &File, ours: &File, theirs: &File) -> Vec<String> {
    let b: BTreeSet<&str> = base.uses.iter().map(|n| n.text.as_str()).collect();
    let o: BTreeSet<&str> = ours.uses.iter().map(|n| n.text.as_str()).collect();
    let t: BTreeSet<&str> = theirs.uses.iter().map(|n| n.text.as_str()).collect();
    let mut all: BTreeSet<String> = BTreeSet::new();
    for &u in b.union(&o).chain(t.iter()) {
        let in_b = b.contains(u);
        let in_o = o.contains(u);
        let in_t = t.contains(u);
        if (in_o && in_t) || (in_o && !in_b) || (in_t && !in_b) {
            all.insert(u.to_owned());
        }
    }
    all.into_iter().collect()
}

fn merge_members(
    target_name: &str,
    base: Option<&Part>,
    ours: &Part,
    theirs: &Part,
    conflicts: &mut Vec<MergeConflict>,
) -> Vec<String> {
    let (mut in_lines, mut field_lines) =
        merge_named_members(target_name, base, ours, theirs, conflicts);
    let join_lines = merge_join_members(target_name, base, ours, theirs, conflicts);
    let check_lines = merge_check_members(base, ours, theirs);
    in_lines.append(&mut field_lines);
    in_lines.extend(join_lines);
    in_lines.extend(check_lines);
    in_lines
}

fn merge_named_members(
    target_name: &str,
    base: Option<&Part>,
    ours: &Part,
    theirs: &Part,
    conflicts: &mut Vec<MergeConflict>,
) -> (Vec<String>, Vec<String>) {
    let mut in_lines = Vec::new();
    let mut field_lines = Vec::new();
    let b_named = index_named(base);
    let o_named = index_named(Some(ours));
    let t_named = index_named(Some(theirs));
    let mut keys: BTreeSet<&str> = BTreeSet::new();
    keys.extend(b_named.keys().copied());
    keys.extend(o_named.keys().copied());
    keys.extend(t_named.keys().copied());

    for key in keys {
        if let Some(member) = pick_three(
            target_name,
            key,
            b_named.get(key).copied(),
            o_named.get(key).copied(),
            t_named.get(key).copied(),
            conflicts,
        ) {
            let line = render_member(member);
            if matches!(member, Member::In(_)) {
                in_lines.push(line);
            } else {
                field_lines.push(line);
            }
        }
    }
    (in_lines, field_lines)
}

fn merge_join_members(
    target_name: &str,
    base: Option<&Part>,
    ours: &Part,
    theirs: &Part,
    conflicts: &mut Vec<MergeConflict>,
) -> Vec<String> {
    let mut out = Vec::new();
    let b_joins = index_joins(base);
    let o_joins = index_joins(Some(ours));
    let t_joins = index_joins(Some(theirs));
    let mut jkeys: BTreeSet<String> = BTreeSet::new();
    jkeys.extend(b_joins.keys().cloned());
    jkeys.extend(o_joins.keys().cloned());
    jkeys.extend(t_joins.keys().cloned());
    for jkey in jkeys {
        if let Some(member) = pick_three(
            target_name,
            &jkey,
            b_joins.get(&jkey).copied(),
            o_joins.get(&jkey).copied(),
            t_joins.get(&jkey).copied(),
            conflicts,
        ) {
            out.push(render_member(member));
        }
    }
    out
}

fn merge_check_members(base: Option<&Part>, ours: &Part, theirs: &Part) -> Vec<String> {
    let mut out = Vec::new();
    let b_checks = index_checks(base);
    let o_checks = index_checks(Some(ours));
    let t_checks = index_checks(Some(theirs));
    let mut ckeys: BTreeSet<String> = BTreeSet::new();
    ckeys.extend(b_checks.keys().cloned());
    ckeys.extend(o_checks.keys().cloned());
    ckeys.extend(t_checks.keys().cloned());
    for ckey in ckeys {
        let in_b = b_checks.contains_key(&ckey);
        let in_o = o_checks.contains_key(&ckey);
        let in_t = t_checks.contains_key(&ckey);
        if ((in_o && in_t) || (in_o && !in_b) || (in_t && !in_b))
            && let Some(member) = o_checks.get(&ckey).or_else(|| t_checks.get(&ckey))
        {
            out.push(render_member(member));
        }
    }
    out
}

fn pick_three<'a>(
    part_name: &str,
    field: &str,
    base: Option<&'a Member>,
    ours: Option<&'a Member>,
    theirs: Option<&'a Member>,
    conflicts: &mut Vec<MergeConflict>,
) -> Option<&'a Member> {
    let bh = base.map(canonical_member_hash);
    let oh = ours.map(canonical_member_hash);
    let th = theirs.map(canonical_member_hash);
    if oh == th {
        return ours;
    }
    if oh == bh {
        return theirs;
    }
    if th == bh {
        return ours;
    }
    conflicts.push(MergeConflict {
        part: part_name.to_owned(),
        field: field.to_owned(),
        base: base.map(render_member),
        ours: ours.map(render_member),
        theirs: theirs.map(render_member),
    });
    ours.or(theirs)
}

fn index_named(part: Option<&Part>) -> BTreeMap<&str, &Member> {
    let mut map = BTreeMap::new();
    let Some(part) = part else {
        return map;
    };
    for member in &part.members {
        if let Some(name) = member.name() {
            map.insert(name.text.as_str(), member);
        }
    }
    map
}

fn join_key(join: &Join) -> String {
    let chain = join
        .chain
        .iter()
        .map(arc_syntax::Path::text)
        .collect::<Vec<_>>()
        .join(",");
    let host = join
        .host
        .as_ref()
        .map(|(p, path)| {
            let kw = match p {
                Place::On => "on",
                Place::In => "in",
                Place::Through => "through",
            };
            format!(" {kw} {}", path.text())
        })
        .unwrap_or_default();
    format!("join:{chain}{host}")
}

fn index_joins(part: Option<&Part>) -> BTreeMap<String, &Member> {
    let mut map = BTreeMap::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let Some(part) = part else {
        return map;
    };
    for member in &part.members {
        if let Member::Join(join) = member {
            let base = join_key(join);
            let n = counts.entry(base.clone()).or_insert(0);
            let key = if *n == 0 { base } else { format!("{base}#{n}") };
            *n += 1;
            map.insert(key, member);
        }
    }
    map
}

fn index_checks(part: Option<&Part>) -> BTreeMap<String, &Member> {
    let mut map = BTreeMap::new();
    let Some(part) = part else {
        return map;
    };
    for member in &part.members {
        if matches!(member, Member::Check { .. }) {
            map.insert(canonical_member_hash(member), member);
        }
    }
    map
}
