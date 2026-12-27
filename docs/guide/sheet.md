# The sheet

How to write each drawing choice (what to choose: `arc --skill draw`). `arc render` picks views, scale, sheet and sizes; a `cad` record on a part or solid changes that; each engine reads only its own record.

Order: complete sheet first, then layout. `arc verify` ends with `sheets:` listing every owed item (fit, size, mark, part number, oil height, row) and layout note with its fix (`--json` under `sheets`). Never script DXF or read images to find gaps.

`arc render FILE --to dxf,pdf -o out.dxf` shares one layout. `--part frame.post` draws one part; `whole = true` leaves it uncut. `arc verify FILE --params '{ "k": "v" }'` sweeps inputs; `arc pick FILE --at X,Y [--norm] [--radius R] [--limit N] [--nearest] [--json]` hit-tests entities (2 KB cap).

## Drawing

- The first shape's axis runs left-right.
- A single piece shows each size once: holes from the edge or face your numbers start at, then pitch. `arc search dimension` or `arc search left view` shows the hint to change it.
- An assembly shows overall size, centre distances, shaft height, foot holes, shaft ends, the fit where two parts meet (`40 mm H7` on `40 mm k6` gives `⌀40 H7/k6`), part numbers and a parts list, cut open where an outside view hides a part or fit. `cad = { dims = ["across"] }` on it or a part adds the other distances. A missing overall size or round fit on an assembly is an `error:` line: the files are written, and `arc render` exits 1.
- `--part stool.seat` draws one piece, `--parts --out out` the assembly and every made part, the same sheets; `--part a,b,c -o set.dxf` those parts as one file.
- A thin plate is drawn on its face, thickness as the note `t = 8`. Equal copies get one size and a count.

## Part sheets

`arc render FILE --parts --out out` is the one call for all sheets, a file each; `--part a,b --to dxf,pdf -o set.dxf` puts chosen parts in one DXF (a layout each) and one PDF (a page each). Each made part, also one from `std`, gets a finished sheet; bought parts (those with a `code`) get none.

Canonical `cad.sheets` recipe (prefer `of`, `heat`, `title = { number }`; aliases `part`/`treatment`/`number` work, duplicates emit `Gap`):

```arcl no_run
cad = {
  sheet = "A1"
  sheets = [{
    of = "line.wheel", name = "Output gear", material = "C45", accuracy = "8"
    heat = "240 to 280 HB", scale = 0.5, sheet = "A2", views = ["section"]
    details = [{ of = "body", view = "right", r = 85 mm, scale = 0.5, boundary = "none" }]
    marks = [{ datum = "A", face = "body.bore" }, { ra = 0.8, machined = true, face = "body.bore" }]
    dims = [{ diameter = "body", say = "<> H7" }]
    tables = [{ title = "NOTES", place = "top right", rows = [["Module", "4 mm"]] }]
    notes = ["Break sharp edges"]
  }]
}
```

- From the assembly, unless the part says otherwise: standard, language, general tolerance, roughness, style, project and signatures, and the drawing number: the assembly's `HGTC-17-07-00` makes the sheet of the third made part `HGTC-17-07-03` (`arc render FILE --parts` order). Type `title = { number }` only for a number you were given; a made-up one contradicts the parts list.
- From the part: limits beside each fit, Ra on each fitted face, key slot limits, the tooth data table of a gear, bevel gear, worm or worm wheel, hardness and accuracy grade its strength sum used, radius and draft of a std casting, material, its count and mass where the title block has a place.
- A part sheet counts on from the assembly number by its place in the parts list; a bare count such as `01` gives way to it, a full number of your own stays.
- What no value gives is listed with its fix, never made up. Write it once on the assembly: `cad = { sheets = [{ of = "line.shaft", name = "Input shaft", heat = "241 to 286 HB", accuracy = "8" }] }`; a row takes any sheet hint (unique `name` per part).
- Your own `cad` wins: `limits = false`, `heat = false`, `teeth = { place = "top left" }`. A part you shape yourself states `kind` (`cast`, `turned`, `toothed`...) to get what that kind owes. Heat treatment comes from the part's `heat = treatment { name = "C45", state = "tempered" }` (`std/material`; `state` left out takes the usual one of the grade), before the hardness of a strength sum; std shafts take theirs from `steel` and `state` of `shaft_plan` or `worm_hold`, the same steel their sums use.

---
## View hints

- views: `cad = { views = ["front", "top", "left"] }`, also `right` `bottom` `iso`, and `section` `section_top` that cut it open. With shafts, `section` cuts the plane holding most and lays open a missed shaft in an outside view; `section_front` always cuts seen from the front; `half` cuts below the axis, `half = "upper"` above. For a 3-view assembly, pick `["section_front", "section_top", "left"]` or `["front", "section_top", "left"]` (never both `front` and `section_front`).
- cross-sections: `cad = { sections = [40 mm, 90 mm] }`
- section through a round part: `cad = { sections = [{ of = "fast.inner", around = "box.centre" }] }`; cuts across the middle of `of` looking along its axis, and optional `around` crops the view to that sub-assembly with wavy break lines
- stepped cut, seen from above: `cad = { views = ["section", "top"], section_path = [[0 mm, 15 mm], [58 mm, 15 mm], [58 mm, -15 mm]] }`
- a part that every assembly shows cut: `cad = { opens = 50 mm }` on it lays it open this far round, in the first outside view along its axis
- local section: `cad = { open = { of = "way", r = 15 mm } }`, or a list; `view = "left"` picks the view, `half = "right"` (also `"left"`, `"top"`, `"bottom"`) scopes the opening to one side of the solid with optional unitless `span` in `(0, 1)` (default `0.5`) and `pad` (default `2 mm`) around the outer silhouette, `outline = [[-30 mm, -50 mm], [30 mm, -50 mm], [0 mm, 60 mm]]` a free break line from the solid's middle. On a sectioned view, `mode = "exterior"` restores the un-sectioned exterior (including ISO 2203 slanted tooth lines) inside the break line and masks its hatch. Descendant `cad.open` entries (such as `split_housing` and `worm_line`) merge with root `cad.open`; root entries override same-target/same-view child entries, and `cad.open = false` opts out explicitly. An assembly opens one reachable fastener of each kind no view shows; `open = "bolts"` names one, `margin` the room beside it, `false` none.
- centre lines: `cad = { centres = ["bore", "pins"] }` only these, `false` none
- plain stretch left out: `cad = { short = [120 mm, 900 mm] }`; sizes stay true
- scale, sheet, turn: `cad = { scale = 0.5, sheet = "A3", turn = -90 deg }`, or `"ANSI A"`; left out, largest ISO 5455 scale (plus 1:2.5, 1:4) that fits, up to A0 (`2A0` when set).
- view square to a sloped face, true size: `cad = { aux = "ramp.side3" }`, or `{ of = "ramp.side3", moved = true }` turned upright with its arc arrow and angle (ISO 128-30:2001, 7), `whole = true` for all of the part behind it; the arrow and letter go on the view that shows the face edge on, sizes placed on that face move to it
- detail: `cad = { details = { of = "groove", scale = 5 } }`
- view order: `cad = { projection = "third" }`, default `"first"`
- hidden lines: `cad = { hidden = false }` keeps only holes seen from the side no section opens; `hidden = "none"` drops all
- hatch, on a solid: `cad = { hatch = false }`; a thin rib cut along its plane has none (ISO 128-44:2001, 4), `true` fills it
- keep whole, on a part: `cad = { whole = true }`; frame: `cad = { frame = false }`

| Scope | Sheet & scale | Target |
| --- | --- | --- |
| Single detail | A4/A3, `1:1`–`2:1` | 55–70% fill, text `>= 2.5 mm` |
| Small assembly | A2/A1, `1:1`–`1:2` | 55–70% fill, text `>= 2.5 mm` |
| Multi-stage / `>= 3` axes / `>= 35` BOM | A0/2A0, `1:1`–`1:2` | 55–70% fill, text `>= 2.5 mm` |

---
## Sheet hints

- general finish: `cad = { roughness = "Ra 3.2", general = "ISO 2768-mK" }`; ISO 286 limits on an assembly: `cad = { limits = true }`
- one tolerance, on a solid: `cad = { tolerances = { length = [0.2 mm, -0.1 mm] } }`, or a class, `{ width = "JS9" }`
- thread, ISO 6410, on a round solid as wide as the thread or a hole as wide as its tap drill: `cad = { thread = "M10" }` or `{ size = "M10x1", class = "6H", hand = "left", starts = 1, length = 15 mm }`; written `M10x1-6H-LH`, coarse pitch left out, a blind hole with its depth. Give the class only if the job does: without one ISO 965-1 means 6H in the hole, 6g on the screw
- lines on a face: `cad = { lines = [{ outline = [[0 mm, 0 mm], [9 mm, 0 mm]], open = true, thin = true }] }`
- on a solid: only these sizes `cad = { dims = ["d", "length"] }` or `dims = false`; place one diameter `cad = { at = 30 mm }`; slanted tooth lines (round solid) `cad = { slant = 20 deg }`
- standard: `cad = { standard = "TCVN" }`, also `"ISO"`, `"GOST"`, `"ANSI"`; a drawing to follow, `"ours.dwg"`; one value changed, `{ of = "TCVN", style = { text = 2.5 mm } }`
- language: `cad = { language = "vi" }` or `"en"`
- oil: `cad = { oil = { of = "base.room", high = -150 mm, low = -180 mm } }`, two levels up from the origin, dashed where the hollow is open; in a `split_housing` named `box`: `{ of = "box.base.centre", high = -size.oil_high, low = -size.oil_low }`
- shaft table: an assembly with two or more shafts that give `speed` and `torque` (a `shaft_plan`, a motor, the load) gets power, ratio, speed and torque per shaft, fastest first; `cad = { shafts = [{ speed = worm_speed, torque = worm_torque }, ...] }` names the rows, `shafts = { title = "...", place = "top left" }` moves it, `false` drops it
- requirements: such an assembly also gets numbered notes for oil, running in, bearing play, seals and paint after your own; `cad = { requirements = { oil = "Fill ISO VG 220 to the upper mark", paint = false } }` changes or drops one, `false` all
- notes: `cad = { notes = ["Break sharp edges", "Paint grey"] }`; `marks`, `tables`, `title`, `parts`: below

---
## Marks

`cad = { marks = [...] }`; each mark names its `face`, such as `"body.side"`, optional `Steer` hints (`view = "detail A"`, `side = "left"|"right"|"above"|"below"`, `layer = "GDT_CUSTOM"`), and one of:

- datum: `{ datum = "A", face = "left.side" }`
- tolerance frame: `{ tolerance = "run-out", value = 0.02 mm, to = "A" }`, also `round = true`, `material = "most"`
- surface: `{ ra = 1.6, machined = true }`, also `rz`, `around`, `process`, or `faces = ["slot.side1", "slot.side3"]` for an ISO 1302 dual-branch V-leader
- taper, slope: `{ taper = true, face = "cone.side" }`, `{ slope = true, face = "wedge.top" }`; ratio and sign direction come from the shape; a taper is twice the slope
- one edge, ISO 13715: `{ edge = -0.3 mm, face = "body.end", meets = "side" }`; minus cut away, plus left on, `[-0.3 mm, -0.1 mm]` both limits
- datum target: `{ target = "A1", face = "base.bottom", size = 8 mm, at = [20 mm, 15 mm] }`, from the face's left or front edge, then up
- weld: `{ weld = "fillet", size = "a5", around = true }`, also `length`, `both`, `other`, `site`, `process`
- centre hole, note: `{ centre = "A 4/8.5", face = "end" }`, `{ text = "Grind" }`

---
## Numbers, for parts and size lines

- Every row of the parts list gets a number; a part no view shows points at where it sits, and opening it in a view (`open`) shows it.
- Twice a size's height (7 mm; 5 mm on A3 and A4) on a short shelf, about 30 mm apart (never under 14 mm), clockwise round each view; the parts list follows them.
- `cad = { numbers = "circle" }` circles them, the ANSI default. `cad = { together = [["bolts", "washers", "nuts"]] }` stacks one fastening's numbers on one leader, in that order.
- `cad = { numbers = { order = "list", from = 10, last = ["guard"] } }` counts down the model's list from 10 and gives a later part the last number, so a workshop's numbers stay.
- Size lines stand 10 mm from the outline and 10 mm apart on paper (`cad = { style = { pitch = 8 mm } }`, never under 7 mm); on a fixed sheet and scale they close to 7 mm when tight.

---
## Choosing sizes

- On a plate inputs are written first, so make the sizes you want to see inputs.
- A record changes one size and names features: `cad = { dims = [{ length = ["eye", "rim"], side = "left" }, { diameter = "eye", write = "inside" }] }`, also `radius`, `angle`, `pitch`, `ordinate`, and `arc` along a round edge.
- `say = "<> H7/k6"` writes around the value, `row = 2` picks the line, `shift = { along = 4 mm, away = 2 mm }` nudges it, `form` is `leader`, `centre`, `across` or `jogged`; `auto = false` keeps only yours.
- **Steer** (`view`, `side`, `layer`) routes annotations like CSS for CAD: `cad.layer = "PHANTOM"` sets a part/solid DXF layer; `cad.marks` accept `view`, `side` (`"left"`, `"right"`, `"above"`, `"below"`), and `layer`; `cad.dims` accept `view`, `side`, and `layer`.
- `["body.side4", "pins"]` measures from that edge to the nearest hole.
- `std/drawing.arql` judges the sheet. `arc read SHEET.dxf views` lists what a drawn sheet holds; `arc read SHEET.dwg standard` its sizes, layers and fonts as a block to paste.
- A left-out mark's note says why: both features at one height for that side, or the edge not level.

---
## Tables and title block

Table values follow the design: write `"Output speed " + speed`, never a typed number; verify names a stale typed one. Numbers follow the sheet's style, a decimal comma in Vietnamese (`style = { comma = true }`):

```arcl
arc 0.1.0

part wheel {
  material = "steel"
  in teeth = 24
  in speed = 13.877 rpm
  body = cylinder { d = 80 mm, length = 12 mm }
  cad = {
    notes = ["Output speed " + speed]
    tables = [{ title = "DATA", place = "top right", widths = [40 mm, 30 mm], rows = [["Teeth", teeth], ["Pitch", "coarse"]] }]
    title = { widths = [60 mm, 40 mm], rows = [[{ show = "name", down = 2, height = 5 mm }, { show = "scale" }], [{ show = "material" }]] }
    parts = { columns = [{ head = "No", show = "number", width = 12 mm }, { head = "Code", show = "code" }, { head = "Name", show = "name" }] }
  }
}
```

- A cell is text, a number, a list of lines or a record: `text` or `show`, `across` and `down` to span, `align`, `height`, `split = ["Shaft", "Value"]` for a diagonal corner. `show` takes `scale`, `sheet` or any part value, in `parts` also `number` and `count`; `head = "Sheet"` writes a word first, `wrap = true` breaks long text.
- Tables take `row` and `text` heights. Places: `top right`, `top left`, `bottom left`, `above title`, `beside title`.
- Hole chart: `tables = [{ title = "HOLES", holes = "top" }]` lists each round hole facing that view with X and Y from the part's lower left corner, its name beside it. Depths go in a section or note.
- `standard = "TCVN"` brings its title block and a bottom-up parts list with a bought part's code in its own column, continued beside the title block when full.
- Fill the block only with facts you were given: `cad = { title = { project = "...", name = "...", number = "...", drawn = ["A. Name", "20.12"], checked = "B. Name", approved = "...", organisation = "...", quantity = 1, mass = 12, page = 1, pages = 3 } }`; `guided` replaces `checked`. Gaps stay empty: never make up a name, date or mass. Your own part gets `code = "..."`.
- For multi-shaft assemblies, let the shaft table come by itself and add numbered `cad.notes` (burr removal, bearing play/shims, oil level & running-in); never hardcode calculated numbers.

## Language

Write the whole sheet in the person's language. `language` turns table heads, title block, headings, ready parts and common part names into it; write your own names, notes and table texts in it with accents; a note names those that are not.
