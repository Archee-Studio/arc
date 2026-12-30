use std::collections::BTreeMap;

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::typeck::Checker;
use crate::check::typeck::ops::unify_pair;
use crate::syntax::{Expr, Span};

impl Checker<'_> {
    pub(crate) fn check_factored_unit(
        &mut self,
        file: &str,
        label: &str,
        expr: &Expr,
        unit_ty: &Ty,
        env: &BTreeMap<String, Ty>,
        span: Span,
    ) -> Result<Ty, CheckError> {
        let unit_dims = unit_ty.dims().unwrap_or(arc_kernel::units::Dims::DIMENSIONLESS);
        match expr {
            Expr::Paren { inner, .. } => {
                self.check_factored_unit(file, label, inner, unit_ty, env, span)
            }
            Expr::Range { start, end, .. } => {
                self.check_factored_bound(file, label, start, unit_dims, env, span)?;
                self.check_factored_bound(file, label, end, unit_dims, env, span)?;
                Ok(Ty::Range(Box::new(unit_ty.clone())))
            }
            Expr::List { items, .. } => {
                let mut elem = unit_ty.clone();
                let mut saw_item = false;
                for it in items {
                    let it_ty = self.check_factored_unit(file, label, it, unit_ty, env, span)?;
                    if !saw_item {
                        elem = it_ty;
                        saw_item = true;
                    } else {
                        elem = unify_pair("list", elem, it_ty, span)?;
                    }
                }
                Ok(Ty::List(Box::new(elem)))
            }
            _ => {
                let ty = self.check_expr(file, label, expr, env)?;
                match ty {
                    Ty::Unknown => Ok(unit_ty.clone()),
                    other if other.is_numeric_scalar() => Ok(unit_ty.clone()),
                    Ty::Qty(d) if d == arc_kernel::units::Dims::DIMENSIONLESS => Ok(unit_ty.clone()),
                    Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
                        op: "unit",
                        lhs: d,
                        rhs: unit_dims,
                        span,
                    }),
                    other => Err(CheckError::TypeMismatch {
                        expected: "numeric scalar".to_owned(),
                        found: other.display_name(),
                        span,
                    }),
                }
            }
        }
    }

    fn check_factored_bound(
        &mut self,
        file: &str,
        label: &str,
        expr: &Expr,
        unit_dims: arc_kernel::units::Dims,
        env: &BTreeMap<String, Ty>,
        span: Span,
    ) -> Result<(), CheckError> {
        let ty = self.check_expr(file, label, expr, env)?;
        match ty {
            Ty::Unknown => Ok(()),
            other if other.is_numeric_scalar() => Ok(()),
            Ty::Qty(d) | Ty::AffineQty(d)
                if d == unit_dims || d == arc_kernel::units::Dims::DIMENSIONLESS =>
            {
                Ok(())
            }
            Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
                op: "..",
                lhs: d,
                rhs: unit_dims,
                span,
            }),
            other => Err(CheckError::TypeMismatch {
                expected: format!("numeric scalar or qty[{unit_dims}]"),
                found: other.display_name(),
                span,
            }),
        }
    }
}
