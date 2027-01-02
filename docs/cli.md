# Commands

`arc COMMAND -h` prints the exact form. Paths are relative to the folder you are in; a path outside it is refused.

Arc implements the 7+1 Universal Engineering AXI verbs:

| Command | Does | Options |
| --- | --- | --- |
| `arc show [PATH\|SYM]` | summary, revision hash, counts, symbol details, or machine unfold | `--with props\|ir\|bom\|mass\|ast\|deps\|ports\|outline\|docs\|sig\|provenance\|callers\|unfold` `--fields` `--since` `-o` |
| `arc find [PATH...]` | filter parts, parameters, ports, features, and constraints | `--kind` `--layer` `--where` `--filter` `--fields` `--limit` `--offset` `--count-only` |
| `arc check [PATH...]` | validate units, fits, lint rules, FEA, and sheet checks | `--with fea\|sheet\|rules\|watertight\|package` `--strict-release` `--package-check` `--fea` `--explain CODE` `--fix` `--dry-run` `--ratchet FILE` `--limit` `--offset` `--count-only` |
| `arc edit <FILE>` | revision-safe parametric edit (`--dry-run` default) | `-e EXPR` `--script PATH` `--filter` `--kind` `--where` `--with` `--dry-run` `--apply` `--revision HASH` `-o OUT` |
| `arc build [PATH]` | compile, export, import (`--to arcl`), or render | `--to FMT` `--emit LIST` `-o OUT` `--into FILE` `--release` `--profile dev\|release` `--focus PART` `--drawing-backend builtin\|cadaver\|auto` `--with` `--dry-run` `--report` |
| `arc diff A B` | semantic, tolerance, BOM, and geometric delta (`0/0/0` proof) | `--strict` `--with` `--fields` `--limit` `--offset` `--count-only` |
| `arc run [FILE]` | run proofs, FEA, scripts, local 3D viewer, or stdio servers | `--with prove\|fea\|viewer\|lsp\|mcp` `--script PATH` `-e EXPR` `--filter` `--dry-run` `--apply` `-o OUT` `--port` `--knobs` |
| `arc test [PATH...]` | run tests, proofs, clash, assembly order, and motion checks | `--filter` `--seed` `--replay` `-x` `--export-lean DIR` `--fea` `--clearance-mm` `--max-bodies` |

Auxiliary developer commands (`arc --help-all`): `new`, `fmt`, `pkg` (`lock`, `why`, `info`), `guide`, `lsp`, `mcp`.

Every command supports `--format json|toon|text` (auto-JSON when stdout is non-TTY/piped), `--json`, `-q/--quiet`, `--workspace`, `--locked`, and `--frozen`. JSON responses use `{ok, engine, verb, revision, data, warnings, errors}`.

| Exit code | Means |
| --- | --- |
| 0 | ok (`check` passed, `diff` lossless or non-strict, `edit --dry-run` preview) |
| 1 | domain check, rule, lint, clash, or proof failure |
| 2 | usage error, bad flag, unsupported format, missing `--revision` |
| 3 | breaking diff under `--strict`, or stale `--revision` on `edit --apply` |
| 4 | I/O error or missing file |
| 5 | solver non-convergence or timeout |

## For agents and editors

- `arc guide` prints how to write a part, with every shape and its inputs.
- `arc run --with lsp` (or `arc lsp`) speaks the Language Server Protocol over stdio.
- `arc run --with mcp` (or `arc mcp`) speaks the Model Context Protocol over stdio with the 7+1 AXI tools: `show`, `find`, `check`, `edit`, `build`, `diff`, `run`, `test`.

## In this repository

`arc-dev` keeps the source in order: `check-docs`, `check-examples`, and `arc-dev gen-sig`, which writes the `.sig` lists. `just mass` runs `cmass diff HEAD`. `just check` runs everything.
