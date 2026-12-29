use std::collections::BTreeSet;

use crate::check::hir::Ty;
use crate::check::resolve::SymbolTable;
use crate::check::typeck::types::{resolve_type_expr, resolve_type_str};
use crate::eval::Program;
use crate::syntax::TypeExpr;

const DEEP: usize = 16;

pub(crate) fn type_in(
    program: &Program,
    home: usize,
    ty: &TypeExpr,
    generic: &BTreeSet<String>,
    depth: usize,
) -> Ty {
    if depth > DEEP {
        return Ty::Unknown;
    }
    let read = |one: &TypeExpr| type_in(program, home, one, generic, depth.saturating_add(1));
    match ty {
        TypeExpr::Path { path, args, span } => {
            let Some(last) = path.segments.last() else {
                return Ty::Unknown;
            };
            if generic.contains(last) {
                return Ty::Unknown;
            }
            let inner = || args.first().map_or(Ty::Unknown, read);
            match last.as_str() {
                "Interval" | "interval" => return inner(),
                "Range" | "range" => return Ty::Range(Box::new(inner())),
                "List" | "list" => return Ty::List(Box::new(inner())),
                _ => {}
            }
            if let Some((at, decl)) = program.find_type(home, last) {
                let own = decl.type_params.iter().map(|one| one.name.clone()).collect();
                return type_in(program, at, &decl.ty, &own, depth.saturating_add(1));
            }
            if program.find_enum(home, last).is_some() {
                return Ty::Enum(last.clone());
            }
            if program.find_part(home, last).is_some() {
                return Ty::Part(last.clone());
            }
            if program.find_trait(home, last).is_some() {
                return Ty::Trait(last.clone());
            }
            resolve_type_str(last, &SymbolTable::default(), *span).unwrap_or(Ty::Unknown)
        }
        TypeExpr::Tuple { items, .. } => Ty::Tuple(items.iter().map(read).collect()),
        TypeExpr::Fn { params, ret, .. } | TypeExpr::Part { params, ret, .. } => Ty::Fn {
            params: params.iter().map(read).collect(),
            ret: Box::new(ret.as_deref().map_or(Ty::Unknown, read)),
        },
        other => resolve_type_expr(other, &SymbolTable::default()).unwrap_or(Ty::Unknown),
    }
}
