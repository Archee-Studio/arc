use arc_syntax::Member;

use super::{Placed, Placer};
use crate::eval::Found;
use crate::library::Of;
use crate::value::Value;

impl Placer<'_, '_> {
    pub(crate) fn sweep(&self, id: usize) -> Found<()> {
        let scope = self.engine.scope(id)?;
        if let Of::Solid(_) = scope.of {
            return self.raws(id).map(|_| ());
        }
        let mut things = Vec::new();
        let mut lost: Vec<&str> = Vec::new();
        for member in self.engine.active_members(id, &scope)? {
            let Member::Set(field) = member else { continue };
            match self.engine.get(id, &field.name, scope.file) {
                Ok(Value::Thing { id: child, .. }) => {
                    if self.engine.scope(child)?.home != Some(id) {
                        continue;
                    }
                    match self.cuts(child) {
                        Ok(Some(_)) => things.push((field.name.text.clone(), child)),
                        Ok(None) => {}
                        Err(_) => lost.push(&field.name.text),
                    }
                }
                Ok(_) => {}
                Err(_) => lost.push(&field.name.text),
            }
        }
        if lost.is_empty() {
            return self.place(id).map(|_| ());
        }
        let things = super::Things::new(things);
        for member in self.engine.active_members(id, &scope)? {
            let Member::Join(join) = member else { continue };
            let paths = join
                .chain
                .iter()
                .chain(join.host.iter().map(|(_, path)| path))
                .chain(&join.also);
            let (blocked, clear): (Vec<_>, Vec<_>) = paths.partition(|path| {
                let first = path.names.first();
                first.is_none_or(|name| lost.contains(&name.text.as_str()))
            });
            if blocked.is_empty() {
                drop(self.link(id, join, &things, &mut Vec::new(), &mut Placed::default()));
                continue;
            }
            for path in clear {
                drop(self.spot(id, path, &things));
            }
        }
        Ok(())
    }
}
