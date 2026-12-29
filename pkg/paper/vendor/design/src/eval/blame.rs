use std::rc::Rc;

use arc_syntax::{ExprKind, Name, Span};

use super::{Engine, Found, Scope};
use crate::value::Value;

type Fields = [(String, Value)];

struct Giver {
    file: usize,
    span: Span,
    list: String,
    item: usize,
}

fn same(item: &Value, record: &Fields) -> bool {
    let Value::Record(own) = item else {
        return false;
    };
    !own.is_empty() && own.iter().all(|field| record.contains(field))
}

impl<'a> Engine<'a> {
    fn giver(&self, scope: &Rc<Scope<'a>>, record: &Fields) -> Option<Giver> {
        let mut scope = Rc::clone(scope);
        let mut found = None;
        while let Some(home) = scope.home {
            let home = self.scope(home).ok()?;
            let next = scope.given.iter().find_map(|field| {
                let Value::List(items) = self.outer(&scope, field).ok()? else {
                    return None;
                };
                let item = items.iter().position(|item| same(item, record))?;
                let span = match &field.value.kind {
                    ExprKind::List(written) => written.get(item)?.span,
                    _ => field.value.span,
                };
                Some(Giver {
                    file: home.file,
                    span,
                    list: field.name.text.clone(),
                    item: item + 1,
                })
            });
            let Some(next) = next else { break };
            let written = self.library(next.file);
            found = Some(next);
            if !written {
                break;
            }
            scope = home;
        }
        found
    }

    pub(super) fn lacks(
        &self,
        id: usize,
        (file, name): (usize, &Name),
        record: &Fields,
    ) -> Found<Value> {
        let known: Vec<&str> = record.iter().map(|(name, _)| name.as_str()).collect();
        let list = known.join(", ");
        let giver = self
            .scope(id)
            .ok()
            .and_then(|scope| self.giver(&scope, record));
        if let Some(giver) = giver {
            return self.fail(
                giver.file,
                giver.span,
                format!(
                    "item {} of `{}` has no `{}`",
                    giver.item, giver.list, name.text
                ),
                format!("add {} = ... to it; it has {list}", name.text),
            );
        }
        let near = arc_syntax::nearest(&name.text, known.iter().copied());
        let fix = near.map_or_else(
            || format!("it has {list}"),
            |near| format!("did you mean `{near}`?"),
        );
        self.fail(
            file,
            name.span,
            format!("this record has no `{}`", name.text),
            fix,
        )
    }
}
