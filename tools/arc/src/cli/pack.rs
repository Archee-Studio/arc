use std::path::Path;

use clap::{Args as Group, Subcommand};

use crate::Outcome;
use crate::folder::pack;

#[derive(Group)]
pub(super) struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    #[command(about = "List available component and rule packs")]
    List {
        #[arg(long, value_name = "DIR", default_value = ".", help = "Project folder")]
        dir: String,
        #[arg(long, help = "Print JSON rows")]
        json: bool,
    },
    #[command(about = "Add a pack to Arc.toml and update Arc.lock")]
    Add {
        #[arg(value_name = "NAME", help = "Pack name (for example: drivetrain)")]
        name: String,
        #[arg(long, value_name = "DIR", default_value = ".", help = "Project folder")]
        dir: String,
        #[arg(
            long,
            value_name = "SOURCE",
            help = "Explicit pack source path or bundled:<name>"
        )]
        source: Option<String>,
    },
}

pub(super) fn run(args: Args) -> Outcome {
    match args.action {
        Action::List { dir, json } => {
            let root = Path::new(&dir);
            if json {
                Ok((pack::list_packs_json(root)?, true))
            } else {
                Ok((pack::list_packs_text(root), true))
            }
        }
        Action::Add { name, dir, source } => {
            let msg = pack::add_pack(Path::new(&dir), &name, source.as_deref())?;
            Ok((msg, true))
        }
    }
}
