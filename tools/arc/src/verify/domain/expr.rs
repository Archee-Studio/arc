use arc_syntax::{
    CompClause, Expr, ExprKind, Field, MatchArm, Name, Op, Origin, Path, Pattern, RecordItem, Unit,
};
use blake3::Hasher;

use super::collect_field_extras;

pub(crate) const PURE_CAD_KEYS: &[&str] = &[
    "standard",
    "defaults",
    "layers",
    "font",
    "views",
    "sections",
    "scale",
    "turn",
    "hidden",
    "dims",
    "sheet",
    "frame",
    "title",
    "tables",
    "notes",
    "parts",
    "marks",
    "limits",
    "details",
    "aux",
    "projection",
    "section_path",
    "open",
    "opens",
    "language",
    "corner",
    "heading",
    "short",
    "roughness",
    "general",
    "edges",
    "half",
    "style",
    "auto",
    "centres",
    "numbers",
    "together",
    "shafts",
    "requirements",
    "sheets",
    "heat",
    "accuracy",
    "shaded",
    "thru",
    "zones",
    "tolerance_table",
    "iso2768",
    "phantom",
    "margins",
    "units",
    "finish",
];

const REPORT_CAD_KEYS: &[&str] = &["notes", "tables", "title", "language"];

pub(crate) fn is_pure_cad_key(name: &str) -> bool {
    PURE_CAD_KEYS.contains(&name)
}

fn is_report_cad_key(name: &str) -> bool {
    REPORT_CAD_KEYS.contains(&name)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldRole {
    Set,
    Binding,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StripMode {
    GeoOnly,
    Full,
}

pub(crate) fn field_is_pure_domain(field: &Field, role: FieldRole) -> bool {
    if role != FieldRole::Set {
        return false;
    }
    match field.name.text.as_str() {
        "dossier" => true,
        "cad" => cad_expr_has_geo(&field.value) == Some(false),
        _ => false,
    }
}

pub(crate) fn cad_expr_has_geo(expr: &Expr) -> Option<bool> {
    match &expr.kind {
        ExprKind::Record { of: None, fields } => {
            Some(fields.iter().any(|f| !is_pure_cad_key(&f.name.text)))
        }
        ExprKind::Spread { of: None, items } => Some(items.iter().any(|item| match item {
            RecordItem::Spread(_) => true,
            RecordItem::Field(f) => !is_pure_cad_key(&f.name.text),
        })),
        _ => None,
    }
}

pub(crate) fn collect_cad_report_extras(expr: &Expr, dos_h: &mut Hasher, has_dos: &mut bool) {
    let mut report: Vec<(&str, &Field)> = match &expr.kind {
        ExprKind::Record { of: None, fields } => fields
            .iter()
            .filter(|f| is_report_cad_key(&f.name.text))
            .map(|f| (f.name.text.as_str(), f))
            .collect(),
        ExprKind::Spread { of: None, items } => items
            .iter()
            .filter_map(|item| match item {
                RecordItem::Field(f) if is_report_cad_key(&f.name.text) => {
                    Some((f.name.text.as_str(), f))
                }
                _ => None,
            })
            .collect(),
        _ => return,
    };
    if report.is_empty() {
        return;
    }
    report.sort_by(|a, b| a.0.cmp(b.0));
    *has_dos = true;
    dos_h.update(b"CR");
    hash_len(dos_h, report.len());
    for (_, field) in report {
        hash_str(dos_h, &field.name.text);
        hash_expr_full(dos_h, &field.value);
    }
}

pub(crate) fn collect_expr_extras(
    expr: &Expr,
    cad_h: &mut Hasher,
    has_cad: &mut bool,
    dos_h: &mut Hasher,
    has_dos: &mut bool,
) {
    match &expr.kind {
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Anchor(_)
        | ExprKind::Hole => {}
        ExprKind::List(items) => {
            for item in items {
                collect_expr_extras(item, cad_h, has_cad, dos_h, has_dos);
            }
        }
        ExprKind::Record { fields, .. } => {
            for field in fields {
                collect_field_extras(field, cad_h, has_cad, dos_h, has_dos);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                match item {
                    RecordItem::Spread(inner) => {
                        collect_expr_extras(inner, cad_h, has_cad, dos_h, has_dos);
                    }
                    RecordItem::Field(field) => {
                        collect_field_extras(field, cad_h, has_cad, dos_h, has_dos);
                    }
                }
            }
        }
        ExprKind::Call { args, .. } => {
            for arg in args {
                collect_expr_extras(arg, cad_h, has_cad, dos_h, has_dos);
            }
        }
        ExprKind::Negate(inner)
        | ExprKind::Not(inner)
        | ExprKind::Convert { value: inner, .. }
        | ExprKind::HolePick { domain: inner } => {
            collect_expr_extras(inner, cad_h, has_cad, dos_h, has_dos);
        }
        ExprKind::Binary(_, l, r)
        | ExprKind::In {
            value: l,
            target: r,
        }
        | ExprKind::Coalesce(l, r)
        | ExprKind::With { scope: l, body: r } => {
            collect_expr_extras(l, cad_h, has_cad, dos_h, has_dos);
            collect_expr_extras(r, cad_h, has_cad, dos_h, has_dos);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            ..
        } => {
            collect_expr_extras(nominal, cad_h, has_cad, dos_h, has_dos);
            collect_expr_extras(upper, cad_h, has_cad, dos_h, has_dos);
            collect_expr_extras(lower, cad_h, has_cad, dos_h, has_dos);
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            collect_expr_extras(left, cad_h, has_cad, dos_h, has_dos);
            collect_expr_extras(right, cad_h, has_cad, dos_h, has_dos);
            collect_expr_extras(tol, cad_h, has_cad, dos_h, has_dos);
        }
        ExprKind::Comp { body, clauses } => {
            collect_expr_extras(body, cad_h, has_cad, dos_h, has_dos);
            for clause in clauses {
                collect_expr_extras(&clause.iter, cad_h, has_cad, dos_h, has_dos);
                for guard in &clause.guards {
                    collect_expr_extras(guard, cad_h, has_cad, dos_h, has_dos);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_expr_extras(s, cad_h, has_cad, dos_h, has_dos);
            }
            if let Some(e) = end {
                collect_expr_extras(e, cad_h, has_cad, dos_h, has_dos);
            }
        }
        ExprKind::Match { value, arms } => {
            collect_expr_extras(value, cad_h, has_cad, dos_h, has_dos);
            for arm in arms {
                for pat in &arm.patterns {
                    match pat {
                        Pattern::Wild => {}
                        Pattern::Value(e) => {
                            collect_expr_extras(e, cad_h, has_cad, dos_h, has_dos);
                        }
                        Pattern::Range { start, end, .. } => {
                            if let Some(s) = start {
                                collect_expr_extras(s, cad_h, has_cad, dos_h, has_dos);
                            }
                            if let Some(e) = end {
                                collect_expr_extras(e, cad_h, has_cad, dos_h, has_dos);
                            }
                        }
                    }
                }
                collect_expr_extras(&arm.body, cad_h, has_cad, dos_h, has_dos);
            }
        }
        ExprKind::Where { body, bindings } => {
            collect_expr_extras(body, cad_h, has_cad, dos_h, has_dos);
            for field in bindings {
                collect_field_extras(field, cad_h, has_cad, dos_h, has_dos);
            }
        }
    }
}

pub(crate) fn hash_field_geo_only(field: &Field, role: FieldRole, h: &mut Hasher) {
    hash_str(h, &field.name.text);
    if role == FieldRole::Set && field.name.text == "cad" {
        match &field.value.kind {
            ExprKind::Record { of: None, fields } => {
                let mut kept: Vec<(&str, &Field)> = fields
                    .iter()
                    .filter(|f| !is_pure_cad_key(&f.name.text))
                    .map(|f| (f.name.text.as_str(), f))
                    .collect();
                kept.sort_by(|a, b| a.0.cmp(b.0));
                h.update(b"CRG");
                hash_len(h, kept.len());
                for (_, sub) in kept {
                    hash_field_geo_only(sub, FieldRole::Binding, h);
                }
            }
            ExprKind::Spread { of: None, items } => {
                h.update(b"CSG");
                let mut kept: Vec<[u8; 32]> = Vec::new();
                for item in items {
                    match item {
                        RecordItem::Spread(inner) => {
                            let mut ih = Hasher::new();
                            ih.update(&[1u8]);
                            hash_expr_geo(&mut ih, inner);
                            kept.push(*ih.finalize().as_bytes());
                        }
                        RecordItem::Field(sub) if !is_pure_cad_key(&sub.name.text) => {
                            let mut ih = Hasher::new();
                            ih.update(&[2u8]);
                            hash_field_geo_only(sub, FieldRole::Binding, &mut ih);
                            kept.push(*ih.finalize().as_bytes());
                        }
                        RecordItem::Field(_) => {}
                    }
                }
                hash_len(h, kept.len());
                for digest in kept {
                    h.update(&digest);
                }
            }
            _ => hash_expr_geo(h, &field.value),
        }
    } else {
        hash_expr_geo(h, &field.value);
    }
    hash_origin(h, field.origin.as_ref());
}

pub(crate) fn hash_expr_geo(h: &mut Hasher, expr: &Expr) {
    hash_expr_inner(h, expr, StripMode::GeoOnly);
}

pub(crate) fn hash_expr_full(h: &mut Hasher, expr: &Expr) {
    hash_expr_inner(h, expr, StripMode::Full);
}

pub(crate) fn hash_expr_opt_geo(h: &mut Hasher, expr: Option<&Expr>) {
    match expr {
        Some(expr) => {
            h.update(&[1u8]);
            hash_expr_geo(h, expr);
        }
        None => {
            h.update(&[0u8]);
        }
    }
}

fn hash_expr_opt(h: &mut Hasher, expr: Option<&Expr>, mode: StripMode) {
    match expr {
        Some(expr) => {
            h.update(&[1u8]);
            hash_expr_inner(h, expr, mode);
        }
        None => {
            h.update(&[0u8]);
        }
    }
}

fn hash_expr_inner(h: &mut Hasher, expr: &Expr, mode: StripMode) {
    let strip_pure = mode == StripMode::GeoOnly;
    match &expr.kind {
        ExprKind::Number { value, unit, fit } => {
            h.update(b"num");
            hash_f64(h, *value);
            match unit {
                Some(unit) => {
                    h.update(&[1u8]);
                    hash_unit(h, unit);
                }
                None => {
                    h.update(&[0u8]);
                }
            }
            hash_opt_str(h, fit.as_deref());
        }
        ExprKind::Text(text) => {
            h.update(b"txt");
            hash_str(h, text);
        }
        ExprKind::Flag(flag) => {
            h.update(b"flg");
            h.update(&[u8::from(*flag)]);
        }
        ExprKind::None => {
            h.update(b"non");
        }
        ExprKind::Path(path) => {
            h.update(b"pth");
            hash_path(h, path);
        }
        ExprKind::List(items) => {
            h.update(b"lst");
            hash_len(h, items.len());
            for item in items {
                hash_expr_inner(h, item, mode);
            }
        }
        ExprKind::Record { of, fields } => {
            h.update(b"rec");
            hash_opt_name(h, of.as_ref());
            let mut sorted: Vec<(&str, &Field)> = fields
                .iter()
                .filter(|f| !strip_pure || !field_is_pure_domain(f, FieldRole::Set))
                .map(|f| (f.name.text.as_str(), f))
                .collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            hash_len(h, sorted.len());
            for (_, field) in sorted {
                if strip_pure {
                    hash_field_geo_only(field, FieldRole::Set, h);
                } else {
                    hash_str(h, &field.name.text);
                    hash_expr_inner(h, &field.value, StripMode::Full);
                    hash_origin(h, field.origin.as_ref());
                }
            }
        }
        ExprKind::Spread { of, items } => {
            h.update(b"spr");
            hash_opt_name(h, of.as_ref());
            let mut kept: Vec<[u8; 32]> = Vec::new();
            for item in items {
                match item {
                    RecordItem::Spread(inner) => {
                        let mut ih = Hasher::new();
                        ih.update(&[1u8]);
                        hash_expr_inner(&mut ih, inner, mode);
                        kept.push(*ih.finalize().as_bytes());
                    }
                    RecordItem::Field(field) => {
                        if strip_pure && field_is_pure_domain(field, FieldRole::Set) {
                            continue;
                        }
                        let mut ih = Hasher::new();
                        ih.update(&[2u8]);
                        if strip_pure {
                            hash_field_geo_only(field, FieldRole::Set, &mut ih);
                        } else {
                            hash_str(&mut ih, &field.name.text);
                            hash_expr_inner(&mut ih, &field.value, StripMode::Full);
                            hash_origin(&mut ih, field.origin.as_ref());
                        }
                        kept.push(*ih.finalize().as_bytes());
                    }
                }
            }
            hash_len(h, kept.len());
            for d in kept {
                h.update(&d);
            }
        }
        ExprKind::Call { name, args } => {
            h.update(b"cll");
            hash_str(h, &name.text);
            hash_len(h, args.len());
            for arg in args {
                hash_expr_inner(h, arg, mode);
            }
        }
        ExprKind::Negate(inner) => {
            h.update(b"neg");
            hash_expr_inner(h, inner, mode);
        }
        ExprKind::Not(inner) => {
            h.update(b"not");
            hash_expr_inner(h, inner, mode);
        }
        ExprKind::Binary(op, left, right) => {
            h.update(b"bin");
            hash_op(h, *op);
            hash_expr_inner(h, left, mode);
            hash_expr_inner(h, right, mode);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            h.update(b"tol");
            h.update(&[u8::from(*symmetric)]);
            hash_expr_inner(h, nominal, mode);
            hash_expr_inner(h, upper, mode);
            hash_expr_inner(h, lower, mode);
        }
        ExprKind::Convert { value, unit } => {
            h.update(b"cvt");
            hash_expr_inner(h, value, mode);
            hash_unit(h, unit);
        }
        ExprKind::Comp { body, clauses } => {
            h.update(b"cmp");
            hash_expr_inner(h, body, mode);
            hash_clauses(h, clauses, mode);
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            h.update(b"rng");
            h.update(&[u8::from(*inclusive)]);
            hash_expr_opt(h, start.as_deref(), mode);
            hash_expr_opt(h, end.as_deref(), mode);
        }
        ExprKind::In { value, target } => {
            h.update(b"in_");
            hash_expr_inner(h, value, mode);
            hash_expr_inner(h, target, mode);
        }
        ExprKind::Match { value, arms } => {
            h.update(b"mch");
            hash_expr_inner(h, value, mode);
            hash_arms(h, arms, mode);
        }
        ExprKind::Coalesce(left, right) => {
            h.update(b"coa");
            hash_expr_inner(h, left, mode);
            hash_expr_inner(h, right, mode);
        }
        ExprKind::HolePick { domain } => {
            h.update(b"hpk");
            hash_expr_inner(h, domain, mode);
        }
        ExprKind::Approx {
            left,
            right,
            tol,
            relative,
        } => {
            h.update(b"apx");
            h.update(&[u8::from(*relative)]);
            hash_expr_inner(h, left, mode);
            hash_expr_inner(h, right, mode);
            hash_expr_inner(h, tol, mode);
        }
        ExprKind::With { scope, body } => {
            h.update(b"wth");
            hash_expr_inner(h, scope, mode);
            hash_expr_inner(h, body, mode);
        }
        ExprKind::Anchor(path) => {
            h.update(b"anc");
            hash_path(h, path);
        }
        ExprKind::Where { body, bindings } => {
            h.update(b"whr");
            hash_expr_inner(h, body, mode);
            hash_len(h, bindings.len());
            for field in bindings {
                hash_str(h, &field.name.text);
                hash_expr_inner(h, &field.value, mode);
                hash_origin(h, field.origin.as_ref());
            }
        }
        ExprKind::Hole => {
            h.update(b"hol");
        }
    }
}

fn hash_clauses(h: &mut Hasher, clauses: &[CompClause], mode: StripMode) {
    hash_len(h, clauses.len());
    for clause in clauses {
        hash_str(h, &clause.name.text);
        hash_expr_inner(h, &clause.iter, mode);
        hash_len(h, clause.guards.len());
        for guard in &clause.guards {
            hash_expr_inner(h, guard, mode);
        }
    }
}

fn hash_arms(h: &mut Hasher, arms: &[MatchArm], mode: StripMode) {
    hash_len(h, arms.len());
    for arm in arms {
        hash_len(h, arm.patterns.len());
        for pat in &arm.patterns {
            match pat {
                Pattern::Wild => {
                    h.update(b"wld");
                }
                Pattern::Value(expr) => {
                    h.update(b"val");
                    hash_expr_inner(h, expr, mode);
                }
                Pattern::Range {
                    start,
                    end,
                    inclusive,
                } => {
                    h.update(b"prg");
                    h.update(&[u8::from(*inclusive)]);
                    hash_expr_opt(h, start.as_ref(), mode);
                    hash_expr_opt(h, end.as_ref(), mode);
                }
            }
        }
        hash_expr_inner(h, &arm.body, mode);
    }
}

pub(crate) fn hash_origin(h: &mut Hasher, origin: Option<&Origin>) {
    match origin {
        Some(origin) => {
            h.update(&[1u8]);
            hash_str(h, origin.basis.text());
            hash_str(h, &origin.reason);
        }
        None => {
            h.update(&[0u8]);
        }
    }
}

pub(crate) fn hash_path(h: &mut Hasher, path: &Path) {
    hash_len(h, path.names.len());
    for seg in &path.names {
        hash_str(h, &seg.text);
    }
}

pub(crate) fn hash_opt_name(h: &mut Hasher, name: Option<&Name>) {
    hash_opt_str(h, name.map(|n| n.text.as_str()));
}

fn hash_unit(h: &mut Hasher, unit: &Unit) {
    hash_str(h, &unit.name);
    for dim in unit.dims {
        h.update(&dim.to_le_bytes());
    }
    hash_f64(h, unit.factor);
}

fn hash_op(h: &mut Hasher, op: Op) {
    hash_str(h, op.text());
}

fn hash_f64(h: &mut Hasher, value: f64) {
    let raw = value.to_bits();
    let bits = if raw == (-0.0_f64).to_bits() {
        0u64
    } else {
        raw
    };
    h.update(&bits.to_le_bytes());
}

pub(crate) fn hash_len(h: &mut Hasher, len: usize) {
    let n = u64::try_from(len).unwrap_or(u64::MAX);
    h.update(&n.to_le_bytes());
}

pub(crate) fn hash_str(h: &mut Hasher, text: &str) {
    hash_len(h, text.len());
    h.update(text.as_bytes());
}

pub(crate) fn hash_opt_str(h: &mut Hasher, text: Option<&str>) {
    match text {
        Some(value) => {
            h.update(&[1u8]);
            hash_str(h, value);
        }
        None => {
            h.update(&[0u8]);
        }
    }
}

pub(crate) fn hex_encode(bytes: &[u8; 32]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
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
