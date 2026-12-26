use std::collections::BTreeMap;

use arc_syntax::{
    CompClause, Expr, ExprKind, Field, File, Hole, Input, Join, MatchArm, Member, Name, Op, Origin,
    Part, Path, Pattern, Place, RecordItem, Source, Unit, parse,
};
use sha2::{Digest as _, Sha256};

use super::SealError;

const PART_DOMAIN: &[u8] = b"arc.semantic.part.v1\0";
const BODY_DOMAIN: &[u8] = b"arc.semantic.body.v1\0";
const MEMBER_DOMAIN: &[u8] = b"arc.semantic.member.v1\0";

pub(crate) fn parse_file(source: &str) -> Result<File, SealError> {
    parse_file_named("seal.arcl", source)
}

pub(crate) fn parse_file_named(name: &str, source: &str) -> Result<File, SealError> {
    let src = Source::new(name, source);
    let (file, reports) = parse(&src);
    if !reports.is_empty() {
        let messages: Vec<&str> = reports.iter().map(|r| r.message.as_str()).collect();
        return Err(SealError::Parse(format!("{name}: {}", messages.join("; "))));
    }
    Ok(file)
}

pub(crate) fn hash_consts(file: &File) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for item in &file.consts {
        let mut hasher = Sha256::new();
        hasher.update(MEMBER_DOMAIN);
        hasher.update([u8::from(item.exported), u8::from(item.sealed)]);
        hash_field(&mut hasher, &item.field);
        map.insert(item.field.name.text.clone(), hex_lower(&hasher.finalize()));
    }
    map
}

#[must_use]
pub fn semantic_hash_part(part: &Part) -> String {
    let mut hasher = Sha256::new();
    hasher.update(PART_DOMAIN);
    hash_str(&mut hasher, &part.name.text);
    hash_part_body(&mut hasher, part);
    hex_lower(&hasher.finalize())
}

#[must_use]
pub fn semantic_hash_part_body(part: &Part) -> String {
    let mut hasher = Sha256::new();
    hasher.update(BODY_DOMAIN);
    hash_part_body(&mut hasher, part);
    hex_lower(&hasher.finalize())
}

pub fn semantic_hashes(source: &str) -> Result<BTreeMap<String, String>, SealError> {
    let file = parse_file(source)?;
    let mut map = BTreeMap::new();
    for part in &file.parts {
        map.insert(part.name.text.clone(), semantic_hash_part(part));
    }
    Ok(map)
}

pub(crate) fn canonical_member_hash(member: &Member) -> String {
    let mut hasher = Sha256::new();
    hasher.update(MEMBER_DOMAIN);
    hash_member(&mut hasher, member);
    hex_lower(&hasher.finalize())
}

fn hash_part_body(hasher: &mut Sha256, part: &Part) {
    let mut named: Vec<(&str, &Member)> = Vec::new();
    let mut unnamed: Vec<[u8; 32]> = Vec::new();
    for member in &part.members {
        match member.name() {
            Some(name) => named.push((name.text.as_str(), member)),
            None => {
                let mut mh = Sha256::new();
                mh.update(MEMBER_DOMAIN);
                hash_member(&mut mh, member);
                let digest = mh.finalize();
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&digest);
                unnamed.push(arr);
            }
        }
    }
    named.sort_by(|a, b| a.0.cmp(b.0));
    unnamed.sort_unstable();

    hasher.update(b"NM");
    hash_len(hasher, named.len());
    for (_, member) in named {
        hash_member(hasher, member);
    }

    hasher.update(b"UM");
    hash_len(hasher, unnamed.len());
    for digest in unnamed {
        hasher.update(digest);
    }

    hash_holes(hasher, &part.holes);
    hasher.update(b"EX");
    hasher.update([u8::from(part.exported)]);
    let mut impls: Vec<&str> = part.implements.iter().map(|n| n.text.as_str()).collect();
    impls.sort_unstable();
    hasher.update(b"IM");
    hash_len(hasher, impls.len());
    for name in impls {
        hash_str(hasher, name);
    }
    hasher.update(b"DF");
    hash_sorted_fields(hasher, &part.defaults);
    let mut exports: Vec<(&str, &Path)> = part
        .exports
        .iter()
        .map(|(n, p)| (n.text.as_str(), p))
        .collect();
    exports.sort_by(|a, b| a.0.cmp(b.0));
    hasher.update(b"EP");
    hash_len(hasher, exports.len());
    for (name, path) in exports {
        hash_str(hasher, name);
        hash_path(hasher, path);
    }
}

fn hash_holes(hasher: &mut Sha256, holes: &[Hole]) {
    let mut names: Vec<&str> = Vec::new();
    for hole in holes {
        for name in &hole.names {
            names.push(name.as_str());
        }
    }
    names.sort_unstable();
    hasher.update(b"HL");
    hash_len(hasher, names.len());
    for name in names {
        hash_str(hasher, name);
    }
}

fn hash_member(hasher: &mut Sha256, member: &Member) {
    match member {
        Member::In(input) => {
            hasher.update(b"I");
            hash_input(hasher, input);
        }
        Member::Let(field) => {
            hasher.update(b"L");
            hash_field(hasher, field);
        }
        Member::Seal(field) => {
            hasher.update(b"K");
            hash_field(hasher, field);
        }
        Member::Set(field) => {
            hasher.update(b"S");
            hash_field(hasher, field);
        }
        Member::Join(join) => {
            hasher.update(b"J");
            hash_join(hasher, join);
        }
        Member::Check { label, test, say } => {
            hasher.update(b"C");
            hash_opt_str(hasher, label.as_ref().map(|n| n.text.as_str()));
            hash_expr(hasher, test);
            hash_opt_str(hasher, say.as_deref());
        }
        Member::When { cond, members, .. } => {
            hasher.update(b"W");
            hash_expr(hasher, cond);
            hash_len(hasher, members.len());
            for inner in members {
                hash_member(hasher, inner);
            }
        }
    }
}

fn hash_input(hasher: &mut Sha256, input: &Input) {
    hash_str(hasher, &input.name.text);
    hash_opt_str(hasher, input.kind.as_ref().map(|k| k.text.as_str()));
    match &input.value {
        Some(expr) => {
            hasher.update([1u8]);
            hash_expr(hasher, expr);
        }
        None => hasher.update([0u8]),
    }
    hash_origin(hasher, input.origin.as_ref());
}

fn hash_field(hasher: &mut Sha256, field: &Field) {
    hash_str(hasher, &field.name.text);
    hash_expr(hasher, &field.value);
    hash_origin(hasher, field.origin.as_ref());
}

fn hash_origin(hasher: &mut Sha256, origin: Option<&Origin>) {
    match origin {
        Some(origin) => {
            hasher.update([1u8]);
            hash_str(hasher, origin.basis.text());
            hash_str(hasher, &origin.reason);
        }
        None => hasher.update([0u8]),
    }
}

fn hash_join(hasher: &mut Sha256, join: &Join) {
    hash_len(hasher, join.chain.len());
    for path in &join.chain {
        hash_path(hasher, path);
    }
    match &join.host {
        Some((place, path)) => {
            let tag = match place {
                Place::On => 1u8,
                Place::In => 2u8,
                Place::Through => 3u8,
            };
            hasher.update([tag]);
            hash_path(hasher, path);
        }
        None => hasher.update([0u8]),
    }
    hash_len(hasher, join.also.len());
    for path in &join.also {
        hash_path(hasher, path);
    }
    hash_sorted_fields(hasher, &join.fields);
    hash_expr_opt(hasher, join.when.as_ref());
}

fn hash_sorted_fields(hasher: &mut Sha256, fields: &[Field]) {
    let mut sorted: Vec<(&str, &Field)> =
        fields.iter().map(|f| (f.name.text.as_str(), f)).collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    hash_len(hasher, sorted.len());
    for (_, field) in sorted {
        hash_field(hasher, field);
    }
}

fn hash_path(hasher: &mut Sha256, path: &Path) {
    hash_len(hasher, path.names.len());
    for seg in &path.names {
        hash_str(hasher, &seg.text);
    }
}

fn hash_opt_name(hasher: &mut Sha256, name: Option<&Name>) {
    hash_opt_str(hasher, name.map(|n| n.text.as_str()));
}

fn hash_f64(hasher: &mut Sha256, value: f64) {
    let raw = value.to_bits();
    let bits = if raw == (-0.0_f64).to_bits() {
        0u64
    } else {
        raw
    };
    hasher.update(bits.to_le_bytes());
}

fn hash_unit(hasher: &mut Sha256, unit: &Unit) {
    hash_str(hasher, &unit.name);
    for dim in unit.dims {
        hasher.update(dim.to_le_bytes());
    }
    hash_f64(hasher, unit.factor);
}

fn hash_op(hasher: &mut Sha256, op: Op) {
    hash_str(hasher, op.text());
}

fn hash_expr_pair(hasher: &mut Sha256, tag: &[u8], left: &Expr, right: &Expr) {
    hasher.update(tag);
    hash_expr(hasher, left);
    hash_expr(hasher, right);
}

fn hash_expr_opt(hasher: &mut Sha256, expr: Option<&Expr>) {
    match expr {
        Some(expr) => {
            hasher.update([1u8]);
            hash_expr(hasher, expr);
        }
        None => hasher.update([0u8]),
    }
}

fn hash_expr(hasher: &mut Sha256, expr: &Expr) {
    match &expr.kind {
        ExprKind::Number { value, unit, fit } => {
            hasher.update(b"num");
            hash_f64(hasher, *value);
            match unit {
                Some(unit) => {
                    hasher.update([1u8]);
                    hash_unit(hasher, unit);
                }
                None => hasher.update([0u8]),
            }
            hash_opt_str(hasher, fit.as_deref());
        }
        ExprKind::Text(text) => {
            hasher.update(b"txt");
            hash_str(hasher, text);
        }
        ExprKind::Flag(flag) => {
            hasher.update(b"flg");
            hasher.update([u8::from(*flag)]);
        }
        ExprKind::None => hasher.update(b"non"),
        ExprKind::Path(path) => {
            hasher.update(b"pth");
            hash_path(hasher, path);
        }
        ExprKind::List(items) => {
            hasher.update(b"lst");
            hash_len(hasher, items.len());
            for item in items {
                hash_expr(hasher, item);
            }
        }
        ExprKind::Record { of, fields } => {
            hasher.update(b"rec");
            hash_opt_name(hasher, of.as_ref());
            hash_sorted_fields(hasher, fields);
        }
        ExprKind::Spread { of, items } => {
            hasher.update(b"spr");
            hash_opt_name(hasher, of.as_ref());
            hash_len(hasher, items.len());
            for item in items {
                match item {
                    RecordItem::Spread(inner) => {
                        hasher.update([1u8]);
                        hash_expr(hasher, inner);
                    }
                    RecordItem::Field(field) => {
                        hasher.update([2u8]);
                        hash_field(hasher, field);
                    }
                }
            }
        }
        ExprKind::Call { name, args } => {
            hasher.update(b"cll");
            hash_str(hasher, &name.text);
            hash_len(hasher, args.len());
            for arg in args {
                hash_expr(hasher, arg);
            }
        }
        ExprKind::Negate(inner) => {
            hasher.update(b"neg");
            hash_expr(hasher, inner);
        }
        ExprKind::Not(inner) => {
            hasher.update(b"not");
            hash_expr(hasher, inner);
        }
        ExprKind::Binary(op, left, right) => {
            hasher.update(b"bin");
            hash_op(hasher, *op);
            hash_expr(hasher, left);
            hash_expr(hasher, right);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            hasher.update(b"tol");
            hasher.update([u8::from(*symmetric)]);
            hash_expr(hasher, nominal);
            hash_expr(hasher, upper);
            hash_expr(hasher, lower);
        }
        ExprKind::Convert { value, unit } => {
            hasher.update(b"cvt");
            hash_expr(hasher, value);
            hash_unit(hasher, unit);
        }
        ExprKind::Comp { body, clauses } => {
            hasher.update(b"cmp");
            hash_expr(hasher, body);
            hash_clauses(hasher, clauses);
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            hasher.update(b"rng");
            hasher.update([u8::from(*inclusive)]);
            hash_expr_opt(hasher, start.as_deref());
            hash_expr_opt(hasher, end.as_deref());
        }
        ExprKind::In { value, target } => hash_expr_pair(hasher, b"in_", value, target),
        ExprKind::Match { value, arms } => {
            hasher.update(b"mch");
            hash_expr(hasher, value);
            hash_arms(hasher, arms);
        }
        ExprKind::Coalesce(left, right) => hash_expr_pair(hasher, b"coa", left, right),
        ExprKind::HolePick { domain } => {
            hasher.update(b"hpk");
            hash_expr(hasher, domain);
        }
        ExprKind::Approx {
            left,
            right,
            tol,
            relative,
        } => {
            hasher.update(b"apx");
            hasher.update([u8::from(*relative)]);
            hash_expr(hasher, left);
            hash_expr(hasher, right);
            hash_expr(hasher, tol);
        }
        ExprKind::With { scope, body } => hash_expr_pair(hasher, b"wth", scope, body),
        ExprKind::Anchor(path) => {
            hasher.update(b"anc");
            hash_path(hasher, path);
        }
        ExprKind::Where { body, bindings } => {
            hasher.update(b"whr");
            hash_expr(hasher, body);
            hash_len(hasher, bindings.len());
            for field in bindings {
                hash_field(hasher, field);
            }
        }
        ExprKind::Hole => hasher.update(b"hol"),
    }
}

fn hash_clauses(hasher: &mut Sha256, clauses: &[CompClause]) {
    hash_len(hasher, clauses.len());
    for clause in clauses {
        hash_str(hasher, &clause.name.text);
        hash_expr(hasher, &clause.iter);
        hash_len(hasher, clause.guards.len());
        for guard in &clause.guards {
            hash_expr(hasher, guard);
        }
    }
}

fn hash_arms(hasher: &mut Sha256, arms: &[MatchArm]) {
    hash_len(hasher, arms.len());
    for arm in arms {
        hash_len(hasher, arm.patterns.len());
        for pat in &arm.patterns {
            match pat {
                Pattern::Wild => hasher.update(b"wld"),
                Pattern::Value(expr) => {
                    hasher.update(b"val");
                    hash_expr(hasher, expr);
                }
                Pattern::Range {
                    start,
                    end,
                    inclusive,
                } => {
                    hasher.update(b"prg");
                    hasher.update([u8::from(*inclusive)]);
                    hash_expr_opt(hasher, start.as_ref());
                    hash_expr_opt(hasher, end.as_ref());
                }
            }
        }
        hash_expr(hasher, &arm.body);
    }
}

fn hash_len(hasher: &mut Sha256, len: usize) {
    let n = u64::try_from(len).unwrap_or(u64::MAX);
    hasher.update(n.to_le_bytes());
}

fn hash_str(hasher: &mut Sha256, text: &str) {
    hash_len(hasher, text.len());
    hasher.update(text.as_bytes());
}

fn hash_opt_str(hasher: &mut Sha256, text: Option<&str>) {
    match text {
        Some(value) => {
            hasher.update([1u8]);
            hash_str(hasher, value);
        }
        None => hasher.update([0u8]),
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        if let Some(&hi) = DIGITS.get(usize::from(byte >> 4)) {
            out.push(char::from(hi));
        }
        if let Some(&lo) = DIGITS.get(usize::from(byte & 0x0f)) {
            out.push(char::from(lo));
        }
    }
    out
}
