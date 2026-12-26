mod surface;

use crate::Outcome;
use arc_syntax::{ArcVersion, Lines as _, SUPPORTED_MAX, SUPPORTED_MIN};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(clap::Args)]

pub(super) struct Args {
    #[arg(long, conflicts_with_all=["json","guide"], help = "Compare an earlier JSON registry")]
    against: Option<PathBuf>,
    #[arg(long, conflicts_with_all=["json","edition"], help = "Print release and migration notes")]
    guide: bool,
    #[arg(long, help = "Print a machine-readable snapshot")]
    json: bool,
    #[arg(long, help = "Apply a supported edition to lifecycle dates")]
    edition: Option<ArcVersion>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
enum Stage {
    Experimental,
    Stable,
    Deprecated {
        since: ArcVersion,
        replacement: String,
        code: String,
        fix: String,
    },
    Removed {
        since: ArcVersion,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    signature: String,
    #[serde(flatten)]
    stage: Stage,
}

type Registry = BTreeMap<String, Entry>;

fn transition(old: &Entry, new: &Entry) -> bool {
    use Stage::{Deprecated, Experimental, Removed, Stable};
    if old == new {
        return true;
    }
    match (&old.stage, &new.stage) {
        (Experimental, Experimental | Stable) => true,
        (Stable, Deprecated { since, .. }) => {
            old.signature == new.signature && *since <= SUPPORTED_MAX
        }
        (Deprecated { since, .. }, Removed { since: removed }) => {
            since < removed && *removed <= SUPPORTED_MIN
        }
        _ => false,
    }
}

fn compare(old: &Registry, new: &Registry) -> Result<String, String> {
    if old.is_empty() {
        return Err("Empty release registry\n".into());
    }
    let mut report = String::new();
    let mut errors = String::new();
    for (key, item) in old {
        match new.get(key) {
            Some(next) if transition(item, next) => {
                if item != next {
                    report.line(format_args!("updated {key}"));
                }
            }
            _ => errors.line(format_args!("ARC1006 incompatible or missing {key}")),
        }
    }
    for key in new.keys().filter(|k| !old.contains_key(*k)) {
        report.line(format_args!("added {key}"));
    }
    if errors.is_empty() {
        Ok(report)
    } else {
        Err(errors)
    }
}

fn guide(items: &Registry) -> String {
    let mut text = format!(
        "# Arc language through {SUPPORTED_MAX}\n\nSupported files range from {SUPPORTED_MIN} through {SUPPORTED_MAX}.\n\n"
    );
    for (name, entry) in items {
        if let Stage::Deprecated {
            since,
            replacement,
            code,
            fix,
        } = &entry.stage
        {
            text.line(format_args!("- {code} since {since}. Replace `{name}` with `{replacement}`. Preview with `{fix} --dry-run`."));
        }
    }
    text
}

pub(super) fn run(args: Args) -> Outcome {
    let edition = args.edition.unwrap_or(SUPPORTED_MAX);
    if !edition.is_supported() {
        return Err(format!("Unsupported edition {edition}\n"));
    }
    let items = surface::collect(edition)?;
    let text = if let Some(path) = args.against {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}\n", path.display()))?;
        let old = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Invalid release registry: {e}\n"))?;
        compare(&old, &items)?
    } else if args.guide {
        guide(&items)
    } else if args.json {
        let mut text = serde_json::to_string_pretty(&items).map_err(|e| format!("{e}\n"))?;
        text.push('\n');
        text
    } else {
        let mut out = String::new();
        for (key, item) in items {
            out.line(format_args!("{key} {:?} {}", item.stage, item.signature));
        }
        out
    };
    Ok((text, true))
}

#[cfg(test)]
#[path = "language.test.rs"]
mod tests;
