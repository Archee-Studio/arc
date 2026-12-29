use crate::error::DriveError;

const MOVED: [(&str, &str); 11] = [
    ("lint", "arc check"),
    ("rewrite", "arc check --fix"),
    ("prove", "arc test"),
    ("verify", "arc test"),
    ("link", "arc build --emit air"),
    ("export", "arc build --into FILE"),
    ("gate", "arc build --release"),
    ("playground", "arc run"),
    ("map", "arc show"),
    ("skill", "arc guide"),
    ("--skill", "arc guide"),
];

pub(crate) fn is_moved(old: &str) -> bool {
    MOVED.iter().any(|(name, _)| *name == old)
}

pub(crate) fn moved(old: &str) -> DriveError {
    let new = MOVED
        .iter()
        .find(|(name, _)| *name == old)
        .map_or("arc --help", |(_, new)| *new);
    DriveError::Usage(format!("`arc {old}` is now `{new}`"))
}

#[must_use]
pub fn help_short() -> &'static str {
    concat!(
        "arc 0.1.0 - compiler and checker for physical systems\n\n",
        "Usage: arc [OPTIONS] <COMMAND> [ARGS]\n\n",
        "Commands:\n",
        "  new        create a package, library, or workspace (--lib, --workspace)\n",
        "  check, c   type check and lint (--fix, --strict-release, --explain)\n",
        "  test, t    tests, proofs, and assembly checks (--fea, --export-lean, -x)\n",
        "  build, b   emit drawings, solids, and data (--emit, --into, --release)\n",
        "  run        open the local 3D viewer ([FILE] [--port N])\n",
        "  diff       compare two revisions (--strict)\n",
        "  show       map a package, or inspect one symbol (--sig, --provenance)\n",
        "  fmt        format .arcl files (--check)\n",
        "  import     turn an external file into .arcl (--dry-run)\n",
        "  pkg        inspect packages and lockfiles (lock, why, info)\n\n",
        "Options:\n",
        "  --workspace   --json   --format=MODE   --locked   --frozen   -q, --quiet\n",
        "  -h, --help    --help-all   -V, --version\n\n",
        "More: arc <command> -h, arc --help-all, arc guide\n",
    )
}

#[must_use]
pub fn help_all() -> String {
    format!(
        concat!(
            "{}\nHidden commands:\n",
            "  guide      built-in reference and agent pages\n",
            "  lsp        language server over stdio\n",
            "  mcp        Model Context Protocol server over stdio\n",
            "  cache      inspect or prune the build cache (stat, prune)\n",
        ),
        help_short()
    )
}

#[must_use]
pub fn help_verb(verb: &str) -> &'static str {
    match verb {
        "new" => "Usage: arc new [PATH] [--lib | --workspace] [--name PKG]\n",
        "check" | "c" => concat!(
            "Usage: arc check [PATH...] [--strict-release] [--package-check] [--explain CODE] [--ratchet FILE]\n",
            "       arc check PATH... --fix [--dry-run] --body B --code C --edition YEAR\n",
            "       arc check PATH... --fix [--dry-run] --binding NAME --origin ORIGIN\n",
        ),
        "test" | "t" => concat!(
            "Usage: arc test [PATH...] [--filter STR] [--seed N] [--replay TOKEN] [-x]\n",
            "       [--export-lean DIR] [--strict-assumptions]\n",
            "       [--fea] [--steps N] [--clearance-mm X] [--max-bodies N]\n",
            "Clash, assembly-order, and motion checks run when one file is named, or with a flag from the last line.\n",
        ),
        "build" | "b" => concat!(
            "Usage: arc build [PATH] [--emit LIST] [-o DIR] [--release] [--profile dev|release]\n",
            "       [--into FILE] [--focus QUERY] [--focus-width PX] [--drawing-backend builtin|cadaver|auto]\n",
            "       arc build UNITS... --emit air [-o OUT.air] [--eco OLD.air]\n",
        ),
        "run" => "Usage: arc run [FILE] [--port N] [--knobs DIR]\n",
        "diff" => "Usage: arc diff <BEFORE.arcl> <AFTER.arcl> [--strict] [--json]\n",
        "show" => concat!(
            "Usage: arc show [PATH...] [--deps] [--ports] [--assumptions] [--outline] [--docs]\n",
            "       arc show <SYM> [PATH] [--sig] [--ports] [--provenance] [--callers] [--docs]\n",
        ),
        "fmt" => "Usage: arc fmt [PATH...] [--check]\n",
        "import" => "Usage: arc import <FILE> [-o OUT.arcl] [--dry-run] [--report]\n",
        "pkg" => "Usage: arc pkg lock|info [PATH] | why <TARGET> [PATH]\n",
        "guide" => "Usage: arc guide [TOPIC|list]\n",
        "lsp" => "Usage: arc lsp [--stdio]\n",
        "mcp" => "Usage: arc mcp [--stdio]\n",
        "cache" => "Usage: arc cache stat|prune [--max-gb N] [--dry-run]\n",
        _ => help_short(),
    }
}
