use std::collections::BTreeMap;

use crate::mid::air::SymbolKind;
use crate::front::syntax::{LayerBinding, TraitField};
use arc_kernel::units::Dims;

use crate::front::check::error::CheckError;
use crate::front::check::hir::{ResolvedPart, ResolvedPort, ResolvedSymbol, SpanRecord};
use crate::front::check::resolve::SymbolTable;
use crate::front::check::typeck::Checker;
use crate::front::check::typeck::ops::{check_bool_cond, check_dim_pair, check_domain_compat};
use crate::front::check::typeck::types::resolve_type_expr;
use crate::front::check::typeck::units::eval_unit_decl_dims;

impl Checker<'_> {
    pub(crate) fn check_types_traits_layers(
        &mut self,
        table: &SymbolTable,
    ) -> Result<Vec<(String, String)>, CheckError> {
        let empty = BTreeMap::new();
        for (name, entry) in &table.units {
            self.spans.push(SpanRecord {
                file: entry.file.clone(),
                symbol: name.clone(),
                span: entry.decl.span,
            });
            let _ = self.check_expr(&entry.file, name, &entry.decl.value, &empty)?;
            let _ = eval_unit_decl_dims(&entry.decl.value, table, 0)?;
        }

        for (name, entry) in &table.types {
            self.spans.push(SpanRecord {
                file: entry.file.clone(),
                symbol: name.clone(),
                span: entry.decl.span,
            });
            let prev_tp = self.push_type_params(&entry.decl.type_params);
            let res = (|| -> Result<(), CheckError> {
                let base_ty = self.resolve_type(&entry.decl.ty)?;
                if let Some(ref r) = entry.decl.refinement {
                    let mut env = BTreeMap::new();
                    env.insert("self".to_owned(), base_ty);
                    let rty = self.check_expr(&entry.file, name, r, &env)?;
                    check_bool_cond(&rty, "where", r.span())?;
                }
                Ok(())
            })();
            self.type_params = prev_tp;
            res?;
        }

        for (tname, entry) in &table.traits {
            let prev_tp = self.push_type_params(&entry.decl.type_params);
            let res = (|| -> Result<(), CheckError> {
                for field in &entry.decl.fields {
                    match field {
                        TraitField::AssocType { .. } => {}
                        TraitField::Field { ty, .. } => {
                            let _ = self.resolve_type(ty)?;
                        }
                        TraitField::Method {
                            name: mname,
                            params,
                            ret_ty,
                            default_body,
                            ..
                        } => {
                            let mut env = BTreeMap::new();
                            for p in params {
                                let pty = self.resolve_type(&p.ty)?;
                                env.insert(p.name.clone(), pty);
                            }
                            let expected_ret = match ret_ty {
                                Some(ret) => Some(self.resolve_type(ret)?),
                                None => None,
                            };
                            if let Some(body) = default_body {
                                let bty = self.check_expr(
                                    &entry.file,
                                    &format!("{tname}.{mname}"),
                                    body,
                                    &env,
                                )?;
                                if let Some(ref rty) = expected_ret {
                                    check_dim_pair("return", rty, &bty, body.span())?;
                                }
                            }
                        }
                    }
                }
                Ok(())
            })();
            self.type_params = prev_tp;
            res?;
        }

        let mut provides = Vec::new();
        for (name, entry) in &table.layers {
            self.spans.push(SpanRecord {
                file: entry.file.clone(),
                symbol: name.clone(),
                span: entry.decl.span,
            });
            let trait_key = entry.decl.trait_path.segments.last().map(String::as_str);
            let local_trait = trait_key.and_then(|k| table.traits.get(k));
            provides.push((entry.decl.trait_path.segments.join("."), name.clone()));
            let empty_env = BTreeMap::new();
            let mut layer_env = BTreeMap::new();
            for b in &entry.decl.bindings {
                if let LayerBinding::Value {
                    name: bname,
                    value,
                    span,
                } = b
                {
                    let vty = self.check_expr(&entry.file, name, value, &empty_env)?;
                    let mut bound_ty = vty.clone();
                    if let Some(tr) = local_trait {
                        for tf in &tr.decl.fields {
                            if let TraitField::Field {
                                name: fname, ty, ..
                            } = tf
                                && fname == bname
                            {
                                let fty = resolve_type_expr(ty, table)?;
                                check_dim_pair("=", &fty, &vty, *span)?;
                                bound_ty = fty;
                            }
                        }
                    }
                    layer_env.insert(bname.clone(), bound_ty);
                }
            }
            for b in &entry.decl.bindings {
                if let LayerBinding::Method { decl, .. } = b {
                    self.check_fn_with_env(&entry.file, &decl.name, decl, &layer_env)?;
                }
            }
        }
        provides.sort();
        Ok(provides)
    }

    pub(crate) fn check_verif_and_tests(&mut self, table: &SymbolTable) -> Result<(), CheckError> {
        for (name, entry) in &table.invariants {
            let mut env = BTreeMap::new();
            for p in &entry.decl.params {
                env.insert(p.name.clone(), resolve_type_expr(&p.ty, table)?);
            }
            if let Some(ref o) = entry.decl.origin {
                self.record_origin(&entry.file, name, o, &env)?;
            }
            let ity = self.check_expr(&entry.file, name, &entry.decl.body, &env)?;
            check_bool_cond(&ity, "invariant", entry.decl.body.span())?;
        }
        for (name, entry) in &table.props {
            let mut env = BTreeMap::new();
            for p in &entry.decl.params {
                let pty = resolve_type_expr(&p.ty, table)?;
                if let Some(ref d) = p.domain {
                    let dty = self.check_expr(&entry.file, name, d, &env)?;
                    check_domain_compat(&pty, &dty, p.span)?;
                }
                env.insert(p.name.clone(), pty);
            }
            if let Some(ref o) = entry.decl.origin {
                self.record_origin(&entry.file, name, o, &env)?;
            }
            let pty = self.check_expr(&entry.file, name, &entry.decl.body, &env)?;
            check_bool_cond(&pty, "prop", entry.decl.body.span())?;
        }
        for (name, entry) in &table.specs {
            let empty = BTreeMap::new();
            if let Some(ref o) = entry.decl.header_origin {
                self.record_origin(&entry.file, name, o, &empty)?;
            }
            if let Some(ref o) = entry.decl.origin {
                self.record_origin(&entry.file, name, o, &empty)?;
            }
            for inv in &entry.decl.invariants {
                if let Some(ref o) = inv.origin {
                    self.record_origin(&entry.file, name, o, &empty)?;
                }
                let ity = self.check_expr(&entry.file, name, &inv.expr, &empty)?;
                check_bool_cond(&ity, "invariant", inv.expr.span())?;
            }
        }
        for (file, test) in &table.tests {
            let mut env = BTreeMap::new();
            for p in &test.params {
                env.insert(p.name.clone(), resolve_type_expr(&p.ty, table)?);
            }
            for s in &test.body {
                self.check_stmt(file, &test.name, s, &mut env)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn collect_symbols(
    table: &SymbolTable,
    resolved_parts: &BTreeMap<String, ResolvedPart>,
    ports: &BTreeMap<String, ResolvedPort>,
) -> Result<Vec<ResolvedSymbol>, CheckError> {
    let mut symbols = Vec::new();
    for rp in resolved_parts.values() {
        symbols.push(ResolvedSymbol {
            name: rp.name.clone(),
            kind: SymbolKind::Part,
            is_pub: rp.is_pub,
            dims: Dims::DIMENSIONLESS,
            span: rp.span,
        });
    }
    for p in ports.values() {
        symbols.push(ResolvedSymbol {
            name: p.name.clone(),
            kind: SymbolKind::Port,
            is_pub: p.is_pub,
            dims: p.effort_dims,
            span: p.span,
        });
    }
    for (name, entry) in &table.types {
        let dims = resolve_type_expr(&entry.decl.ty, table)?
            .dims()
            .unwrap_or(Dims::DIMENSIONLESS);
        symbols.push(ResolvedSymbol {
            name: name.clone(),
            kind: SymbolKind::Type,
            is_pub: entry.is_pub,
            dims,
            span: entry.decl.span,
        });
    }
    for (name, entry) in &table.enums {
        symbols.push(ResolvedSymbol {
            name: name.clone(),
            kind: SymbolKind::Enum,
            is_pub: entry.is_pub,
            dims: Dims::DIMENSIONLESS,
            span: entry.decl.span,
        });
    }
    for (name, entry) in &table.units {
        let dims = eval_unit_decl_dims(&entry.decl.value, table, 0)?;
        symbols.push(ResolvedSymbol {
            name: name.clone(),
            kind: SymbolKind::Const,
            is_pub: entry.is_pub,
            dims,
            span: entry.decl.span,
        });
    }
    for (name, entry) in &table.layers {
        symbols.push(ResolvedSymbol {
            name: name.clone(),
            kind: SymbolKind::Layer,
            is_pub: entry.is_pub,
            dims: Dims::DIMENSIONLESS,
            span: entry.decl.span,
        });
    }
    symbols.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(symbols)
}
