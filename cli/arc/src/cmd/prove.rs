use std::collections::BTreeMap;
use std::fmt::Write as _;

use arc_compiler::eval::limits_um;
use arc_compiler::prove::{Interval, ProofConfig, ProofExpr, ProofOutcome, export_lean4, prove_bound_with_report};
use arc_compiler::syntax::{BinaryOp, Expr, File, ItemKind, Stmt, TestDecl, UnaryOp, UnitExp, UnitExpr, UnitOp};
use arc_sys::fs::Fs;
use arc_kernel::units::{Dims, Quantity, parse_unit};

use crate::error::DriveError;
use crate::files::join_path;

type BoxExpr = Box<ProofExpr>;
struct Lowered { vars: Vec<String>, bounds: Vec<Interval>, expr: ProofExpr, strict: bool }
pub(crate) struct PropRow { pub file: String, pub prop: String, pub outcome: &'static str, pub boxes: usize, pub reason: String }

fn clean_id(raw: &str, fb: &str) -> String {
    let mut s: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if s.is_empty() { return fb.to_owned(); }
    if s.chars().next().is_some_and(|c| c.is_ascii_digit()) { s.insert(0, '_'); }
    s
}

fn unit_str(unit: &UnitExpr) -> String {
    let mut out = String::new();
    for (i, f) in unit.factors.iter().enumerate() {
        if i > 0 { out.push(if matches!(f.op, Some(UnitOp::Div)) { '/' } else { '*' }); }
        out.push_str(&f.symbol);
        match f.exp {
            Some(UnitExp::Int(n)) => { let _w = write!(&mut out, "^{n}"); }
            Some(UnitExp::Frac(n, d)) => { let _w = write!(&mut out, "^({n}/{d})"); }
            None => {}
        }
    }
    out
}

fn num(raw: &str) -> Result<f64, String> {
    let v = raw.replace('_', "").parse::<f64>().map_err(|e| format!("bad num `{raw}`: {e}"))?;
    v.is_finite().then_some(v).ok_or_else(|| format!("non-finite `{raw}`"))
}

fn const_band(expr: &Expr) -> Result<(Quantity, f64, f64), String> {
    match expr {
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => const_band(inner),
        Expr::Fit { value, fit, .. } => {
            let q = qty(value)?;
            if !fit.shaft.is_empty() {
                return Err("paired fit has no single limit band".to_owned());
            }
            if q.dims != Dims::LENGTH {
                return Err("fit requires a length".to_owned());
            }
            let (hi_um, lo_um) = limits_um(q.base * 1e3, &fit.hole)
                .ok_or_else(|| format!("ISO 286 has no limits for `{}`", fit.hole))?;
            Ok((q, q.base + lo_um * 1e-6, q.base + hi_um * 1e-6))
        }
        Expr::Tolerance { value, tol, .. } => {
            let q = qty(value)?;
            let half = if tol.is_percent {
                let p = qty(&tol.delta)?;
                if !p.dims.is_dimensionless() {
                    return Err("percent tolerance must be dimensionless".to_owned());
                }
                q.base.abs() * (p.base / 100.0)
            } else {
                let d = qty(&tol.delta)?;
                let _ = same_dim(q.dims, d.dims)?;
                d.base
            };
            if !half.is_finite() || half < 0.0 {
                return Err("invalid tolerance delta".to_owned());
            }
            Ok((q, q.base - half, q.base + half))
        }
        Expr::AsymTolerance { base, upper, lower, .. } => {
            let (q, u, l) = (qty(base)?, qty(upper)?, qty(lower)?);
            let _ = same_dim(q.dims, u.dims)?;
            let _ = same_dim(q.dims, l.dims)?;
            if u.base < l.base {
                return Err("upper tolerance below lower tolerance".to_owned());
            }
            Ok((q, q.base + l.base, q.base + u.base))
        }
        _ => {
            let q = qty(expr)?;
            Ok((q, q.base, q.base))
        }
    }
}

fn qty(expr: &Expr) -> Result<Quantity, String> {
    let es = |e: arc_kernel::units::UnitError| e.to_string();
    match expr {
        Expr::Field { target, name, .. } if matches!(name.as_str(), "min" | "max" | "nominal") => {
            let (q, lo, hi) = const_band(target)?;
            let val = match name.as_str() {
                "min" => lo,
                "max" => hi,
                _ => q.base,
            };
            Quantity::new(val, q.dims, q.is_affine).map_err(es)
        }
        Expr::Int { raw, .. } | Expr::Float { raw, .. } => Quantity::dimensionless(num(raw)?).map_err(es),
        Expr::Quantity { raw, unit, .. } => Quantity::from_unit(num(raw)?, &parse_unit(&unit_str(unit)).map_err(es)?).map_err(es),
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => qty(inner),
        Expr::Unary { op: UnaryOp::Neg, expr: i, .. } => {
            let q = qty(i)?;
            Quantity::new(-q.base, q.dims, q.is_affine).map_err(es)
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let (l, r) = (qty(lhs)?, qty(rhs)?);
            match op {
                BinaryOp::Add => l.checked_add(r),
                BinaryOp::Sub => l.checked_sub(r),
                BinaryOp::Mul => l.checked_mul(r),
                BinaryOp::Div => l.checked_div(r),
                _ => return Err("unsupported const op".to_owned()),
            }.map_err(es)
        }
        _ => Err("non-const bound".to_owned()),
    }
}

fn same_dim(a: Dims, b: Dims) -> Result<Dims, String> {
    (a == b).then_some(a).ok_or_else(|| format!("dim mismatch: {a} vs {b}"))
}

fn lower_arith(expr: &Expr, vars: &BTreeMap<String, (usize, Dims)>) -> Result<(ProofExpr, Dims), String> {
    let ov = || "dim overflow".to_owned();
    match expr {
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => lower_arith(inner, vars),
        Expr::Ident { name, .. } => vars.get(name).map(|&(i, d)| (ProofExpr::Var(i), d)).ok_or_else(|| format!("unknown `{name}`")),
        Expr::Int { .. } | Expr::Float { .. } | Expr::Quantity { .. } => { let q = qty(expr)?; Ok((ProofExpr::Const(q.base), q.dims)) }
        Expr::Field { name, .. } if matches!(name.as_str(), "min" | "max" | "nominal") => {
            let q = qty(expr)?;
            Ok((ProofExpr::Const(q.base), q.dims))
        }
        Expr::Unary { op: UnaryOp::Neg, expr: i, .. } => { let (e, d) = lower_arith(i, vars)?; Ok((ProofExpr::Sub(BoxExpr::new(ProofExpr::Const(0.0)), BoxExpr::new(e)), d)) }
        Expr::Binary { op, lhs, rhs, .. } => {
            let ((le, ld), (re, rd)) = (lower_arith(lhs, vars)?, lower_arith(rhs, vars)?);
            let (lb, rb) = (BoxExpr::new(le), BoxExpr::new(re));
            match op {
                BinaryOp::Add => Ok((ProofExpr::Add(lb, rb), same_dim(ld, rd)?)),
                BinaryOp::Sub => Ok((ProofExpr::Sub(lb, rb), same_dim(ld, rd)?)),
                BinaryOp::Mul => Ok((ProofExpr::Mul(lb, rb), ld.checked_mul(rd).ok_or_else(ov)?)),
                BinaryOp::Div => Ok((ProofExpr::Div(lb, rb), ld.checked_div(rd).ok_or_else(ov)?)),
                BinaryOp::Pow => match *rb { ProofExpr::Const(x) if rd.is_dimensionless() && x.to_bits() == 2.0_f64.to_bits() => Ok((ProofExpr::Pow2(lb), ld.checked_pow_int(2).ok_or_else(ov)?)), _ => Err("only ^ 2 supported".to_owned()) },
                _ => Err("unsupported op".to_owned()),
            }
        }
        Expr::Call { callee, args, .. } => {
            let Expr::Ident { name, .. } = callee.as_ref() else { return Err("unsupported call".to_owned()); };
            match (name.as_str(), args.as_slice()) {
                ("sqrt", [a]) => {
                    let (e, d) = lower_arith(a, vars)?;
                    Ok((ProofExpr::Sqrt(BoxExpr::new(e)), d.checked_nth_root(2).ok_or_else(|| format!("non-square dim: {d}"))?))
                }
                ("min", [a, b]) | ("max", [a, b]) => {
                    let ((ea, da), (eb, db)) = (lower_arith(a, vars)?, lower_arith(b, vars)?);
                    let d = same_dim(da, db)?;
                    let (ab, bb) = (BoxExpr::new(ea), BoxExpr::new(eb));
                    Ok((if name == "min" { ProofExpr::Min(ab, bb) } else { ProofExpr::Max(ab, bb) }, d))
                }
                _ => Err(format!("unsupported call `{name}`")),
            }
        }
        _ => Err("unsupported expr".to_owned()),
    }
}

fn lower_prop(p: &TestDecl) -> Result<Lowered, String> {
    let (mut names, mut bounds, mut map) = (Vec::with_capacity(p.params.len()), Vec::with_capacity(p.params.len()), BTreeMap::new());
    for (idx, param) in p.params.iter().enumerate() {
        let Some(domain) = param.domain.as_ref() else { return Err(format!("unbounded `{}`", param.name)); };
        let mut dom = domain;
        while let Expr::Paren { inner, .. } = dom { dom = inner.as_ref(); }
        let Expr::Range { start, end, .. } = dom else { return Err(format!("unsupported domain `{}`", param.name)); };
        let (lo, hi) = (qty(start)?, qty(end)?);
        let dim = same_dim(lo.dims, hi.dims)?;
        let iv = Interval::new(lo.base, hi.base).map_err(|e| e.to_string())?;
        if !iv.is_finite() { return Err(format!("non-finite domain `{}`", param.name)); }
        names.push(param.name.clone());
        bounds.push(iv);
        let _ = map.insert(param.name.clone(), (idx, dim));
    }
    let [Stmt::Expr { expr, .. } | Stmt::Require { expr, .. }] = p.body.as_slice() else { return Err("body is not one rule".to_owned()); };
    let mut body = expr;
    loop {
        match body {
            Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => body = inner.as_ref(),
            Expr::Block { stmts, tail: Some(inner), .. } if stmts.is_empty() => body = inner.as_ref(),
            _ => break,
        }
    }
    let Expr::Binary { op, lhs, rhs, .. } = body else { return Err("body not an inequality".to_owned()); };
    let (strict, is_le) = match op {
        BinaryOp::Le => (false, true), BinaryOp::Lt => (true, true),
        BinaryOp::Ge => (false, false), BinaryOp::Gt => (true, false),
        _ => return Err("body must use <=, <, >=, or >".to_owned()),
    };
    let ((le, ld), (re, rd)) = (lower_arith(lhs, &map)?, lower_arith(rhs, &map)?);
    let _ = same_dim(ld, rd)?;
    let expr = if is_le { ProofExpr::Le(BoxExpr::new(le), BoxExpr::new(re)) } else { ProofExpr::Ge(BoxExpr::new(le), BoxExpr::new(re)) };
    Ok(Lowered { vars: names, bounds, expr, strict })
}

pub(crate) fn prove_prop(
    fs: &mut dyn Fs,
    file: &str,
    p: &TestDecl,
    export_lean: Option<&str>,
    lean_files: &mut Vec<String>,
) -> Result<PropRow, DriveError> {
    let row = |outcome, boxes, reason| PropRow { file: file.to_owned(), prop: p.name.clone(), outcome, boxes, reason };
    let l = match lower_prop(p) {
        Ok(l) => l,
        Err(reason) => return Ok(row("unsupported", 0, reason)),
    };
    let rep = prove_bound_with_report(&l.expr, &l.bounds, &ProofConfig::default());
    let (outcome, reason) = match rep.outcome {
        ProofOutcome::Proved if l.strict && !rep.min_margin_lo.is_some_and(|m| m > 0.0) => ("unknown", "strict inequality touches boundary".to_owned()),
        ProofOutcome::Proved => ("proved", String::new()),
        ProofOutcome::Counterexample(_) => ("counterexample", String::new()),
        ProofOutcome::Unknown(_) => ("unknown", String::new()),
    };
    if let Some(dir) = export_lean && outcome == "proved" {
        let name = clean_id(&p.name, "prop");
        let ps: Vec<String> = l.vars.iter().enumerate().map(|(i, n)| clean_id(n, &format!("x{i}"))).collect();
        let refs: Vec<&str> = ps.iter().map(String::as_str).collect();
        let dest = join_path(dir, &format!("{name}.lean"));
        fs.write_atomic(&dest, export_lean4(&name, &refs, &l.expr, &l.bounds)?.as_bytes())?;
        lean_files.push(dest);
    }
    Ok(row(outcome, rep.boxes_checked, reason))
}

pub(crate) fn props(file: &File) -> impl Iterator<Item = &TestDecl> {
    file.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Test(p) if !p.params.is_empty() => Some(p),
        _ => None,
    })
}
