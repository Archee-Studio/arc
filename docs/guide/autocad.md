# Work in a person's DWG or DXF

The file must look as if a colleague had changed it: only the asked thing differs, every object can still be edited, their layers, styles and blocks are used, however odd.

## Look, change, look

```sh
arc read Plate.dwg views
arc verify Plate.dwg scratch/edit.arql
arc render Plate.dwg --change scratch/edit.arql -o outputs/Plate.dwg
arc render outputs/Plate.dwg --to png -o scratch/after.png
```

`render --to png` plots the sheet as printed: layout, title block, parts list, numbers, hatches and line types. `verify` only shows what would change; `render --change` writes it and keeps the rest, with no `--to` beside it. A `.json` list of sheet ops (`{"view": "Model", "ops": [{"id": "1", "kind": "move", "handles": ["2A"], "params": {"dx": 5, "dy": 0}}]}`) goes in the same two calls and answers with what changed by handle, and with `!` each size or leader left on a moved or deleted edge. The answer opens with `verdict: direct`, or `verdict: draft` and a `*` line for each reason with its repair. If an op is dropped, nothing is written: repair it and run the whole list again. Add `"busy": ["2A"]` for what the person is working on. One file can hold many changes:

```arql
arc 0.1.0

change layers {
  for l in layer
}

change bore {
  for c in circle
  where c.d == 50 mm and c.layer == "OBJECT"
  check count == 1
  set c { d = 55 mm }
}

change bore_size {
  for s in size
  where s.value == 50 mm and s.form == "diameter"
  check count == 1
  set s { value = 55 mm }
}

change material {
  for t in text
  where has(t.text, "S235")
  set t { text = swap(t.text, "S235", "S355") }
}
```

The first only lists, with every value. Look for `entity`, a shape, `text`, `cell` (of a table), `size`, `balloon`, `insert`, `attribute`, `layer`, `style` or `block`; then `set`, `move`, `copy`, `cut`, `extend`, `corner`, `stretch`, `align`, `renumber`, `delete` or `add` (`arc search change`).

- A shape and its size change apart: set both, and read each `note`. It names lines and centre marks in the other views that must follow, with the `change` that moves them: copy it in.
- Then ask what else says the old value: notes, hole tables, title block, parts list, other sheets. Change it if the request covers it, else tell the person.
- Leave number, revision, date and names in the title block alone unless asked, and say so.

Trim all that a fence crosses back to one line, on the fence's side. `"2A"` is a handle from a listing; never work out a crossing or a tangent point yourself:

```arql
arc 0.1.0

change ends {
  for c in line
  across [[0 mm, 95 mm], [200 mm, 95 mm]]
  cut c { at = "2A", lose = c.hit }
}
```

Carry a place into the third view the same way, with no helper lines. `mitre` is the corner of the 45 degree line, a 45 degree line that is there, or one known pair `[top, side]`; first and third angle both work, as it goes by where the views lie:

```arql
arc 0.1.0

change side {
  add polyline {
    points = [
      { front = { end = "2A", near = [60 mm, 0 mm] }, top = [60 mm, -30 mm], mitre = [80 mm, -20 mm] },
      { front = [60 mm, 40 mm], top = [60 mm, -30 mm], mitre = [80 mm, -20 mm] },
    ],
    layer = "OBJECT",
  }
}
```

A mark sits on a found line or circle, and looks as in a new design, in the layer and size of the dimensions beside it:

```arql
arc 0.1.0

change cone {
  for l in line
  where l.layer == "OBJECT" and l.length == 40.05 mm
  check count == 1
  add mark { taper = true, place = [60 mm, 80 mm] }
}
```

`taper` and `slope` read the ratio and the way it falls from the lines. Also `edge`, `target`, `datum`, `tolerance`, `ra`, `rz` and `weld`, with the words of `cad.marks` (`arc --skill sheet`). `place` is where the sign stands, `at` the point it touches.

## Edit by handle

A `.json` list of sheet ops changes objects by the handles `arc read SHEET.dxf sheet` prints. This list is one file, `scratch/edit.json`, for `arc verify Plate.dxf scratch/edit.json` and `arc render Plate.dxf --change scratch/edit.json -o outputs/Plate.dxf`:

```json
{"view": "Model", "ops": [{"id": "1", "kind": "move", "handles": ["2A"], "params": {"dx": 5, "dy": 0}},
 {"id": "2", "kind": "delete", "handles": ["2B"]},
 {"id": "3", "kind": "set_props", "handles": ["2C"], "params": {"layer": "CENTER"}},
 {"id": "4", "kind": "create", "params": {"cmd": "line", "items": [{"t": "L", "layer": "OBJECT", "p": [0, 0, 40, 0]}]}},
 {"id": "5", "kind": "replace", "handles": ["2D"], "params": {"cmd": "trim", "edges": ["2E"], "x": 9, "y": 0}},
 {"id": "6", "kind": "replace", "handles": ["2F"], "params": {"cmd": "set_note", "text": "2x Ø13"}},
 {"id": "7", "kind": "replace", "handles": ["30"], "params": {"cmd": "set_dim", "line": [60, 95]}},
 {"id": "8", "kind": "replace", "handles": ["31", "32"], "params": {"cmd": "chamfer", "ax": 5, "ay": 40, "bx": 60, "by": 5, "d1": 10, "d2": 10, "new_handles": ["c"]}}]}
```

Kinds: `move`, `copy`, `delete`, `rotate` (`angle`, `cx`, `cy`), `scale` (`factor`, `cx`, `cy`), `mirror` (`x0`, `y0`, `x1`, `y1`), `set_props` (`layer`, `color`, `linetype`, `lineweight`), `create`, `replace`, `group` (`action`: `make` or `split`), `layer`, `att` (`tag`, `value`), `xref`. Items: `L` line and `P` polyline (`z: true` closes it) with `p`; `R` two corners; `C` with `p`, `r`; `A` with `a`: start and end in degrees; `T` with `s`, `ht`; `D` size with `p` (the two measured points), `at` (on its line), `dm`: `linear` (level or upright by where `at` is; `ro` only when slanted), `aligned`, `radius`, `diameter` or `angular`. `replace` also has `extend` (`bounds`), `offset` (`distance`), `fillet` (as `chamfer`, with `radius`) and `geometry` (`items`, one per handle).

- `set_note`: `text` writes any text or frame; `by` moves a text and what points from it.
- A leader takes the same op: `text` for its words, `index` and `to` for one of its points, 0 is the tip.
- `set_dim`: `from`, `to` are the measured points, `line` a point the dimension line goes through, `words` the place of the text, each `[x, y]`; `text` with `<>` for the measured value. It keeps style and fit, so never delete a size to draw it again.
- `chamfer`, `fillet`: `ax`, `ay` and `bx`, `by` are on the part of each line that stays.
- `move`, `copy`, `rotate`, `scale` and `mirror` take sizes and leaders along when their handles are in the list.
- `trim`: `x`, `y` is on the piece to lose. An edit that makes new pieces wants `new_handles`, one name each; the refusal says how many.

## Habits a draughtsperson keeps

| Habit | In the file |
| --- | --- |
| Model at full size, 1:1 | never scale a shape to fit paper; the scale is in the layout's viewport or in the plot |
| Colour, line type and width come from the layer | put a new object on the layer its neighbours use; no colour of its own; `Defpoints` does not print |
| A size is a live dimension in their style | `<>` in its text is the measured value; add to what is there, `set s { text = swap(s.text, "<>", "<> H7") }`; a typed number hides the truth |
| Text has a height on paper | 3.5 mm at 1:2 is 7 mm in the model; copy height and style of the text beside it |
| Each part in each view is one named group, such as `gearbox_base_1` | click one line to take the whole part; Ctrl+Shift+A turns groups off to edit one line |
| Repeated things and the title block are blocks | change the `attribute` or the block; never explode |
| In a sheet Arc drew, the title block is the block `ARC_TITLE` with a field per entry (`NAME`, `NUMBER`, `SCALE`, `MATERIAL`, `DRAWN_DATE`), and lists are tables | double-click a field or a cell; `arc verify FILE` later names each text, size, field and cell changed by hand and the line of the source to change |
| Ends meet exactly (object snap) | take points from `arc read`, never from a picture |

---
## Commands they name, in Arc words

| They say | Do |
| --- | --- |
| MOVE, COPY, ROTATE, SCALE, ARRAY, ERASE | `move`, `copy` with `by` and `count`, `delete`; turn and scale need `about` |
| MIRROR, OFFSET | `copy c { mirror = "2A" }`, or `[[0 mm, 0 mm], [0 mm, 9 mm]]`; `copy c { offset = 5 mm, toward = [0 mm, 9 mm] }`; `move` keeps no original |
| STRETCH "make it 20 longer" | `for e in entity`, `touching` the box, `stretch e { by = [20 mm, 0 mm] }`: sizes and hatches in it follow |
| TRIM, BREAK | `cut c { at = "2A", lose = [9 mm, 0 mm] }`; `at` also takes places; `gap = 4 mm` opens it there |
| EXTEND | `extend c { to = "2A" }` |
| FILLET, CHAMFER | `corner c { with = "2A", round = 5 mm }` or `chamfer = [3 mm, 15 deg]`; a polyline: `at`, or all its corners |
| XLINE, RAY | `add xline { at = [0 mm, 20 mm], angle = 90 deg }`, `along`, `between`; first see if a place does |
| OSNAP | `{ cross = ["2A", "2B"] }`, `{ end = "2A", near = [0 mm, 9 mm] }`, `middle`, `centre` |
| Fence, crossing, window | `across` a path, then `c.hit` is the place; `touching` or `inside` a box |
| ALIGN balloons | `for b in balloon`, `align b`: straight rows, even steps, no leader across another, each arrow stays on its part; `into = [[0 mm, 0 mm], [200 mm, 90 mm]]` is the box they stand round |
| RENUMBER | `renumber b`: round each view, or `{ order = "list", from = 10 }`; the parts list and notes such as "part 4" change with it. A part added later: choose its balloon with `where`, then `order = "end"`, so numbers in use stay |
| Balloons against the list | `arc verify FILE` names a row no number points at, a number without a row, and one number on two rows |
| LAYER, MATCHPROP, PROPERTIES | `set` on the layer, or `set c { layer = "CL" }` on the object |
| DIMSTYLE | `ezdxf` |
| BLOCK, ATTEDIT, INSERT | `block`, `attribute`, `insert`, `add insert` |
| LTSCALE, "dashes look solid" | `ezdxf`: `doc.header["$LTSCALE"]`, about 0.25 to 0.5 at 1:1 with metric line types |
| LAYOUT, VPORTS, PLOT, CTB | `ezdxf` changes them on a DXF; `arc render FILE.dxf --to pdf` (or `png`) plots the first filled layout as AutoCAD prints it, `--view NAME` another, black, widths from the layers |
| XREF | a file outside this one: ask for it if it is missing, never bind it unasked |
| PURGE, AUDIT | `ezdxf audit FILE`; purge only if asked |

What Arc cannot do, `ezdxf` does on a copy of a DXF in `outputs/`. It cannot open a DWG: ask for a DXF only then.

## Turn a drawing into a part

`arc read SHEET.dxf -o part.arcl` rebuilds one part from all the views of a DXF or DWG and draws it again to prove it. `whole:` means every line came back. `fits every line, and so does another part:` gives the simplest part and names what would decide. `partial` lists each line left out and where it is: finish the part by hand. It ends with the next calls: compare, add the missing view, write STEP.

---
## Diagram, drawn from nothing

A kinematic diagram shows the path of power, not the shape. Lay all shafts in one plane, number them I, II, III from the motor, number wheels 1, 2, 3 along the path, and write teeth, module, power and speed beside them. A cross means fixed to the shaft, an empty wheel turns freely on it, two short lines are a bearing. Signs: ISO 3952; hydraulics and air: ISO 1219, drawn at rest, tank at the bottom, cylinder on top. Make each sign a block once:

```python
import ezdxf

doc = ezdxf.new("R2010", setup=True, units=4)
for name, width in [("SHAFT", 70), ("SIGN", 35), ("TEXT", 25)]:
    doc.layers.add(name, lineweight=width)
wheel = doc.blocks.new("WHEEL")
wheel.add_lwpolyline([(-3, -10), (3, -10), (3, 10), (-3, 10)], close=True)
wheel.add_line((-2, -2), (2, 2))
wheel.add_line((-2, 2), (2, -2))
bearing = doc.blocks.new("BEARING")
for y in (-2.5, 2.5):
    bearing.add_line((-5, y), (5, y))

page = doc.modelspace()
for name, y, high, words in [("I", 100, 1, "1: z = 20, m = 2"), ("II", 60, 3, "2: z = 60")]:
    page.add_line((20, y), (150, y), {"layer": "SHAFT"})
    page.add_blockref("WHEEL", (85, y), {"layer": "SIGN", "yscale": high})
    for x in (50, 120):
        page.add_blockref("BEARING", (x, y), {"layer": "SIGN"})
    for text, at in [(name, (8, y - 2)), (words, (92, y + 6))]:
        page.add_text(text, height=5, dxfattribs={"layer": "TEXT"}).set_placement(at)
doc.saveas("outputs/diagram.dxf")
```
