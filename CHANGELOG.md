# Changelog

## Unreleased

- A drawing PDF is titled with its own number and name. The line that names the design it came from is now in the Keywords field.
- Equal relief groove notes on a sheet are written once, with their count.
- `arc search` runs when it is given `--scope library`.

## 0.1.1

- **Windows.** Arc 0.1.0 could check the wrong part when a path was written with `\`, and still say it passed. If you used it on Windows, check your designs again. Arc now reads `/` and `\` the same way, has enough memory for large machines, and works inside an editor there. Every change is tested on Windows from now on.
- **apt and dnf.** `apt upgrade` and `dnf upgrade` bring new versions.
- **[A first drawing](docs/first-drawing.md)**, a page a person or an agent can follow to the end.
- Files that Arc writes name the version that made them.

Designs from 0.1.0 work as they are. If a project has an `Arc.lock`, write it again, because it names the version of Arc.

## 0.1.0

The first public version.

- **The language.** Parts, joins, checks and rules in plain text. Every number has a unit, and can say whether it was given, measured or assumed.
- **`arc verify`.** Places every part, then looks for clashes, failed checks and parts that cannot be put together. It offers a way out it has tried, and lists what it did not check.
- **`arc render`.** Drawings as DXF, DWG, SVG, PDF and PNG. Solids as STEP, STL, 3MF, GLB and glTF. A report with every calculation.
- **`arc read`.** Turns a drawing or a scan of one simple part back into Arc.
- **Changing a DXF or DWG in place**, with everything else left as it was.
- **The library.** Standard parts, calculations and rules, written in Arc.
- **Editors.** `arc lsp`, and an extension for VS Code.
- **Agents.** `arc mcp`, and a skill in `tools/skill`.
- **Two examples**: the turbine end of a rocket turbopump, and the upper arm of a humanoid.

Arc is young. The language can still change before 1.0, and `arc migrate` moves old files forward.
