use crate::syntax::{Contract, Expr, Span, TraitField, TypeExpr, format_expr};

use crate::eval::engine::expr::Evaluator;
use crate::eval::env::{LayerRef, Scope};
use crate::eval::error::EvalError;
use crate::eval::text::plain;
use crate::eval::value::Value;

const MOST: usize = 6;

fn chain(expr: &Expr) -> bool {
    match expr {
        Expr::Ident { .. } | Expr::SelfRef { .. } => true,
        Expr::Field { target, .. } => chain(target),
        _ => false,
    }
}

fn read_in<'e>(expr: &'e Expr, out: &mut Vec<&'e Expr>) {
    match expr {
        Expr::Call { args, .. } => args.iter().for_each(|arg| read_in(arg, out)),
        one if chain(one) => out.push(one),
        other => other.each_child(&mut |child| read_in(child, out)),
    }
}

impl Evaluator {
    pub(crate) fn rule_said(
        &mut self,
        scope: &mut Scope,
        expr: &Expr,
        message: Option<&str>,
    ) -> Result<String, EvalError> {
        let written = message.map(|text| self.rule_text(scope, text)).transpose()?;
        if let Some(text) = written.as_ref().filter(|text| message != Some(text.as_str())) {
            return Ok(text.clone());
        }
        let mut read = Vec::new();
        read_in(expr, &mut read);
        let mut values: Vec<String> = Vec::new();
        for one in read {
            let known = self.eval_expr(scope, one).ok().as_ref().and_then(plain);
            let shown = known.map(|value| format!("`{}` = {value}", format_expr(one)));
            if let Some(shown) = shown.filter(|shown| values.len() < MOST && !values.contains(shown)) {
                values.push(shown);
            }
        }
        let rule = written.unwrap_or_else(|| format!("`{}` must hold", format_expr(expr)));
        Ok(if values.is_empty() {
            rule
        } else {
            format!("{rule}, with {}", values.join(", "))
        })
    }

    pub(crate) fn meets(
        &mut self,
        scope: &mut Scope,
        expr: &Expr,
        message: Option<&str>,
        span: Span,
    ) -> Result<(), EvalError> {
        if self.eval_expr(scope, expr)?.as_bool()? {
            return Ok(());
        }
        let message = self.rule_said(scope, expr, message)?;
        Err(self.refuse(scope, message, span))
    }

    fn refuse(&mut self, scope: &Scope, message: String, span: Span) -> EvalError {
        let error = EvalError::InvariantFailed {
            path: scope.path.clone(),
            message,
        };
        self.keep(&error, scope.home, span);
        error
    }

    pub(crate) fn header_fault(&mut self, scope: &Scope, rules: &[Contract]) -> Option<EvalError> {
        rules.iter().find_map(|rule| {
            let mut scope = scope.clone();
            match self.meets(&mut scope, &rule.expr, rule.message.as_deref(), rule.span) {
                Err(error @ EvalError::InvariantFailed { .. }) => Some(error),
                _ => None,
            }
        })
    }

    pub(crate) fn meets_type(
        &mut self,
        scope: &Scope,
        ty: &TypeExpr,
        value: &Value,
        name: &str,
        span: Span,
    ) -> Result<(), EvalError> {
        match self.type_fault(scope, scope.home, ty, value)? {
            Some(wants) => Err(self.refuse(scope, format!("{name} {wants}"), span)),
            None => Ok(()),
        }
    }

    pub(crate) fn type_fault(
        &mut self,
        scope: &Scope,
        home: usize,
        ty: &TypeExpr,
        value: &Value,
    ) -> Result<Option<String>, EvalError> {
        let TypeExpr::Path { path, args, .. } = ty else {
            return Ok(None);
        };
        let Some(name) = path.segments.last() else {
            return Ok(None);
        };
        if let (Value::List(items), [each]) = (value, args.as_slice())
            && name == "List"
        {
            for item in items {
                if let Some(wants) = self.type_fault(scope, home, each, item)? {
                    return Ok(Some(wants));
                }
            }
            return Ok(None);
        }
        let Some((at, known)) = self.program.find_type(home, name) else {
            return Ok(None);
        };
        if let Some(rule) = &known.refinement {
            let mut own = scope.child_call(at, scope.path.clone(), scope.depth);
            let _ = own.locals.insert("self".to_owned(), value.clone());
            if !self.eval_expr(&mut own, rule)?.as_bool()? {
                let shown = plain(value).map_or_else(String::new, |value| format!("is {value}, and "));
                return Ok(Some(format!("{shown}`{}` asks for `{}`", known.name, format_expr(rule))));
            }
        }
        self.type_fault(scope, at, &known.ty, value)
    }
    pub(crate) fn offered(
        &mut self,
        scope: &Scope,
        layer: &LayerRef,
        name: &str,
        value: Value,
    ) -> Result<Value, EvalError> {
        let home = self.program.layer_trait(layer.home, &layer.name);
        let wanted = home.and_then(|home| {
            let module = self.program.modules.get(home.module)?;
            module.traits.get(&home.name)?.fields.iter().find_map(|field| match field {
                TraitField::Field { name: known, ty, span } if known == name => Some((home.module, ty.clone(), *span)),
                _ => None,
            })
        });
        if let Some((home, ty, span)) = wanted
            && let Some(wants) = self.type_fault(scope, home, &ty, &value)?
        {
            return Err(self.refuse(scope, format!("`{name}` of `{}` {wants}", layer.name), span));
        }
        Ok(value)
    }

    pub(crate) fn port_faults(
        &mut self,
        scope: &mut Scope,
        kind: &str,
        given: &[Expr],
    ) -> Result<Vec<String>, EvalError> {
        let Some((at, port)) = self.program.find_port(scope.home, kind) else {
            return Ok(Vec::new());
        };
        let mut home = scope.child_call(at, scope.path.clone(), scope.depth);
        let mut out = Vec::new();
        for (index, field) in port.fields.iter().enumerate() {
            let value = match (given.get(index), &field.default) {
                (Some(own), _) => self.eval_expr(scope, own)?,
                (None, Some(usual)) => self.eval_expr(&mut home, usual)?,
                (None, None) => continue,
            };
            let wants = self.type_fault(scope, at, &field.ty, &value)?;
            out.extend(wants.map(|wants| format!("`{}` {wants}", field.name)));
        }
        Ok(out)
    }
}
