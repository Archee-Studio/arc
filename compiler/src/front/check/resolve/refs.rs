use crate::front::syntax::{
    ConnectEndpoint, Expr, LayerBinding, Origin, OriginTarget, PartMember, Stmt, TraitField,
};

use crate::front::check::error::CheckError;
use crate::front::check::resolve::SymbolTable;
use crate::front::check::typeck::join::is_builtin_struct_target;

fn validate_endpoint_refs(ep: &ConnectEndpoint, table: &SymbolTable) -> Result<(), CheckError> {
    if let Some(ref idx) = ep.index {
        validate_expr_refs(idx, table)?;
    }
    Ok(())
}

fn validate_origin_refs(origin: Option<&Origin>, table: &SymbolTable) -> Result<(), CheckError> {
    let Some(o) = origin else {
        return Ok(());
    };
    if let OriginTarget::Expr(ref e) = o.target {
        validate_expr_refs(e, table)?;
    }
    if let Some(ref d) = o.digest {
        validate_expr_refs(d, table)?;
    }
    for m in &o.meta {
        validate_expr_refs(&m.value, table)?;
    }
    Ok(())
}

pub(crate) fn validate_references(table: &SymbolTable) -> Result<(), CheckError> {
    for entry in table.units.values() {
        validate_expr_refs(&entry.decl.value, table)?;
    }
    for entry in table.ports.values() {
        for f in &entry.decl.fields {
            if let Some(ref d) = f.default {
                validate_expr_refs(d, table)?;
            }
        }
    }
    for entry in table.parts.values() {
        if let Some(ref needs) = entry.decl.needs {
            for p in &needs.items {
                if !table.has_trait_or_import(p) {
                    return Err(CheckError::UnresolvedSymbol {
                        kind: "trait",
                        name: p.segments.join("."),
                        span: p.span,
                    });
                }
            }
        }
        for p in &entry.decl.params {
            validate_origin_refs(p.origin.as_ref(), table)?;
            if let Some(ref d) = p.default {
                validate_expr_refs(d, table)?;
            }
        }
        for c in &entry.decl.contracts {
            validate_origin_refs(c.origin.as_ref(), table)?;
            validate_expr_refs(&c.expr, table)?;
        }
        if let Some(ref dec) = entry.decl.decreases {
            validate_expr_refs(dec, table)?;
        }
        validate_part_member_refs(&entry.decl.members, table)?;
    }
    for entry in table.fns.values() {
        validate_fn_refs(&entry.decl, table)?;
    }
    for entry in table.types.values() {
        if let Some(ref r) = entry.decl.refinement {
            validate_expr_refs(r, table)?;
        }
    }
    for entry in table.traits.values() {
        for f in &entry.decl.fields {
            if let TraitField::Method {
                params,
                default_body,
                ..
            } = f
            {
                for p in params {
                    validate_origin_refs(p.origin.as_ref(), table)?;
                    if let Some(ref d) = p.default {
                        validate_expr_refs(d, table)?;
                    }
                }
                if let Some(body) = default_body {
                    validate_expr_refs(body, table)?;
                }
            }
        }
    }
    for entry in table.layers.values() {
        if !table.has_trait_or_import(&entry.decl.trait_path) {
            return Err(CheckError::UnresolvedSymbol {
                kind: "trait",
                name: entry.decl.trait_path.segments.join("."),
                span: entry.decl.trait_path.span,
            });
        }
        for b in &entry.decl.bindings {
            match b {
                LayerBinding::Value { value, .. } => validate_expr_refs(value, table)?,
                LayerBinding::Method { decl, .. } => validate_fn_refs(decl, table)?,
            }
        }
    }
    for entry in table.invariants.values() {
        validate_origin_refs(entry.decl.origin.as_ref(), table)?;
        validate_expr_refs(&entry.decl.body, table)?;
    }
    for entry in table.props.values() {
        validate_origin_refs(entry.decl.origin.as_ref(), table)?;
        for p in &entry.decl.params {
            if let Some(ref d) = p.domain {
                validate_expr_refs(d, table)?;
            }
        }
        validate_expr_refs(&entry.decl.body, table)?;
    }
    for entry in table.specs.values() {
        validate_origin_refs(entry.decl.header_origin.as_ref(), table)?;
        validate_origin_refs(entry.decl.origin.as_ref(), table)?;
        for inv in &entry.decl.invariants {
            validate_origin_refs(inv.origin.as_ref(), table)?;
            validate_expr_refs(&inv.expr, table)?;
        }
    }
    for (_, test) in &table.tests {
        for s in &test.body {
            validate_stmt_refs(s, table)?;
        }
    }
    Ok(())
}

fn validate_fn_refs(decl: &crate::front::syntax::FnDecl, table: &SymbolTable) -> Result<(), CheckError> {
    if let Some(ref needs) = decl.needs {
        for p in &needs.items {
            if !table.has_trait_or_import(p) {
                return Err(CheckError::UnresolvedSymbol {
                    kind: "trait",
                    name: p.segments.join("."),
                    span: p.span,
                });
            }
        }
    }
    for p in &decl.params {
        validate_origin_refs(p.origin.as_ref(), table)?;
        if let Some(ref d) = p.default {
            validate_expr_refs(d, table)?;
        }
    }
    for c in &decl.contracts {
        validate_origin_refs(c.origin.as_ref(), table)?;
        validate_expr_refs(&c.expr, table)?;
    }
    if let Some(ref dec) = decl.decreases {
        validate_expr_refs(dec, table)?;
    }
    validate_expr_refs(&decl.body, table)
}

fn validate_part_member_refs(members: &[PartMember], table: &SymbolTable) -> Result<(), CheckError> {
    for m in members {
        match m {
            PartMember::Attributed { member, .. } => {
                validate_part_member_refs(std::slice::from_ref(member.as_ref()), table)?;
            }
            PartMember::Port { path, args, .. } => {
                if !table.has_port_or_import(path) {
                    return Err(CheckError::UnresolvedSymbol {
                        kind: "port",
                        name: path.segments.join("."),
                        span: path.span,
                    });
                }
                for a in args {
                    validate_expr_refs(a, table)?;
                }
            }
            PartMember::Let { value, origin, .. } | PartMember::Assign { value, origin, .. } => {
                validate_origin_refs(origin.as_ref(), table)?;
                validate_expr_refs(value, table)?;
            }
            PartMember::Solve { domain, guess, .. } => {
                if let Some(d) = domain {
                    validate_expr_refs(d, table)?;
                }
                if let Some(g) = guess {
                    validate_expr_refs(g, table)?;
                }
            }
            PartMember::Eq {
                lhs, rhs, within, ..
            } => {
                validate_expr_refs(lhs, table)?;
                validate_expr_refs(rhs, table)?;
                if let Some(w) = within {
                    validate_expr_refs(w, table)?;
                }
            }
            PartMember::Minimize {
                expr, condition, ..
            }
            | PartMember::Maximize {
                expr, condition, ..
            } => {
                validate_expr_refs(expr, table)?;
                if let Some(c) = condition {
                    validate_expr_refs(c, table)?;
                }
            }
            PartMember::Rel { expr, .. } | PartMember::Expr { expr, .. } => {
                validate_expr_refs(expr, table)?;
            }
            PartMember::Invariant { expr, origin, .. } => {
                validate_origin_refs(origin.as_ref(), table)?;
                validate_expr_refs(expr, table)?;
            }
            PartMember::Join {
                targets,
                hosts,
                options,
                entries,
                ..
            } => {
                for t in targets {
                    validate_expr_refs(t, table)?;
                }
                for h in hosts {
                    validate_expr_refs(h, table)?;
                }
                for opt in options {
                    validate_expr_refs(&opt.value, table)?;
                }
                for entry in entries {
                    validate_expr_refs(&entry.target, table)?;
                    for opt in &entry.options {
                        validate_expr_refs(&opt.value, table)?;
                    }
                }
            }
            PartMember::Case { members, .. } => {
                validate_part_member_refs(members, table)?;
            }
            PartMember::Sweep {
                range,
                step,
                members,
                ..
            } => {
                validate_expr_refs(range, table)?;
                if let Some(s) = step {
                    validate_expr_refs(s, table)?;
                }
                validate_part_member_refs(members, table)?;
            }
            PartMember::If {
                cond,
                then_members,
                else_members,
                ..
            } => {
                validate_expr_refs(cond, table)?;
                validate_part_member_refs(then_members, table)?;
                validate_part_member_refs(else_members, table)?;
            }
            PartMember::Connect { from, targets, .. } => {
                validate_endpoint_refs(from, table)?;
                for t in targets {
                    validate_endpoint_refs(t, table)?;
                }
            }
        }
    }
    Ok(())
}

fn validate_stmt_refs(stmt: &Stmt, table: &SymbolTable) -> Result<(), CheckError> {
    match stmt {
        Stmt::Let { value, origin, .. } => {
            validate_origin_refs(origin.as_ref(), table)?;
            validate_expr_refs(value, table)
        }
        Stmt::Eq {
            lhs, rhs, within, ..
        } => {
            validate_expr_refs(lhs, table)?;
            validate_expr_refs(rhs, table)?;
            if let Some(w) = within {
                validate_expr_refs(w, table)?;
            }
            Ok(())
        }
        Stmt::Rel { expr, .. } | Stmt::Expr { expr, .. } => validate_expr_refs(expr, table),
        Stmt::Invariant { expr, origin, .. } => {
            validate_origin_refs(origin.as_ref(), table)?;
            validate_expr_refs(expr, table)
        }
        Stmt::Solve { domain, guess, .. } => {
            if let Some(d) = domain {
                validate_expr_refs(d, table)?;
            }
            if let Some(g) = guess {
                validate_expr_refs(g, table)?;
            }
            Ok(())
        }
        Stmt::Connect { from, targets, .. } => {
            validate_endpoint_refs(from, table)?;
            for t in targets {
                validate_endpoint_refs(t, table)?;
            }
            Ok(())
        }
    }
}

fn validate_expr_refs(expr: &Expr, table: &SymbolTable) -> Result<(), CheckError> {
    match expr {
        Expr::Provide { layers, body, .. } => {
            for l in layers {
                if !table.has_layer_or_import(l) {
                    return Err(CheckError::UnresolvedSymbol {
                        kind: "layer",
                        name: l.segments.join("."),
                        span: l.span,
                    });
                }
            }
            validate_expr_refs(body, table)
        }
        Expr::StructLit {
            target,
            fields,
            spread,
            ..
        } => {
            if !is_builtin_struct_target(target) && !table.is_known_constructible(target) {
                return Err(CheckError::UnresolvedSymbol {
                    kind: "part",
                    name: target.segments.join("."),
                    span: target.span,
                });
            }
            for f in fields {
                if let Some(ref v) = f.value {
                    validate_expr_refs(v, table)?;
                }
            }
            if let Some(s) = spread {
                validate_expr_refs(s, table)?;
            }
            Ok(())
        }
        Expr::Binary { lhs, rhs, .. }
        | Expr::Pipe { lhs, rhs, .. }
        | Expr::Range {
            start: lhs,
            end: rhs,
            ..
        }
        | Expr::Index {
            target: lhs,
            index: rhs,
            ..
        } => {
            validate_expr_refs(lhs, table)?;
            validate_expr_refs(rhs, table)
        }
        Expr::Unary { expr: inner, .. }
        | Expr::Fit { value: inner, .. }
        | Expr::Cast { expr: inner, .. }
        | Expr::Anchor { target: inner, .. }
        | Expr::Field { target: inner, .. }
        | Expr::Paren { inner, .. }
        | Expr::FactoredUnit { expr: inner, .. }
        | Expr::Lambda { body: inner, .. } => validate_expr_refs(inner, table),
        Expr::Placed {
            value,
            hosts,
            options,
            ..
        } => {
            validate_expr_refs(value, table)?;
            for h in hosts {
                validate_expr_refs(h, table)?;
            }
            for opt in options {
                validate_expr_refs(&opt.value, table)?;
            }
            Ok(())
        }
        Expr::Origin {
            expr: inner,
            origin,
            ..
        } => {
            validate_origin_refs(Some(origin), table)?;
            validate_expr_refs(inner, table)
        }
        Expr::Tolerance { value, tol, .. } => {
            validate_expr_refs(value, table)?;
            validate_expr_refs(&tol.delta, table)
        }
        Expr::AsymTolerance {
            base, upper, lower, ..
        } => {
            validate_expr_refs(base, table)?;
            validate_expr_refs(upper, table)?;
            validate_expr_refs(lower, table)
        }
        Expr::Call { callee, args, .. } => {
            validate_expr_refs(callee, table)?;
            for a in args {
                validate_expr_refs(a, table)?;
            }
            Ok(())
        }
        Expr::List { items, .. } | Expr::Tuple { items, .. } => {
            for it in items {
                validate_expr_refs(it, table)?;
            }
            Ok(())
        }
        Expr::Block { stmts, tail, .. } => {
            for s in stmts {
                validate_stmt_refs(s, table)?;
            }
            if let Some(t) = tail {
                validate_expr_refs(t, table)?;
            }
            Ok(())
        }
        Expr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            validate_expr_refs(cond, table)?;
            validate_expr_refs(then_branch, table)?;
            if let Some(eb) = else_branch {
                validate_expr_refs(eb, table)?;
            }
            Ok(())
        }
        Expr::Match { scrutinee, arms, .. } => {
            validate_expr_refs(scrutinee, table)?;
            for arm in arms {
                if let Some(ref g) = arm.guard {
                    validate_expr_refs(g, table)?;
                }
                validate_expr_refs(&arm.body, table)?;
            }
            Ok(())
        }
        Expr::For {
            iter, filter, body, ..
        }
        | Expr::Quantifier {
            iter, filter, body, ..
        } => {
            validate_expr_refs(iter, table)?;
            if let Some(f) = filter {
                validate_expr_refs(f, table)?;
            }
            validate_expr_refs(body, table)
        }
        Expr::Int { .. }
        | Expr::Float { .. }
        | Expr::Quantity { .. }
        | Expr::Bool { .. }
        | Expr::Str { .. }
        | Expr::RawStr { .. }
        | Expr::Ident { .. }
        | Expr::SelfRef { .. }
        | Expr::DotVariant { .. }
        | Expr::Error { .. } => Ok(()),
    }
}
