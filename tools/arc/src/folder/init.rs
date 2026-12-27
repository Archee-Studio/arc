use std::fs;
use std::path::Path;

use arc_syntax::Lines as _;
use arc_syntax::nearest_within;

use crate::Outcome;

const DEFAULT_DIR: &str = "design";
const CONTRACT: &str = "contract.json";

pub(crate) struct Archetype {
    pub(crate) name: &'static str,
    pub(crate) summary: &'static str,
    pub(crate) files: &'static [(&'static str, &'static str)],
}

include!(concat!(env!("OUT_DIR"), "/templates.rs"));

pub(crate) fn list() -> Outcome {
    let mut out = String::new();
    for item in ARCHETYPES {
        out.line(format_args!("{:<10} {}", item.name, item.summary));
    }
    Ok((out, true))
}

pub(crate) fn scaffold(kind: Option<&str>, dir: Option<&str>) -> Outcome {
    let Some(kind) = kind else {
        let (all, _) = list()?;
        return Err(format!(
            "say which starter\n    fix: `arc init --kind KIND`, KIND one of:\n{all}"
        ));
    };
    let Some(item) = ARCHETYPES.iter().find(|entry| entry.name == kind) else {
        let names = ARCHETYPES.iter().map(|entry| entry.name);
        let all: Vec<&str> = names.clone().collect();
        let fix = match nearest_within(kind, names, 2) {
            Some(near) => format!("did you mean `{near}`? valid kinds: {}", all.join(", ")),
            None => format!("valid kinds: {}", all.join(", ")),
        };
        return Err(format!("unknown archetype `{kind}`\n    fix: {fix}\n"));
    };
    let target = Path::new(dir.unwrap_or(DEFAULT_DIR));
    for (name, _) in item.files {
        let path = target.join(name);
        if path.exists() {
            return Err(format!(
                "`{}` already exists\n    fix: choose an empty folder or remove existing files\n",
                path.display()
            ));
        }
    }
    fs::create_dir_all(target)
        .map_err(|err| format!("cannot create `{}`: {err}\n", target.display()))?;
    for (name, text) in item.files {
        let path = target.join(name);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)
                .map_err(|err| format!("cannot create `{}`: {err}\n", folder.display()))?;
        }
        fs::write(&path, text)
            .map_err(|err| format!("cannot write `{}`: {err}\n", path.display()))?;
    }
    let mut out = String::new();
    out.line(format_args!(
        "initialized {} in {}",
        item.name,
        target.display()
    ));
    for (name, _) in item.files {
        out.line(format_args!("  {}", target.join(name).display()));
    }
    out.line(format_args!("next: `arc verify {}`", target.display()));
    if item.files.iter().any(|(name, _)| *name == CONTRACT) {
        out.line(format_args!(
            "{} starts empty: add a datum, fit, size or power line only for what the person asked for",
            target.join(CONTRACT).display()
        ));
    }
    Ok((out, true))
}
