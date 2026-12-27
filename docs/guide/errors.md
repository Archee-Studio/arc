# Arc errors and fixes

Every `arc::record::Cause`, CLI code and common mistake, one fix each. Fix the first parse or schema error first; later ones are often its echoes.

## Verification causes (`Cause`)

| Code | Raised when | Fix |
| --- | --- | --- |
| `text` | Lex, parse, import, missing file, version or schema fault in `.arcl`, `.arql` or `Arc.toml` | Fix the first reported `file:line`, then `arc verify --fast` |
| `check` | A `check` in a `part` is false, a tolerance chain (`play`) is out of bounds, a cast wall is under `least_wall`, or `--strict` rejected unchecked items | Read the `way out` of `arc verify FILE`; change an assumed or free input, or the check with a stated reason |
| `rule` | A rule of `spec.arql` or a `std/*.arql` pack is false | `arc read rules --sig` names the rule; meet it or revise it |
| `clash` | Solids overlap, a fastener lacks tool room, a part is held twice, a loop cannot come off, or faces nearly coincide | Move or size with `join` faces; `adjusts = true` or `bends = true` only where physically true (`arc --skill checks`) |
| `miss` | A cut removes no material | `join CUT in FACE`, or check its `depth` and direction |
| `engine` | An engine record (strength, flow, making, toolpaths) is over a limit or lacks data | Change the inputs the message names |
| `assembly` | No straight or bent way exists to put a part into the assembly, so the parts hold each other | Open a side as wide as what must pass, move the stopping shoulder, or mark a ring or seal that opens with `bends = true` |
| `strength` | A load-bearing part has no library sum behind its strength, life or key pressure | Use `bearing_life`, `key_stress`, `bevel_strength`, `gear_strength` or `shaft_plan` for that load |

## CLI and migration codes

| Code | Raised when | Fix |
| --- | --- | --- |
| `ARC1001` | `--strict` saw unchecked items | Close each line of `not checked`, or leave out `--strict` on purpose |
| `ARC1002` | Unknown key in `cad`, `cae`, `cfd`, `dfm`, `cam` or `mesh`, or an old field such as `cad.oil` under `--deny-deprecated` | `arc verify FILE --fix`, or write the current key: `cad.medium = [{ kind = "oil", ... }]` |
| `ARC1003` | Duplicate `cad` block or key, old and new key together, or no safe rewrite | Keep one `cad = { ... }` per part, each key once |
| `ARC1004` | A migration changed the model or drawing, or did not settle | Undo it and upgrade by hand |
| `ARC1005` | A file changed during migration, or is a symlink | Stop other writers; use a regular file |
| `ARC1006` | `arc language` found missing or incompatible metadata | Regenerate that entry |
| `ARC1007` | No `arc X.Y.Z` header, or no upgrade path | Line 1 is `arc 0.1.0` (or `arc 0.2.0`) |

## Drawing audit codes (`arc verify FILE.dxf`)

| Code | Raised when | Fix |
| --- | --- | --- |
| `CAD_COUNT` | A hole, feature or bolt count on one view disagrees with another or the design | Recount matching holes/items across views and update the drawing or design count |
| `CAD_VIEWS_DISAGREE` | Two orthographic views show different sizes, depths or positions for the same feature | Align dimensions and outlines across views so projection pairs agree |
| `CAD_NO_BALLOON` | A parts-list item has no balloon callout on any view | Add a balloon pointing to the part (or open it with `cad.open`) |
| `CAD_GIVEN_TWICE` | The same dimension or datum is placed twice on the sheet | Keep one driving dimension/datum per feature and remove the duplicate |

## Common mistakes

| Mistake or message | Fix |
| --- | --- |
| `bore` or `h` on `cylinder` | `tube { d, bore, length }` is hollow; `cylinder { d, length }` is solid |
| `use` of the wrong library file | Library parts need no `use`; `casing_size` lives in `std/casing`, `casing_base` in `std/shell`, `casing_lid` in `std/shell_lid` |
| `pick()` finds no row | `arc read std/FILE PART --source` shows the rows; pass one of them |
| `looks like a file path, not a folder` | With `--parts`, pass a folder: `-o outputs/`; for one file, `--part a,b -o set.dxf` |
| `DFM-CAST-19`, heavy solid disc | `gear` webs itself at `pitch_d >= 180 mm`; else give a web, or `solid = true` on purpose |
| Closed housing hides seats and seals | Add a `"section"` view, or `cad.open = [{ of = "way", view = "front" }]` |
| `--fast` passed, full verify failed | `--fast` skips solids, clashes and geometry rules; end with `arc verify FILE --only fail` |
| `arc verify ... \| head` looks green | A pipe hides the exit code; run `--only fail` alone |
| `arc search` has no ISO or handbook entry | It covers only the library and these pages; search the web for standards |
| `--source` on your own file | Only library files: `arc read std/FILE PART --source` |
| `--layout` without `sheet` | `arc read DRAWING.dxf sheet --layout Model` |
| `Verification policies require Arc source` | `--strict` and `--deny-deprecated` take `.arcl`, not drawings |
| `pass one .arcl file` | A study takes one file; for a folder run `arc verify design/ --fast` |
| `` `cad` takes no `project` `` | `project` belongs in `cad.title`. `cad = { title = { project = "..." } }` |
| `takes no helix` | `gear`/`gear_wheel` take `helix`; `toothed` and `bevel_gear` are straight |
| `` `dims` takes no `from` `` | Invalid `cad.dims` key. Use `length`, `diameter`, `radius`, `angle`, `leader`, `shift`, `side`, `hide` |
| `design/contract.json` bad/unknown key | `{"version":1,"datums":[{"name":"A","part":"p"}],"fits":[{"part":"p","feature":"d","diameter_mm":40,"fit":"k6"}],"sizes":[{"name":"len","target_mm":100,"tol_mm":0.1,"part":"p"}],"power":[{"name":"in","power_kw":1.0}],"deliverables":{"assembly":true,"dossier":true,"detail_sheets":[{"part":"p","require_gdt":true,"require_ra":true}]}}` |
| `no way out found` | `arc read FILE --impact NAME`, then change the layout |
| `cannot hold together` | The checks contradict; change the geometry or the wrong check, with a reason |
