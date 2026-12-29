use arc_syntax::{Expr, Name, Span};

use super::{Engine, FastMap, Found, Scope};
use crate::lever::{Spot, literal};
use crate::library::Of;
use crate::value::{Quantity, Value};

const DEEP: usize = 1500;
const INSIDE: usize = 60;
pub(super) const LINK: usize = 4;

pub(super) fn overrides(swaps: &[(Spot, f64)]) -> FastMap<Spot, f64> {
    let mut index = FastMap::default();
    if swaps.len() > 1 {
        index.reserve(swaps.len());
        for &(spot, value) in swaps {
            index.entry(spot).or_insert(value);
        }
    }
    index
}

impl Engine<'_> {
    pub(crate) fn library(&self, file: usize) -> bool {
        let loaded = self.library.files.get(file);
        loaded.is_some_and(|loaded| loaded.source.name.starts_with("std/"))
    }

    pub(super) fn deeper<T>(
        &self,
        by: usize,
        (file, span): (usize, Span),
        work: impl FnOnce() -> Found<T>,
    ) -> Found<T> {
        let depth = self.depth.get();
        if depth + by > DEEP {
            return self.fail(
                file,
                span,
                "this value rests on too long a row of other values",
                "give one value in the middle of the row its own number",
            );
        }
        self.depth.set(depth + by);
        let done = work();
        self.depth.set(depth);
        done
    }

    pub(super) fn swapped(&self, file: usize, expr: &Expr, value: Value) -> Value {
        let spot = Spot {
            file,
            start: expr.span.start,
        };
        if !literal(expr) {
            return value;
        }
        let replacement = match self.ask.swaps.as_slice() {
            [] => None,
            [(key, number)] => (*key == spot).then_some(number),
            _ => self.overrides.get(&spot),
        };
        match replacement {
            Some(base) => match value {
                Value::Number(number) => Value::Number(Quantity {
                    base: *base,
                    ..number
                }),
                other => other,
            },
            _ => value,
        }
    }

    pub(super) fn fits(&self, scope: &Scope<'_>, of: &Name, target: Of) -> Found<()> {
        let Of::Part(file, part) = target else {
            return Ok(());
        };
        let same = |of: Of| matches!(of, Of::Part(own, at) if (own, at) == (file, part));
        let mut home = scope.home;
        let mut inside = same(scope.of);
        let mut steps = 0;
        while let Some(next) = home.filter(|_| !inside).and_then(|id| self.scope(id).ok()) {
            inside = same(next.of);
            home = next.home;
            steps += 1;
        }
        if inside {
            return self.fail(
                scope.file,
                of.span,
                format!("`{}` is made of itself", of.text),
                "a part cannot hold itself",
            );
        }
        if steps > INSIDE {
            return self.fail(
                scope.file,
                of.span,
                format!("there are parts inside parts more than {INSIDE} deep"),
                "join some of them side by side in one part",
            );
        }
        Ok(())
    }
}
