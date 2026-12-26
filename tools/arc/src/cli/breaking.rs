use std::fs;
use std::path::Path;

use arc_syntax::Lines as _;
use clap::Args as Group;

use crate::Outcome;
use crate::folder::manifest::{MANIFEST_FILE, Manifest};
use arc_design::seal::{SemverImpact, classify_breaking};

#[derive(Group)]
pub(super) struct Args {
    old: String,
    new: String,
    #[arg(long)]
    json: bool,
}

fn impact_label(impact: SemverImpact) -> &'static str {
    match impact {
        SemverImpact::Patch => "patch",
        SemverImpact::Minor => "minor",
        SemverImpact::Major => "major",
    }
}

fn read_target(raw: &str) -> Result<String, String> {
    let path = Path::new(raw);
    if path.is_dir() && path.join(MANIFEST_FILE).is_file() {
        let manifest = Manifest::load(path).map_err(|err| format!("{err}\n"))?;
        let entry = manifest.entry_path(path);
        return fs::read_to_string(&entry)
            .map_err(|err| format!("read {}: {err}\n", entry.display()));
    }
    fs::read_to_string(path).map_err(|err| format!("read {raw}: {err}\n"))
}

pub(super) fn run(args: Args) -> Outcome {
    let old_text = read_target(&args.old)?;
    let new_text = read_target(&args.new)?;
    let report =
        classify_breaking(&old_text, &new_text, None, None).map_err(|err| format!("{err}\n"))?;
    let ok = report.impact != SemverImpact::Major;
    if args.json {
        let body = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{body}\n"), ok));
    }
    let mut out = String::new();
    out.line(format_args!("impact: {}", impact_label(report.impact)));
    for change in &report.changes {
        let target = match &change.member {
            Some(member) => format!("{}.{member}", change.part),
            None => change.part.clone(),
        };
        out.line(format_args!(
            "  [{}] {target}: {}",
            impact_label(change.impact),
            change.reason
        ));
    }
    Ok((out, ok))
}
