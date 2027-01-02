use std::collections::BTreeMap;

use arc_kernel::geom::TopoId;
use arc_cad::mcad::BomLine;
use arc_compiler::syntax::{
    Expr, Origin, OriginTarget, PartDecl, PartMember, UnaryOp, UnitExp, UnitExpr,
    UnitOp,
};
use arc_kernel::units::{Dims, Quantity, parse_unit};

use crate::cmd::diff::{fit_limits_m, record_bom_line};
use crate::error::DriveError;

pub(crate) fn collect_ast_part(
    decl: &PartDecl,
    bom_map: &mut BTreeMap<String, BomLine>,
    tolerances: &mut BTreeMap<String, (f64, f64)>,
) -> Result<(), DriveError> {
    let prefix = decl.name.to_ascii_lowercase();
    let mut material = "unspecified".to_owned();
    let mut spec_ref = first_per_ref(decl);
    let mut mass_kg = 0.0_f64;
    for param in &decl.params {
        if let Some(expr) = &param.default {
            record_ast_expr(
                &prefix,
                &param.name,
                expr,
                tolerances,
                &mut material,
                &mut spec_ref,
                &mut mass_kg,
            );
        }
    }
    collect_ast_members(
        &prefix,
        &decl.members,
        tolerances,
        &mut material,
        &mut spec_ref,
        &mut mass_kg,
    );
    let topo = TopoId::derive("arc.diff.part", &decl.name, &prefix)?;
    record_bom_line(
        bom_map,
        &decl.name,
        &decl.name,
        &material,
        spec_ref,
        mass_kg,
        topo,
    );
    Ok(())
}

pub(crate) fn first_per_ref(decl: &PartDecl) -> Option<String> {
    for param in &decl.params {
        if let Some(r) = param.origin.as_ref().and_then(origin_per_text) {
            return Some(r);
        }
    }
    for member in &decl.members {
        if let Some(r) = member_per_ref(member) {
            return Some(r);
        }
    }
    None
}

fn collect_ast_members(
    prefix: &str,
    members: &[PartMember],
    tolerances: &mut BTreeMap<String, (f64, f64)>,
    material: &mut String,
    spec_ref: &mut Option<String>,
    mass_kg: &mut f64,
) {
    for member in members {
        match member {
            PartMember::Attributed { member: inner, .. } => {
                collect_ast_members(
                    prefix,
                    std::slice::from_ref(inner.as_ref()),
                    tolerances,
                    material,
                    spec_ref,
                    mass_kg,
                );
            }
            PartMember::Let { name, value, .. } | PartMember::Assign { name, value, .. } => {
                record_ast_expr(prefix, name, value, tolerances, material, spec_ref, mass_kg);
            }
            PartMember::If {
                then_members,
                else_members,
                ..
            } => {
                collect_ast_members(prefix, then_members, tolerances, material, spec_ref, mass_kg);
                collect_ast_members(prefix, else_members, tolerances, material, spec_ref, mass_kg);
            }
            _ => {}
        }
    }
}

fn record_ast_expr(
    prefix: &str,
    name: &str,
    expr: &Expr,
    tolerances: &mut BTreeMap<String, (f64, f64)>,
    material: &mut String,
    spec_ref: &mut Option<String>,
    mass_kg: &mut f64,
) {
    let key = format!("{prefix}.{name}");
    match expr {
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => {
            record_ast_expr(prefix, name, inner, tolerances, material, spec_ref, mass_kg);
        }
        Expr::Str { value, .. } | Expr::RawStr { value, .. } => {
            if name == "material" {
                *material = value.clone();
            } else if name == "spec" {
                *spec_ref = Some(value.clone());
            }
        }
        Expr::Quantity { raw, unit, .. } => {
            if let Some(q) = eval_simple_qty(raw, unit) {
                if name == "mass" && q.dims == Dims::MASS {
                    *mass_kg = q.base;
                }
                let _ = tolerances.insert(key, (q.base, q.base));
            }
        }
        Expr::Int { raw, .. } | Expr::Float { raw, .. } => {
            if let Some(v) = parse_num(raw) {
                let _ = tolerances.insert(key, (v, v));
            }
        }
        Expr::Tolerance { value, tol, .. } => {
            if let Some(base) = eval_simple_scalar(value)
                && let Some(delta) = eval_simple_scalar(&tol.delta)
                && delta >= 0.0
            {
                let half = if tol.is_percent {
                    base.abs() * (delta / 100.0)
                } else {
                    delta
                };
                if (base - half).is_finite() && (base + half).is_finite() {
                    let _ = tolerances.insert(key, (base - half, base + half));
                }
            }
        }
        Expr::AsymTolerance {
            base, upper, lower, ..
        } => {
            if let (Some(b), Some(u), Some(l)) = (
                eval_simple_scalar(base),
                eval_simple_scalar(upper),
                eval_simple_scalar(lower),
            ) && (b + l).is_finite()
                && (b + u).is_finite()
            {
                let _ = tolerances.insert(key, (b + l, b + u));
            }
        }
        Expr::Fit { value, fit, .. } => {
            if let Some(q) = eval_simple_qty_expr(value) {
                let bounds = if q.dims == Dims::LENGTH {
                    fit_limits_m(q.base, &fit.hole, &fit.shaft).unwrap_or((q.base, q.base))
                } else {
                    (q.base, q.base)
                };
                let _ = tolerances.insert(key, bounds);
            }
        }
        Expr::Range { start, end, .. } => {
            if let (Some(lo), Some(hi)) = (eval_simple_scalar(start), eval_simple_scalar(end)) {
                let _ = tolerances.insert(key, (lo, hi));
            }
        }
        _ => {}
    }
}

fn eval_simple_qty_expr(expr: &Expr) -> Option<Quantity> {
    match expr {
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => eval_simple_qty_expr(inner),
        Expr::Quantity { raw, unit, .. } => eval_simple_qty(raw, unit),
        _ => None,
    }
}

fn eval_simple_scalar(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => eval_simple_scalar(inner),
        Expr::Quantity { raw, unit, .. } => eval_simple_qty(raw, unit).map(|q| q.base),
        Expr::Int { raw, .. } | Expr::Float { raw, .. } => parse_num(raw),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => eval_simple_scalar(inner).map(|v| -v),
        _ => None,
    }
}

fn eval_simple_qty(raw: &str, unit: &UnitExpr) -> Option<Quantity> {
    let val = parse_num(raw)?;
    let mut unit_str = String::new();
    for (idx, factor) in unit.factors.iter().enumerate() {
        if idx > 0 {
            match factor.op {
                Some(UnitOp::Div) => unit_str.push('/'),
                Some(UnitOp::Mul) | None => unit_str.push('*'),
            }
        }
        unit_str.push_str(&factor.symbol);
        if let Some(exp) = &factor.exp {
            match exp {
                UnitExp::Int(n) => {
                    unit_str.push('^');
                    unit_str.push_str(&n.to_string());
                }
                UnitExp::Frac(num, den) => {
                    unit_str.push_str("^(");
                    unit_str.push_str(&num.to_string());
                    unit_str.push('/');
                    unit_str.push_str(&den.to_string());
                    unit_str.push(')');
                }
            }
        }
    }
    let parsed = parse_unit(&unit_str).ok()?;
    Quantity::from_unit(val, &parsed).ok()
}

fn parse_num(raw: &str) -> Option<f64> {
    raw.replace('_', "")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn member_per_ref(member: &PartMember) -> Option<String> {
    match member {
        PartMember::Attributed { member: inner, .. } => member_per_ref(inner),
        PartMember::Let {
            origin: Some(o), ..
        }
        | PartMember::Assign {
            origin: Some(o), ..
        }
        | PartMember::Require {
            origin: Some(o), ..
        } => origin_per_text(o),
        _ => None,
    }
}

fn origin_per_text(origin: &Origin) -> Option<String> {
    match &origin.target {
        OriginTarget::Text(text) => Some(text.clone()),
        OriginTarget::MultiText(items) => items.first().cloned(),
        OriginTarget::Expr(_) => None,
    }
}
