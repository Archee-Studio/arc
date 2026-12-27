use clap::Args as Group;

#[derive(Group)]
pub(super) struct MigrateArgs {
    pub(super) file: String,
    pub(super) rules: Vec<String>,
    #[command(flatten)]
    pub(super) migration: crate::verify::Migration,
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
