use std::fs;
use std::path::{Path, PathBuf};

use arc_design::{Design, Rewrite, Value, deprecated_cad_hint, moved};
use arc_syntax::{ArcVersion, Lines as _};

use super::migrate::rewrite_source;
use crate::Form;
use crate::Record;
use crate::folder::project::{FsStore, LoadedProject, is_std};
use crate::folder::record::Solved;
use crate::show::render;

struct Change {
    path: PathBuf,
    old: String,
    new: String,
}

fn normalize(value: &Value, kind: &str) -> Option<Value> {
    match value {
        Value::Flag(_) => Some(value.clone()),
        Value::Record(entries) => {
            let mut fields = entries.clone();
            if !fields.iter().any(|(key, _)| key == "kind") {
                fields.insert(0, ("kind".into(), Value::Text(kind.into())));
            }
            Some(Value::List(vec![Value::Record(fields)]))
        }
        Value::List(values) => {
            let mut result = Vec::new();
            for item in values {
                let Value::Record(_) = item else { return None };
                let Value::List(mut wrapped) = normalize(item, kind)? else {
                    return None;
                };
                result.append(&mut wrapped);
            }
            Some(Value::List(result))
        }
        _ => None,
    }
}

fn same_hint(old: &Value, new: &Value) -> bool {
    if old == new {
        return true;
    }
    let (Value::Record(before), Value::Record(after)) = (old, new) else {
        return false;
    };
    before.len() == after.len()
        && before.iter().all(|(name, value)| {
            let Some((_, into, _, rewrite)) = deprecated_cad_hint(name) else {
                return new.field(name) == Some(value);
            };
            match rewrite {
                Rewrite::None => false,
                Rewrite::RenameKey => new.field(into) == Some(value),
                Rewrite::WrapListWithKind(kind) => {
                    normalize(value, kind).is_some_and(|v| new.field(into) == Some(&v))
                }
            }
        })
}

fn equivalent(a: &Design, b: &Design) -> bool {
    a.overlaps == b.overlaps
        && a.meets == b.meets
        && a.checks
            .iter()
            .map(|c| (&c.path, c.pass, &c.say))
            .eq(b.checks.iter().map(|c| (&c.path, c.pass, &c.say)))
        && a.root
            .walk()
            .map(|n| (&n.path, &n.of, &n.poses, &n.pieces))
            .eq(b.root.walk().map(|n| (&n.path, &n.of, &n.poses, &n.pieces)))
        && a.root.walk().zip(b.root.walk()).all(|(before, after)| {
            before.facts.len() == after.facts.len()
                && before.facts.iter().zip(&after.facts).all(|(x, y)| {
                    x.name == y.name
                        && if x.name == "cad" {
                            same_hint(&x.value, &y.value)
                        } else {
                            x.value == y.value
                        }
                })
        })
}

fn svg(root: &Solved<'_>) -> Result<Vec<u8>, String> {
    render::draw((root.design, &root.bodies), Form::Svg, None, &|| {
        moved(&root.library, root.design)
    })
    .map(|drawn| drawn.bytes)
}

fn validate(project: &LoadedProject, old: &Record, new: &Record) -> Result<(), String> {
    let sources = project.rule_sources();
    let mut before = old.review(&sources);
    let mut after = new.review(&sources);
    loop {
        match (before.next(), after.next()) {
            (Some(left), Some(right)) => {
                if left.design.file != right.design.file
                    || !equivalent(left.design, right.design)
                    || left.bodies != right.bodies
                    || svg(&left)? != svg(&right)?
                {
                    return Err(format!(
                        "ARC1004 {}: migration changed the model or drawing\n",
                        left.design.file
                    ));
                }
            }
            (None, None) => break,
            _ => return Err("ARC1004 migration changed the design roots\n".into()),
        }
    }
    let a = before.finish();
    let b = after.finish();
    if a.designs.is_empty()
        || a.problems
            .iter()
            .any(|p| p.cause == crate::folder::record::Cause::Text)
        || !a.designs.keys().eq(b.designs.keys())
        || a.rules != b.rules
        || a.unchecked != b.unchecked
        || a.problems != b.problems
        || project.check_specs(&a.designs) != project.check_specs(&b.designs)
    {
        return Err(
            "ARC1004 migration changed verification results or no design could be evaluated\n"
                .into(),
        );
    }
    Ok(())
}

fn replace(change: &Change, expected: &str, next: &str) -> Result<(), String> {
    let path = &change.path;
    if path.is_symlink() || fs::read_to_string(path).as_deref().ok() != Some(expected) {
        return Err(format!(
            "ARC1005 {} changed during migration or is a symlink\n",
            path.display()
        ));
    }
    arc_syntax::keep(path, next.as_bytes()).map_err(|e| format!("{}: {e}\n", path.display()))
}

fn commit(changes: &[Change]) -> Result<(), String> {
    for (index, change) in changes.iter().enumerate() {
        if let Err(mut error) = replace(change, &change.old, &change.new) {
            for done in changes.iter().take(index).rev() {
                if let Err(reason) = replace(done, &done.new, &done.old) {
                    error.line(format_args!("rollback failed: {reason}"));
                }
            }
            return Err(error);
        }
    }
    Ok(())
}

#[derive(Default, clap::Args)]
pub(crate) struct Migration {
    #[arg(long, help = "Validate and list edits without writing")]
    dry_run: bool,
    #[arg(long, help = "Opt design files into this supported edition")]
    edition: Option<ArcVersion>,
    #[arg(
        long,
        requires = "dry_run",
        help = "Print proposed whole-file replacements as JSON"
    )]
    json: bool,
}

pub(crate) fn migrate(file: &str, rules: &[String], mode: Migration) -> Result<String, String> {
    let root = Path::new(file);
    if is_std(file) {
        return Ok(String::new());
    }
    let project = LoadedProject::load(root, rules, &FsStore)
        .map_err(crate::folder::project::ProjectError::shown)?;
    let old = project.record();
    let mut new = None;
    let mut changes = Vec::new();
    let mut out = String::new();
    for name in &project.files {
        let text = old
            .files
            .get(name)
            .ok_or_else(|| format!("missing {name}\n"))?;
        let Some((next, count)) = rewrite_source(name, text, mode.edition)? else {
            continue;
        };
        if rewrite_source(name, &next, mode.edition)?.is_some() {
            return Err(format!("ARC1004 unstable rewrite in {name}\n"));
        }
        new.get_or_insert_with(|| old.clone())
            .files
            .insert(name.clone(), next.clone());
        let path = if root.is_dir() {
            root.join(name)
        } else {
            root.to_owned()
        };
        let verb = if mode.dry_run {
            "would migrate"
        } else {
            "migrated"
        };
        out.line(format_args!(
            "{verb} {count} deprecated hint(s) in {}",
            path.display()
        ));
        changes.push(Change {
            path,
            old: text.clone(),
            new: next,
        });
    }
    if let Some(new) = new {
        validate(&project, &old, &new)?;
        if !mode.dry_run {
            commit(&changes)?;
        }
    }
    if mode.json {
        let replacements = changes
            .iter()
            .map(|change| (&change.path, &change.new))
            .collect::<std::collections::BTreeMap<_, _>>();
        return serde_json::to_string_pretty(&replacements).map_err(|e| format!("{e}\n"));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "upgrade.test.rs"]
mod tests;
