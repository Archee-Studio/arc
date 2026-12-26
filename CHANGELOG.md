# Changelog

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
