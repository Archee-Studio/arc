use clap::Args as Group;

#[derive(Group)]
pub(super) struct Args {
    #[arg(
        long,
        conflicts_with_all = ["part", "parts", "to", "view", "into", "change", "crop", "dossier", "params"],
        help = "Write the folder a workshop quotes and makes from: drawings and STEP of each made part, an index, the bought parts and a letter; refused while `arc verify` fails; -o names the folder"
    )]
    pub(super) package: bool,
    #[arg(
        long,
        requires = "package",
        value_parser = clap::value_parser!(u32).range(1..),
        help = "How many machines the letter asks for; left blank without it"
    )]
    pub(super) quantity: Option<u32>,
    #[arg(long, requires = "package", help = "The date the letter asks for")]
    pub(super) date: Option<String>,
    #[arg(
        long,
        requires = "package",
        help = "Where the letter asks for delivery"
    )]
    pub(super) place: Option<String>,
}
