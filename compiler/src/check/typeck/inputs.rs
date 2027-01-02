use std::collections::{BTreeMap, BTreeSet};

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::near::{listed, meant};
use crate::check::say;
use crate::check::typeck::{Checker, builtins, types};
use crate::check::typeck::foreign::type_in;
use crate::check::typeck::ops::check_dim_pair_exprs;
use crate::syntax::{EnumDecl, Expr, Param, PartDecl, PartMember, Path, Pattern, Span, TypeExpr};
use arc_kernel::units::Dims;

pub(crate) struct Input {
    pub(crate) name: String,
    pub(crate) ty: Ty,
    pub(crate) need: bool,
}

pub(crate) struct Takes {
    pub(crate) name: String,
    pub(crate) inputs: Vec<Input>,
    pub(crate) gives: Ty,
}

pub(crate) struct Given<'e> {
    pub(crate) name: Option<&'e str>,
    pub(crate) ty: Ty,
    pub(crate) expr: Option<&'e Expr>,
    pub(crate) span: Span,
}

impl Takes {
    pub(crate) fn told(&self) -> String {
        let names = |need: bool| {
            let some = self.inputs.iter().filter(move |one| one.need == need);
            listed(some.map(|one| one.name.as_str()))
        };
        match (names(true), names(false)) {
            (need, may) if need.is_empty() && may.is_empty() => "it takes no inputs".to_owned(),
            (need, may) if may.is_empty() => format!("it takes {need}"),
            (need, may) if need.is_empty() => format!("it takes, all optional, {may}"),
            (need, may) => format!("it takes {need} and optionally {may}"),
        }
    }
}

pub(crate) fn taught(message: String, span: Span) -> CheckError {
    CheckError::Taught { message, span }
}

fn clash(want: &Ty, got: &Ty, expr: Option<&Expr>) -> bool {
    match (want, got) {
        (Ty::Unknown, _) | (_, Ty::Unknown) => false,
        (Ty::List(a), Ty::List(b)) => match expr {
            Some(Expr::List { items, .. }) if !matches!(**b, Ty::List(_)) => {
                items.iter().any(|one| item_clash(a, b, Some(one)))
            }
            _ => item_clash(a, b, None),
        },
        (Ty::List(a), one) => item_clash(a, one, expr),
        (one, Ty::List(b)) => item_clash(one, b, None),
        (Ty::Part(_) | Ty::Enum(_), Ty::Qty(_) | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Str)
        | (Ty::Qty(_) | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Str, Ty::Part(_) | Ty::Enum(_))
        | (Ty::U32 | Ty::F64, Ty::Bool | Ty::Str)
        | (Ty::Bool | Ty::Str, Ty::U32 | Ty::F64)
        | (Ty::Bool, Ty::Str)
        | (Ty::Str, Ty::Bool) => true,
        _ => check_dim_pair_exprs("=", want, got, None, expr, Span::EMPTY).is_err(),
    }
}

fn item_clash(want: &Ty, got: &Ty, expr: Option<&Expr>) -> bool {
    let own = |ty: &Ty| matches!(ty, Ty::Part(_));
    own(want) == own(got) && clash(want, got, expr)
}

fn bound_names(pattern: &Pattern, out: &mut BTreeSet<String>) {
    match pattern {
        Pattern::Ident { name, .. } => {
            let _ = out.insert(name.clone());
        }
        Pattern::Tuple { items, .. } => items.iter().for_each(|one| bound_names(one, out)),
        Pattern::Record { fields, .. } => {
            out.extend(fields.iter().map(|one| one.rename.clone().unwrap_or_else(|| one.name.clone())));
        }
        _ => {}
    }
}

pub(crate) fn member_names(members: &[PartMember], out: &mut BTreeSet<String>) {
    for member in members {
        match member {
            PartMember::Attributed { member, .. } => {
                member_names(core::slice::from_ref(member.as_ref()), out);
            }
            PartMember::Let { name, pattern, .. } => {
                let _ = out.insert(name.clone());
                pattern.iter().for_each(|one| bound_names(one, out));
            }
            PartMember::Assign { name, .. }
            | PartMember::Port { name, .. }
            | PartMember::Unknown { name, .. } => {
                let _ = out.insert(name.clone());
            }
            PartMember::If {
                then_members,
                else_members,
                ..
            } => {
                member_names(then_members, out);
                member_names(else_members, out);
            }
            PartMember::Join { .. } | PartMember::Require { .. } | PartMember::Expr { .. } => {}
        }
    }
}

impl Checker<'_> {
    pub(crate) fn keep(&mut self, result: Result<(), CheckError>) -> Result<(), CheckError> {
        match result {
            Err(fault) if self.program.is_some() => {
                self.found.push(fault);
                Ok(())
            }
            other => other,
        }
    }

    pub(crate) fn takes(&self, name: &str) -> Option<Takes> {
        let generic = |params: &[crate::syntax::TypeParam]| -> BTreeSet<String> {
            params.iter().map(|one| one.name.clone()).collect()
        };
        if let Some(program) = self.program {
            let read = |home: usize, params: &[Param], own: &BTreeSet<String>| {
                let input = |param: &Param| Input {
                    name: param.name.clone(),
                    ty: type_in(program, home, &param.ty, own, 0),
                    need: param.default.is_none(),
                };
                params.iter().map(input).collect()
            };
            if let Some((home, decl)) = program.find_fn(0, name) {
                let own = generic(&decl.type_params);
                let gives = decl.ret_ty.as_ref();
                return Some(Takes {
                    name: name.to_owned(),
                    inputs: read(home, &decl.params, &own),
                    gives: gives.map_or(Ty::Unknown, |ty| type_in(program, home, ty, &own, 0)),
                });
            }
            let (home, decl) = program.find_part(0, name)?;
            return Some(Takes {
                name: name.to_owned(),
                inputs: read(home, &decl.params, &generic(&decl.type_params)),
                gives: Ty::Part(decl.name),
            });
        }
        let known = self.table.fns.get(name)?;
        let own = generic(&known.decl.type_params);
        let read = |ty: &TypeExpr| {
            types::resolve_type_expr_with_params(ty, self.table, &own)
                .unwrap_or(Ty::Unknown)
        };
        let input = |param: &Param| Input {
            name: param.name.clone(),
            ty: read(&param.ty),
            need: param.default.is_none(),
        };
        Some(Takes {
            name: name.to_owned(),
            inputs: known.decl.params.iter().map(input).collect(),
            gives: known.decl.ret_ty.as_ref().map_or(Ty::Unknown, read),
        })
    }

    pub(crate) fn bind(
        &mut self,
        takes: &Takes,
        given: &[Given<'_>],
        whole: bool,
        span: Span,
    ) -> Result<(), CheckError> {
        let of = &takes.name;
        let mut bound = BTreeSet::new();
        for (index, one) in given.iter().enumerate() {
            let place = match one.name {
                Some(name) => takes.inputs.iter().position(|input| input.name == name),
                None => (index < takes.inputs.len()).then_some(index),
            };
            let Some((place, input)) = place.and_then(|at| Some((at, takes.inputs.get(at)?))) else {
                let what = match one.name {
                    Some(name) => {
                        let near = meant(name, takes.inputs.iter().map(|input| input.name.as_str()));
                        format!("`{of}` has no `{name}`{near}")
                    }
                    None => format!("`{of}` is given {} inputs", given.len()),
                };
                let end = if what.ends_with('?') { " " } else { "; " };
                let told = takes.told();
                self.keep(Err(taught(format!("{what}{end}{told}"), one.span)))?;
                continue;
            };
            if !bound.insert(place) {
                let twice = format!("`{of}` is given `{}` twice", input.name);
                self.keep(Err(taught(twice, one.span)))?;
                continue;
            }
            self.fits(of, input, one)?;
        }
        let missing = takes.inputs.iter().enumerate();
        let missing: Vec<&str> = missing
            .filter(|(at, input)| input.need && !bound.contains(at))
            .map(|(_, input)| input.name.as_str())
            .collect();
        if whole && !missing.is_empty() {
            let needs = format!("`{of}` needs {}; {}", listed(missing), takes.told());
            self.keep(Err(taught(needs, span)))?;
        }
        Ok(())
    }

    fn fits(&mut self, of: &str, input: &Input, one: &Given<'_>) -> Result<(), CheckError> {
        if let (Ty::Enum(name), Some(Expr::DotVariant { name: picked, span })) = (&input.ty, one.expr) {
            let fault = self.variant(name, picked, *span);
            return self.keep(fault.map_or(Ok(()), Err));
        }
        if !clash(&input.ty, &one.ty, one.expr) {
            let fault = self.setting(of, &input.name, one.expr);
            return self.keep(fault.map_or(Ok(()), Err));
        }
        let message = format!(
            "`{}` of `{of}` is {}; this is {}",
            input.name,
            say::wanted(&input.ty),
            say::kind(&one.ty)
        );
        self.keep(Err(taught(message, one.span)))
    }

    pub(crate) fn enum_named(&self, name: &str) -> Option<&EnumDecl> {
        match self.program {
            Some(program) => program.modules.iter().find_map(|module| module.enums.get(name)),
            None => self.table.enums.get(name).map(|entry| &entry.decl),
        }
    }

    pub(crate) fn variant(&self, of: &str, picked: &str, span: Span) -> Option<CheckError> {
        let decl = self.enum_named(of)?;
        if decl.variants.iter().any(|one| one == picked) {
            return None;
        }
        let names = || decl.variants.iter().map(String::as_str);
        let near = meant(picked, names());
        let end = if near.is_empty() { "; " } else { " " };
        let message = format!("`{of}` has no `{picked}`{near}{end}it is one of {}", listed(names()));
        Some(taught(message, span))
    }

    fn part_named(&self, name: &str) -> Option<&PartDecl> {
        let modules = &self.program?.modules;
        let mut found = modules.iter().filter_map(|module| module.parts.get(name));
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }

    pub(crate) fn field(&self, of: &Ty, name: &str, span: Span) -> Result<Ty, CheckError> {
        const SIZE: [&str; 3] = ["min", "max", "nominal"];
        const RANGE: [&str; 6] = ["lo", "hi", "mid", "midpoint", "width", "inclusive"];
        let none = |known: &mut dyn Iterator<Item = &str>, what: String| {
            let known: Vec<&str> = known.collect();
            let near = meant(name, known.iter().copied());
            let end = if near.is_empty() { "; " } else { " " };
            let has = if known.is_empty() {
                "it has no fields".to_owned()
            } else {
                format!("it has {}", listed(known))
            };
            Err(taught(format!("{what} has no `{name}`{near}{end}{has}"), span))
        };
        match of {
            Ty::Qty(_) | Ty::AffineQty(_) | Ty::U32 | Ty::F64 if SIZE.contains(&name) => Ok(of.clone()),
            Ty::Range(inner) if RANGE.contains(&name) => Ok(match name {
                "inclusive" => Ty::Bool,
                _ => inner.as_ref().clone(),
            }),
            Ty::Range(_) => none(&mut RANGE.into_iter(), "a range".to_owned()),
            Ty::Qty(_) | Ty::AffineQty(_) | Ty::U32 | Ty::F64 => none(&mut SIZE.into_iter(), say::kind(of)),
            Ty::List(_) | Ty::Str | Ty::Bool => none(&mut core::iter::empty(), say::kind(of)),
            Ty::Part(part) => {
                const FEA: [&str; 4] = ["stress", "moved", "limit", "reserve"];
                if part == "FeaResult" && self.part_named(part).is_none() {
                    return match name {
                        "stress" | "limit" => Ok(Ty::Qty(Dims::PRESSURE)),
                        "moved" => Ok(Ty::Qty(Dims::LENGTH)),
                        "reserve" => Ok(Ty::Qty(Dims::DIMENSIONLESS)),
                        _ => none(&mut FEA.into_iter(), "FEA result".to_owned()),
                    };
                }
                let (Some(decl), Some(program)) = (self.part_named(part), self.program) else {
                    return Ok(Ty::Unknown);
                };
                if let Some(param) = decl.params.iter().find(|param| param.name == name) {
                    let home = program.modules.iter().position(|module| module.parts.contains_key(part));
                    let own = decl.type_params.iter().map(|one| one.name.clone()).collect();
                    return Ok(home.map_or(Ty::Unknown, |home| type_in(program, home, &param.ty, &own, 0)));
                }
                let mut inside = BTreeSet::new();
                member_names(&decl.members, &mut inside);
                if inside.contains(name) {
                    return Ok(Ty::Unknown);
                }
                if name == "fea" && inside.contains("sim") {
                    return Ok(Ty::Part("FeaResult".to_owned()));
                }
                let params = decl.params.iter().map(|param| param.name.as_str());
                none(&mut params.chain(inside.iter().map(String::as_str)), format!("`{part}`"))
            }
            _ => Ok(Ty::Unknown),
        }
    }

    fn around(&self) -> Vec<&str> {
        let Some(program) = self.program else {
            return Vec::new();
        };
        let mut out: Vec<&str> = self.later.iter().map(String::as_str).collect();
        if let Some(own) = program.modules.first() {
            out.extend(own.fns.keys().map(String::as_str));
            out.extend(own.parts.keys().map(String::as_str));
            out.extend(own.enums.keys().map(String::as_str));
            out.extend(own.layers.keys().map(String::as_str));
            out.extend(own.traits.keys().map(String::as_str));
            out.extend(own.uses.keys().map(String::as_str));
            out.extend(own.absent.keys().map(String::as_str));
        }
        out
    }

    pub(crate) fn offered(&self, name: &str) -> bool {
        let modules = self.program.iter().flat_map(|program| &program.modules);
        modules.flat_map(|module| module.traits.values()).any(|decl| {
            decl.fields.iter().any(|field| match field {
                crate::syntax::TraitField::Field { name: known, .. }
                | crate::syntax::TraitField::Method { name: known, .. } => known == name,
                crate::syntax::TraitField::AssocType { .. } => false,
            })
        })
    }

    pub(crate) fn is_known(&self, name: &str, env: &BTreeMap<String, Ty>) -> bool {
        env.contains_key(name)
            || self.type_params.contains(name)
            || self.around().contains(&name)
            || self.table.types.contains_key(name)
            || self.table.ports.contains_key(name)
            || self.table.imported.contains_key(name)
            || self.offered(name)
    }

    pub(crate) fn no_such(&self, what: &str, name: &str, env: &BTreeMap<String, Ty>, span: Span) -> CheckError {
        let near = env.keys().map(String::as_str).chain(self.around());
        let near = match what {
            "function or part" => meant(name, near.chain(builtins::NAMES)),
            "type" => meant(name, near.chain(types::NAMES)),
            _ => meant(name, near),
        };
        let lives = (self.lives)(name).map_or_else(String::new, |path| {
            format!("; to use the one in std, add `use {path}.{{{name}}}` at the top")
        });
        let hint = if lives.is_empty() { near } else { lives };
        taught(format!("there is no {what} `{name}` here{hint}"), span)
    }

    pub(crate) fn check_layer_names<'p>(
        &mut self,
        paths: impl IntoIterator<Item = &'p Path>,
    ) -> Result<(), CheckError> {
        if self.program.is_none() {
            return Ok(());
        }
        for path in paths {
            if let [name] = path.segments.as_slice()
                && !self.around().contains(&name.as_str())
            {
                let fault = self.no_such("trait or layer", name, &BTreeMap::new(), path.span);
                self.keep(Err(fault))?;
            }
        }
        Ok(())
    }

    pub(crate) fn check_place(
        &mut self,
        file: &str,
        label: &str,
        place: &Expr,
        env: &BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        if self.program.is_none() {
            return self.check_expr(file, label, place, env).map(|_| ());
        }
        match place {
            Expr::Ident { name, span } => {
                if self.is_known(name, env) {
                    return Ok(());
                }
                let fault = self.no_such("part", name, env, *span);
                self.keep(Err(fault))
            }
            Expr::Field { target, .. } | Expr::Anchor { target, .. } => {
                self.check_place(file, label, target, env)
            }
            Expr::Index { target, index, .. } => {
                self.check_place(file, label, target, env)?;
                self.check_expr(file, label, index, env).map(|_| ())
            }
            Expr::List { items, .. } => {
                items.iter().try_for_each(|one| self.check_place(file, label, one, env))
            }
            Expr::SelfRef { .. } => Ok(()),
            other => self.check_expr(file, label, other, env).map(|_| ()),
        }
    }
}
