use crate::syntax::{BinaryOp, Expr, Path, Span, Stmt, UnaryOp};
use arc_kernel::units::{Quantity, parse_unit};

use crate::eval::env::{EvalConfig, Scope};
use crate::eval::error::EvalError;
use crate::eval::engine::call::match_pattern;
use crate::eval::ops::{eval_binary, eval_unary};
use crate::eval::ops::lit::{
    eval_quantity_literal, parse_f64_literal, parse_i64_literal, unit_expr_to_string,
};
use crate::eval::ops::math::builtin_const;
use crate::eval::program::Program;
use crate::eval::value::{EvaluatedInvariant, FeaAnswer, Value, indexed_path};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Evaluator {
    pub program: Program,
    pub config: EvalConfig,
    pub steps: usize,
    pub fea: BTreeMap<String, Result<FeaAnswer, String>>,
    pub(crate) fault: Option<Fault>,
    pub(crate) trying: bool,
    pub(crate) broken: Vec<EvaluatedInvariant>,
}

#[derive(Debug)]
pub(crate) struct Fault {
    pub(crate) error: EvalError,
    pub(crate) inner: (usize, Span),
    pub(crate) own: Option<Span>,
}

impl Evaluator {
    #[must_use]
    pub fn new(file: &crate::syntax::File, config: EvalConfig) -> Self {
        Self::of(Program::single(file), config)
    }

    #[must_use]
    pub const fn of(program: Program, config: EvalConfig) -> Self {
        Self {
            program,
            config,
            steps: 0,
            fea: BTreeMap::new(),
            fault: None,
            trying: false,
            broken: Vec::new(),
        }
    }

    pub fn tick(&mut self) -> Result<(), EvalError> {
        self.steps = self.steps.saturating_add(1);
        if self.steps > self.config.max_steps {
            return Err(EvalError::StepLimit {
                steps: self.steps,
                max_steps: self.config.max_steps,
            });
        }
        Ok(())
    }

    pub fn resolve_name(&mut self, scope: &mut Scope, name: &str) -> Result<Value, EvalError> {
        self.tick()?;
        if let Some(val) = scope.locals.get(name) {
            return Ok(val.clone());
        }
        if let Some(val) = scope.memo.get(name) {
            return Ok(val.clone());
        }
        if scope.visiting.contains(name) {
            return Err(EvalError::CyclicBinding {
                name: name.to_owned(),
            });
        }
        if let Some(expr) = scope.lazy.get(name).cloned() {
            let prev_hint = scope.next_child_hint.take();
            scope.visiting.insert(name.to_owned());
            scope.next_child_hint = Some(name.to_owned());
            let nearer = scope
                .active_layers
                .split_off(scope.given_layers.min(scope.active_layers.len()));
            let result = self.eval_expr(scope, &expr);
            scope.active_layers.extend(nearer);
            scope.next_child_hint = prev_hint;
            scope.visiting.remove(name);
            let value = result?;
            let _ = scope.memo.insert(name.to_owned(), value.clone());
            return Ok(value);
        }
        if scope.unknowns.contains_key(name) {
            return Err(EvalError::Unsolved {
                part: scope.path.clone(),
                name: name.to_owned(),
                why: "it is read before an equation settles it".to_owned(),
            });
        }
        if let Some((layer, expr)) = self.lookup_layer_value(scope, name) {
            let visit_key = format!("layer::{}::{}::{name}", layer.home, layer.name);
            if scope.visiting.contains(&visit_key) {
                return Err(EvalError::CyclicBinding { name: visit_key });
            }
            scope.visiting.insert(visit_key.clone());
            let prev_hint = scope.next_child_hint.take();
            let home = core::mem::replace(&mut scope.home, layer.home);
            let result = self.eval_expr(scope, &expr);
            scope.home = home;
            scope.next_child_hint = prev_hint;
            scope.visiting.remove(&visit_key);
            return self.offered(scope, &layer, name, result?);
        }
        if let Some(val) = builtin_const(name) {
            return Ok(val);
        }
        Err(EvalError::UnknownName {
            name: name.to_owned(),
        })
    }

    pub(crate) fn keep(&mut self, error: &EvalError, home: usize, span: Span) {
        let own = (home == 0).then_some(span);
        match &mut self.fault {
            Some(known) if known.error == *error => known.own = known.own.or(own),
            fault => *fault = Some(Fault { error: error.clone(), inner: (home, span), own }),
        }
    }

    pub fn eval_expr(&mut self, scope: &mut Scope, expr: &Expr) -> Result<Value, EvalError> {
        let home = scope.home;
        let found = self.value_of(scope, expr);
        if let Err(error) = &found {
            self.keep(error, home, expr.span());
        }
        found
    }

    fn value_of(&mut self, scope: &mut Scope, expr: &Expr) -> Result<Value, EvalError> {
        self.tick()?;
        match expr {
            Expr::Int { raw, .. } => Ok(Value::Int(parse_i64_literal(raw)?)),
            Expr::Float { raw, .. } => Ok(Value::Qty(Quantity::dimensionless(parse_f64_literal(raw)?)?)),
            Expr::Quantity { raw, unit, .. } => Ok(Value::Qty(eval_quantity_literal(raw, unit)?)),
            Expr::Bool { value, .. } => Ok(Value::Bool(*value)),
            Expr::Str { value, .. } => self.eval_text(scope, value),
            Expr::RawStr { value, .. } => Ok(Value::Text(value.clone())),
            Expr::DotVariant { name, .. } => Ok(Value::Variant(name.clone())),
            Expr::Ident { name, .. } => self.resolve_name(scope, name),
            Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => self.eval_expr(scope, inner),
            Expr::Unary { op, expr, .. } => {
                if *op == UnaryOp::Neg
                    && let Expr::Quantity { raw, unit, .. } = expr.as_ref()
                {
                    let val = -parse_f64_literal(raw)?;
                    let unit_str = unit_expr_to_string(unit);
                    let parsed_unit = parse_unit(&unit_str)?;
                    return Ok(Value::Qty(Quantity::from_unit(val, &parsed_unit)?));
                }
                let prev_hint = scope.next_child_hint.take();
                let val = self.eval_expr(scope, expr)?;
                scope.next_child_hint = prev_hint;
                eval_unary(*op, val)
            }
            Expr::Binary { op, lhs, rhs, .. } => self.eval_binary_expr(scope, *op, lhs, rhs),
            Expr::Pipe { lhs, rhs, .. } => self.eval_pipe(scope, lhs, rhs),
            Expr::Tolerance { value, tol, .. } => self.eval_tolerance(scope, value, &tol.delta, tol.is_percent),
            Expr::AsymTolerance {
                base,
                upper,
                lower,
                ..
            } => self.eval_asym_tolerance(scope, base, upper, lower),
            Expr::Anchor { target, anchor, .. } => self.eval_anchor(scope, target, anchor),
            Expr::Range {
                start,
                end,
                inclusive,
                ..
            } => self.eval_range(scope, start, end, *inclusive),
            Expr::Field { target, name, .. } => self.eval_field(scope, target, name),
            Expr::Index { target, index, .. } => self.eval_index(scope, target, index),
            Expr::Call {
                callee,
                args,
                arg_names,
                ..
            } => self.eval_call(scope, callee, args, arg_names),
            Expr::List { items, .. } | Expr::Tuple { items, .. } => self.eval_list(scope, items),
            Expr::Block { stmts, tail, .. } => self.eval_block(scope, stmts, tail.as_deref()),
            Expr::Provide { layers, body, .. } => self.eval_provide(scope, layers, body),
            Expr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => self.eval_if(scope, cond, then_branch, else_branch.as_deref()),
            Expr::Match { scrutinee, arms, .. } => self.eval_match(scope, scrutinee, arms),
            Expr::For {
                var,
                pattern,
                iter,
                filter,
                body,
                ..
            } => self.eval_for(scope, var, pattern.as_ref(), iter, filter.as_deref(), body),
            Expr::Fit { value, fit, .. } => {
                let size = self.eval_expr(scope, value)?.as_qty()?;
                Ok(Value::Fitted {
                    size,
                    hole: fit.hole.clone(),
                    shaft: fit.shaft.clone(),
                })
            }
            Expr::Placed { value, .. } => self.eval_expr(scope, value),
            Expr::FactoredUnit { expr, unit, .. } => self.eval_factored_unit(scope, expr, unit),
            Expr::SelfRef { .. } => scope.locals.get("self").cloned().ok_or(EvalError::Unsupported { what: "self" }),
            Expr::StructLit {
                target,
                fields,
                spread,
                ..
            } => self.eval_struct_lit(scope, target, fields, spread.as_deref()),
            Expr::Lambda { .. } => Err(EvalError::Unsupported { what: "lambda" }),
            Expr::Error { .. } => Err(EvalError::Parse {
                message: "error expression node in AST".to_owned(),
            }),
        }
    }

    fn eval_binary_expr(
        &mut self,
        scope: &mut Scope,
        op: BinaryOp,
        lhs: &Expr,
        rhs: &Expr,
    ) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let res = match op {
            BinaryOp::And => {
                let left = self.eval_expr(scope, lhs)?.as_bool()?;
                if !left {
                    Ok(Value::Bool(false))
                } else {
                    Ok(Value::Bool(self.eval_expr(scope, rhs)?.as_bool()?))
                }
            }
            BinaryOp::Or => {
                let left = self.eval_expr(scope, lhs)?.as_bool()?;
                if left {
                    Ok(Value::Bool(true))
                } else {
                    Ok(Value::Bool(self.eval_expr(scope, rhs)?.as_bool()?))
                }
            }
            _ => {
                let left = self.eval_expr(scope, lhs)?;
                let right = self.eval_expr(scope, rhs)?;
                eval_binary(op, left, right)
            }
        };
        scope.next_child_hint = prev_hint;
        res
    }

    fn eval_pipe(&mut self, scope: &mut Scope, lhs: &Expr, rhs: &Expr) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let first_val = self.eval_expr(scope, lhs)?;
        let mut target = rhs;
        while let Expr::Paren { inner, .. } = target {
            target = inner.as_ref();
        }
        let res = match target {
            Expr::Call {
                callee,
                args,
                arg_names,
                ..
            } => {
                let mut all_args = Vec::with_capacity(args.len().saturating_add(1));
                all_args.push(first_val);
                let mut all_names = Vec::with_capacity(arg_names.len().saturating_add(1));
                all_names.push(None);
                for arg in args {
                    all_args.push(self.eval_expr(scope, arg)?);
                }
                all_names.extend(arg_names.iter().cloned());
                scope.next_child_hint = prev_hint.clone();
                self.invoke_callee_expr(scope, callee, all_args, &all_names)
            }
            _ => {
                scope.next_child_hint = prev_hint.clone();
                self.invoke_callee_expr(scope, target, vec![first_val], &[])
            }
        };
        scope.next_child_hint = prev_hint;
        res
    }

    fn eval_index(&mut self, scope: &mut Scope, target: &Expr, index: &Expr) -> Result<Value, EvalError> {
        let container = self.eval_expr(scope, target)?;
        let idx = self.eval_expr(scope, index)?.as_int()?;
        let items = container.as_list()?;
        let Ok(pos) = usize::try_from(idx) else {
            return Err(EvalError::IndexOutOfBounds {
                index: idx,
                len: items.len(),
            });
        };
        items.get(pos).cloned().ok_or(EvalError::IndexOutOfBounds {
            index: idx,
            len: items.len(),
        })
    }

    fn eval_list(&mut self, scope: &mut Scope, items: &[Expr]) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let mut out = Vec::with_capacity(items.len());
        for (idx, item) in items.iter().enumerate() {
            if let Some(ref base) = prev_hint {
                scope.next_child_hint = Some(indexed_path(base, idx));
            }
            if let Some(cond) = crate::eval::engine::part::omitted(item)
                && !self.eval_expr(scope, cond)?.as_bool()?
            {
                continue;
            }
            out.push(self.eval_expr(scope, item)?);
        }
        scope.next_child_hint = prev_hint;
        Ok(Value::List(out))
    }

    fn eval_block(&mut self, scope: &mut Scope, stmts: &[Stmt], tail: Option<&Expr>) -> Result<Value, EvalError> {
        if let ([], Some(only)) = (stmts, tail) {
            return self.eval_expr(scope, only);
        }
        let mut block_scope = scope.clone();
        block_scope.next_child_hint = None;
        for stmt in stmts {
            match stmt {
                Stmt::Let {
                    name,
                    pattern,
                    ty,
                    value,
                    span,
                    ..
                } => {
                    let val = self.eval_expr(&mut block_scope, value)?;
                    if let Some(ty) = ty {
                        self.meets_type(&block_scope, ty, &val, &format!("`{name}`"), *span)?;
                    }
                    if let Some(pat) = pattern {
                        let mut bindings = Vec::new();
                        if !match_pattern(pat, &val, &mut bindings)? {
                            return Err(EvalError::NoMatchingArm);
                        }
                        for (bound_name, bound_val) in bindings {
                            let _ = block_scope.locals.insert(bound_name, bound_val);
                        }
                    } else {
                        let _ = block_scope.locals.insert(name.clone(), val);
                    }
                }
                Stmt::Expr { expr, .. } => {
                    let _ = self.eval_expr(&mut block_scope, expr)?;
                }
                Stmt::Require {
                    expr, message, span, ..
                } => self.meets(&mut block_scope, expr, message.as_deref(), *span)?,
            }
        }
        if let Some(tail_expr) = tail {
            block_scope.next_child_hint = scope.next_child_hint.clone();
            self.eval_expr(&mut block_scope, tail_expr)
        } else {
            Ok(Value::Bool(true))
        }
    }

    fn eval_provide(&mut self, scope: &mut Scope, layers: &[Path], body: &Expr) -> Result<Value, EvalError> {
        let saved_len = scope.active_layers.len();
        for layer_path in layers {
            let Some(name) = layer_path.segments.last() else {
                scope.active_layers.truncate(saved_len);
                return Err(EvalError::EmptyPath);
            };
            let Some(layer) = self.find_layer(scope.home, name) else {
                scope.active_layers.truncate(saved_len);
                return Err(EvalError::UnknownLayer { name: name.clone() });
            };
            scope.active_layers.push(layer);
        }
        let result = self.eval_expr(scope, body);
        scope.active_layers.truncate(saved_len);
        result
    }

    fn eval_if(
        &mut self,
        scope: &mut Scope,
        cond: &Expr,
        then_branch: &Expr,
        else_branch: Option<&Expr>,
    ) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let cond_val = self.eval_expr(scope, cond)?.as_bool()?;
        scope.next_child_hint = prev_hint;
        if cond_val {
            self.eval_expr(scope, then_branch)
        } else if let Some(el) = else_branch {
            self.eval_expr(scope, el)
        } else {
            Ok(Value::Bool(false))
        }
    }
}
