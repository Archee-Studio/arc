# Arc in one page

Say what a thing is made of and how pieces touch; Arc places, checks and draws it. Files start with `arc 0.1.0` (or `arc 0.2.0`; additive 0.x).

```sh
arc verify plate.arcl
arc verify plate.arcl --to dxf,pdf,png     # check + write
arc read plate.arcl                        # tree & positions
arc read std/gear.arcl                     # cards (`std` lists all)
arc read std --card --llm                             # live cheat sheet
arc fix plate.arcl                         # auto-import, fix, fmt
arc render plate.arcl --to dxf,pdf,png     # --parts, --dossier pdf
arc diff old.arcl new.arcl [--json|--md]   # semantic diff
arc verify plate.arcl std/drawing.arql     # drawing rules
```
Other pages: `quick`, `errors`, `draw`, `sheet`, `calc`, `checks`, `autocad`, `build` (`arc --skill PAGE [KEY]`).

## First part

```arcl
arc 0.1.0

part plate(length = 160 mm, width = 90 mm, edge = 20 mm) {
  material = "S235"
  body = block { length = length, width = width, height = 10 mm, round = 12 mm, corners = ["back left", "back right"] }

  corners = hole { d = 11 mm, depth = body.height }
  join corners in body.top { left = edge, right = edge, front = edge, back = edge }

  cad = {
    sheet = "A4"
    general = "ISO 2768-mK"
    roughness = "Ra 6.3"
    notes = ["Break sharp edges"]
  }
}
```

## Files

- `.arcl` holds parts; `.arql` holds rules or drawing edits; `Arc.toml` + `Arc.lock` configure project packs/deliverables and `spec.arql` holds the requirements, one `need` block each.
- The main part matches the file name, else the last part; `--part` picks another.
- A machine is a folder: sums in `calc/`, bodies in `parts/`, the assembly beside them (`arc init drive design`). A number has one home: `use ./calc/plan`, then `plan.torque`.
- `arc read design/`: what each file is for, uses and holds.

```arcl no_run
// spec.arcl
arc 0.2.0
export seal m = 4 mm
// calc/plan.arcl
arc 0.2.0
use ../spec
export part plan { pitch_d = m * 20 }
// parts/wheel.arcl
arc 0.2.0
use ../spec
export part wheel { body = cylinder { d = m * 20, length = 40 mm } }
// main.arcl
arc 0.2.0
use ./calc/plan
use ./parts/wheel
export part drive { p = plan {}; w = wheel {} }
```

## Parts

A part holds solids and other parts, to any depth; lines in any order.

- `use ./frame`: your own file; library parts need no `use`
- `in d: length`: an input that must be given
- `in d = 20 mm`: an input with a default
- `r = d / 2`: a value others read as `thing.r`
- `let r = d / 2`: a helper value that stays inside
- `seat = cylinder { ... }`: a solid or part, with its inputs
- `join ...`: where it goes
- `check a > b, "why"`: must hold, or `arc verify` fails

- `//` comments; put reasons in `about` or `check`. `name` and `material` feed the title block and parts list; `about` feeds `arc search`.
- Solids in one part melt into one piece. Separate pieces are separate parts that may not share space.
- A part of only cuts (`hole`, `spotface`) removes material from its host, the part it is joined into.

## Values

- Numbers carry a unit: `20 mm`, `45 deg`, `3 kN`.
- A fit follows the size: `40 mm @ k6`, `85 mm @ H7/k6`. It does not travel: `stem.d` read elsewhere is the plain size; `x @ H7` adds one.
- Lists `[1 mm, 2 mm]`, records `{ a = 1 mm }`, text `"like this"`; `+ - * / ^`, `== != < <= > >=`, `and or not`.

## Solids

A solid's axis starts mid start face; its faces follow the colon. `cut name = ...` removes material.

- `cylinder { d, length }`: `start` `end` `side`
- `tube { d, bore, length }`: `start` `end` `side`
- `cone { d, d_end, length }`: `start` `end`
- `block { length, width, height }`, `round` for its long edges or `corners`: `start` `end` `front` `back` `top` `bottom`
- `extrude { outline, length }`: `start` `end` `side1` `side2` ...
- `revolve { outline }`: `start` `end`
- `sweep { path, d, bore, bend }`: `start` `end`
- `fillet { r, edges }`, `chamfer { size, edges }`, no join: `edges = ["base.top wall.front", "boss.end"]` (`arc search fillet`)

`cylinder`, `tube`, `block`, `extrude` take `start_chamfer`, `end_chamfer`, `start_round`, `end_round`; `[3 mm, 15 deg]` sets the angle. Cast: `draft = 2 deg`.

## Joins

`left` `right` `front` `back` `top` `bottom` are as the finished part stands in front of you, however a solid was made.

```arcl
arc 0.1.0

part bracket {
  wall = block { length = 160 mm, width = 10 mm, height = 150 mm }
  shelf = block { length = 160 mm, width = 100 mm, height = 10 mm, round = 12 mm, corners = ["front left", "front right"] }
  join shelf on wall { back = 0, bottom = 0, round = 4 mm }

  rib = extrude { length = 8 mm, view = "left", outline = [[0, 0], [60, 0], [0, 60]] mm }
  join rib on wall.front, shelf.top { centred = true, round = 4 mm }

  anchors = hole { d = 11 mm, depth = wall.width }
  join anchors in wall.front { left = 20 mm, right = 20 mm, top = [20 mm, 80 mm] }

  pins = hole { d = 9 mm, depth = shelf.height }
  join pins in shelf.top { back = 65 mm, pitch = 70 mm }
}
```

A `block` is `length` left to right, `width` front to back, `height` up. Other solids take `view`, the side you see from: the end faces you, the outline runs right and up, so `view = "top"` is a plan with `length` upward. From the left `x` runs toward the front, from the right toward the back. Without `view` a first solid is seen from the right, a solid on a face from that face.

- `left = 20 mm`: 20 mm in from the host's left; also `right`, `front` ...
- `left = 20 mm, right = 20 mm`: one at each end; `top = [20 mm, 80 mm]` one row at each
- `centred = true`: middle wherever nothing else is said
- `pitch = 70 mm`, `count = 4`: copies 70 mm apart about the middle, two without `count`; with `left = 20 mm` the row starts there; `pitch = [30 mm, 40 mm], count = [4, 2]` a grid
- `from = wall.front`: measure from that face or solid
- `lift = 5 mm`: off the face, as `screws.head` for a screw
- `round = 5 mm`: cast radius where it meets a flat face

- `on plate.top` stands on top, `in plate.top` sinks into the first material, `on wall.front, shelf.top` seats a bracket's rib in the corner of two faces, `on wall` needs a distance each way.
- Holes, round things, hexagon bolts and nuts measure to their centre, all else to the nearest side. Say each direction once.
- The sheet shows what you state; `centred` and `pitch` draw the middle line. The main solid has no join; `arc read` says where each landed.

## Outlines

An outline lists corners `[x, y]` (a third rounds it); `revolve` uses `[along, radius]`. `side1` runs from corner 1 to 2. A shape made of arcs lists discs and lines counter-clockwise; Arc finds tangent points.

```arcl
arc 0.1.0

part lever {
  body = extrude { length = 8 mm, outline = [
    { at = [0, 0] mm, r = 24 mm },
    { at = [115 mm, 14 mm], r = 38 mm },
    { at = [129 mm, 77 mm], r = 24 mm, fillet = 84 mm }
  ] }
}
```

- `[x, y]`, `[x, y, r]`: a corner, sharp or rounded
- `{ at, r }`: around this disc counter-clockwise; `hollow = true` when it bites into the shape, and clockwise on an open line
- `{ from, to }`: along this line, as far as its neighbours let it
- `fillet = 84 mm` on an item: inner curve of that radius to the next item; `0 mm` a sharp inner corner
- `round = 60 mm` on an item: the same, outer curve

- Without `fillet` or `round` two discs link by their common tangent line. `polar(39 mm, 240 deg)` is a place at an angle; `around(6, [...])` repeats items evenly about `[0, 0]`.
- Cut a window from the plate's origin with `join window on plate`; `in plate.end` mirrors it. `side3` is the straight edge leaving item 3; `name = "flank"` lets joins use `body.flank`.

## Axis joins, by face and angle

For turned parts and places round an axis.

- `join a, b, c`: end to end along one axis
- `join a on b`: same axis, flush
- `join a on b.end`, `join a in b.side`: `a` stands on that face, or sinks into it
- `join a.bottom on b.top`: these faces touch; `start` when none is named

A record moves it: `{ at, across, lift, around, angle, count, centre, flip, overlap, open, round }`.

- `at` runs along the host from its start, `across` sideways, `lift` off the face. `across` starts mid-face on a `cylinder`/`block`, at the start of `side1` on an outline, mid-end on a `sweep`.
- `around` turns about the host's axis (`0 deg` top, `90 deg` front on a side); `angle` spins the piece; `flip = true` reverses it.
- `count = 6` spaces copies evenly (`0` none); `centre = [at, across]` shifts the middle. Lists in `at`/`across` already copy (do not pair with `count` except `count = 1`). Copies carry joined children.
- `open = true` says a hole is meant to break out of the edge of its part, as a scallop or a relief does; without it `arc verify` fails a hole whose rim leaves the part. The two halves of a split bore need no word.
- `overlap = [a, b]` lets meshing teeth share space (`true` for both joined items); `arc verify` flags other hidden overlaps.
- A `check` reads landed geometry: `gap(point(a.body.end), point(b.body, 5 mm)) < 0.1 mm`, `angle(axis(a.body), axis(b.body)) == 90 deg`.
- Dotted paths reach any depth: `slow.body.side`. `arc verify` notes what floats, misses or cuts.

Two plates with screws between them:

```arcl
arc 0.1.0

part top_plate {
  material = "S235"
  body = block { length = 80 mm, width = 80 mm, height = 10 mm }
  holes = hole { d = 6.6 mm, depth = body.height }
  join holes in body.top { pitch = [60 mm, 60 mm] }
}

part bottom_plate {
  material = "S235"
  body = block { length = 80 mm, width = 80 mm, height = 20 mm }
  threads = tapped_through_hole { size = "M6", depth = body.height }
  join threads in body.top { pitch = [60 mm, 60 mm] }
}

part box {
  base = bottom_plate {}
  lid = top_plate {}
  join lid on base.body.top { centred = true }

  screws = socket_screw { size = "M6", length = 20 mm }
  join screws in lid.body.top { pitch = [60 mm, 60 mm], lift = screws.head }
}
```

## Mistakes often made

- thing or hole misplaced: `at`/`across` use hidden starts; use `left`, `top`, `centred` and `view`
- `count` with list `at`/`across`: rejected; lists already copy
- rounding one corner: `corners = ["front left"]` with `round` on `block`, or `[x, y, 12 mm]` in an outline
- missing sheet size: `arc search dimension`
- sheet check: trust `sheets:` in `arc verify FILE` and exact values from `arc read`; look once at the end

---
## Weight and 3D files

- A `material` from `std/material.arcl` or a `density` gives `mass`, `volume`, `area` and centre of mass in `arc read`; a bought part takes `mass = 1.2 kg`.
- `arc render FILE --to step` writes true faces for any CAD program, `stl` prints, `glb` is for the web; gears get true teeth, turned to mesh. `mesh = { section, count, twist, at, apex }` gives your own round solid a true section.

---
## Strength, flow, making, toolpaths

`arc verify` runs each requested engine and names broken limits; `--json` lists each engine. Shaft twist limits apply both ways.

- `cae`: bending and stress in a frame of beams
- `cfd`: flow, pressure and heat in pipes
- `dfm`: size, stock, walls, holes, bends, draft for one shop
- `cam`: drill, chamfer and tap inside the stock

- `force_N` and kin take any unit of force; temperatures are plain °C.
- `dfm.shop` sets the machine for a part tree (deeper wins; all fields optional): `dfm = { shop = { process = "printing", size = [220 mm, 220 mm, 250 mm], materials = ["PLA"] } }`. Each separate body must fit `size`.

---
## Rules

```arql
arc 0.1.0

rule wall_is_thick_enough {
  for t in tube
  where not t.cut
  check (t.d - t.bore) / 2 >= 1 mm
  say "this wall is thinner than 1 mm"
}
```

`for` takes a solid, part name, `part`, `solid`, or sheet `circle`, `slope`, `size`, `input`. Graph facts on nodes: `role`, `has_role`, `touches`, `joined_to`. Two `for` lines test pairs. Built-in rules: `std/shop.arql`, `std/bought.arql`, `std/dfm_{cnc,sheet,mold,cast,weld,am,asm}.arql`.

---
## Sources

A traceable number gets a `source`; it has no shape, and `arc verify hook.arcl std/trace.arql` checks each is complete:

```arcl
arc 0.1.0

part hook {
  load_source = source { title = "Crane handbook", place = "page 41" }
  in load = 20 kN
  stem = cylinder { d = 30 mm, length = 80 mm }
}
```

## Facts and assumptions

End a value with its origin and the reason in quotes:

```arcl
arc 0.1.0

part hook {
  in load = 20 kN given "customer brief, page 2"
  in wear = 1 mm measured "caliper on the old hook"
  in margin = 2 assumed "no shock in normal lifting"
  stress = 120 MPa

  d = ceil((4 * margin * load / (pi * stress)) ^ 0.5 + 2 * wear, 1 mm)
  stem = cylinder { d = d, length = 80 mm }

  check load * margin / (pi / 4 * (stem.d - 2 * wear) ^ 2) <= stress, "the worn stem is too thin"
}
```

- `given` and `measured` are facts, `assumed` an assumption; a value with none is your silent choice. They work on inputs, named values and values passed to a part, `hook { load = 5 kN assumed "..." }`; the passed one counts, not the default's.
- `arc verify` lists assumptions, heaviest first, with the passing checks resting on them; never a failure. `arc read FILE hook.d` shows those behind one value. Settle the heaviest first: measure or ask.

None at release (`p.assumed` counts the thing and all in it):

```arql
arc 0.1.0

rule nothing_assumed {
  for p in part
  check p.assumed == 0
  say "replace this assumption with a fact"
}
```

## Work in this order

A whole machine starts with what it must do and what is still open. Write that down first.

1. `arc read std --card --llm` / `arc search --idiom` first; cards: `arc read std/FILE PART` or `--kit`.
2. Write parts (header params, `export seal`), joins, `Arc.toml`, `spec.arql`.
3. `arc fix FILE` and `arc verify FILE --fast --only fail`; `arc fmt --fix` canonicalizes.
4. `arc read FILE a.d b.width` (`--why` formulas, `--steps` order, `--cost` price); `arc diff OLD NEW [--json|--md]` compares designs; `arc verify FILE --drawing SHEET.dxf` catches stale sheets.
5. `arc verify FILE --to dxf,pdf,png -o outputs/` checks and exports (`--parts --dossier pdf` or `--package` via `arc render`).

Exit 0 ok, 1 failed, 2 error. `--json` returns `problems`. Long output names the full file.

---
## Many files at once

```sh
arc verify design/      # every design and rule in it
arc verify design/box.arcl --only fail          # failed checks, clashes, faults, sheet lines owed
arc read design/box.arcl box.lid box.wall --fields path,value,unit
arc read design/box.arcl --name mass,life       # these names at any depth
arc render design/ --to dxf --out outputs
```

`verify --only fail,notes,unchecked,assumptions` filters output. `arc read FILE PATH... --json` emits `{path,name,value,unit,text}`; `--deep`, `--why`, `--name`, `--fields` slice it.

## Checking a release

`arc verify FILE --strict` fails on unchecked items or missing checks; `--deny-deprecated` rejects deprecated fields. `arc language --json`, `--against release.json`, and `--guide` check contracts ([upgrade notes](upgrade.md)).

`arc migrate PATH --dry-run` previews replacements; without `--dry-run` it writes them after comparing results. `--edition 0.2.0` moves headers. Keep a versioned copy before migrating.
