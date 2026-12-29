---
id: cli
version: 0.1.0
owns: [cli, compiler/session, tools/lsp, tools/mcp]
topics: [cli, subcommands, flags, cargo, rustc, blood, json, exit-codes, agent-dx]
---

# `arc` CLI 0.1.0

`arc` is the single binary for the entire physical-systems lifecycle. Its verb taxonomy, flag grammar, and machine output combine [Cargo](https://doc.rust-lang.org/cargo/commands/), [rustc](https://doc.rust-lang.org/rustc/command-line-arguments.html), and [Blood](https://github.com/anomalyco/blood) so humans and coding agents predict every command on the first try.

## Reverse-Engineered CLI Patterns

| Source | Patterns Adopted in `arc` |
| --- | --- |
| `cargo` | Package/workspace scoping (`-p`, `--workspace`, `--manifest-path`), reproducibility locks (`--locked`, `--offline`, `--frozen`), verbosity (`-q`, `-v`), diagnostic docs (`--explain CODE`), single-letter aliases (`b`, `c`, `t`, `r`), clean subcommands (`new`, `check`, `test`, `build`, `doc`, `clean`, `pkg`/`add`/`remove`). |
| `rustc` | Explicit multi-artifact `--emit=KIND[=PATH]` list, strict `--deny`/`--warn` lint levels, deterministic exit codes, structured JSON diagnostic envelopes (`--error-format=json`). |
| `blood` | Compact 1-screen `--help` vs `--help-all` split; uniform global flags (`--json`, `--format=tty\|compact\|json`, `--color`, `--no-color`, `--all-errors`, `--self-profile`); agent-native codebase verbs (`map`, `show`, `guide`, `rewrite --apply`, `lint --fix --dry-run`); reproducible property testing (`--seed`, `--fuzz`, `--replay TOKEN`, `-x`, `--failed`). |

## Everyday Verbs (`arc --help`)

| Verb | Alias | Purpose | Key Flags |
| --- | --- | --- | --- |
| `arc new` | | Create a package, library, or workspace | `[PATH]`, `--lib`, `--workspace`, `--name` |
| `arc check` | `c` | Parse, resolve, SI-8 typecheck, port & termination check, lower `.air` | `[PATH\|PART...]`, `--strict-release`, `--explain CODE` |
| `arc build` | `b` | Compile, link, solve, and emit compiled views | `[PART]`, `--emit LIST`, `-o DIR`, `--profile dev\|release`, `--drawing-backend builtin\|cadaver\|auto` |
| `arc gate` | | Run staged engineering gates (`paper`, `solid`, `verify`, `all`) | `<FILE>`, `--stage paper\|solid\|verify\|all`, `--json` |
| `arc skill` | | Print self-teaching agent skill page (alias: `arc --skill [PAGE]`) | `[index\|pipeline\|paper\|std\|solvers\|quick\|full]` |
| `arc diff` | | Compare BOM lines and tolerance PMI between two `.arcl` files | `<BEFORE.arcl> <AFTER.arcl>`, `--strict`, `--json` |
| `arc link` | | Hot-Tier zero-copy link, conservation nets, ICF, ECO diff | `<UNITS...>`, `--eco OLD.air`, `-o OUT.air` |
| `arc playground` | | Serve interactive loopback 3D viewer with live sliders & Arc Texture | `[FILE]`, `--port N` (default `4173`), `--knobs DIR` |
| `arc test` | `t` | Run `test` blocks and `prop` property checks | `[FILTER]`, `-x`, `--failed`, `--seed N`, `--fuzz N\|Ns`, `--replay TOKEN` |
| `arc prove` | | Run formal interval B&B proofs & emit Lean 4 certificates | `[PART]`, `--export-lean DIR`, `--strict-assumptions` |
| `arc verify` | | Run geometric, clearance, motion, and optional FEA verification | `[PATH]`, `--fea`, `--steps N`, `--clearance-mm X`, `--max-bodies N` |
| `arc lint` | | Engineering, provenance, and assumption-ratchet lints | `--strict-release`, `--ratchet FILE`, `--fix`, `--dry-run` |
| `arc fmt` | | Canonical lossless `.arcl` formatter | `[PATH...]`, `--check` |
| `arc map` | | Workspace dependency graph, parts, ports, and provenance outline | `[PATH\|GLOB...]`, `--deps`, `--ports`, `--assumptions`, `--outline` |
| `arc show` | | Inspect one symbol: source, signature, ports, callers, or `per` chain | `SYM...`, `--sig`, `--ports`, `--callers`, `--provenance` |
| `arc pkg` | | Dependency & lockfile manager (`add\|remove\|update\|lock\|fetch\|why\|info\|vendor`) | `--path`, `--rev`, `--hash`, `--grant CAP`, `--offline`, `--dry-run` |

## Advanced & Interop Verbs (`arc --help-all`)

| Verb | Purpose | Key Flags |
| --- | --- | --- |
| `arc import` | Import external engineering files into `.arcl` with explicit `ImportReport` (`--dry-run` summarizes without writing) | `<FILE>`, `-o OUT.arcl`, `--dry-run`, `--report` |
| `arc export` | Export or update an external engineering format (`--in-place` preserves untouched foreign metadata) | `<FILE>`, `--in-place`, `--format EXT`, `-o OUT`, `--drawing-backend builtin\|cadaver\|auto` |
| `arc rewrite` | Semantic AST/CST rewrites (pin `per` editions, settle assumptions, rename) | `--pass NAME`, `--apply`, `--dry-run`, `--allow-dirty` |
| `arc cache` | Inspect or prune `~/.cache/arc/0.1.0/` content-addressed store | `stat \| prune --max-gb N [--dry-run]` |
| `arc lsp` | Start Language Server Protocol over stdio (`Content-Length` JSON-RPC 2.0) | `--stdio` |
| `arc mcp` | Start Model Context Protocol agent server over stdio | `--stdio` |
| `arc guide` | Print built-in concise reference (`cli`, `syntax`, `units`, `formats`, `per`) | `[TOPIC \| list]` |

## `--emit` Compiled View Targets

`arc build --emit <comma-list>` accepts any subset of views registered by `compiler/emit` and `pkg/*`:

`ir` (`.air`), `bom` (`.csv`, `.json`), `dossier`/`doc` (`.md`), `typst` (`.typ`), `latex` (`.tex`), `wat`/`wasm` (`.wat`), `stl`, `obj`, `glb`, `step`, `iges`, `3mf`, `ply`, `svg`, `dxf`, `dwg` (backend: `--drawing-backend builtin|cadaver|auto` or `ARC_DRAWING_BACKEND`), `pdf`, `png`, `gcode`, `gerber`, `excellon`, `kicad`, `urdf`, `sdf`, `mjcf`.

## MCP Tools (`arc mcp`, 10 Tools)

`tools/mcp` exposes ten JSON-RPC tools over stdio for coding agents:

| Tool | Purpose |
| --- | --- |
| `arc_parse` | Parse `.arcl 0.1.0` source and return green hash, outline, and diagnostics |
| `arc_fmt` | Canonically format `.arcl 0.1.0` source via `arc-syntax` |
| `arc_norm_ref` | Parse and canonicalize engineering standard citations (`body`, `code`, `edition`, `clause`) |
| `arc_check` | Parse, type-check, and lint `.arcl` source or a workspace file |
| `arc_sig` | Extract compact public API signature and norm refs from `.arcl` source or a file |
| `arc_verify` | Evaluate root part invariants in memory with optional numeric param overrides |
| `arc_skill` | Return self-teaching Arc agent skill page (`index\|pipeline\|paper\|std\|solvers\|quick\|full`) |
| `arc_workload` | Classify `.arcl` source into `WorkloadDim` (`Dim0..Dim4`), pure-2D flag, and active `DimBridge`s |
| `arc_playground_knob` | Create or upsert a live slider knob and/or power-law rule in a workspace `.knobs.json` file |
| `arc_playground_list` | List workspace `.knobs.json` files and knobs directories with ids, names, and slider inputs |

## Global Flags & Exit Codes

Every verb accepts: `-p, --package PKG`, `--workspace`, `--manifest-path PATH`, `--json`, `--format=tty|compact|json`, `--color auto|always|never`, `--no-color`, `--offline`, `--locked`, `--frozen`, `--all-errors`, `--self-profile`, `-q, --quiet`, `-v, --verbose`, `-h, --help`, `-V, --version`.

| Exit Code | Meaning |
| --- | --- |
| `0` | Success (all checks, proofs, tests, and strict lints passed). |
| `1` | Engineering or compiler failure (syntax, SI-8 dim mismatch, port clash, proof counterexample, lint warning under `--strict-release`, or `--check` drift). |
| `2` | CLI usage, missing file, lockfile drift under `--locked`/`--frozen`, or internal host I/O error. |
| `3` | Breaking BOM or tolerance PMI change detected by `arc diff --strict`. |
