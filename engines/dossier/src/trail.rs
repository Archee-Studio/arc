use arc_design::{Node, Value};
use arc_syntax::{Expr, ExprKind, Path};

use super::graph::{Place, paths};
use super::head::literal;
use super::reach::{Reach, Use};
use super::sum::sum;
use super::trim::live;

const HOPS: usize = 32;

impl<'d> Reach<'_, 'd> {
    fn twin(&self, place: Place<'d>) -> Place<'d> {
        let twin = self.twins.get(place.node.path.as_str());
        let found = twin.and_then(|node| {
            let fact = node
                .facts
                .iter()
                .find(|fact| fact.name == place.fact.name)?;
            Some(Place { node, fact })
        });
        found.unwrap_or(place)
    }

    pub(super) fn own(&self, place: Place<'d>) -> Place<'d> {
        self.source(place).place
    }

    pub(super) fn source(&self, place: Place<'d>) -> Use<'d> {
        self.settled(Use { place, field: None }, HOPS)
    }

    fn settled(&self, from: Use<'d>, hops: usize) -> Use<'d> {
        let mut at = Use {
            place: self.twin(from.place),
            ..from
        };
        for _ in 0..hops {
            if at.place.node.path == self.head.path && at.place.fact.input {
                return at;
            }
            match self.behind(&at) {
                Some(next) => at = next,
                None => return at,
            }
        }
        at
    }

    fn behind(&self, at: &Use<'d>) -> Option<Use<'d>> {
        let scope = self.graph.scope(at.place);
        let formula = at.place.fact.formula.as_str();
        let expr = match &at.field {
            None => live(self.graph, scope, formula)?,
            Some(_) => self.graph.tree(formula)?.clone(),
        };
        match (&expr.kind, &at.field) {
            (ExprKind::Path(path), field) => {
                let (place, used) = self.graph.find(scope, path)?;
                let rest = path.names.iter().skip(used).map(|name| name.text.as_str());
                let rest: Vec<&str> = rest.chain(field.as_deref()).collect();
                Some(Use {
                    place: self.twin(place),
                    field: (!rest.is_empty()).then(|| rest.join(".")),
                })
            }
            (ExprKind::Record { .. } | ExprKind::Call { .. }, Some(field)) => {
                self.passed(scope, &expr, field)
            }
            (_, None) if at.place.fact.input => self.same(at.place, scope),
            _ => None,
        }
    }

    fn same(&self, at: Place<'d>, scope: &'d Node) -> Option<Use<'d>> {
        let formula = at.fact.formula.as_str();
        if scope.path == at.node.path || literal(formula) {
            return None;
        }
        let mut facts = scope.facts.iter();
        let fact = facts.find(|fact| !fact.input && fact.formula == formula)?;
        Some(Use {
            place: Place { node: scope, fact },
            field: None,
        })
    }

    fn passed(&self, scope: &'d Node, expr: &Expr, field: &str) -> Option<Use<'d>> {
        let inner = |expr: &Expr, scope: &'d Node| {
            let ExprKind::Record { fields, .. } = &expr.kind else {
                return None;
            };
            let found = fields.iter().find(|one| one.name.text == field)?;
            let ExprKind::Path(path) = &found.value.kind else {
                return None;
            };
            let (place, used) = self.graph.find(scope, path)?;
            let rest = path.names.iter().skip(used).map(|name| name.text.as_str());
            let rest: Vec<&str> = rest.collect();
            Some(Use {
                place: self.twin(place),
                field: (!rest.is_empty()).then(|| rest.join(".")),
            })
        };
        let ExprKind::Call { name, args } = &expr.kind else {
            return inner(expr, scope);
        };
        let ("pick", [table, column, by, ..]) = (name.text.as_str(), args.as_slice()) else {
            return None;
        };
        let (ExprKind::Path(path), ExprKind::Text(column)) = (&table.kind, &column.kind) else {
            return None;
        };
        let by = sum(self.graph, scope, by)?;
        let (place, _) = self.graph.find(scope, path)?;
        let Value::List(items) = &place.fact.value else {
            return None;
        };
        let matches = |item: &Value| match (item.field(column), &by) {
            (Some(Value::Number(a)), Value::Number(b)) => a.base.total_cmp(&b.base).is_eq(),
            (Some(Value::Text(a)), Value::Text(b)) => a == b,
            _ => false,
        };
        let at = items.iter().position(matches)?;
        let ExprKind::List(rows) = &self.graph.tree(&place.fact.formula)?.kind else {
            return None;
        };
        inner(rows.get(at)?, self.graph.scope(place))
    }

    pub(super) fn point(&self, scope: &'d Node, path: &Path) -> Option<Use<'d>> {
        let (place, used) = self.graph.find(scope, path)?;
        let rest = path.names.iter().skip(used).map(|name| name.text.as_str());
        let rest: Vec<&str> = rest.collect();
        let field = (!rest.is_empty()).then(|| rest.join("."));
        Some(self.settled(Use { place, field }, HOPS))
    }

    pub(super) fn uses(&self, text: &str, scope: &'d Node) -> Vec<Use<'d>> {
        let Some(expr) = live(self.graph, scope, text) else {
            return Vec::new();
        };
        self.read(&expr, scope)
    }

    pub(super) fn read(&self, expr: &Expr, scope: &'d Node) -> Vec<Use<'d>> {
        let mut all = Vec::new();
        paths(expr, &mut all);
        let found = all.into_iter().filter_map(|path| self.point(scope, path));
        found.collect()
    }
}
