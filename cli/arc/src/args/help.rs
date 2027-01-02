#[must_use]
pub fn help_short() -> &'static str {
    concat!(
        concat!(
            "arc ",
            env!("CARGO_PKG_VERSION"),
            " - compiler and checker for physical systems\n\n"
        ),
        "Usage: arc [OPTIONS] <COMMAND> [ARGS]\n\n",
        "Commands (7+1 Universal Engineering AXI):\n",
        "  show       summary, revision, props/ir/bom/mass/ast, symbol or unfold\n",
        "  find       filter parts, parameters, ports, constraints (--kind, --where)\n",
        "  check      validate units, fits, rules, FEA, sheet (--with, --fix)\n",
        "  edit       revision-safe mutation (--dry-run default, --apply --revision)\n",
        "  build      compile, export, import, or render (-o, --to, --release)\n",
        "  diff       semantic and geometric delta (0/0/0 proof, exit 3 breaking)\n",
        "  run        execute proofs, FEA, viewer, scripts, lsp/mcp (--with, -e)\n",
        "  test       run tests, proofs, and assembly checks (--fea, --export-lean)\n\n",
        "Universal flags:\n",
        "  -o, --out PATH    --to FMT    --format json|toon|text    --fields LIST\n",
        "  --limit N         --offset N  --count-only               --revision HASH\n",
        "  --dry-run         --apply     --filter EXPR              --kind K --layer L --where P\n",
        "  --with SPEC       --script F  -e EXPR                    -q, --quiet\n",
        "  --workspace       --locked    --frozen                   -h, --help  --help-all  -V\n\n",
        "Exit codes: 0 ok | 1 check fail | 2 usage | 3 diff/stale rev | 4 io/missing | 5 solver\n",
        "More: arc <command> -h, arc --help-all\n",
    )
}

#[must_use]
pub fn help_all() -> String {
    format!(
        concat!(
            "{}\nDeveloper commands:\n",
            "  new        create a package, library, or workspace (--lib, --workspace)\n",
            "  fmt        format .arcl files (--check)\n",
            "  pkg        inspect packages and lockfiles (lock, why, info)\n",
            "  guide      built-in reference and agent pages\n",
            "  lsp        language server over stdio (also: arc run --with lsp)\n",
            "  mcp        Model Context Protocol server over stdio (also: arc run --with mcp)\n",
        ),
        help_short()
    )
}

#[must_use]
pub fn help_verb(verb: &str) -> &'static str {
    match verb {
        "show" => concat!(
            "Usage: arc show [PATH...] [--with props|ir|bom|mass|ast|deps|ports|outline|docs|unfold] [--fields LIST]\n",
            "       arc show <SYM> [PATH] [--sig] [--ports] [--provenance] [--callers] [--docs] [--fields LIST]\n",
            "       arc show <FILE.arcl> --unfold [--since REV] [-o DIR]\n",
        ),
        "find" => concat!(
            "Usage: arc find [PATH...] [--kind K] [--layer L] [--where PRED] [--filter EXPR]\n",
            "       [--fields LIST] [--limit N] [--offset N] [--count-only]\n",
        ),
        "check" => concat!(
            "Usage: arc check [PATH...] [--with fea|sheet|rules|watertight|package] [--strict-release]\n",
            "       [--package-check] [--fea] [--explain CODE] [--ratchet FILE]\n",
            "       [--limit N] [--offset N] [--count-only]\n",
            "       arc check PATH... --fix [--dry-run] --body B --code C --edition YEAR\n",
        ),
        "edit" => concat!(
            "Usage: arc edit <FILE.arcl> [-e EXPR]... [--script PATH] [--filter EXPR] [--kind K] [--where PRED]\n",
            "       [--with SPEC] [--dry-run | --apply --revision HASH] [-o OUT.arcl]\n",
        ),
        "build" => concat!(
            "Usage: arc build [PATH] [--to FMT | --emit LIST] [-o OUT] [--release] [--profile dev|release]\n",
            "       [--into FILE] [--focus QUERY] [--focus-width PX] [--drawing-backend builtin|cadaver|auto]\n",
            "       [--with SPEC] [--dry-run] [--report]\n",
            "       arc build UNITS... --to air [-o OUT.air]\n",
            "       arc build <EXTERNAL_FILE> --to arcl [-o OUT.arcl] [--dry-run] [--report]\n",
        ),
        "diff" => concat!(
            "Usage: arc diff <BEFORE.arcl> <AFTER.arcl> [--strict] [--with SPEC]\n",
            "       [--fields LIST] [--limit N] [--offset N] [--count-only]\n",
        ),
        "run" => concat!(
            "Usage: arc run [FILE] [--with prove|fea|viewer|lsp|mcp] [--script PATH] [-e EXPR]\n",
            "       [--filter STR] [--dry-run] [--apply] [-o OUT] [--port N] [--knobs DIR]\n",
        ),
        "test" => concat!(
            "Usage: arc test [PATH...] [--filter STR] [--seed N] [--replay TOKEN] [-x]\n",
            "       [--export-lean DIR]\n",
            "       [--fea] [--clearance-mm X] [--max-bodies N]\n",
        ),
        "new" => "Usage: arc new [PATH] [--lib | --workspace] [--name PKG]\n",
        "fmt" => "Usage: arc fmt [PATH...] [--check]\n",
        "pkg" => "Usage: arc pkg lock|info [PATH] | why <TARGET> [PATH]\n",
        "guide" => "Usage: arc guide [TOPIC|list]\n",
        "lsp" => "Usage: arc lsp [--stdio]\n",
        "mcp" => "Usage: arc mcp [--stdio]\n",
        _ => help_short(),
    }
}
