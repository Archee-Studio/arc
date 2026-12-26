use clap::Args as Group;

use crate::Outcome;
use crate::folder::init;

#[derive(Group)]
pub(super) struct Args {
    #[arg(long, value_name = "KIND", help = "Starter archetype name")]
    kind: Option<String>,
    #[arg(
        long = "dir",
        value_name = "DIR",
        help = "Target folder (defaults to design)"
    )]
    dir_flag: Option<String>,
    #[arg(long, help = "List all starter archetypes")]
    list: bool,
    #[arg(
        value_name = "KIND_OR_DIR",
        help = "Starter archetype name (or target folder when --kind is passed)"
    )]
    first: Option<String>,
    #[arg(value_name = "DIR", help = "Target folder (defaults to design)")]
    second: Option<String>,
}

fn resolve_target<'a>(
    flag: Option<&'a str>,
    positional: Option<&'a str>,
) -> Result<Option<&'a str>, String> {
    match (flag, positional) {
        (Some(a), Some(b)) if a != b => Err(format!(
            "`--dir {a}` and positional folder `{b}` conflict\n    fix: pass the target folder once\n"
        )),
        (Some(a), _) => Ok(Some(a)),
        (None, pos) => Ok(pos),
    }
}

pub(super) fn run(args: Args) -> Outcome {
    if args.list {
        return init::list();
    }
    let (kind, dir) = match args.kind.as_deref() {
        Some(kind) => {
            if let Some(extra) = args.second.as_deref() {
                return Err(format!(
                    "unexpected argument `{extra}` when `--kind {kind}` is already given\n    fix: run `arc init --kind {kind} <DIR>` or `arc init {kind} <DIR>`\n"
                ));
            }
            (
                Some(kind),
                resolve_target(args.dir_flag.as_deref(), args.first.as_deref())?,
            )
        }
        None => (
            args.first.as_deref(),
            resolve_target(args.dir_flag.as_deref(), args.second.as_deref())?,
        ),
    };
    init::scaffold(kind, dir)
}
