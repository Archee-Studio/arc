mod basic;
mod breaking;
mod check_agent;
mod diff;
mod dispatch;
use dispatch::{Stop, act};
mod doctest;
mod eval;
mod explain;
mod fix;
mod fmt;
mod gate;
mod init;
mod inspect;
mod language;
mod mcp;
mod new;
mod pack;
mod package;
mod patch;
mod pick;
mod query;
mod render;
mod run;
mod scan;
pub(crate) mod search;
mod short;
mod snapshot;
mod test;
mod usage;
mod verify;
mod visual_tools;

use clap::{Parser, Subcommand};

pub use run::run;

use crate::show::read;
use crate::show::read::FilterArgs;
use crate::show::render::{Dossier, Form};
use crate::verify::{Only, Policy};

#[derive(Parser)]
#[command(
    name = "arc",
    version,
    about = "Describe a thing in text. Check it. Draw it.",
    after_help = "Start with `arc --skill`: one page that teaches the whole language.\nAn answer over 4 kB comes short: the first lines, the last lines, lines alike counted, and the file named in the answer, which holds all of it. --full prints it all; --json, --skill and output sent to a file are always whole.\nExit codes: 0 the call answered, even in part: a path or name it could not find is named in the answer; 1 `arc verify` ran and a check, rule test, clash or fault failed; 2 nothing could be answered: the input is broken or none of the paths asked exists.",
    arg_required_else_help = true
)]
struct Cli {
    #[arg(
        long,
        value_name = "PAGE KEY",
        num_args = 0..,
        help = "Print a short guide and its index of sections; KEY prints one section, `all` the whole page. Pages: guide (the language), quick (one-screen card), errors (every code and mistake with its fix), calc (calculations and the report), kit, draw (what a good sheet shows), sheet (every sheet hint), checks, autocad (work in a person's DWG or DXF), build (how machines are put together), drive, job (the job behind a machine), questions"
    )]
    skill: Option<Vec<String>>,
    #[arg(
        long,
        global = true,
        help = "The whole answer, however long; with --skill, the whole page even when it was read before in this turn"
    )]
    full: bool,
    #[arg(
        long,
        global = true,
        help = "With --skill, <=40-line card; with verify, compound agent summary; with read, compact rows"
    )]
    summary: bool,
    #[command(subcommand)]
    verb: Option<Verb>,
}

#[derive(Subcommand)]
enum Verb {
    #[command(about = "List language contracts, compare a release or generate upgrade notes")]
    Language(language::Args),
    #[command(about = "Upgrade deprecated hints after comparing designs and rule results")]
    Migrate(basic::MigrateArgs),
    #[command(about = "Find a part, a solid, a function, a unit or a word of the language")]
    Search {
        #[arg(help = "What to look for; leave it out to list everything")]
        words: Vec<String>,
        #[arg(
            long,
            value_name = "TOPIC",
            num_args = 0..=1,
            default_missing_value = "",
            help = "Show canonical idiom recipe(s); omit TOPIC to list all 7"
        )]
        idiom: Option<String>,
        #[arg(
            long,
            help = "Print one JSON array of hits { name, form, place, note }"
        )]
        json: bool,
        #[arg(
            long,
            value_name = "N",
            help = "Show only the first N lines of the answer"
        )]
        limit: Option<usize>,
    },
    #[command(about = "Print a compact live language card or anti-pattern contrast sheet")]
    Card(basic::CardArgs),
    #[command(about = "Extract and test fenced Arc code blocks in Markdown docs")]
    Doc(doctest::Args),
    #[command(about = "Show the tree, or one value with its formula and where it is used")]
    Read {
        #[arg(
            help = "A .arcl file; a folder for what each of its files is for; std for one line per library part; a library file such as std/key.arcl for a card per part; or a .dxf or .dwg drawing to turn back into a part"
        )]
        file: String,
        #[arg(
            value_name = "PATH",
            help = "What to show, many in one call: of a library file, part names for their cards; post.stem.d post.stem.length post.cap; of a drawing: views, view1, view1.circle3, view1@40,20 for what lies there, standard for its sizes, layers and fonts; texts, dims (value, fits), balloons (numbers, gaps), layers (counts by kind), extents (units, layouts, counts) as the file stores them, texts@X,Y,R for those within R of a place; sheet for the whole sheet as text with handles: views, groups, sizes, notes, parts list; sheet@X,Y,R or sheet@X,Y,W,H, sheet.layer=NAME, sheet.part=NAME (a part, a group or a handle in it), sheet.block=NAME, sheet.handles=2A,2B for every line there; --full leaves nothing out"
        )]
        paths: Vec<String>,
        #[arg(
            long,
            value_name = "NAME",
            conflicts_with_all = ["since", "json", "source", "kit", "out", "deep", "why", "fields", "names", "like", "compact", "params", "steps", "cost"],
            help = "Of a drawing with many sheets, the one to show, by name; with `sheet` paths any layout, the fullest one if left out"
        )]
        layout: Option<String>,
        #[arg(
            long,
            conflicts_with = "since",
            help = "With many paths or --json, also say where each value comes from, what it rests on and what uses it; one path always says so"
        )]
        why: bool,
        #[arg(
            long,
            value_name = "OLD",
            help = "Show only what differs from this older file"
        )]
        since: Option<String>,
        #[arg(
            long,
            conflicts_with = "since",
            help = "Print one JSON array of rows { path, name, value, unit, text }: of a value one row, of a part its own values; of a library file one row per card"
        )]
        json: bool,
        #[arg(
            long,
            help = "Also every value of the parts inside, one row each; without --json one `path = value` line each"
        )]
        deep: bool,
        #[command(flatten)]
        filter: FilterArgs,
        #[arg(
            long,
            conflicts_with_all = ["since", "json", "why"],
            help = "Of a library file, print a 1-line index, one part's text, or filtered lines with --like/--lines/--full"
        )]
        source: bool,
        #[arg(
            long,
            conflicts_with_all = ["since", "json", "why", "source", "deep", "fields", "names", "compact", "lines", "toon", "kit"],
            help = "Print a compact 1-page stdlib and grammar card, or a <=20-line card for named std parts"
        )]
        card: bool,
        #[arg(
            long,
            requires = "card",
            conflicts_with = "examples",
            help = "With --card: print the live-generated <2k-token LLM cheat sheet"
        )]
        llm: bool,
        #[arg(
            long,
            requires = "card",
            conflicts_with = "llm",
            help = "With --card: print the <2k-token Write-this / Not-this contrast pack"
        )]
        examples: bool,
        #[arg(
            long,
            conflicts_with_all = ["since", "json", "why", "source", "deep", "fields", "names", "like", "compact", "lines", "toon"],
            help = "One short card of each library part a design calls, or of std parts named: what it needs with units, its usual inputs, what it gives and one example line"
        )]
        kit: bool,
        #[arg(
            short,
            long,
            conflicts_with_all = ["since", "json", "paths"],
            help = "Write the .arcl text of a drawing to this file"
        )]
        out: Option<String>,
        #[arg(
            long,
            value_name = "FILE",
            allow_hyphen_values = true,
            conflicts_with = "since",
            help = "Override numeric inputs from a JSON file or - (stdin)"
        )]
        params: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["since", "source", "kit", "out", "deep", "why", "fields", "names", "like", "paths", "params", "toon"],
            help = "How the parts go together: what to start with, what comes next and the way each one moves in; with --json { steps, stuck }"
        )]
        steps: bool,
        #[arg(
            long,
            value_name = "PRICES",
            num_args = 0..=1,
            default_missing_value = "",
            conflicts_with_all = ["since", "kit", "out", "why", "paths", "params", "steps", "toon", "sig", "impact"],
            help = "What it costs to buy and make, from a JSON file of prices; without one, the stock and what has no price"
        )]
        cost: Option<String>,
        #[command(flatten)]
        inspect: read::InspectArgs,
    },
    #[command(about = "Check the design: sizes, joins, clashes, its own checks and any rules")]
    Verify {
        #[command(flatten)]
        policy: Policy,
        #[arg(
            help = "A .arcl file, a folder to check every design in it, or a .dxf or .dwg drawing to review"
        )]
        file: String,
        #[arg(
            help = "Rule files: .arql files, or std/shop.arql; for a drawing, the .arql file with changes to try, or a .json list of sheet ops"
        )]
        rules: Vec<String>,
        #[arg(long, help = "Check this part instead of the main one")]
        part: Option<String>,
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with = "json",
            help = "Also check that this drawing is what the design draws today"
        )]
        drawing: Option<String>,
        #[arg(
            long,
            value_name = "SHEET",
            help = "Also compare the part with the views and sizes on any .dxf, .dwg or .pdf, whoever drew it"
        )]
        against: Option<String>,
        #[arg(
            long,
            requires = "against",
            help = "Print numeric score and per-view metrics for --against"
        )]
        score: bool,
        #[arg(
            long,
            value_name = "FILE",
            allow_hyphen_values = true,
            help = "Override numeric inputs from a JSON file or - (stdin)"
        )]
        params: Option<String>,
        #[arg(
            long,
            value_name = "SPEC",
            conflicts_with_all = ["drawing", "against", "fix"],
            help = "Sweep one input: param=start..end:step"
        )]
        sweep: Option<String>,
        #[arg(
            long,
            value_name = "SPEC",
            conflicts_with_all = ["drawing", "against", "fix", "sweep", "fast", "to"],
            help = "Solve one input over a range or list: param=start..end[:step] or param=v1,v2,..."
        )]
        solve: Option<String>,
        #[arg(
            long,
            help = "Tidy the layout of the text first, and give a belt or chain pull to the one end that turns at its speed"
        )]
        fix: bool,
        #[arg(long, help = "Print the finished design as JSON")]
        json: bool,
        #[arg(
            long,
            conflicts_with_all = ["drawing", "against", "sweep", "to", "fix"],
            help = "Fast parse, type, formula and check pass without 3D meshing"
        )]
        fast: bool,
        #[arg(
            long,
            value_enum,
            value_delimiter = ',',
            value_name = "KINDS",
            help = "Print only these parts of the answer and the pass line: fail (each failed check, rule test, clash, fault and sheet line still owed, with its fix), notes, unchecked, assumptions; with --json `pass` and the same keys"
        )]
        only: Vec<Only>,
        #[arg(
            long,
            value_enum,
            value_delimiter = ',',
            value_name = "KINDS",
            conflicts_with_all = ["json", "sweep"],
            help = "Also write these kinds of file from the same solve, as `arc render --to`, even when a check fails: --to dxf,pdf,png; the answer names each file"
        )]
        to: Vec<Form>,
        #[arg(
            short,
            long,
            requires = "to",
            help = "The file or folder --to writes, as `arc render -o`"
        )]
        out: Option<String>,
        #[arg(
            long,
            value_name = "PATH",
            conflicts_with_all = ["fast", "sweep"],
            help = "Write a SHA-256-hashed verification certificate JSON to PATH (implies --prove)"
        )]
        cert: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["fast", "sweep"],
            help = "Audit M6 sheet collisions and emit concrete shift/side patch edits"
        )]
        m6_patch: bool,
    },
    #[command(
        about = "Draw the design, write its report, or write a drawing with its changes made"
    )]
    Render {
        #[arg(
            help = "A .arcl file, a folder to draw every design in it, or a .dxf or .dwg drawing, plotted to svg, png or pdf as AutoCAD prints it"
        )]
        file: Option<String>,
        #[command(flatten)]
        batch: render::BatchArgs,
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with_all = ["part", "parts", "to", "view", "into"],
            help = "Make the changes in this .arql file, or the sheet ops in this .json file, to the drawing; -o names the new drawing"
        )]
        change: Vec<String>,
        #[arg(
            long,
            alias = "format",
            value_enum,
            value_delimiter = ',',
            value_name = "KINDS",
            help = "Kinds to write (--to dxf,pdf,step); -o ending picks kind, else dxf; typ is report"
        )]
        to: Vec<Form>,
        #[arg(long, help = "Emit AP242 STEP with semantic PMI")]
        pmi: bool,
        #[arg(
            long,
            value_enum,
            value_name = "FORMAT",
            conflicts_with_all = ["view", "change"],
            help = "Write the dossier, the design report with every calculation: pdf (through typst), docx, tex or typ; with --to and --parts in the same call, one solve"
        )]
        dossier: Option<Dossier>,
        #[arg(
            long,
            value_delimiter = ',',
            value_name = "PART",
            help = "Draw this part instead of the main one, at any depth: frame.post; --part a,b,c makes one set: a sheet per part, numbered 1 to 3, in one dxf, dwg or pdf"
        )]
        part: Vec<String>,
        #[arg(
            long,
            conflicts_with = "part",
            help = "Also draw every different made part on its own sheet, in every --to kind; bought parts are left out"
        )]
        parts: bool,
        #[arg(
            long,
            value_name = "X,Y,W,H",
            conflicts_with_all = ["parts", "change", "into", "dossier"],
            help = "Write a cropped PNG of mm box X,Y,W,H (lower-left corner + size) from one sheet"
        )]
        crop: Option<String>,
        #[arg(
            long,
            value_name = "PATH",
            conflicts_with_all = ["parts", "change", "into", "crop", "view"],
            help = "Write a 2x3 zoomed contact-sheet PNG of dense details alongside normal output"
        )]
        zoom: Option<String>,
        #[arg(
            long,
            conflicts_with = "parts",
            help = "Draw this view alone: front, top, left, right, bottom, iso, section; of a drawing a layout by name (the first filled one if left out), or view1, view1@40,20,15 for a close-up of 15 mm around a spot"
        )]
        view: Option<String>,
        #[arg(
            long,
            value_name = "SHEET",
            requires = "view",
            conflicts_with = "parts",
            help = "Put the view into this .dxf or .dwg, in line with the views there and on its layers; all else in it stays"
        )]
        into: Option<String>,
        #[arg(
            long,
            value_name = "X,Y",
            requires = "into",
            help = "Put the lower left corner of the view here, in mm as `arc read SHEET views` gives them"
        )]
        at: Option<String>,
        #[arg(
            short,
            long,
            help = "The file or folder to write; the default sits beside the .arcl file; the ending of a file is its kind, and with many kinds each takes its own"
        )]
        out: Option<String>,
        #[command(flatten)]
        wanted: package::Args,
        #[arg(
            long,
            value_name = "FILE",
            allow_hyphen_values = true,
            conflicts_with = "change",
            help = "Override numeric inputs from a JSON file or - (stdin)"
        )]
        params: Option<String>,
    },
    #[command(about = "Scaffold a ready-to-verify starter design project")]
    Init(init::Args),
    #[command(about = "Scaffold a modern multi-file Arc project template")]
    New(new::Args),
    #[command(about = "List available packs or add a pack to Arc.toml")]
    Pack(pack::Args),
    #[command(about = "Run inline tests and parametric sweep checks in parallel")]
    Test(test::Args),
    #[command(about = "Capture or verify golden regression snapshots (arc.snap.json)")]
    Snapshot(snapshot::Args),
    #[command(about = "Compare two designs or project folders")]
    Diff(diff::Args),
    #[command(about = "Classify semver impact between two .arcl files")]
    Breaking(breaking::Args),
    #[command(about = "Print a compact one-line-per-part signature map for a file or folder")]
    Sig(basic::SigArgs),
    #[command(about = "Format .arcl or .arql files, or check formatting drift")]
    Fmt(fmt::Args),
    #[command(about = "Run fmt --check, lint, verify --brief --headroom, and m6 in one call")]
    Check(check_agent::Args),
    #[command(about = "Run stratified embodied-CAD stage gates L0-L4 or all")]
    Gate(gate::Args),
    #[command(about = "Verify executable spec.arcl contracts against a design")]
    Spec(gate::SpecArgs),
    #[command(
        about = "Apply safe machine-applicable fixes (imports, clash offsets, formatting rules)"
    )]
    Fix(fix::Args),
    #[command(about = "Explain a diagnostic error or warning code")]
    Explain(explain::Args),
    #[command(about = "Evaluate an Arc expression with units and ISO fits")]
    Eval(eval::Args),
    #[command(about = "Surgically patch a part using AST spans")]
    Patch(patch::Args),
    #[command(about = "Query joinable faces, completions, and hover info")]
    Query(query::Args),
    #[command(about = "Inspect typed holes (?) and ranked catalog candidates")]
    Holes(query::HolesArgs),
    #[command(about = "Trace causal dependency DAG and parameter sensitivities")]
    Trace(query::TraceArgs),
    #[command(about = "Inspect spatial layout: ASCII projections, bounds, and mating pairs")]
    Inspect(inspect::Args),
    #[command(about = "Hit-test entities at sheet mm or normalized [0..1] coordinates")]
    Pick(pick::Args),
    #[command(about = "Reverse-engineer, probe, diff, and inspect 3D scan meshes")]
    Scan(scan::Args),
    #[command(about = "Serve Arc tools over stdio JSON-RPC 2.0 MCP")]
    Mcp,
    #[command(
        about = "Serve editors and coding agents: errors while typing, hover, jump, rename, completion"
    )]
    Lsp,
}
