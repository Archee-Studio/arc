use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::near::listed;
use crate::check::typeck::Checker;
use crate::check::typeck::inputs::taught;
use crate::syntax::{Expr, MatchArm, Pattern, Span};

impl Checker<'_> {
    pub(crate) fn picks(&mut self, want: &Ty, expr: &Expr) -> Result<(), CheckError> {
        let Ty::Enum(of) = want else {
            return Ok(());
        };
        match expr {
            Expr::DotVariant { name, span } => {
                let fault = self.variant(of, name, *span);
                self.keep(fault.map_or(Ok(()), Err))
            }
            Expr::Paren { inner, .. } => self.picks(want, inner),
            Expr::Block { tail: Some(last), .. } => self.picks(want, last),
            Expr::If { then_branch, else_branch, .. } => {
                self.picks(want, then_branch)?;
                else_branch.as_ref().map_or(Ok(()), |other| self.picks(want, other))
            }
            Expr::Match { arms, .. } => arms.iter().try_for_each(|arm| self.picks(want, &arm.body)),
            _ => Ok(()),
        }
    }

    pub(crate) fn arms(&mut self, of: &Ty, arms: &[MatchArm], span: Span) -> Result<(), CheckError> {
        let Ty::Enum(name) = of else {
            return Ok(());
        };
        let mut left = self.enum_named(name).map(|decl| decl.variants.clone()).unwrap_or_default();
        for arm in arms {
            let open = arm.guard.is_none();
            if let Pattern::DotVariant { name: picked, span } = &arm.pattern {
                let fault = self.variant(name, picked, *span);
                self.keep(fault.map_or(Ok(()), Err))?;
                left.retain(|one| one != picked || !open);
            } else if open {
                left.clear();
            }
        }
        if left.is_empty() {
            return Ok(());
        }
        let left = listed(left.iter().map(String::as_str));
        self.keep(Err(taught(format!("this `match` has no arm for {left} of `{name}`"), span)))
    }
}
