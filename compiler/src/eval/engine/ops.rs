use arc_kernel::math::Interval;
use crate::syntax::{Expr, UnitExpr};
use arc_kernel::units::{Dims, Quantity, UnitError, parse_unit};

use crate::eval::band::{Band, limit};
use crate::eval::env::Scope;
use crate::eval::error::EvalError;
use crate::eval::engine::expr::Evaluator;
use crate::eval::ops::{value_to_numeric_qty, value_to_scalar};
use crate::eval::ops::lit::{i64_to_f64, unit_expr_to_string};
use crate::eval::rational::rational_to_f64;
use crate::eval::value::Value;

impl Evaluator {
    pub(crate) fn eval_tolerance(
        &mut self,
        scope: &mut Scope,
        value: &Expr,
        delta: &Expr,
        is_percent: bool,
    ) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let base_res = self.eval_expr(scope, value);
        let delta_res = if base_res.is_ok() {
            self.eval_expr(scope, delta)
        } else {
            Ok(Value::Bool(false))
        };
        scope.next_child_hint = prev_hint;
        let base_val = base_res?;
        let delta_val = delta_res?;
        let nominal = value_to_numeric_qty(&base_val)?;
        let (center, half_width) = match base_val {
            Value::Qty(q) => {
                let d = tolerance_delta_for_qty(q, &delta_val, is_percent)?;
                (q.base, d)
            }
            Value::Int(n) => {
                let c = i64_to_f64(n)?;
                let d = value_to_scalar(&delta_val)?;
                if d < 0.0 {
                    return Err(EvalError::InvalidOperator { op: "+-" });
                }
                if is_percent {
                    (c, c.abs() * (d / 100.0))
                } else {
                    (c, d)
                }
            }
            Value::Rational { num, den } => {
                let c = rational_to_f64(num, den)?;
                let d = value_to_scalar(&delta_val)?;
                if d < 0.0 {
                    return Err(EvalError::InvalidOperator { op: "+-" });
                }
                if is_percent {
                    (c, c.abs() * (d / 100.0))
                } else {
                    (c, d)
                }
            }
            other => {
                return Err(EvalError::TypeMismatch {
                    expected: "quantity or int",
                    actual: other.kind_name(),
                });
            }
        };
        if !half_width.is_finite() {
            return Err(EvalError::Unit(UnitError::NonFiniteValue));
        }
        let range = Interval::new(center - half_width, center + half_width)?;
        Ok(Value::Interval(Band::new(range, nominal)?))
    }

    pub(crate) fn eval_asym_tolerance(
        &mut self,
        scope: &mut Scope,
        base: &Expr,
        upper: &Expr,
        lower: &Expr,
    ) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let base_val = match self.eval_expr(scope, base) {
            Ok(v) => v,
            Err(err) => {
                scope.next_child_hint = prev_hint;
                return Err(err);
            }
        };
        let upper_val = match self.eval_expr(scope, upper) {
            Ok(v) => v,
            Err(err) => {
                scope.next_child_hint = prev_hint;
                return Err(err);
            }
        };
        let lower_val = self.eval_expr(scope, lower);
        scope.next_child_hint = prev_hint;
        let lower_val = lower_val?;
        let base_qty = match base_val {
            Value::Qty(q) => q,
            Value::Int(n) => Quantity::dimensionless(i64_to_f64(n)?)?,
            Value::Rational { num, den } => Quantity::dimensionless(rational_to_f64(num, den)?)?,
            other => {
                return Err(EvalError::TypeMismatch {
                    expected: "quantity or int",
                    actual: other.kind_name(),
                });
            }
        };
        let up = asym_delta_for_qty(base_qty, &upper_val)?;
        let low = asym_delta_for_qty(base_qty, &lower_val)?;
        if up.is_nan() || low.is_nan() || up < low {
            return Err(EvalError::InvalidOperator { op: "tol" });
        }
        let raw_lo = base_qty.base + low;
        let raw_hi = base_qty.base + up;
        if !raw_lo.is_finite() || !raw_hi.is_finite() {
            return Err(EvalError::Unit(UnitError::NonFiniteValue));
        }
        let range = Interval::new(raw_lo.next_down(), raw_hi.next_up())?;
        Ok(Value::Interval(Band::new(range, base_qty)?))
    }

    pub(crate) fn eval_factored_unit(
        &mut self,
        scope: &mut Scope,
        expr: &Expr,
        unit: &UnitExpr,
    ) -> Result<Value, EvalError> {
        let unit_str = unit_expr_to_string(unit);
        let parsed = parse_unit(&unit_str)?;
        let val = self.eval_expr(scope, expr)?;
        apply_unit_to_value(val, &parsed)
    }

    pub(crate) fn eval_anchor(
        &mut self,
        scope: &mut Scope,
        target: &Expr,
        anchor: &str,
    ) -> Result<Value, EvalError> {
        if let Expr::Ident { name, .. } = target
            && !scope.locals.contains_key(name)
            && !scope.memo.contains_key(name)
            && !scope.lazy.contains_key(name)
            && self
                .lookup_layer_value(scope, name)
                .is_none()
        {
            return Ok(Value::Text(format!("{name}#{anchor}")));
        }
        let prev_hint = scope.next_child_hint.take();
        let val = self.eval_expr(scope, target);
        scope.next_child_hint = prev_hint;
        match val? {
            Value::PartInstance(part) => Ok(Value::Text(format!("{}#{anchor}", part.path))),
            Value::Text(s) => Ok(Value::Text(format!("{s}#{anchor}"))),
            other => Ok(other),
        }
    }

    pub(crate) fn eval_range(
        &mut self,
        scope: &mut Scope,
        start: &Expr,
        end: &Expr,
        inclusive: bool,
    ) -> Result<Value, EvalError> {
        let prev_hint = scope.next_child_hint.take();
        let a_res = self.eval_expr(scope, start);
        let b_res = if a_res.is_ok() {
            self.eval_expr(scope, end)
        } else {
            Ok(Value::Bool(false))
        };
        scope.next_child_hint = prev_hint;
        let a = a_res?;
        let b = b_res?;
        let (lo, hi, dims) = match (a, b) {
            (Value::Qty(qa), Value::Qty(qb)) => {
                if qa.dims != qb.dims {
                    return Err(EvalError::Unit(UnitError::DimensionMismatch {
                        expected: qa.dims,
                        actual: qb.dims,
                    }));
                }
                let d = if qa.dims.is_dimensionless() {
                    None
                } else {
                    Some(qa.dims)
                };
                (qa.base, qb.base, d)
            }
            (lhs, rhs) => (value_to_scalar(&lhs)?, value_to_scalar(&rhs)?, None),
        };
        let iv = finite_interval(Interval::new(lo, hi)?)?;
        Ok(Value::Range {
            lo: iv.lo(),
            hi: iv.hi(),
            inclusive,
            dims,
        })
    }

    pub(crate) fn eval_field(
        &mut self,
        scope: &mut Scope,
        target: &Expr,
        name: &str,
    ) -> Result<Value, EvalError> {
        if let Expr::Ident {
            name: target_name, ..
        } = target
            && !scope.locals.contains_key(target_name)
            && !scope.memo.contains_key(target_name)
            && !scope.lazy.contains_key(target_name)
        {
            if self.has_variant(scope.home, target_name, name) {
                return Ok(Value::Variant(name.to_owned()));
            }
            if let Some(layer) = self
                .active_layer(scope, target_name)
                .or_else(|| self.layer_offering(scope, target_name))
                && let Some(expr) = self.layer_value(&layer, name)
            {
                let visit_key = format!("layer::{}::{}::{name}", layer.home, layer.name);
                if scope.visiting.contains(&visit_key) {
                    return Err(EvalError::CyclicBinding { name: visit_key });
                }
                scope.visiting.insert(visit_key.clone());
                let prev_hint = scope.next_child_hint.take();
                let prev_layers = scope.active_layers.clone();
                scope.pin_layer(&layer);
                let home = core::mem::replace(&mut scope.home, layer.home);
                let res = self.eval_expr(scope, &expr);
                scope.home = home;
                scope.active_layers = prev_layers;
                scope.next_child_hint = prev_hint;
                scope.visiting.remove(&visit_key);
                return self.offered(scope, &layer, name, res?);
            }
        }
        let val = self.eval_expr(scope, target)?;
        let target_label = match &val {
            Value::PartInstance(part) => part.path.clone(),
            other => other.kind_name().to_owned(),
        };
        match lookup_value_field(&val, name)? {
            Some(field) => Ok(field),
            None => {
                if name == "fea"
                    && let Value::PartInstance(part) = &val
                    && part.fields.contains_key("sim")
                {
                    let key = part.part_name.to_ascii_lowercase();
                    let reason = match self.fea.get(&key).or_else(|| self.fea.get(&part.part_name)) {
                        Some(Err(why)) => format!("{}: {why}", part.part_name),
                        Some(Ok(_)) => format!("{}: pass no inputs to read its `--fea` result", part.part_name),
                        None if self.fea.is_empty() => "pass --fea to read FEA results".to_owned(),
                        None => format!("no FEA result for `{}`", part.part_name),
                    };
                    return Err(EvalError::FeaNotRun { reason });
                }
                Err(self.absent_or(scope, target, name).unwrap_or(EvalError::MissingField {
                    target: target_label,
                    field: name.to_owned(),
                }))
            }
        }
    }

    fn absent_or(&mut self, scope: &Scope, target: &Expr, field: &str) -> Option<EvalError> {
        let Expr::Ident { name, .. } = target else {
            return None;
        };
        let cond = crate::syntax::format_expr(crate::eval::engine::part::omitted(scope.lazy.get(name)?)?);
        let off = matches!(scope.memo.get(name), Some(Value::Bool(false)))
            || matches!(scope.memo.get(name), Some(Value::PartInstance(held)) if held.part_name == "cut" && held.fields.values().next() == Some(&Value::Bool(false)));
        off.then(|| EvalError::Absent {
            name: name.clone(),
            cond: cond.clone(),
            fix: format!("read `{field}` of it only `if {cond}`, or give `{name}` an `else`"),
        })
    }
}

pub(crate) fn lookup_value_field(val: &Value, name: &str) -> Result<Option<Value>, EvalError> {
    match val {
        Value::PartInstance(part) => {
            if let Some(field) = part.fields.get(name) {
                return Ok(Some(field.clone()));
            }
            if let Some(child) = part.children.get(name) {
                return Ok(Some(Value::PartInstance(Box::new(child.clone()))));
            }
            Ok(None)
        }
        Value::Range {
            lo,
            hi,
            inclusive,
            dims,
        } => {
            let d = dims.unwrap_or(Dims::DIMENSIONLESS);
            match name {
                "lo" => Ok(Some(Value::Qty(Quantity::new(*lo, d, false)?))),
                "hi" => Ok(Some(Value::Qty(Quantity::new(*hi, d, false)?))),
                "mid" | "midpoint" => Ok(Some(Value::Qty(Quantity::new(
                    lo + 0.5 * (hi - lo),
                    d,
                    false,
                )?))),
                "width" => Ok(Some(Value::Qty(Quantity::new(hi - lo, d, false)?))),
                "inclusive" => Ok(Some(Value::Bool(*inclusive))),
                _ => Ok(None),
            }
        }
        other => limit(other, name),
    }
}

fn finite_interval(iv: Interval) -> Result<Interval, EvalError> {
    if !iv.lo().is_finite() || !iv.hi().is_finite() {
        return Err(EvalError::Unit(UnitError::NonFiniteValue));
    }
    Ok(iv)
}

fn asym_delta_for_qty(base_qty: Quantity, delta_val: &Value) -> Result<f64, EvalError> {
    match delta_val {
        Value::Qty(dq) => {
            if dq.dims != base_qty.dims {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: base_qty.dims,
                    actual: dq.dims,
                }));
            }
            if dq.is_affine {
                return Err(EvalError::Unit(if base_qty.is_affine {
                    UnitError::AffineAdd { dims: base_qty.dims }
                } else {
                    UnitError::MixedAffineLinear { dims: base_qty.dims }
                }));
            }
            Ok(dq.base)
        }
        Value::Int(n) => {
            if !base_qty.dims.is_dimensionless() {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: base_qty.dims,
                    actual: Dims::DIMENSIONLESS,
                }));
            }
            i64_to_f64(*n)
        }
        Value::Rational { num, den } => {
            if !base_qty.dims.is_dimensionless() {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: base_qty.dims,
                    actual: Dims::DIMENSIONLESS,
                }));
            }
            rational_to_f64(*num, *den)
        }
        other => Err(EvalError::TypeMismatch {
            expected: "quantity or int",
            actual: other.kind_name(),
        }),
    }
}

fn tolerance_delta_for_qty(q: Quantity, delta_val: &Value, is_percent: bool) -> Result<f64, EvalError> {
    if is_percent {
        if q.is_affine {
            return Err(EvalError::Unit(UnitError::AffineMulDiv { dims: q.dims }));
        }
        let pct = value_to_scalar(delta_val)?;
        if pct < 0.0 {
            return Err(EvalError::InvalidOperator { op: "+-" });
        }
        return Ok(q.base.abs() * (pct / 100.0));
    }
    match delta_val {
        Value::Qty(dq) => {
            if dq.dims != q.dims {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: q.dims,
                    actual: dq.dims,
                }));
            }
            if dq.is_affine {
                return Err(EvalError::Unit(if q.is_affine {
                    UnitError::AffineAdd { dims: q.dims }
                } else {
                    UnitError::MixedAffineLinear { dims: q.dims }
                }));
            }
            if dq.base < 0.0 {
                return Err(EvalError::InvalidOperator { op: "+-" });
            }
            Ok(dq.base)
        }
        Value::Int(n) => {
            if !q.dims.is_dimensionless() {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: q.dims,
                    actual: Dims::DIMENSIONLESS,
                }));
            }
            if *n < 0 {
                return Err(EvalError::InvalidOperator { op: "+-" });
            }
            i64_to_f64(*n)
        }
        Value::Rational { num, den } => {
            if !q.dims.is_dimensionless() {
                return Err(EvalError::Unit(UnitError::DimensionMismatch {
                    expected: q.dims,
                    actual: Dims::DIMENSIONLESS,
                }));
            }
            if *num < 0 {
                return Err(EvalError::InvalidOperator { op: "+-" });
            }
            rational_to_f64(*num, *den)
        }
        other => Err(EvalError::TypeMismatch {
            expected: "quantity or int",
            actual: other.kind_name(),
        }),
    }
}

fn apply_unit_to_value(val: Value, unit: &arc_kernel::units::Unit) -> Result<Value, EvalError> {
    match val {
        Value::Int(n) => Ok(Value::Qty(Quantity::from_unit(i64_to_f64(n)?, unit)?)),
        Value::Rational { num, den } => {
            Ok(Value::Qty(Quantity::from_unit(rational_to_f64(num, den)?, unit)?))
        }
        Value::Qty(q) if q.dims.is_dimensionless() && !q.is_affine => {
            Ok(Value::Qty(Quantity::from_unit(q.base, unit)?))
        }
        Value::Qty(q) if q.dims == unit.dims => Ok(Value::Qty(q)),
        Value::Qty(q) => Err(EvalError::Unit(UnitError::DimensionMismatch {
            expected: unit.dims,
            actual: q.dims,
        })),
        Value::Range {
            lo,
            hi,
            inclusive,
            dims,
        } => {
            let (scaled_lo, scaled_hi) = match dims {
                None => (
                    Quantity::from_unit(lo, unit)?.base,
                    Quantity::from_unit(hi, unit)?.base,
                ),
                Some(d) if d == unit.dims => (lo, hi),
                Some(d) => {
                    return Err(EvalError::Unit(UnitError::DimensionMismatch {
                        expected: unit.dims,
                        actual: d,
                    }));
                }
            };
            let iv = finite_interval(Interval::new(scaled_lo, scaled_hi)?)?;
            let out_dims = if unit.dims.is_dimensionless() {
                None
            } else {
                Some(unit.dims)
            };
            Ok(Value::Range {
                lo: iv.lo(),
                hi: iv.hi(),
                inclusive,
                dims: out_dims,
            })
        }
        Value::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(apply_unit_to_value(item, unit)?);
            }
            Ok(Value::List(out))
        }
        other => Err(EvalError::TypeMismatch {
            expected: "number, range, or list",
            actual: other.kind_name(),
        }),
    }
}
