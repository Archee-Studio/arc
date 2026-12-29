use crate::front::syntax::{Expr, FnDecl, InvariantDecl, MatchArm, Param, Pattern, QuantifierKind};
use arc_kernel::units::Quantity;

use crate::mid::eval::env::{LayerRef, Scope};
use crate::mid::eval::error::EvalError;
use crate::mid::eval::engine::expr::Evaluator;
use crate::mid::eval::engine::ops::lookup_value_field;
use crate::mid::eval::engine::part::eval_part_instance;
use crate::mid::eval::engine::record::{build_descriptor_value, is_descriptor_call};
use crate::mid::eval::ops::compare_order;
use crate::mid::eval::ops::lit::{f64_to_exact_i64, i64_to_f64, parse_f64_literal, parse_i64_literal};
use crate::mid::eval::ops::math::eval_builtin_call;
use crate::mid::eval::rational::rational_to_f64;
use crate::mid::eval::value::{Value, child_path, indexed_path};

impl Evaluator {
    pub(crate) fn eval_call(
        &mut self,
        scope: &mut Scope,
        callee: &Expr,
        args: &[Expr],
        arg_names: &[Option<String>],
    ) -> Result<Value, EvalError> {
        let hint = scope.next_child_hint.take();
        let mut evaluated_args = Vec::with_capacity(args.len());
        for arg in args {
            evaluated_args.push(self.eval_expr(scope, arg)?);
        }
        scope.next_child_hint = hint;
        self.invoke_callee_expr(scope, callee, evaluated_args, arg_names)
    }

    pub(crate) fn invoke_callee_expr(
        &mut self,
        scope: &mut Scope,
        callee: &Expr,
        args: Vec<Value>,
        arg_names: &[Option<String>],
    ) -> Result<Value, EvalError> {
        match callee {
            Expr::Ident { name, .. } => self.invoke_named_with_args(scope, name, args, arg_names),
            Expr::Field { target, name, .. } => {
                if let Expr::Ident {
                    name: layer_name, ..
                } = target.as_ref()
                    && let Some(layer) = self.active_layer(scope, layer_name)
                    && let Some(method) = self.layer_method(&layer, name)
                {
                    let args = bind_args(name, &method.params, args, arg_names)?;
                    return self.call_bound(scope, layer.home, Some(&layer), &method, args);
                }
                Err(EvalError::UnknownFunction {
                    name: name.clone(),
                })
            }
            _ => Err(EvalError::Unsupported {
                what: "dynamic callee",
            }),
        }
    }

    pub fn invoke_named(
        &mut self,
        scope: &mut Scope,
        name: &str,
        args: Vec<Value>,
    ) -> Result<Value, EvalError> {
        self.invoke_named_with_args(scope, name, args, &[])
    }

    fn invoke_named_with_args(
        &mut self,
        scope: &mut Scope,
        name: &str,
        args: Vec<Value>,
        arg_names: &[Option<String>],
    ) -> Result<Value, EvalError> {
        let bare: Vec<Value> = args.iter().cloned().map(Value::bare).collect();
        if let Some(val) = eval_builtin_call(name, &bare)? {
            return Ok(val);
        }
        if let Some((home, method)) = self.lookup_layer_method(scope, name) {
            let args = bind_args(name, &method.params, args, arg_names)?;
            return self.call_bound(scope, home, None, &method, args);
        }
        if let Some((home, fn_decl)) = self.find_fn(scope.home, name) {
            let args = bind_args(name, &fn_decl.params, args, arg_names)?;
            return self.call_bound(scope, home, None, &fn_decl, args);
        }
        if let Some((home, inv_decl)) = self.find_invariant(scope.home, name) {
            let args = bind_args(name, &inv_decl.params, args, arg_names)?;
            return self.call_invariant_bound(scope, home, &inv_decl, args);
        }
        if let Some((home, part_decl)) = self.find_part(scope.home, name) {
            let args = bind_args(name, &part_decl.params, args, arg_names)?;
            let next_depth = scope.depth.checked_add(1).ok_or(EvalError::RecursionLimit {
                part: part_decl.name.clone(),
                depth: usize::MAX,
                max_depth: self.config.max_depth,
            })?;
            let hint = scope
                .next_child_hint
                .clone()
                .unwrap_or_else(|| part_decl.name.to_ascii_lowercase());
            let path = child_path(&scope.path, &hint);
            let part = eval_part_instance(self, scope, home, &part_decl, path, next_depth, args)?;
            return Ok(Value::PartInstance(Box::new(part)));
        }
        if is_descriptor_call(name) {
            return build_descriptor_value(scope, name, args, arg_names);
        }
        Err(self.unknown_call(scope.home, name))
    }

    pub fn call_fn_decl(
        &mut self,
        caller: &Scope,
        decl: &FnDecl,
        args: Vec<Value>,
    ) -> Result<Value, EvalError> {
        let args = bind_args(&decl.name, &decl.params, args, &[])?;
        self.call_bound(caller, caller.home, None, decl, args)
    }

    fn prepare_call_scope(
        &mut self,
        caller: &Scope,
        home: usize,
        pinned: Option<&LayerRef>,
        target: &str,
        params: &[Param],
        args: Vec<Option<Value>>,
    ) -> Result<Scope, EvalError> {
        let next_depth = caller.depth.checked_add(1).ok_or(EvalError::RecursionLimit {
            part: target.to_owned(),
            depth: usize::MAX,
            max_depth: self.config.max_depth,
        })?;
        if next_depth > self.config.max_depth {
            return Err(EvalError::RecursionLimit {
                part: target.to_owned(),
                depth: next_depth,
                max_depth: self.config.max_depth,
            });
        }
        let mut call_scope = caller.child_call(home, caller.path.clone(), next_depth);
        if let Some(layer) = pinned {
            call_scope.pin_layer(layer);
        }
        let mut arg_iter = args.into_iter();
        for param in params {
            let val = if let Some(arg) = arg_iter.next().flatten() {
                arg
            } else if let Some(default_expr) = &param.default {
                self.eval_expr(&mut call_scope, default_expr)?
            } else {
                return Err(EvalError::MissingParameter {
                    target: target.to_owned(),
                    param: param.name.clone(),
                });
            };
            let _ = call_scope.locals.insert(param.name.clone(), val);
        }
        Ok(call_scope)
    }

    pub(crate) fn call_bound(
        &mut self,
        caller: &Scope,
        home: usize,
        pinned: Option<&LayerRef>,
        decl: &FnDecl,
        args: Vec<Option<Value>>,
    ) -> Result<Value, EvalError> {
        let mut fn_scope =
            self.prepare_call_scope(caller, home, pinned, &decl.name, &decl.params, args)?;
        self.eval_expr(&mut fn_scope, &decl.body)
    }

    pub(crate) fn call_invariant_bound(
        &mut self,
        caller: &Scope,
        home: usize,
        decl: &InvariantDecl,
        args: Vec<Option<Value>>,
    ) -> Result<Value, EvalError> {
        let mut inv_scope =
            self.prepare_call_scope(caller, home, None, &decl.name, &decl.params, args)?;
        let passed = self.eval_expr(&mut inv_scope, &decl.body)?.as_bool()?;
        Ok(Value::Bool(passed))
    }

    pub(crate) fn eval_match(
        &mut self,
        scope: &mut Scope,
        scrutinee: &Expr,
        arms: &[MatchArm],
    ) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let val = self.eval_expr(scope, scrutinee)?;
        scope.next_child_hint = prev_hint;
        for arm in arms {
            let mut bindings = Vec::new();
            if match_pattern(&arm.pattern, &val, &mut bindings)? {
                let mut arm_scope = scope.clone();
                for (name, bound) in bindings {
                    let _ = arm_scope.locals.insert(name, bound);
                }
                if let Some(ref guard) = arm.guard
                    && !self.eval_expr(&mut arm_scope, guard)?.as_bool()?
                {
                    continue;
                }
                return self.eval_expr(&mut arm_scope, &arm.body);
            }
        }
        Err(EvalError::NoMatchingArm)
    }

    fn collect_iter_items(
        &mut self,
        scope: &mut Scope,
        iter: &Expr,
    ) -> Result<Vec<Value>, EvalError> {
        match iter {
            Expr::Range {
                start,
                end,
                inclusive,
                ..
            } => {
                let lo = self.eval_expr(scope, start)?.as_int()?;
                let hi = self.eval_expr(scope, end)?.as_int()?;
                let mut seq = Vec::new();
                let mut cur = lo;
                while if *inclusive { cur <= hi } else { cur < hi } {
                    self.tick()?;
                    seq.push(Value::Int(cur));
                    let Some(next) = cur.checked_add(1) else {
                        break;
                    };
                    cur = next;
                }
                Ok(seq)
            }
            _ => match self.eval_expr(scope, iter)? {
                Value::List(list) => Ok(list),
                Value::Range {
                    lo,
                    hi,
                    inclusive,
                    dims: None,
                } => {
                    let (Some(lo_i), Some(hi_i)) = (f64_to_exact_i64(lo), f64_to_exact_i64(hi))
                    else {
                        return Err(EvalError::TypeMismatch {
                            expected: "int range or list",
                            actual: "range",
                        });
                    };
                    let mut seq = Vec::new();
                    let mut cur = lo_i;
                    while if inclusive { cur <= hi_i } else { cur < hi_i } {
                        self.tick()?;
                        seq.push(Value::Int(cur));
                        let Some(next) = cur.checked_add(1) else {
                            break;
                        };
                        cur = next;
                    }
                    Ok(seq)
                }
                other => Err(EvalError::TypeMismatch {
                    expected: "list",
                    actual: other.kind_name(),
                }),
            },
        }
    }

    pub(crate) fn eval_for(
        &mut self,
        scope: &mut Scope,
        var: &str,
        pattern: Option<&Pattern>,
        iter: &Expr,
        filter: Option<&Expr>,
        body: &Expr,
    ) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let items = self.collect_iter_items(scope, iter)?;
        let mut results = Vec::new();
        for (idx, item) in items.into_iter().enumerate() {
            let mut iter_scope = scope.clone();
            if let Some(pat) = pattern {
                let mut bindings = Vec::new();
                if !match_pattern(pat, &item, &mut bindings)? {
                    return Err(EvalError::NoMatchingArm);
                }
                for (name, bound) in bindings {
                    let _ = iter_scope.locals.insert(name, bound);
                }
            } else {
                let _ = iter_scope.locals.insert(var.to_owned(), item);
            }
            if let Some(filter_expr) = filter
                && !self.eval_expr(&mut iter_scope, filter_expr)?.as_bool()?
            {
                continue;
            }
            iter_scope.next_child_hint = prev_hint.as_ref().map(|base| indexed_path(base, idx));
            results.push(self.eval_expr(&mut iter_scope, body)?);
        }
        scope.next_child_hint = prev_hint;
        Ok(Value::List(results))
    }

    pub(crate) fn eval_quantifier(
        &mut self,
        scope: &mut Scope,
        kind: QuantifierKind,
        var: &str,
        iter: &Expr,
        filter: Option<&Expr>,
        body: &Expr,
    ) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let items = self.collect_iter_items(scope, iter)?;
        for item in items {
            self.tick()?;
            let mut iter_scope = scope.clone();
            let _ = iter_scope.locals.insert(var.to_owned(), item);
            if let Some(filter_expr) = filter
                && !self.eval_expr(&mut iter_scope, filter_expr)?.as_bool()?
            {
                continue;
            }
            let cond = self.eval_expr(&mut iter_scope, body)?.as_bool()?;
            match kind {
                QuantifierKind::Forall if !cond => {
                    scope.next_child_hint = prev_hint;
                    return Ok(Value::Bool(false));
                }
                QuantifierKind::Exists if cond => {
                    scope.next_child_hint = prev_hint;
                    return Ok(Value::Bool(true));
                }
                _ => {}
            }
        }
        scope.next_child_hint = prev_hint;
        Ok(Value::Bool(matches!(kind, QuantifierKind::Forall)))
    }
}

pub(crate) fn bind_args(
    target: &str,
    params: &[Param],
    args: Vec<Value>,
    arg_names: &[Option<String>],
) -> Result<Vec<Option<Value>>, EvalError> {
    let given = args.len();
    let mut bound: Vec<Option<Value>> = vec![None; params.len()];
    for (index, arg) in args.into_iter().enumerate() {
        let place = match arg_names.get(index).and_then(Option::as_ref) {
            Some(name) => params
                .iter()
                .position(|param| param.name == *name)
                .ok_or_else(|| EvalError::UnknownParameter {
                    target: target.to_owned(),
                    param: name.clone(),
                })?,
            None => index,
        };
        let Some(slot) = bound.get_mut(place) else {
            return Err(EvalError::ArityMismatch {
                target: target.to_owned(),
                expected: params.len(),
                actual: given,
            });
        };
        if slot.replace(arg).is_some() {
            return Err(EvalError::RepeatedParameter {
                target: target.to_owned(),
                param: params
                    .get(place)
                    .map_or_else(String::new, |param| param.name.clone()),
            });
        }
    }
    Ok(bound)
}

fn pattern_bound_to_value(pat: &Pattern) -> Result<Value, EvalError> {
    match pat {
        Pattern::Int { raw, .. } => Ok(Value::Int(parse_i64_literal(raw)?)),
        Pattern::Float { raw, .. } => {
            Ok(Value::Qty(Quantity::dimensionless(parse_f64_literal(raw)?)?))
        }
        _ => Err(EvalError::Unsupported {
            what: "non-numeric range pattern bound",
        }),
    }
}

pub(crate) fn match_pattern(
    pattern: &Pattern,
    value: &Value,
    bindings: &mut Vec<(String, Value)>,
) -> Result<bool, EvalError> {
    match pattern {
        Pattern::Wildcard { .. } => Ok(true),
        Pattern::Ident { name, .. } => {
            bindings.push((name.clone(), value.clone()));
            Ok(true)
        }
        Pattern::DotVariant { name, .. } => Ok(matches!(value, Value::Variant(v) if v == name)),
        Pattern::Path { path, .. } => {
            if let Some(last) = path.segments.last() {
                Ok(matches!(value, Value::Variant(v) if v == last))
            } else {
                Ok(false)
            }
        }
        Pattern::Bool { value: b, .. } => Ok(matches!(value, Value::Bool(vb) if vb == b)),
        Pattern::Int { raw, .. } => {
            let target = parse_i64_literal(raw)?;
            Ok(matches!(value, Value::Int(vn) if *vn == target))
        }
        Pattern::Float { raw, .. } => {
            let target = parse_f64_literal(raw)?;
            Ok(match value {
                Value::Qty(q) if q.dims.is_dimensionless() && !q.is_affine => q.base == target,
                Value::Int(n) => i64_to_f64(*n)? == target,
                Value::Rational { num, den } => rational_to_f64(*num, *den)? == target,
                _ => false,
            })
        }
        Pattern::Str { value: s, .. } => Ok(matches!(value, Value::Text(vs) if vs == s)),
        Pattern::Range {
            start,
            end,
            inclusive,
            ..
        } => {
            match value {
                Value::Int(_) | Value::Rational { .. } => {}
                Value::Qty(q) if q.dims.is_dimensionless() => {}
                _ => return Ok(false),
            }
            if let Some(s) = start {
                let bound = pattern_bound_to_value(s)?;
                if !compare_order(value, &bound)?.is_ge() {
                    return Ok(false);
                }
            }
            if let Some(e) = end {
                let bound = pattern_bound_to_value(e)?;
                let ord = compare_order(value, &bound)?;
                let within = if *inclusive { ord.is_le() } else { ord.is_lt() };
                if !within {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Pattern::Tuple { items, .. } => {
            let Value::List(vals) = value else {
                return Ok(false);
            };
            if items.len() != vals.len() {
                return Ok(false);
            }
            for (pat, val) in items.iter().zip(vals.iter()) {
                if !match_pattern(pat, val, bindings)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Pattern::Record { fields, .. } => {
            for field in fields {
                let Some(found) = lookup_value_field(value, &field.name)? else {
                    return Ok(false);
                };
                let target_name = field.rename.as_deref().unwrap_or(&field.name);
                bindings.push((target_name.to_owned(), found));
            }
            Ok(true)
        }
        Pattern::Error { .. } => Err(EvalError::Parse {
            message: "error pattern node in AST".to_owned(),
        }),
    }
}
