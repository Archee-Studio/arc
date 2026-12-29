---
id: cli
version: 0.1.0
owns: [cli/arc, cli/dev, cli/editors, compiler/src/front/cache]
topics: [cli, subcommands, flags, cargo, rustc, blood, json, exit-codes, agent-dx]
---

# `arc` CLI 0.1.0

`arc` is the single binary for the entire physical-systems lifecycle. Its verb taxonomy, flag grammar, and machine output combine [Cargo](https://doc.rust-lang.org/cargo/commands/), [rustc](https://doc.rust-lang.org/rustc/command-line-arguments.html), and [Blood](https://github.com/anomalyco/blood) so humans and coding agents predict every command on the first try.

## Reverse-Engineered CLI Patterns

| Source | Patterns Adopted in `arc` |
| --- | --- |
| `cargo` | Package/workspace scoping (`-p`, `--workspace`, `--manifest-path`), reproducibility locks (`--locked`, `--offline`, `--frozen`), verbosity (`-q`, `-v`), diagnostic docs (`--explain CODE`), single-letter aliases (`b`, `c`, `t`, `r`), clean subcommands (`new`, `check`, `test`, `build`, `doc`, `clean`, `pkg`/`add`/`remove`). |
| `rustc` | Explicit multi-artifact `--emit=KIND[=PATH]` list, strict `--deny`/`--warn` lint levels, deterministic exit codes, structured JSON diagnostic envelopes (`--error-format=json`). |
| `blood` | Compact 1-screen `--help` vs `--help-all` split; uniform global flags (`--json`, `--format=tty\|compact\|json`, `-q/--quiet`); agent-native codebase verbs (`show`, `guide`, `check --fix --dry-run`); reproducible property testing (`--seed`, `--fuzz`, `--replay TOKEN`, `-x`, `--failed`). |

## Everyday Verbs (`arc --help`)

| Verb | Alias | Purpose | Key Flags |
| --- | --- | --- | --- |
| `arc new` | | Create a package, library, or workspace | `[PATH]`, `--lib`, `--workspace`, `--name` |
| `arc check` | `c` | Type check and lint together; `--fix` applies the safe rewrites (pin `per` editions, settle assumptions) | `[PATH...]`, `--strict-release`, `--package-check`, `--explain CODE`, `--ratchet FILE`, `--fix`, `--dry-run` |
| `arc build` | `b` | Compile, link, solve, and emit views; `--release` refuses a sheet that fails and says why | `[PATH]`, `--emit LIST`, `-o DIR`, `--release`, `--into FILE`, `--eco OLD.air`, `--drawing-backend builtin\|cadaver\|auto` |
| `arc diff` | | Compare BOM lines and tolerance PMI between two `.arcl` files | `<BEFORE.arcl> <AFTER.arcl>`, `--strict`, `--json` |
| `arc run` | | Serve interactive loopback 3D viewer with live sliders & Arc Texture | `[FILE]`, `--port N` (default `4173`), `--knobs DIR` |
| `arc test` | `t` | Tests, then proofs, then clash, assembly-order, and motion checks of the named assembly; reports passed, failed, and not run | `[PATH...]`, `--filter STR`, `--seed N`, `--replay TOKEN`, `-x`, `--fea`, `--export-lean DIR`, `--strict-assumptions`, `--steps N`, `--clearance-mm X`, `--max-bodies N` |
| `arc fmt` | | Canonical lossless `.arcl` formatter | `[PATH...]`, `--check` |
| `arc show` | | With no name: map parts, ports, and provenance. With a name: inspect one symbol | `[PATH...]`, `--deps`, `--ports`, `--assumptions`, `--outline` / `SYM`, `--sig`, `--callers`, `--provenance` |
| `arc pkg` | | Dependency & lockfile manager (`add\|remove\|update\|lock\|fetch\|why\|info\|vendor`) | `--path`, `--rev`, `--hash`, `--grant CAP`, `--offline`, `--dry-run` |

## Advanced & Interop Verbs (`arc --help-all`)

| Verb | Purpose | Key Flags |
| --- | --- | --- |
| `arc import` | Import external engineering files into `.arcl` with explicit `ImportReport` (`--dry-run` summarizes without writing) | `<FILE>`, `-o OUT.arcl`, `--dry-run`, `--report` |
| `arc cache` | Inspect or prune `~/.cache/arc/0.1.0/` content-addressed store | `stat \| prune --max-gb N [--dry-run]` |
| `arc lsp` | Start Language Server Protocol over stdio (`Content-Length` JSON-RPC 2.0) | `--stdio` |
| `arc mcp` | Start Model Context Protocol agent server over stdio | `--stdio` |
| `arc guide` | Print built-in concise reference (`cli`, `syntax`, `units`, `formats`, `per`) | `[TOPIC \| list]` |

## `--emit` Compiled View Targets

`arc build --emit <comma-list>` accepts any subset of views registered by `compiler/src/back/emit` and `pkg/*`:

`ir` (`.air`), `bom` (`.csv`, `.json`), `dossier`/`doc` (`.md`), `typst` (`.typ`), `latex` (`.tex`), `wat`/`wasm` (`.wat`), `stl`, `obj`, `glb`, `step`, `iges`, `3mf`, `ply`, `svg`, `dxf`, `dwg` (backend: `--drawing-backend builtin|cadaver|auto` or `ARC_DRAWING_BACKEND`), `pdf`, `png`, `gcode`, `gerber`, `excellon`, `kicad`, `urdf`, `sdf`, `mjcf`.

## MCP Tools (`arc mcp`, 10 Tools)

`cli/arc/src/mcp` exposes ten JSON-RPC tools over stdio for coding agents (with LSP built into `cli/arc/src/lsp`):

| Tool | Purpose |
| --- | --- |
| `arc_parse` | Parse `.arcl 0.1.0` source and return green hash, outline, and diagnostics |
| `arc_fmt` | Canonically format `.arcl 0.1.0` source via `compiler/src/front/syntax` |
| `arc_norm_ref` | Parse and canonicalize engineering standard citations (`body`, `code`, `edition`, `clause`) |
| `arc_check` | Parse, type-check, and lint `.arcl` source or a workspace file |
| `arc_sig` | Extract compact public API signature and norm refs from `.arcl` source or a file |
| `arc_verify` | Evaluate root part invariants in memory with optional numeric param overrides |
| `arc_skill` | Return self-teaching Arc agent skill page (`index\|pipeline\|paper\|std\|solvers\|quick\|full`) |
| `arc_workload` | Classify `.arcl` source into `WorkloadDim` (`Dim0..Dim4`), pure-2D flag, and active `DimBridge`s |
| `arc_playground_knob` | Create or upsert a live slider knob and/or power-law rule in a workspace `.knobs.json` file |
| `arc_playground_list` | List workspace `.knobs.json` files and knobs directories with ids, names, and slider inputs |

## Global Flags & Exit Codes

Every verb accepts: `--workspace`, `--json`, `--format=tty|compact|json`, `--locked`, `--frozen`, `-q, --quiet`, `-h, --help`, `-V, --version`, `--skill [PAGE]`.

| Exit Code | Meaning |
| --- | --- |
| `0` | Success (all checks, proofs, tests, and strict lints passed). |
| `1` | Engineering or compiler failure (syntax, SI-8 dim mismatch, port clash, proof counterexample, lint warning under `--strict-release`, or `--check` drift). |
| `2` | CLI usage, missing file, lockfile drift under `--locked`/`--frozen`, or internal host I/O error. |
| `3` | Breaking BOM or tolerance PMI change detected by `arc diff --strict`. |
