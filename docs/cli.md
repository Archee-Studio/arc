# Commands

`arc COMMAND -h` prints the exact form. Paths are relative to the folder you are in; a path outside it is refused.

| Command | Does | Options |
| --- | --- | --- |
| `arc new [PATH]` | makes a package | `--lib` `--workspace` `--name` |
| `arc check [PATH...]` | reads types, units and lint rules | `--strict-release` `--explain CODE` `--fix` `--dry-run` `--ratchet FILE` `--package-check` |
| `arc test [PATH...]` | runs tests and proofs. For one named file also clash, assembly order and motion | `--filter` `--seed` `--replay` `-x` `--strict-assumptions` `--export-lean DIR` `--clearance-mm` `--steps` `--max-bodies` `--fea` |
| `arc build [PATH]` | writes drawings, solids and lists | `--emit LIST` `-o DIR` `--release` `--into FILE` `--focus PART` `--drawing-backend builtin\|cadaver\|auto` |
| `arc run [FILE]` | opens a 3D viewer with sliders on this computer | `--port` `--knobs DIR` |
| `arc diff A B` | compares parts lists and tolerances | `--strict` |
| `arc show` | maps a package, or explains one name | `--deps` `--ports` `--assumptions` `--outline` `--docs` `--sig` `--provenance` `--callers` |
| `arc fmt [PATH...]` | formats | `--check` |
| `arc import FILE` | turns an outside file into `.arcl` | `-o` `--dry-run` `--report` |
| `arc pkg` | `lock`, `why`, `info` | |

`check`, `test` and `build` also answer to `c`, `t` and `b`. `build --release` refuses a sheet that fails its own check and says why.

Every command takes `--json`, `--format=tty|compact|json`, `--workspace`, `--locked`, `--frozen` and `-q`.

| Exit code | Means |
| --- | --- |
| 0 | it passed |
| 1 | the design or the source is wrong |
| 2 | wrong usage, a missing file, or a lock that does not match |
| 3 | `arc diff --strict` found a breaking change |

## For agents and editors

- `arc guide` prints how to write a part, with every shape and its inputs.
- `arc lsp` speaks the Language Server Protocol, `arc mcp` the Model Context Protocol, both over standard input and output.

| Agent tool | Does |
| --- | --- |
| `arc_check` `arc_parse` `arc_fmt` | check, parse or format source |
| `arc_test` | evaluates the rules of a part, with other inputs if you give them |
| `arc_sig` `arc_catalog` | list public names |
| `arc_norm_ref` | reads a standard citation |
| `arc_workload` | says which [levels](first-principles.md#levels) a design uses |
| `arc_skill` | returns a guide page |
| `arc_playground_knob` `arc_playground_list` | make and list sliders for `arc run` |

## In this repository

`arc-dev` keeps the source in order: `audit-size`, `check-docs`, `check-examples`, and `arc-dev gen-sig`, which writes the `.sig` lists. `just check` runs everything.
