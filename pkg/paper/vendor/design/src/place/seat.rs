use arc_syntax::{Expr, ExprKind, Path};

use super::Placer;
use super::spot::axis;
use crate::call::PLACES;
use crate::eval::{Found, Halt};
use crate::value::{Quantity, Value};

fn list(items: [f64; 3], of: impl Fn(f64) -> Quantity) -> Value {
    Value::List(items.map(|item| Value::Number(of(item))).to_vec())
}

impl Placer<'_, '_> {
    pub(crate) fn seats(&self, id: usize, expr: &Expr) -> Found<()> {
        match &expr.kind {
            ExprKind::Call { name, args } => {
                if let (true, Some(ExprKind::Path(path))) = (
                    PLACES.contains(&name.text.as_str()),
                    args.first().map(|arg| &arg.kind),
                ) {
                    self.seat(id, path)?;
                }
                args.iter().try_for_each(|arg| self.seats(id, arg))
            }
            ExprKind::List(items) => items.iter().try_for_each(|item| self.seats(id, item)),
            ExprKind::Negate(inner) | ExprKind::Not(inner) => self.seats(id, inner),
            ExprKind::Binary(_, a, b) => self.seats(id, a).and_then(|()| self.seats(id, b)),
            _ => Ok(()),
        }
    }

    fn seat(&self, id: usize, path: &Path) -> Found<()> {
        let placed = self.place(id)?;
        let spot = self.spot(id, path, placed.as_ref())?;
        let child = placed.children.get(spot.child).ok_or(Halt)?;
        let face = self.end(&spot, "start")?;
        let start = !spot.face || path.names.last().is_some_and(|name| name.text == "start");
        let face = if start { axis(&face) } else { face };
        let pose = child.poses.first().ok_or(Halt)?.then(&face);
        let found = Value::Record(vec![
            (
                "point".to_owned(),
                list([pose.at.x, pose.at.y, pose.at.z], Quantity::length),
            ),
            (
                "axis".to_owned(),
                list([pose.x.x, pose.x.y, pose.x.z], Quantity::plain),
            ),
        ]);
        self.engine.seat(id, path.span, found);
        Ok(())
    }
}
