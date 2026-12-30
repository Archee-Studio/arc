use crate::check::error::CheckError;
use crate::check::kept::unkept;
use crate::check::near::{listed, meant};
use crate::check::resolve::gather;
use crate::check::typeck::faults_in;
use crate::check::typeck::inputs::taught;
use crate::eval::{Program, ProgramEnv, Reader};
use crate::syntax::{File, ItemKind, Span, UseTarget, parse};

const SHOWN: usize = 24;

pub type Lives<'a> = &'a dyn Fn(&str) -> Option<String>;

fn exports(module: &ProgramEnv) -> Vec<&str> {
    let mut out: Vec<&str> = module.parts.keys().map(String::as_str).collect();
    out.extend(module.fns.keys().map(String::as_str));
    out.extend(module.enums.keys().map(String::as_str));
    out.extend(module.layers.keys().map(String::as_str));
    out.extend(module.traits.keys().map(String::as_str));
    out.extend(module.types.keys().map(String::as_str));
    out.extend(module.ports.keys().map(String::as_str));
    out.extend(module.uses.keys().map(String::as_str));
    out
}

fn wrong_use(program: &Program, name: &str, from: &str, span: Span) -> Option<CheckError> {
    let own = program.modules.first()?;
    if let Some(path) = own.absent.get(name) {
        return Some(taught(format!("`{name}` is used from `{from}`, and there is no file `{path}`"), span));
    }
    let (index, original) = own.uses.get(name)?;
    let known = exports(program.modules.get(*index)?);
    if known.contains(&original.as_str()) {
        return None;
    }
    let near = meant(original, known.iter().copied());
    let more = if near.is_empty() {
        format!("; it has {}", listed(known.into_iter().take(SHOWN)))
    } else {
        near
    };
    Some(taught(format!("`{from}` has no `{original}`{more}"), span))
}

fn wrong_uses(program: &Program, file: &File) -> Vec<CheckError> {
    let mut out = Vec::new();
    for item in &file.items {
        let ItemKind::Use(decl) = &item.kind else {
            continue;
        };
        match &decl.target {
            UseTarget::Plain => {
                if let Some((name, folder)) = decl.path.segments.split_last() {
                    out.extend(wrong_use(program, name, &folder.join("."), decl.span));
                }
            }
            UseTarget::Group(items) => {
                let from = decl.path.segments.join(".");
                out.extend(items.iter().filter_map(|one| wrong_use(program, &one.name, &from, one.span)));
            }
        }
    }
    out
}

pub fn faults(path: &str, read: Reader<'_>, lives: Lives<'_>) -> Vec<CheckError> {
    let Some(source) = read(path) else {
        return Vec::new();
    };
    let parsed = parse(&source);
    if !parsed.errors.is_empty() {
        return Vec::new();
    }
    let program = match Program::load(path, read) {
        Ok(program) => program,
        Err(err) => return vec![taught(err.to_string(), Span::EMPTY)],
    };
    let mut out = wrong_uses(&program, &parsed.file);
    out.extend(unkept(&program, &parsed.file));
    match gather(&[(path.to_owned(), parsed.file)]) {
        Ok(table) => out.extend(faults_in(&table, &program, lives)),
        Err(err) => out.push(err),
    }
    let mut seen = Vec::new();
    out.retain(|fault| {
        let key = (fault.span(), fault.to_string());
        let fresh = !seen.contains(&key);
        if fresh {
            seen.push(key);
        }
        fresh
    });
    out.sort_by_key(|fault| fault.span().map(|span| span.start));
    out
}
