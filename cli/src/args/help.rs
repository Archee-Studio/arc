#[must_use]
pub fn help_short() -> &'static str {
    concat!(
        "arc 0.1.0 - compiler and verification toolchain for physical systems\n\n",
        "Usage: arc [OPTIONS] <COMMAND> [ARGS]\n\n",
        "Commands:\n",
        "  new       Create a package, library, or workspace\n",
        "  check, c  Parse, typecheck SI-8 units, verify ports, lower .air\n",
        "  build, b  Compile, link, solve, and emit views (--emit LIST --focus Q)\n",
        "  diff      Compare two .arcl revisions (--strict --json)\n",
        "  link      Link .air/.arcl units, check conservation, diff ECO\n",
        "  test, t   Run test blocks and prop property checks\n",
        "  prove     Run interval B&B proofs and optional Lean 4 export\n",
        "  verify    Run clash, swept-motion, assembly-order, and --fea checks\n",
        "  gate      Run 2D-paper -> 3D-solid -> verify pipeline gate (--stage S)\n",
        "  skill     Self-teaching pages (index|pipeline|paper|std|solvers|quick)\n",
        "  lint      Run engineering and provenance lints\n",
        "  fmt       Format .arcl files canonically (--check)\n",
        "  map       Print package, part, port, and assumption map\n",
        "  show      Inspect one symbol (--sig --ports --provenance --docs)\n",
        "  playground Launch local web playground ([FILE] [--port N] [--knobs DIR])\n",
        "  pkg       Inspect packages and lockfiles (lock|why|info)\n\n",
        "Global options:\n",
        "  -p, --package PKG     --workspace          --manifest-path PATH\n",
        "  --json                --format=MODE        --color=MODE / --no-color\n",
        "  --offline             --locked             --frozen\n",
        "  --all-errors          --self-profile       -q/--quiet  -v/--verbose\n",
        "  -h, --help            --help-all           -V, --version  --skill [PAGE]\n",
    )
}

#[must_use]
pub fn help_all() -> String {
    format!(
        concat!(
            "{}\nAdvanced & Interop commands:\n",
            "  import    Import external engineering files into .arcl (--dry-run --report)\n",
            "  export    Export or update an external format (--in-place --format|--to EXT --focus Q -o OUT)\n",
            "  rewrite   Semantic AST/CST rewrites (pin-norm|settle-assumption|rename)\n",
            "  cache     Inspect or prune content-addressed cache (stat|prune)\n",
            "  lsp       Start Language Server Protocol over stdio\n",
            "  mcp       Start Model Context Protocol server over stdio\n",
            "  guide     Built-in reference (cli|syntax|units|formats|per|list)\n",
        ),
        help_short()
    )
}

#[must_use]
pub fn help_verb(verb: &str) -> &'static str {
    match verb {
        "new" => "Usage: arc new [PATH] [--lib | --workspace] [--name PKG]\n",
        "check" | "c" => "Usage: arc check [PATH...] [--strict-release] [--package-check] [--explain CODE]\n",
        "build" | "b" => "Usage: arc build [PATH] [--emit LIST] [-o DIR] [--profile dev|release] [--focus QUERY] [--focus-width PX] [--drawing-backend builtin|cadaver|auto]\n",
        "diff" => "Usage: arc diff <BEFORE.arcl> <AFTER.arcl> [--strict] [--json]\n",
        "link" => "Usage: arc link <UNITS...> [-o OUT.air] [--eco OLD.air]\n",
        "test" | "t" => "Usage: arc test [PATH...] [--filter STR] [--seed N] [--replay TOKEN] [-x]\n",
        "prove" => "Usage: arc prove [PATH] [--export-lean DIR] [--strict-assumptions]\n",
        "verify" => "Usage: arc verify [PATH] [--fea] [--steps N] [--clearance-mm X] [--max-bodies N]\n",
        "gate" => "Usage: arc gate <FILE> [--stage paper|solid|verify|all] [--json]\n",
        "skill" => "Usage: arc skill [index|pipeline|paper|std|solvers|quick] (or arc --skill [PAGE])\n",
        "lint" => "Usage: arc lint [PATH...] [--strict-release] [--ratchet FILE] [--dry-run]\n",
        "fmt" => "Usage: arc fmt [PATH...] [--check]\n",
        "map" => "Usage: arc map [PATH...] [--deps] [--ports] [--assumptions] [--outline] [--docs]\n",
        "show" => "Usage: arc show [--sig] [--ports] [--provenance] [--callers] [--docs] <SYM> [PATH]\n",
        "import" => "Usage: arc import <FILE> [-o OUT.arcl] [--dry-run] [--report]\n",
        "export" => "Usage: arc export <FILE> [--in-place] [--format|--to EXT] [-o OUT] [--focus QUERY] [--focus-width PX] [--drawing-backend builtin|cadaver|auto]\n",
        "rewrite" => "Usage: arc rewrite <FILE> --pass pin-norm|settle-assumption|rename [PASS_OPTS] [--apply|--dry-run]\n",
        "pkg" => "Usage: arc pkg lock|info [PATH] | why <TARGET> [PATH]\n",
        "playground" => "Usage: arc playground [FILE] [--port N] [--knobs DIR]\n",
        "cache" => "Usage: arc cache stat|prune [--max-gb N] [--dry-run]\n",
        "lsp" => "Usage: arc lsp [--stdio]\n",
        "mcp" => "Usage: arc mcp [--stdio]\n",
        "guide" => "Usage: arc guide [cli|syntax|units|formats|per|list]\n",
        _ => help_short(),
    }
}
