use arc_design::{Design, Rewrite, deprecated_cad_hint, deprecation_message};
use arc_syntax::{
    ArcVersion, Expr, ExprKind, Field, Lines as _, Member, Source, format, parse, parse_with_header,
};

use crate::ask::note::Note;
use crate::folder::find;
use crate::folder::project::is_std;

pub(crate) fn tidy(file: &str, rules: &[String]) -> Result<String, String> {
    let mut out = String::new();
    for path in std::iter::once(file).chain(rules.iter().map(String::as_str)) {
        if is_std(path) {
            continue;
        }
        let Some(text) = find::file(path) else {
            continue;
        };
        let source = Source::new(path, text);
        let (_, reports) = parse(&source);
        if !reports.is_empty() {
            return Err(find::shown(&reports));
        }
        let neat = format(&source);
        if neat != source.text {
            arc_syntax::keep(path, neat.as_bytes()).map_err(|err| format!("{path}: {err}\n"))?;
            out.line(format_args!("tidied {path}"));
        }
    }
    Ok(out)
}

struct Edits<'a> {
    source: &'a str,
    cursor: usize,
    out: String,
}

impl Edits<'_> {
    fn replace(&mut self, start: usize, end: usize, text: &str) -> Option<()> {
        let unchanged = self.source.get(self.cursor..start)?;
        self.source.get(start..end)?;
        self.out.push_str(unchanged);
        self.out.push_str(text);
        self.cursor = end;
        Some(())
    }

    fn tag(&mut self, expr: &Expr, kind: &str) -> Option<()> {
        let ExprKind::Record { of: None, fields } = &expr.kind else {
            return None;
        };
        if fields.iter().any(|field| field.name.text == "kind") {
            return Some(());
        }
        let raw = self.source.get(expr.span.start..expr.span.end)?;
        raw.strip_prefix('{')?;
        let at = expr.span.start + 1;
        let comma = if fields.is_empty() { "" } else { "," };
        self.replace(at, at, &format!(" kind = \"{kind}\"{comma} "))
    }

    fn field(&mut self, field: &Field, into: &str, rewrite: Rewrite) -> Option<()> {
        let name = field.name.span;
        self.replace(name.start, name.end, into)?;
        let value = &field.value;
        match rewrite {
            Rewrite::None => None,
            Rewrite::RenameKey => Some(()),
            Rewrite::WrapListWithKind(kind) => match &value.kind {
                ExprKind::Flag(_) => Some(()),
                ExprKind::Record { of: None, .. } => {
                    self.replace(value.span.start, value.span.start, "[")?;
                    self.tag(value, kind)?;
                    self.replace(value.span.end, value.span.end, "]")
                }
                ExprKind::List(items) => items.iter().try_for_each(|item| self.tag(item, kind)),
                _ => None,
            },
        }
    }
}

pub(crate) fn rewrite_source(
    path: &str,
    text: &str,
    edition: Option<ArcVersion>,
) -> Result<Option<(String, usize)>, String> {
    let source = Source::new(path, text.to_owned());
    let (file, reports, header) = parse_with_header(&source);
    if !reports.is_empty() {
        return Err(find::shown(&reports));
    }
    let mut edits = Edits {
        source: text,
        cursor: 0,
        out: String::new(),
    };
    if let Some(target) = edition {
        let (Some(current), Some(span)) = (file.version, header) else {
            return Err(format!("ARC1007 missing version in {path}\n"));
        };
        if target < current || !target.is_supported() {
            return Err(format!(
                "ARC1007 {path}: cannot upgrade {current} to {target}\n"
            ));
        }
        if target != current {
            edits
                .replace(span.start, span.end, &target.to_string())
                .ok_or_else(|| format!("ARC1007 invalid version span in {path}\n"))?;
        }
    }
    let mut count = 0;
    for part in &file.parts {
        for member in &part.members {
            let Member::Set(cad) = member else { continue };
            if cad.name.text != "cad" {
                continue;
            }
            let ExprKind::Record { of: None, fields } = &cad.value.kind else {
                continue;
            };
            for field in fields {
                let Some((_, into, _, rewrite)) = deprecated_cad_hint(&field.name.text) else {
                    continue;
                };
                if fields.iter().any(|f| f.name.text == into) {
                    return Err(format!(
                        "ARC1003 {path}: both cad.{} and cad.{into} exist\n",
                        field.name.text
                    ));
                }
                if fields
                    .iter()
                    .any(|f| f.name.text == field.name.text && f.name.span != field.name.span)
                {
                    return Err(format!(
                        "ARC1003 {path}: duplicate cad.{}\n",
                        field.name.text
                    ));
                }
                if edits.field(field, into, rewrite).is_some() {
                    count += 1;
                } else {
                    return Err(format!(
                        "ARC1003 {path}: no safe rewrite for cad.{}\n",
                        field.name.text
                    ));
                }
            }
        }
    }
    if edits.cursor == 0 {
        return Ok(None);
    }
    let tail = text
        .get(edits.cursor..)
        .ok_or_else(|| format!("ARC1003 invalid edit boundary in {path}\n"))?;
    edits.out.push_str(tail);
    let next = if count == 0 {
        edits.out
    } else {
        format(&Source::new(path, edits.out))
    };
    Ok(Some((next, count)))
}

pub(crate) fn deprecations(design: &Design) -> Vec<Note> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        let Some(fact) = node.facts.iter().find(|fact| fact.name == "cad") else {
            continue;
        };
        let arc_design::Value::Record(fields) = &fact.value else {
            continue;
        };
        for (name, _) in fields {
            let Some(message) = deprecation_message(name) else {
                continue;
            };
            out.push(Note {
                file: fact.file.clone(),
                line: fact.line,
                at: format!("{}.cad.{name}", node.path),
                message: format!("ARC1002 {message}"),
                fix: "run `arc verify --fix`",
            });
        }
    }
    out
}

#[cfg(test)]
#[path = "migrate.test.rs"]
mod tests;
