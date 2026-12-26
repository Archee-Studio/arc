mod faces;
mod holes;
mod lsp;
mod standard;
mod trace;

use clap::{Args as Group, Subcommand};

use crate::Outcome;

pub(super) use holes::Args as HolesArgs;
pub(super) use holes::run as run_holes;
pub(super) use trace::Args as TraceArgs;
pub(super) use trace::run as run_trace;

#[derive(Group)]
pub(super) struct Args {
    #[command(subcommand)]
    cmd: QueryCmd,
}

#[derive(Group)]
struct WhereDrawnArgs {
    #[arg(help = "Path to a .arcl file")]
    file: String,
    #[arg(help = "Part or part.face path to locate across views")]
    target: String,
    #[arg(long, help = "Print JSON output")]
    json: bool,
}

#[derive(Subcommand)]
enum QueryCmd {
    #[command(
        about = "List every joinable face/port on a part with normal, center, bounds, and join snippet"
    )]
    Faces(faces::Args),
    #[command(about = "Map a 3D part or part.face to every 2D view where it projects")]
    WhereDrawn(WhereDrawnArgs),
    #[command(about = "Run LSP completion at FILE:LINE:COL without a stateful server")]
    Complete(lsp::Args),
    #[command(about = "Run LSP hover at FILE:LINE:COL without a stateful server")]
    Hover(lsp::Args),
    #[command(
        about = "Look up and translate mechanical CAD standards across TCVN, ISO, DIN, ASME, JIS, GB, GOST, BS, IS, KS, NF"
    )]
    Standard(standard::Args),
}

pub(super) fn run(args: Args) -> Outcome {
    match args.cmd {
        QueryCmd::Faces(inner) => faces::run(inner),
        QueryCmd::WhereDrawn(inner) => {
            let output = if inner.json {
                super::visual_tools::Output::Json
            } else {
                super::visual_tools::Output::Text
            };
            super::visual_tools::where_drawn_report(&inner.file, &inner.target, output)
        }
        QueryCmd::Complete(inner) => lsp::complete(inner),
        QueryCmd::Hover(inner) => lsp::hover(inner),
        QueryCmd::Standard(inner) => standard::run(inner),
    }
}

#[cfg(test)]
#[path = "query.test.rs"]
mod tests;
