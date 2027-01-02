use crate::prove::error::ProveError;
use crate::prove::expr::ProofExpr;
use crate::prove::interval::Interval;

const LEAN4_KEYWORDS: &[&str] = &[
    "by", "def", "else", "end", "exists", "forall", "fun", "have", "if", "import", "in",
    "let", "match", "namespace", "section", "show", "sorry", "then", "theorem", "where",
];

fn validate_ident(name: &str) -> Result<(), ProveError> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(ProveError::InvalidIdentifier(name.to_owned()));
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(ProveError::InvalidIdentifier(name.to_owned()));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(ProveError::InvalidIdentifier(name.to_owned()));
    }
    if LEAN4_KEYWORDS.contains(&name) {
        return Err(ProveError::InvalidIdentifier(name.to_owned()));
    }
    Ok(())
}

fn format_real(val: f64) -> Result<String, ProveError> {
    if !val.is_finite() {
        return Err(ProveError::NonFiniteBound);
    }
    let clean = if val == 0.0 { 0.0 } else { val };
    let text = format!("{clean}");
    if text.contains('.') || text.contains('e') || text.contains('E') {
        Ok(format!("({text} : Real)"))
    } else {
        Ok(format!("({text}.0 : Real)"))
    }
}

fn render_expr(expr: &ProofExpr, var_names: &[&str]) -> Result<String, ProveError> {
    match expr {
        ProofExpr::Var(idx) => var_names
            .get(*idx)
            .map(|s| (*s).to_owned())
            .ok_or(ProveError::VarOutOfBounds {
                index: *idx,
                count: var_names.len(),
            }),
        ProofExpr::Const(val) => format_real(*val),
        ProofExpr::Add(a, b) => Ok(format!(
            "({} + {})",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        )),
        ProofExpr::Sub(a, b) => Ok(format!(
            "({} - {})",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        )),
        ProofExpr::Mul(a, b) => Ok(format!(
            "({} * {})",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        )),
        ProofExpr::Div(a, b) => Ok(format!(
            "({} / {})",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        )),
        ProofExpr::Pow2(a) => Ok(format!("(({}) ^ 2)", render_expr(a, var_names)?)),
        ProofExpr::Sqrt(a) => Ok(format!("Real.sqrt ({})", render_expr(a, var_names)?)),
        ProofExpr::Min(a, b) => Ok(format!(
            "min ({}) ({})",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        )),
        ProofExpr::Max(a, b) => Ok(format!(
            "max ({}) ({})",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        )),
        ProofExpr::Le(a, b) => Ok(format!(
            "({} <= {})",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        )),
        ProofExpr::Ge(a, b) => Ok(format!(
            "({} >= {})",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        )),
    }
}

pub fn export_lean4(
    theorem_name: &str,
    var_names: &[&str],
    expr: &ProofExpr,
    box_bounds: &[Interval],
) -> Result<String, ProveError> {
    validate_ident(theorem_name)?;
    if var_names.len() != box_bounds.len() {
        return Err(ProveError::VarNameCountMismatch {
            names: var_names.len(),
            dims: box_bounds.len(),
        });
    }
    for &name in var_names {
        validate_ident(name)?;
    }

    let mut out = String::new();
    out.push_str(&format!("theorem {theorem_name}\n"));
    for name in var_names {
        out.push_str(&format!("  ({name} : Real)\n"));
    }
    for (name, iv) in var_names.iter().zip(box_bounds.iter()) {
        let lo = format_real(iv.lo())?;
        let hi = format_real(iv.hi())?;
        out.push_str(&format!("  (h_{name} : {lo} <= {name} ∧ {name} <= {hi})\n"));
    }

    let goal = match expr {
        ProofExpr::Le(a, b) => format!(
            "{} <= {}",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        ),
        ProofExpr::Ge(a, b) => format!(
            "{} >= {}",
            render_expr(a, var_names)?,
            render_expr(b, var_names)?
        ),
        other => format!("{} >= (0.0 : Real)", render_expr(other, var_names)?),
    };
    out.push_str(&format!("  : {goal} := by\n  sorry\n"));
    Ok(out)
}
