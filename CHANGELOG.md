# Changelog

## Not released yet

What drawing whole gear reducers taught us.

- **A shorter `arc --help`.** It lists the nine commands a person starts with, in two groups; `arc help all` lists every command. Nothing else is removed, except two names that repeated another: `arc new` is `arc init KIND DIR` (`arc init --list` names the kinds), and `arc card --llm` is `arc read std --card --llm` (also `--card` and `--examples`). Typing the old name says what to type instead.
- **`arc explain` knows every code.** `ARC1001` to `ARC1007` are explained like `E0104`, and a test fails when a code is printed that has no explanation.
- **A name Arc prints is a name Arc accepts.** `arc verify --solve` lists inputs such as `sums.end_d`; `--params`, `--sweep` and `arc read --params` take the same name.
- **`arc read std/FILE --match WORDS`** also finds a library part by what its text holds, such as the row `6310` of a bearing table; `std/parts/FILE.arcl` reads the same library file. `--match 'a\|b'`, as grep wants it, means `a` or `b`, like `a|b`.
- **Sheets in one file.** `arc render FILE --part a,b --to dxf,pdf -o set.dxf` puts the parts you choose in one DXF with a layout each, and one PDF with a page each. `arc verify` and `arc render` read every sheet of such a file.
- **Sections.** The outline of a round part is there in every section, a cut runs along the seats that carry a fit, and part numbers and their lines cross less often.
- **Sizes.** Two size texts keep air between them, and a text that moves along its line stays off the line. A hole right through can say so with `cad = { thru = true }`.
- **Shafts.** The fillet at a shoulder, the undercut and the shape tolerances of each seat come from one place, so the sheet and the strength sum agree.
- **A seat you ask for is kept or refused.** `seat_choice` and `shaft_plan` used to choose another diameter or number of keys when yours could not carry the torque, and say nothing. Now `arc verify` fails and says what to change; leave the size out to take the one chosen. Reading back a request where the part chose something else gives the note `W0106`, and a check that compares a value with itself is noted too.
- **Reports** name each sign once in `max` and `min`, count a toleranced size once per shape, give belt and bearing life to the hour, and cite the standard of the steel in hand. Grey iron is `EN-GJL-200`; `GG20` still works.
- **Oil.** `arc verify` says when no wheel of a gear pair reaches the oil.
- **Motors.** `motor_choice` tells the mean load from the peak load, and checks that the motor can start and carry the peak.
- **Requirements.** Reports say which requirement a design made easier, and what that costs.
- **Chamfers and rounds** on the end of a `block` or `extrude` cut only their own solid. Before, one could cut a groove into another solid of the same part that stood flush with it, and `arc verify` still passed.
- **Loose parts.** The first line of `arc verify` says how many groups of parts float free, and a part that seems to have no way in is tried in more directions.
- **Drawing titles.** The title of a drawing PDF is its number and name. The line that names the design it came from is in the Keywords field.
- **Relief grooves** that are equal are written once on a sheet, with their count.
- **`arc search --scope library`** runs.
- **Kept drawings** are used again when the `arc` program is copied or moved. Before, each copy drew everything once more.
- **`atan2(y, x)`** and the kind `acceleration`.
- **Starters** no longer lock sizes nobody asked for in `contract.json`.
- [What Arc reads](docs/files.md) listed formats it does not read. It is right now.

A design that asked for a shaft seat its torque does not allow passed before and fails now. Designs from 0.1.1 can give a different sheet, and a gear above 180 mm has a web and four holes of a slightly different shape. If a project has an `Arc.lock`, write it again.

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
