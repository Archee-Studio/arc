use std::collections::BTreeMap;
use std::fmt::Write as _;

use arc_compiler::eval::{EvalConfig, Evaluator, Program, Scope, Value};
use arc_compiler::lint::{LintConfig, lint_named_file};
use arc_compiler::prove::{Interval, ProofConfig, ProofExpr, ProofOutcome, export_lean4, prove_bound_with_report};
use arc_compiler::syntax::{BinaryOp, Expr, ItemKind, PropDecl, UnaryOp, UnitExp, UnitExpr, UnitOp, parse};
use arc_sys::fs::Fs;
use arc_sys::io::Severity;
use arc_kernel::units::{Dims, Quantity, parse_unit};

use crate::args::GlobalOpts;
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{
    collect_arcl_files, join_path, read_source_with_embedded, read_utf8, resolve_primary_arcl,
};
use crate::render::{CliOutput, OutputFormat, json_escape};

pub use crate::verify::geom::{VerifyOpts, cmd_verify};

type BoxExpr = Box<ProofExpr>;
struct Lowered { vars: Vec<String>, bounds: Vec<Interval>, expr: ProofExpr, strict: bool }
struct PropRow { prop: String, outcome: &'static str, boxes: usize, reason: String }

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

fn qty(expr: &Expr) -> Result<Quantity, String> {
    let es = |e: arc_kernel::units::UnitError| e.to_string();
    match expr {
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

fn lower_prop(p: &PropDecl) -> Result<Lowered, String> {
    let (mut names, mut bounds, mut map) = (Vec::with_capacity(p.params.len()), Vec::with_capacity(p.params.len()), BTreeMap::new());
    for (idx, param) in p.params.iter().enumerate() {
        let Some(mut dom) = param.domain.as_ref() else { return Err(format!("unbounded `{}`", param.name)); };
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
    let mut body = &p.body;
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

fn parse_err_out(file: &str, source: &str, errors: &[arc_compiler::syntax::ParseError], g: &GlobalOpts) -> CliOutput {
    let mut errs = String::new();
    for e in errors {
        let (l, c) = e.span.line_col(source);
        let _w = writeln!(&mut errs, "{file}:{l}:{c}: error[PARSE]: {}", e.message);
    }
    let out = if g.format == OutputFormat::Json { format!("{{\"ok\":false,\"file\":{},\"parse_errors\":{}}}\n", json_escape(file), errors.len()) } else { String::new() };
    CliOutput::fail(EXIT_FAIL, out, errs)
}
pub fn cmd_prove(fs: &mut dyn Fs, path: Option<&str>, export_lean: Option<&str>, strict_assumptions: bool, global: &GlobalOpts) -> Result<CliOutput, DriveError> {
    let file = resolve_primary_arcl(fs, path)?;
    let source = read_utf8(fs, &file)?;
    let parsed = parse(&source);
    if !parsed.errors.is_empty() { return Ok(parse_err_out(&file, &source, &parsed.errors, global)); }
    let (mut assumption_errs, mut failed) = (Vec::new(), false);
    if strict_assumptions {
        for f in &lint_named_file(&file, &source, &LintConfig::strict_release()).findings {
            if f.diagnostic.severity == Severity::Error { failed = true; assumption_errs.push(format!("{file}: error[{}]: {}", f.rule.code(), f.diagnostic.message)); }
        }
    }
    let (mut rows, mut lean_files) = (Vec::new(), Vec::new());
    for item in &parsed.file.items {
        let ItemKind::Prop(p) = &item.kind else { continue; };
        let l = match lower_prop(p) { Ok(l) => l, Err(reason) => { rows.push(PropRow { prop: p.name.clone(), outcome: "unsupported", boxes: 0, reason }); continue; } };
        let rep = prove_bound_with_report(&l.expr, &l.bounds, &ProofConfig::default());
        let (outcome, reason) = match rep.outcome {
            ProofOutcome::Proved if l.strict && !rep.min_margin_lo.is_some_and(|m| m > 0.0) => ("unknown", "strict inequality touches boundary".to_owned()),
            ProofOutcome::Proved => ("proved", String::new()),
            ProofOutcome::Counterexample(_) => { failed = true; ("counterexample", String::new()) }
            ProofOutcome::Unknown(_) => ("unknown", String::new()),
        };
        rows.push(PropRow { prop: p.name.clone(), outcome, boxes: rep.boxes_checked, reason });
        if let Some(dir) = export_lean && matches!(rep.outcome, ProofOutcome::Proved) && outcome == "proved" {
            let name = clean_id(&p.name, "prop");
            let ps: Vec<String> = l.vars.iter().enumerate().map(|(i, n)| clean_id(n, &format!("x{i}"))).collect();
            let refs: Vec<&str> = ps.iter().map(String::as_str).collect();
            let dest = join_path(dir, &format!("{name}.lean"));
            fs.write_atomic(&dest, export_lean4(&name, &refs, &l.expr, &l.bounds)?.as_bytes())?;
            lean_files.push(dest);
        }
    }

    let errs = if assumption_errs.is_empty() { String::new() } else { format!("{}\n", assumption_errs.join("\n")) };
    let code = if failed { EXIT_FAIL } else { 0 };
    if global.format == OutputFormat::Json {
        let items: Vec<String> = rows.iter().map(|r| {
            let ex = if r.reason.is_empty() { String::new() } else { format!(",\"reason\":{}", json_escape(&r.reason)) };
            format!("{{\"prop\":{},\"outcome\":{},\"boxes_checked\":{}{ex}}}", json_escape(&r.prop), json_escape(r.outcome), r.boxes)
        }).collect();
        let lj: Vec<String> = lean_files.iter().map(|p| json_escape(p)).collect();
        let aj: Vec<String> = assumption_errs.iter().map(|m| json_escape(m)).collect();
        return Ok(CliOutput::fail(code, format!("{{\"ok\":{},\"file\":{},\"proofs\":[{}],\"lean_files\":[{}],\"assumption_errors\":[{}]}}\n", !failed, json_escape(&file), items.join(","), lj.join(","), aj.join(",")), errs));
    }
    let mut out = format!("prove {file}: {} obligation(s)\n", rows.len());
    for r in rows { let sfx = if r.reason.is_empty() { String::new() } else { format!(": {}", r.reason) }; let _w = writeln!(&mut out, "  {}: {} ({} box{sfx})", r.prop, r.outcome, r.boxes); }
    for lf in lean_files { let _w = writeln!(&mut out, "  lean: {lf}"); }
    Ok(CliOutput::fail(code, out, errs))
}

pub fn cmd_test(fs: &dyn Fs, paths: &[String], filter: Option<&str>, seed: u64, replay: Option<&str>, fail_fast: bool, global: &GlobalOpts) -> Result<CliOutput, DriveError> {
    let files = collect_arcl_files(fs, paths)?;
    if files.is_empty() { return Err(DriveError::MissingFile("no .arcl files to test".to_owned())); }
    let cfg = EvalConfig::default();
    let (mut passed, mut failed, mut pfail, mut stop) = (0_usize, 0_usize, false, false);
    let (mut details, mut errs) = (Vec::new(), String::new());
    for file in &files {
        let source = read_utf8(fs, file)?;
        let parsed = parse(&source);
        if !parsed.errors.is_empty() {
            pfail = true;
            for e in &parsed.errors { let (l, c) = e.span.line_col(&source); let _w = writeln!(&mut errs, "{file}:{l}:{c}: error[PARSE]: {}", e.message); }
            if fail_fast { break; }
            continue;
        }
        let read = |p: &str| read_source_with_embedded(fs, p);
        let prog = match Program::load(file, &read) { Ok(p) => p, Err(err) => { pfail = true; let _w = writeln!(&mut errs, "{file}: error[EVAL]: {err}"); if fail_fast { break; } continue; } };
        for item in &parsed.file.items {
            let ItemKind::Test(t) = &item.kind else { continue; };
            if filter.is_some_and(|f| !t.name.contains(f)) { continue; }
            let block = Expr::Block { stmts: t.body.clone(), tail: None, span: t.span };
            let (mut ev, mut sc) = (Evaluator::of(prog.clone(), cfg), Scope::root(format!("{file}::{}", t.name)));
            let (ok, reason) = match ev.eval_expr(&mut sc, &block) {
                Ok(Value::Bool(true)) => (true, String::new()),
                Ok(Value::Bool(false)) => (false, "invariant evaluated to false".to_owned()),
                Ok(v) => (false, format!("expected bool, got {}", v.kind_name())),
                Err(e) => (false, e.to_string()),
            };
            if ok { passed = passed.saturating_add(1); } else { failed = failed.saturating_add(1); }
            details.push((file.clone(), t.name.clone(), ok, reason));
            if !ok && fail_fast { stop = true; break; }
        }
        if stop { break; }
    }

    let any_fail = failed > 0 || pfail;
    let code = if any_fail { EXIT_FAIL } else { 0 };
    let tok = replay.map_or_else(|| format!("seed:{seed}"), str::to_owned);
    if global.format == OutputFormat::Json {
        let items: Vec<String> = details.iter().map(|(f, n, ok, r)| {
            format!("{{\"file\":{},\"name\":{},\"ok\":{ok},\"reason\":{}}}", json_escape(f), json_escape(n), json_escape(r))
        }).collect();
        return Ok(CliOutput::fail(code, format!("{{\"ok\":{},\"files\":{},\"passed\":{passed},\"failed\":{failed},\"replay\":{},\"tests\":[{}]}}\n", !any_fail, files.len(), json_escape(&tok), items.join(",")), errs));
    }
    let head = if files.len() == 1 { files.first().map(String::as_str).unwrap_or(".").to_owned() } else { format!("{} files", files.len()) };
    let mut out = format!("test {head} (replay {tok}): {passed} passed, {failed} failed\n");
    for (f, n, ok, r) in details {
        let (lbl, q) = (if ok { "ok" } else { "FAIL" }, if files.len() > 1 { format!("{f}::{n}") } else { n });
        if r.is_empty() { let _w = writeln!(&mut out, "  [{lbl}] {q}"); } else { let _w = writeln!(&mut out, "  [{lbl}] {q}: {r}"); }
    }
    Ok(CliOutput::fail(code, out, errs))
}

#[cfg(test)]
mod tests {
    use super::{cmd_prove, cmd_test};
    use crate::args::GlobalOpts;
    use crate::error::EXIT_FAIL;
    use crate::render::OutputFormat;
    use arc_sys::fs::{Fs, MemFs};

    fn jo() -> GlobalOpts { GlobalOpts { format: OutputFormat::Json, ..GlobalOpts::default() } }

    #[test]
    fn prove_honesty_and_empty() -> Result<(), String> {
        let mut fs = MemFs::new();
        let src = "arcl 0.1.0\npub prop ok_p(w: Length in 1 mm..10 mm) { w > 0 mm }\npub prop bad_p(w: Length in 1 mm..10 mm) { w > 5 mm }\npub prop unk_s(w: Length in 0 mm..5 mm) { w > 0 mm }\npub prop u_call(x: Ratio in 0..1) { sin(x) <= 1 }\npub prop u_unb(x: Ratio) { x >= 0 }\npub prop u_dim(w: Length in 1 mm..10 mm) { w > 0 s }\n";
        fs.write_atomic("p.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = cmd_prove(&mut fs, Some("p.arcl"), Some("lean"), false, &jo()).map_err(|e| e.to_string())?;
        if out.exit_code != EXIT_FAIL { return Err(format!("exit {}", out.exit_code)); }
        for n in ["\"ok_p\",\"outcome\":\"proved\"", "\"bad_p\",\"outcome\":\"counterexample\"", "\"unk_s\",\"outcome\":\"unknown\"", "\"u_call\",\"outcome\":\"unsupported\",\"boxes_checked\":0", "\"u_unb\",\"outcome\":\"unsupported\",\"boxes_checked\":0", "\"u_dim\",\"outcome\":\"unsupported\",\"boxes_checked\":0"] {
            if !out.stdout.contains(n) { return Err(format!("missing {n} in {}", out.stdout)); }
        }
        let lean = String::from_utf8(fs.read("lean/ok_p.lean").map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if !lean.contains("(w : Real)") || !lean.contains("0.001") || !lean.contains("0.01") { return Err(lean); }
        fs.write_atomic("e.arcl", b"arcl 0.1.0\npub part P() {}\n").map_err(|e| e.to_string())?;
        let e = cmd_prove(&mut fs, Some("e.arcl"), None, false, &jo()).map_err(|e| e.to_string())?;
        if e.exit_code != 0 || !e.stdout.contains("\"proofs\":[]") { return Err(e.stdout); }
        Ok(())
    }

    #[test]
    fn test_lets_and_errors() -> Result<(), String> {
        let mut fs = MemFs::new();
        let src = "arcl 0.1.0\ntest \"ok\" {\n let a = 2 mm\n let b = 3 mm\n invariant a + b == 5 mm, \"sum\"\n}\ntest \"err\" {\n invariant missing > 0, \"bad\"\n}\ntest \"nb\" {\n invariant 42, \"bad\"\n}\n";
        fs.write_atomic("t.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = cmd_test(&fs, &["t.arcl".to_owned()], None, 0, None, false, &jo()).map_err(|e| e.to_string())?;
        if out.exit_code != EXIT_FAIL || !out.stdout.contains("\"passed\":1,\"failed\":2") { return Err(out.stdout); }
        Ok(())
    }

    #[test]
    fn test_resolves_embedded_std_and_norms() -> Result<(), String> {
        let mut fs = MemFs::new();
        let src = "arcl 0.1.0\nuse std.mcad.fasteners.key.{key_for, key_width}\nuse pkg.norms.iso.iso.{IsoTolClass}\ntest \"std_key\" {\n invariant key_width(key_for(40 mm)) == 12 mm, \"key\"\n}\n";
        fs.write_atomic("design/verify.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = cmd_test(&fs, &["design/verify.arcl".to_owned()], None, 0, None, false, &jo()).map_err(|e| e.to_string())?;
        if out.exit_code != 0 || !out.stdout.contains("\"passed\":1,\"failed\":0") { return Err(format!("{}{}", out.stdout, out.stderr)); }
        Ok(())
    }
}