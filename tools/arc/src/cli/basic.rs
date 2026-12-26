use clap::Args as Group;

#[derive(Group)]
pub(super) struct MigrateArgs {
    pub(super) file: String,
    pub(super) rules: Vec<String>,
    #[command(flatten)]
    pub(super) migration: crate::verify::Migration,
}

#[derive(Group)]
pub(super) struct CardArgs {
    #[arg(
        long,
        conflicts_with = "examples",
        help = "Print a live-generated <2k-token LLM cheat sheet from syntax/units/std"
    )]
    pub(super) llm: bool,
    #[arg(
        long,
        conflicts_with = "llm",
        help = "Print a <2k-token Write-this / Not-this anti-pattern contrast pack"
    )]
    pub(super) examples: bool,
    #[arg(help = "Optional library target (defaults to std)")]
    pub(super) file: Option<String>,
    #[arg(value_name = "PART")]
    pub(super) paths: Vec<String>,
}

#[derive(Group)]
pub(super) struct SigArgs {
    #[arg(help = "A .arcl file or a folder to scan recursively")]
    pub(super) path: String,
    #[arg(long, help = "Print one JSON array of part signatures")]
    pub(super) json: bool,
    #[arg(
        long,
        value_name = "SUBSTR",
        help = "Keep only signatures containing SUBSTR (case-insensitive)"
    )]
    pub(super) filter: Option<String>,
}
