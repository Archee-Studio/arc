use arc_syntax::{
    EnumDecl, ExprKind, Field, MatchArm, Name, Path, Pattern, Span, SpecDecl, kind as dims_of,
};

use super::sugar::Outcome;
use super::{Engine, Found, Scope};
use crate::library::Of;
use crate::value::{Value, alike};

impl<'a> Engine<'a> {
    pub(super) fn suits(&self, kind: &str, value: &Value, file: usize, field: &Field) -> Found<()> {
        let good = match kind {
            "any" => true,
            crate::kind::BEVEL => match value {
                Value::List(_) => true,
                Value::Number(size) => {
                    size.dims == crate::value::Quantity::length(0.0).dims
                        || (size.base == 0.0 && size.dims == [0; 5])
                }
                _ => false,
            },
            "flag" | "text" | "list" | "record" | "part" => value.what() == kind,
            "standard" => matches!(value, Value::Text(_) | Value::Record(_)),
            _ => match (dims_of(kind), value) {
                (Some(dims), Value::Number(quantity)) => {
                    alike(quantity.dims, dims) || (quantity.base == 0.0 && quantity.dims == [0; 5])
                }
                _ => false,
            },
        };
        if good {
            return Ok(());
        }
        let fix = match kind {
            "length" => "give it a length such as 20 mm".to_owned(),
            "angle" => "give it an angle such as 30 deg".to_owned(),
            "flag" => "write true or false".to_owned(),
            crate::kind::BEVEL => {
                "write 2 mm, or [3 mm, 15 deg] for a length and its angle".to_owned()
            }
            _ => format!("give it a {kind}"),
        };
        self.fail(
            file,
            field.value.span,
            format!("`{}` needs {kind}, got {}", field.name.text, value.what()),
            fix,
        )
    }

    pub(super) fn find_enum(&self, file: usize, name: &str) -> Option<(usize, &'a EnumDecl)> {
        if let Some(loaded) = self.library.files.get(file)
            && let Some(found) = loaded.file.enums.iter().find(|e| e.name.text == name)
        {
            return Some((file, found));
        }
        for (idx, loaded) in self.library.files.iter().enumerate() {
            if idx == file {
                continue;
            }
            if let Some(found) = loaded.file.enums.iter().find(|e| e.name.text == name) {
                return Some((idx, found));
            }
        }
        None
    }

    pub(super) fn find_spec(&self, file: usize, name: &str) -> Option<(usize, &'a SpecDecl)> {
        if let Some(loaded) = self.library.files.get(file)
            && let Some(found) = loaded.file.specs.iter().find(|s| s.name.text == name)
        {
            return Some((file, found));
        }
        for (idx, loaded) in self.library.files.iter().enumerate() {
            if idx == file {
                continue;
            }
            if let Some(found) = loaded.file.specs.iter().find(|s| s.name.text == name) {
                return Some((idx, found));
            }
        }
        None
    }

    pub(super) fn resolve_enum_path(
        &self,
        file: usize,
        first: &Name,
        path: &Path,
    ) -> Found<Option<(Outcome, usize)>> {
        let Some((_, decl)) = self.find_enum(file, &first.text) else {
            return Ok(None);
        };
        let Some(second) = path.names.get(1) else {
            let examples: Vec<String> = decl
                .variants
                .iter()
                .take(3)
                .map(|v| format!("{}.{}", decl.name.text, v.text))
                .collect();
            return self.fail(
                file,
                first.span,
                format!("enum `{}` needs a variant name", decl.name.text),
                format!("write one of {}", examples.join(", ")),
            );
        };
        if decl.variants.iter().any(|v| v.text == second.text) {
            let value = Value::Text(format!("{}.{}", decl.name.text, second.text));
            return Ok(Some((Outcome::Val(value), 1)));
        }
        let valid: Vec<String> = decl
            .variants
            .iter()
            .map(|v| format!("{}.{}", decl.name.text, v.text))
            .collect();
        self.fail(
            file,
            second.span,
            format!("enum `{}` has no variant `{}`", decl.name.text, second.text),
            format!("use one of {}", valid.join(", ")),
        )
    }

    pub(super) fn check_match_exhaustiveness(
        &self,
        file: usize,
        arms: &[MatchArm],
        span: Span,
    ) -> Found<()> {
        let mut has_wild = false;
        let mut enum_hits: Vec<(String, Vec<String>)> = Vec::new();
        for arm in arms {
            for pattern in &arm.patterns {
                match pattern {
                    Pattern::Wild => has_wild = true,
                    Pattern::Value(expr) => {
                        if let ExprKind::Path(path) = &expr.kind
                            && let [en, var] = path.names.as_slice()
                            && let Some((_, decl)) = self.find_enum(file, &en.text)
                        {
                            if !decl.variants.iter().any(|v| v.text == var.text) {
                                let valid: Vec<String> = decl
                                    .variants
                                    .iter()
                                    .map(|v| format!("{}.{}", decl.name.text, v.text))
                                    .collect();
                                return self.fail(
                                    file,
                                    var.span,
                                    format!(
                                        "enum `{}` has no variant `{}`",
                                        decl.name.text, var.text
                                    ),
                                    format!("use one of {}", valid.join(", ")),
                                );
                            }
                            if let Some((_, seen)) =
                                enum_hits.iter_mut().find(|(n, _)| n == &en.text)
                            {
                                if !seen.contains(&var.text) {
                                    seen.push(var.text.clone());
                                }
                            } else {
                                enum_hits.push((en.text.clone(), vec![var.text.clone()]));
                            }
                        }
                    }
                    Pattern::Range { .. } => {}
                }
            }
        }
        if has_wild {
            return Ok(());
        }
        for (enum_name, seen) in enum_hits {
            let Some((_, decl)) = self.find_enum(file, &enum_name) else {
                continue;
            };
            let missing: Vec<String> = decl
                .variants
                .iter()
                .filter(|v| !seen.contains(&v.text))
                .map(|v| format!("{enum_name}.{}", v.text))
                .collect();
            if !missing.is_empty() {
                return self.fail(
                    file,
                    span,
                    format!(
                        "non-exhaustive match on enum `{enum_name}`: missing {}",
                        missing.join(", ")
                    ),
                    format!(
                        "add arms for {} or a `_ => ...` fallback",
                        missing.join(", ")
                    ),
                );
            }
        }
        Ok(())
    }

    pub(super) fn value_matches_kind(
        &self,
        file: usize,
        kind: &str,
        value: &Value,
    ) -> Result<(), String> {
        if kind == "any" {
            return Ok(());
        }
        if let Some((_, decl)) = self.find_enum(file, kind) {
            let ok = value.text().is_some_and(|t| {
                t.strip_prefix(&format!("{}.", decl.name.text))
                    .is_some_and(|v| decl.variants.iter().any(|known| known.text == v))
            });
            if ok {
                return Ok(());
            }
            let valid: Vec<String> = decl
                .variants
                .iter()
                .map(|v| format!("{}.{}", decl.name.text, v.text))
                .collect();
            return Err(format!(
                "expected enum `{}` ({}), got {value}",
                decl.name.text,
                valid.join(", ")
            ));
        }
        if let Some((spec_file, spec)) = self.find_spec(file, kind) {
            return self.value_matches_spec(spec_file, spec, value);
        }
        if let Some((def_file, def_idx)) = self.library.find_type(file, kind)
            && let Some(refinement) = self.library.refinement((def_file, def_idx))
        {
            return self.value_matches_kind(def_file, &refinement.base.text, value);
        }
        if matches!(
            kind,
            "flag" | "text" | "list" | "record" | "part" | "standard"
        ) {
            return if value.what() == kind {
                Ok(())
            } else {
                Err(format!("expected {kind}, got {}", value.what()))
            };
        }
        if let Some(dims) = dims_of(kind) {
            return match value {
                Value::Number(q) if alike(q.dims, dims) || (q.base == 0.0 && q.dims == [0; 5]) => {
                    Ok(())
                }
                _ => Err(format!("expected {kind}, got {}", value.what())),
            };
        }
        Err(format!("unknown kind `{kind}`"))
    }

    pub(super) fn value_matches_spec(
        &self,
        spec_file: usize,
        spec: &SpecDecl,
        value: &Value,
    ) -> Result<(), String> {
        match value {
            Value::Record(_) => {
                for field in &spec.fields {
                    let Some(val) = value.field(&field.name.text) else {
                        return Err(format!(
                            "missing required field `{}` for spec `{}`",
                            field.name.text, spec.name.text
                        ));
                    };
                    self.value_matches_kind(spec_file, &field.kind.text, val)
                        .map_err(|msg| {
                            format!(
                                "field `{}` in spec `{}`: {msg}",
                                field.name.text, spec.name.text
                            )
                        })?;
                }
                Ok(())
            }
            Value::Thing { id, .. } => {
                let Ok(scope) = self.scope(*id) else {
                    return Err(format!("cannot inspect part for spec `{}`", spec.name.text));
                };
                for field in &spec.fields {
                    if !self.has(&scope, &field.name.text) {
                        return Err(format!(
                            "part `{}` is missing required field `{}` for spec `{}`",
                            scope.name, field.name.text, spec.name.text
                        ));
                    }
                    let Ok(val) = self.peek(*id, &field.name, spec_file) else {
                        return Err(format!(
                            "cannot evaluate field `{}` of `{}` for spec `{}`",
                            field.name.text, scope.name, spec.name.text
                        ));
                    };
                    self.value_matches_kind(spec_file, &field.kind.text, &val)
                        .map_err(|msg| {
                            format!(
                                "field `{}` in `{}` for spec `{}`: {msg}",
                                field.name.text, scope.name, spec.name.text
                            )
                        })?;
                }
                Ok(())
            }
            other => Err(format!(
                "spec `{}` requires a record or part, got {}",
                spec.name.text,
                other.what()
            )),
        }
    }

    pub(crate) fn check_part_specs(&self, id: usize) -> Found<()> {
        let scope = self.scope(id)?;
        let Of::Part(file, part_idx) = scope.of else {
            return Ok(());
        };
        let Some(part) = self.library.part((file, part_idx)) else {
            return Ok(());
        };
        for spec_ref in &part.implements {
            let Some((spec_file, spec)) = self.find_spec(file, &spec_ref.text) else {
                return self.fail(
                    file,
                    spec_ref.span,
                    format!("there is no spec `{}`", spec_ref.text),
                    "declare it with `spec Name { field: kind }`",
                );
            };
            for field in &spec.fields {
                if !self.has(&scope, &field.name.text) {
                    return self.fail(
                        file,
                        part.name.span,
                        format!(
                            "part `{}` implements `{}` but is missing `{}`: {}",
                            part.name.text, spec.name.text, field.name.text, field.kind.text
                        ),
                        format!(
                            "add `{}` = ... to part `{}`",
                            field.name.text, part.name.text
                        ),
                    );
                }
                let val = self.peek(id, &field.name, file)?;
                if let Err(msg) = self.value_matches_kind(spec_file, &field.kind.text, &val) {
                    return self.fail(
                        file,
                        part.name.span,
                        format!(
                            "part `{}` fails spec `{}` on `{}`: {msg}",
                            part.name.text, spec.name.text, field.name.text
                        ),
                        format!("make `{}` have kind `{}`", field.name.text, field.kind.text),
                    );
                }
            }
        }
        Ok(())
    }

    pub(super) fn check_contract_input(
        &self,
        scope: &Scope<'a>,
        kind: &str,
        value: &Value,
        err_file: usize,
        field: &Field,
    ) -> Found<()> {
        if let Some((_, decl)) = self.find_enum(scope.file, kind) {
            if let Err(msg) = self.value_matches_kind(scope.file, kind, value) {
                let valid: Vec<String> = decl
                    .variants
                    .iter()
                    .map(|v| format!("{}.{}", decl.name.text, v.text))
                    .collect();
                return self.fail(
                    err_file,
                    field.value.span,
                    format!("`{}` {msg}", field.name.text),
                    format!("use one of {}", valid.join(", ")),
                );
            }
            return Ok(());
        }
        if let Some((spec_file, spec)) = self.find_spec(scope.file, kind)
            && let Err(msg) = self.value_matches_spec(spec_file, spec, value)
        {
            return self.fail(
                err_file,
                field.value.span,
                format!(
                    "`{}` fails spec `{}`: {msg}",
                    field.name.text, spec.name.text
                ),
                format!("pass a record or part matching `spec {}`", spec.name.text),
            );
        }
        Ok(())
    }
}
