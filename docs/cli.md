# Commands

`arc COMMAND -h` prints the exact form. Paths are relative to the folder you are in; a path outside it is refused.

| Command | Does | Options |
| --- | --- | --- |
| `arc new [PATH]` | makes a package | `--lib` `--workspace` `--name` |
| `arc check [PATH...]` | reads types, units and lint rules | `--strict-release` `--explain CODE` `--fix` `--dry-run` `--ratchet FILE` `--package-check` |
| `arc test [PATH...]` | runs tests and proofs. For one named file also clash, assembly order and motion | `--filter` `--seed` `--replay` `-x` `--export-lean DIR` `--clearance-mm` `--steps` `--max-bodies` `--fea` |
| `arc build [PATH]` | writes drawings, solids and lists | `--emit LIST` `-o DIR` `--release` `--into FILE` `--focus PART` `--drawing-backend builtin\|cadaver\|auto` |
| `arc run [FILE]` | opens a 3D viewer with sliders on this computer | `--port` `--knobs DIR` |
| `arc diff A B` | compares parts lists and tolerances | `--strict` |
| `arc show` | maps a package, or explains one name | `--deps` `--ports` `--outline` `--docs` `--sig` `--provenance` `--callers` `--unfold` `--since` `-o` |
| `arc show FILE --unfold` | writes `pages.json` and one picture for each kind of thing, in an order in which nothing hides what is still to come: its name on the parts list, what it is joined to, where each one is, its material, sizes, fits and `per`, and each rule that speaks of it with its numbers: `holds`, `fails` or `not decided yet` | `-o DIR` |
| `arc show FILE --unfold --since REV` | the same pages for what differs from a saved version: added, changed, gone and moved, with the old place dashed. REV is a commit, branch or tag of git, or an older `.arcl` file; the standard parts are those of today in both | `-o DIR` |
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

Each agent tool is the command of the same name: the same inputs, by the names of its flags, and the same answer as with `--json`.

| Agent tool | Does |
| --- | --- |
| `arc_check` | says what is wrong; with `fix` alone it formats the file |
| `arc_build` | writes files and returns the picture |
| `arc_test` | runs tests, proofs and the checks of the assembly |
| `arc_show` | finds a part, in the files or in `std`, and shows its inputs |
| `arc_guide` | returns a guide page |
| `arc_playground_knob` `arc_playground_list` | make and list sliders for `arc run` |

## In this repository

`arc-dev` keeps the source in order: `check-docs`, `check-examples`, and `arc-dev gen-sig`, which writes the `.sig` lists. `just mass` runs `cmass diff HEAD`. `just check` runs everything.
