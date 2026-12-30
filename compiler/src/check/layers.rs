use std::collections::{BTreeMap, BTreeSet};

use crate::check::error::CheckError;
use crate::eval::{Home, Program, Reader};
use crate::syntax::ast::walk::{each_member_expr, each_stmt_expr};
use crate::syntax::{Expr, File, FnDecl, ItemKind, LayerBinding, NeedsClause, PartDecl, Span, parse};

struct Walk<'a> {
    program: &'a Program,
    file: &'a str,
    caller: String,
    gaps: Vec<CheckError>,
}

#[derive(Clone, Default)]
struct Around {
    traits: BTreeSet<Home>,
    open: bool,
}

impl Walk<'_> {
    fn needed(&self, home: usize, needs: Option<&NeedsClause>) -> Vec<Home> {
        let paths = needs.into_iter().flat_map(|clause| &clause.items);
        paths
            .filter_map(|path| self.program.find_trait(home, path.segments.last()?))
            .collect()
    }

    fn enter(&self, needs: Option<&NeedsClause>) -> Around {
        let wanted = needs.map_or(0, |clause| clause.items.len());
        let traits: BTreeSet<Home> = self.needed(0, needs).into_iter().collect();
        Around {
            open: traits.len() < wanted,
            traits,
        }
    }

    fn ask(&mut self, what: &str, wanted: &Home, around: &Around, span: Span) {
        if around.open || around.traits.contains(wanted) {
            return;
        }
        self.gaps.push(CheckError::MissingLayer {
            file: self.file.into(),
            caller: self.caller.as_str().into(),
            what: what.into(),
            wanted: wanted.name.clone(),
            layers: self.program.layers_for(wanted),
            span,
        });
    }

    fn called(&mut self, name: &str, around: &Around, span: Span) {
        let program = self.program;
        let wanted = if let Some((home, decl)) = program.find_fn(0, name) {
            self.needed(home, decl.needs.as_ref())
        } else if let Some((home, decl)) = program.find_part(0, name) {
            self.needed(home, decl.needs.as_ref())
        } else {
            return;
        };
        for one in wanted {
            self.ask(name, &one, around, span);
        }
    }

    fn expr(&mut self, expr: &Expr, around: &Around) {
        match expr {
            Expr::Provide { layers, .. } => {
                let mut inner = around.clone();
                for path in layers {
                    match path
                        .segments
                        .last()
                        .and_then(|name| self.program.layer_trait(0, name))
                    {
                        Some(offered) => {
                            let _ = inner.traits.insert(offered);
                        }
                        None => inner.open = true,
                    }
                }
                expr.each_child(&mut |child| self.expr(child, &inner));
                return;
            }
            Expr::Call { callee, span, .. } => {
                if let Expr::Ident { name, .. } = callee.as_ref() {
                    self.called(name, around, *span);
                }
            }
            Expr::Pipe { rhs, .. } => {
                if let Expr::Ident { name, span } = rhs.as_ref() {
                    self.called(name, around, *span);
                }
            }
            Expr::StructLit { target, span, .. } => {
                if let [name] = target.segments.as_slice() {
                    self.called(name, around, *span);
                }
            }
            Expr::Field { target, name, span } => {
                if let Expr::Ident { name: root, .. } = target.as_ref()
                    && let Some(wanted) = self.program.find_trait(0, root)
                {
                    self.ask(&format!("{root}.{name}"), &wanted, around, *span);
                }
            }
            _ => {}
        }
        expr.each_child(&mut |child| self.expr(child, around));
    }

    fn function(&mut self, decl: &FnDecl, extra: Option<Home>) {
        self.caller = decl.name.clone();
        let mut around = self.enter(decl.needs.as_ref());
        around.traits.extend(extra);
        for param in &decl.params {
            param.default.iter().for_each(|one| self.expr(one, &around));
        }
        for rule in &decl.contracts {
            self.expr(&rule.expr, &around);
        }
        self.expr(&decl.body, &around);
    }

    fn part(&mut self, decl: &PartDecl) {
        self.caller = decl.name.clone();
        let around = self.enter(decl.needs.as_ref());
        for param in &decl.params {
            param.default.iter().for_each(|one| self.expr(one, &around));
        }
        for rule in &decl.contracts {
            self.expr(&rule.expr, &around);
        }
        for member in &decl.members {
            each_member_expr(member, &mut |one| self.expr(one, &around));
        }
    }
}

fn missing_layers(program: &Program, name: &str, file: &File) -> Vec<CheckError> {
    let mut walk = Walk {
        program,
        file: name,
        caller: String::new(),
        gaps: Vec::new(),
    };
    for item in &file.items {
        match &item.kind {
            ItemKind::Part(decl) => walk.part(decl),
            ItemKind::Fn(decl) => walk.function(decl, None),
            ItemKind::Test(decl) => {
                walk.caller = decl.name.clone();
                let around = Around::default();
                for stmt in &decl.body {
                    each_stmt_expr(stmt, &mut |one| walk.expr(one, &around));
                }
            }
            ItemKind::Layer(decl) => {
                let own = program.layer_trait(0, &decl.name);
                for binding in &decl.bindings {
                    match binding {
                        LayerBinding::Method { decl, .. } => walk.function(decl, own.clone()),
                        LayerBinding::Value { value, .. } => {
                            walk.caller = decl.name.clone();
                            let around = Around {
                                traits: own.iter().cloned().collect(),
                                open: false,
                            };
                            walk.expr(value, &around);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    walk.gaps
}

pub fn layer_gaps(path: &str, read: Reader<'_>) -> Vec<CheckError> {
    let (Ok(program), Some(source)) = (Program::load(path, read), read(path)) else {
        return Vec::new();
    };
    missing_layers(&program, path, &parse(&source).file)
}

pub(crate) fn check_layers(sources: &[(&str, &str)]) -> Result<(), CheckError> {
    let known: BTreeMap<&str, &str> = sources.iter().copied().collect();
    let read = |path: &str| known.get(path).map(|text| (*text).to_owned());
    for &(name, _) in sources {
        if let Some(gap) = layer_gaps(name, &read).into_iter().next() {
            return Err(gap);
        }
    }
    Ok(())
}
