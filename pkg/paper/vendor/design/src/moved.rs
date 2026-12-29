use std::sync::Arc;

use arc_solid::Body;
use arc_syntax::{Expr, ExprKind, Member, Op, unit};

use crate::library::Library;
use crate::model::{Design, design};
use crate::value::Value;

const STEP: f64 = 0.01;

#[derive(Clone, Debug)]
pub struct Moved {
    pub name: String,
    pub by: f64,
    pub design: Design,
    pub bodies: Vec<Body>,
}

fn pushed(
    library: &Library,
    (file, part): (usize, usize),
    name: &str,
    by: &str,
) -> Option<Library> {
    let mut library = library.clone();
    let loaded = library.files.get_mut(file)?;
    let members = &mut Arc::make_mut(&mut loaded.file).parts.get_mut(part)?.members;
    let value = members.iter_mut().find_map(|member| match member {
        Member::In(input) if input.name.text == name => input.value.as_mut(),
        _ => None,
    })?;
    let span = value.span;
    let step = Expr {
        kind: ExprKind::Number {
            value: STEP,
            unit: unit(by),
            fit: None,
        },
        span,
    };
    let old = std::mem::replace(
        value,
        Expr {
            kind: ExprKind::Hole,
            span,
        },
    );
    value.kind = ExprKind::Binary(Op::Add, Box::new(old), Box::new(step));
    Some(library)
}

#[must_use]
pub fn moved(library: &Library, whole: &Design) -> Vec<Moved> {
    let root = whole.root.path.as_str();
    let Some(target) = library.find(library.root(), root) else {
        return Vec::new();
    };
    let inputs = whole.root.facts.iter().filter(|fact| fact.input);
    inputs
        .filter_map(|fact| {
            let Value::Number(size) = &fact.value else {
                return None;
            };
            let by = if size.angle().is_some() {
                "deg"
            } else if size.dims == unit("mm")?.dims {
                "mm"
            } else {
                return None;
            };
            let library = pushed(library, target, &fact.name, by)?;
            let (design, bodies) = design(&library, Some(root)).ok()?;
            Some(Moved {
                name: fact.name.clone(),
                by: STEP,
                design,
                bodies,
            })
        })
        .collect()
}
