use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use arc_syntax::{Lines as _, nearest_within};
use serde::Deserialize;

use crate::Outcome;

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(value_name = "TEMPLATE", help = "Starter template name")]
    template: String,
    #[arg(
        value_name = "DIR",
        help = "Target folder (defaults to the template name)"
    )]
    dir: Option<String>,
}

#[derive(Deserialize)]
struct Template {
    name: String,
    summary: String,
    files: Vec<(String, String)>,
}

static TEMPLATES: LazyLock<Vec<Template>> =
    LazyLock::new(|| serde_json::from_str(include_str!("templates.json")).unwrap_or_default());

pub(crate) fn scaffold(template: &str, dir: Option<&str>) -> Outcome {
    let Some(item) = TEMPLATES.iter().find(|entry| entry.name == template) else {
        let names = TEMPLATES.iter().map(|entry| entry.name.as_str());
        let all: Vec<&str> = names.clone().collect();
        let fix = match nearest_within(template, names, 2) {
            Some(near) => format!("did you mean `{near}`? templates: {}", all.join(", ")),
            None => format!("templates: {}", all.join(", ")),
        };
        return Err(format!("unknown template `{template}`\n    fix: {fix}\n"));
    };
    let target = Path::new(dir.unwrap_or(&item.name));
    for (name, _) in &item.files {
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
    for (name, text) in &item.files {
        let path = target.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("cannot create `{}`: {err}\n", parent.display()))?;
        }
        fs::write(&path, text)
            .map_err(|err| format!("cannot write `{}`: {err}\n", path.display()))?;
    }
    let mut out = String::new();
    out.line(format_args!(
        "created {} ({}) in {}",
        item.name,
        item.summary,
        target.display()
    ));
    for (name, _) in &item.files {
        out.line(format_args!("  {}", target.join(name).display()));
    }
    out.line(format_args!(
        "next: `arc fmt --width 120 --check {}` && `arc verify --fast {}` && `arc test {}`",
        target.display(),
        target.display(),
        target.display()
    ));
    Ok((out, true))
}

pub(super) fn run(args: Args) -> Outcome {
    scaffold(&args.template, args.dir.as_deref())
}

#[cfg(test)]
#[path = "new.test.rs"]
mod tests;
