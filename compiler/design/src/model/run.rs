use std::cell::RefCell;

use arc_solid::Body;
use arc_syntax::{Report, Span};

use super::{Builder, Design, bodies};
use crate::eval::{Engine, Gap};
use crate::lever::Ask;
use crate::library::Library;
use crate::memo::PartMemo;

pub fn design(library: &Library, part: Option<&str>) -> Result<(Design, Vec<Body>), Vec<Report>> {
    attempt(library, part, &Ask::default())
}

pub fn design_with_memo(
    library: &Library,
    part: Option<&str>,
    memo: &mut PartMemo,
) -> Result<(Design, Vec<Body>), Vec<Report>> {
    attempt_with_memo(library, part, &Ask::default(), memo)
}

pub fn attempt(
    library: &Library,
    part: Option<&str>,
    ask: &Ask,
) -> Result<(Design, Vec<Body>), Vec<Report>> {
    let mut memo = PartMemo::temporary();
    attempt_with_memo(library, part, ask, &mut memo)
}

pub fn attempt_with_memo(
    library: &Library,
    part: Option<&str>,
    ask: &Ask,
    memo: &mut PartMemo,
) -> Result<(Design, Vec<Body>), Vec<Report>> {
    let memo_cell = RefCell::new(std::mem::take(memo));
    let out = run_attempt(library, part, ask, &memo_cell);
    *memo = memo_cell.into_inner();
    out
}

fn suggest_part(root: &super::Node, wanted: &str) -> Option<String> {
    let suffix = format!(".{wanted}");
    let mut hits: Vec<String> = root
        .walk()
        .filter(|node| node.path.ends_with(&suffix))
        .map(|node| node.path.clone())
        .collect();
    hits.sort_by_key(|path| (path.matches('.').count(), path.len()));
    hits.truncate(3);
    if hits.is_empty() {
        None
    } else {
        Some(format!("did you mean `{}`?", hits.join("` or `")))
    }
}

fn run_attempt(
    library: &Library,
    part: Option<&str>,
    ask: &Ask,
    memo: &RefCell<PartMemo>,
) -> Result<(Design, Vec<Body>), Vec<Report>> {
    let engine = Engine::new(library, ask);
    let file = library.root();
    let loaded = library.files.get(file);
    let source = engine.source(file);
    let wrong =
        |message: String, fix: &str| vec![Report::new(&source, Span::default(), message, fix)];
    let (head, rest) = part.map_or((None, ""), |path| {
        path.split_once('.')
            .map_or((Some(path), ""), |(head, rest)| (Some(head), rest))
    });
    if let Some(asked) = part
        && let Some(name) = head
        && library.find(file, name).is_none()
        && let Some(main) = loaded.and_then(|loaded| loaded.main())
        && let Some(main) = library
            .part((file, main))
            .map(|part| part.name.text.clone())
        && main != name
    {
        let whole = format!("{main}.{asked}");
        if let Ok(done) = run_attempt(library, Some(&whole), ask, memo) {
            return Ok(done);
        }
    }
    let target = match head {
        Some(name) => library.find(file, name),
        None => loaded
            .and_then(|loaded| loaded.main())
            .map(|main| (file, main)),
    };
    let Some(target) = target else {
        let names: Vec<&str> = library.visible(file).collect();
        return Err(match head {
            Some(name) => {
                let asked = part.unwrap_or(name);
                let hint = loaded
                    .and_then(|loaded| loaded.main())
                    .and_then(|main| engine.root((file, main), Gap::Told))
                    .and_then(|id| {
                        let mut builder = Builder::new(&engine, Some(memo));
                        builder.root(id).ok()
                    })
                    .and_then(|root| suggest_part(&root, asked));
                let fix = hint.unwrap_or_else(|| format!("this file knows {}", names.join(", ")));
                wrong(format!("there is no part `{name}` here"), &fix)
            }
            None => wrong(
                "this file holds no part".to_owned(),
                "add `part name { ... }`",
            ),
        });
    };
    let id = engine.root(target, Gap::Told).ok_or_else(Vec::new)?;
    let mut builder = Builder::new(&engine, Some(memo));
    let root = builder.root(id)?;
    let mut design = builder.finish(source.name.clone(), root);
    if !rest.is_empty() {
        let Some(found) = design.part(rest) else {
            let fix = suggest_part(&design.root, rest)
                .unwrap_or_else(|| "run `arc read FILE` to see the tree".to_owned());
            return Err(wrong(
                format!("`{}` has no part `{rest}`", design.root.name),
                &fix,
            ));
        };
        design = found;
    }
    if ask.light {
        return Ok((design, Vec::new()));
    }
    let solids = bodies(&design.root).map_err(|(message, fix)| wrong(message, &fix))?;
    Ok((design, solids))
}

#[cfg(test)]
#[path = "run.test.rs"]
mod tests;
