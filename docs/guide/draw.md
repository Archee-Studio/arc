# How a good sheet comes about

Choose once, in this order, then write it. Arc does line types, scale, hatch, arrows, counts and layout; `arc --skill sheet` has every hint, including `Steer` (`view`, `side`, `layer`) on `cad.marks`, `cad.dims` and `cad.layer` to steer annotations without raw coordinates. Then the last look.

`arc render FILE --part frame.post --to dxf,pdf -o outputs/post.dxf` writes one installed part's DXF and its PDF from one solve: take the instance path from `arc read FILE`, and the title and table from that instance. A set, such as "the detail drawings" in one file: `arc render FILE --part drive.shaft,drive.wheel.rim --to dxf,pdf -o details.dxf` gives a layout and a PDF page per part, numbered `1/2`, `2/2`; never merge DXF files by script. The report: `arc --skill calc dossier`. Check the exported pages against the brief; refresh affected files after edits.

## 1. Who reads it, and what must they decide

Shop: stock, tool, order. Inspector: pass or not. Fitter: what goes next, press or slide, how far to set it. Buyer: what to order. Put on what changes such a decision, once.

| Sheet | Reader must | Put on | Leave off |
| --- | --- | --- | --- |
| detail, one made part | make and inspect it without a question | every size, fits with limits, surface, material, heat treatment, notes | how it is used |
| assembly | assemble and install it | overall size, centre distances, fits such as `H7/k6`, mounting holes, shaft ends, travel; balloons, parts list, power and speed, oil, test | single part sizes |
| welded part | cut, weld, then machine | pieces as a list, weld marks, faces finished after welding | |
| diagram (schematic) | see how it works | signs, numbers, power path: `arc --skill autocad` | shape, scale |

A bought part gets only its full name: `Bolt ISO 4014 M12 x 45 8.8`.

## 2. Views

Main view shows the most shape: turned parts axis level as in the lathe, a housing as in use. Then the fewest others.

| Part | `views` |
| --- | --- |
| shaft, pin, screw | none: one view; `sections` at each key slot or flat; `details` for a groove under 3 mm on paper |
| hub, flange, cover, pulley, gear | `["section", "left"]`; the second only to place holes or a key slot |
| flat plate | none: its face and `t` |
| bracket, block | `["front", "top"]`, `"left"` if a shape is still open |
| housing | `["section", "top", "left"]`, `section_path` through bores not in line |
| machine, gearbox | `["section_front", "section_top", "left"]` or `["front", "section_top", "left"]` (3 views max; never combine `front` and `section_front`); leave `scale` out |

Cut only when a shape inside matters: whole for a part hollow throughout, `half` when symmetric and the outside matters, `open` for one hole in a solid part; with a good cut, `hidden = false`. A hole or boss on a slope needs `aux`. Shafts, screws, keys, pins, balls, ribs and spokes stay uncut along their length (a part of yours: `whole = true`). Cut each kind of joint once; repeats get centre lines.

## 3. Sizes, by what they are for

1. Datum: the face or bore that sits on the next part. Join holes from it, so the sheet measures from it.
2. Working sizes first and direct: seats, centre distance, the length that holds a ring; never a sum of others.
3. Then maker sizes: step lengths from the end the tool comes from.
4. A tool must reach every size: a key slot from the far side of bore or shaft, never from a centre or a cut-away edge.
5. Leave out the least important length of a chain, or bracket it.

## 4. Fit and surface, by what the face does

A start; a maker's catalogue or the person's standard wins.

| Face | Fit | Ra | Also |
| --- | --- | --- | --- |
| bearing shaft seat, shaft turns | k6, heavy m6 | 0.8 | run-out 0.01 to 0.02 mm to both seats |
| bearing housing seat, ring still | H7 | 1.6 | in line with the other bore |
| keyed gear or hub | H7/k6; often removed H7/h6; shocks H7/p6 | 1.6 | |
| shoulder holding a ring or hub | | 1.6 | run-out 0.02 mm |
| under a shaft seal | h11 | 0.2 to 0.8 | ground, no spiral marks, chamfer |
| cover in a bore | H7/h8 | 3.2 | |
| shaft turning or sliding in a bush | H8/f7 | 0.8 | |
| dowel pin | H7/m6 | 0.8 | |
| key slot | N9 shaft, JS9 hub | 3.2 | |
| gasket joint | | 3.2 | flatness |

All else, bolt holes too: general tolerance, Ra 6.3 to 12.5. Finer costs more: mark only touching faces.

## 5. Part-family detail checklist

| Family | Must show on its detail sheet |
| --- | --- |
| Shaft | bearing/seal journal ISO fits (`k6`/`m6`, `h11`), shoulder & journal run-out GD&T to the datum axis, `Ra` (`0.8` journals, `0.2–0.8` seals, `1.6` shoulders), local keyway/cross-section break-outs, chamfers & stress-relief undercuts |
| Toothed wheel / disc | bore fit & keyway (`H7/k6`, `JS9`), rim & face run-out GD&T to bore datum, tooth/feature data table, heat treatment & accuracy grade, half- or full-section with proper hatching (webs/spokes uncut) |
| Cast housing | mating flatness & coaxiality GD&T on split/mounting faces & bore pairs, wall thickness, draft angles, cast fillets/radii |

Common `std` micro-parts on detail/assembly sheets: `spotface` (`std/hole`), `flat_gasket` & `sealing_ring` (`std/gasket`), 6×-vent `vent` (`M10`..`M24`) & dual-knurl `dipstick` (`std/accessory`), and `spring_washer` (DIN 127).

Give every instantiated part a unique BOM `name` (never hardcode one generic `name` inside a reused `part` template), and keep minimum annotation text `>= 2.5 mm` on paper.

## 6. Notes

What no sign says and a person can check: hardness and where, edges, casting radii, paint, test; material with grade.

---
## Example

```arcl
arc 0.1.0

use std/hole
use std/key

part hub(length = 50 mm, face = 12 mm, shaft = 40 mm) {
  name = "Drive hub"
  material = "C45"

  boss = cylinder { d = 70 mm, length = length, start_chamfer = 1 mm }
  rim = cylinder { d = 125 mm, length = face }
  join rim on boss.end { lift = -face }

  bore = hole { d = shaft @ H7, depth = length }
  join bore in boss.end
  slot = hub_keyway { d = shaft, length = length }
  join slot on boss
  bolts = hole { d = 9 mm, depth = face }
  join bolts in rim.end { across = 50 mm, count = 6 }

  cad = {
    views = ["section", "left"]
    limits = true
    general = "ISO 2768-m"
    roughness = "Ra 6.3"
    marks = [
      { datum = "A", face = "bore.bore.side" },
      { ra = 1.6, machined = true, face = "bore.bore.side" },
      { tolerance = "run-out", value = 0.03 mm, to = "A", face = "rim.end" },
      { ra = 1.6, machined = true, face = "rim.end" }
    ]
    notes = ["Break sharp edges"]
  }
}
```

## Last look

- Never leave an assembly elevation as an opaque closed exterior box — cut open seats, seals, fasteners, and internal media (`cad.open` + `cad.medium`).
- Detail sheets of machined or cast parts must show real manufacturable form (web, hub, holes, fillets, and chamfers on large blanks), datum `A`, GD&T, fitted `Ra`, and split-side monotonic diameter ladders.
- Look at every key sheet once, the assembly and the main detail sheet. Five looks at one cover and none at the main part is no check.

Clear the `sheets:` block of `arc verify FILE` (`std/drawing.arql` adds the drawing rules for a part, `arc verify SHEET.dxf` for an assembly) until clean: its notes are the truth for what is missing or crossing, so no script reads the DXF back: `arc read SHEET.dxf texts`, `dims`, `balloons`, `layers` or `extents` answers what a script would (`arc --skill draw readback`). Then look once, at the end: `arc verify FILE --to png` checks and draws from one solve (`arc render SHEET.dxf --to png`: as printed, with title block, parts list, numbers), look at the picture once, on A1 and A0 also the areas it names, as a checker who did not draw it:

- **Detail:** each hole: size, depth, count, place both ways. Each step: diameter, length. Each touching face: fit, Ra, datum. Could a workshop order the metal now?
- **Assembly:** each shaft two supports, a stop each way, a seal where it comes out? Every item one balloon and one row? Fits match the part sheets?
- **Both:** nothing overlaps, no half empty sheet, title block filled.

Fix all in one edit, verify again, stop; look again only when the sheet changed shape. Hand out `arc render design/main.arcl --to dxf,pdf,png --dossier pdf -o outputs/`: one solve writes the assembly, detail sheets and dossier, and the answer names each file.

---
## Readback: what a sheet holds, one call each

Places are drawing units as stored in the file; every row has its layer, layout and handle. Add `--json` for rows, `--fields text,at,layer` for tab lines, `--like 'oil,k6'` to keep rows holding a word, `KIND@X,Y,R` for those within R of a place.

| Question | Call |
| --- | --- |
| every text and where it stands | `arc read SHEET.dxf texts`, `texts --like 'oil level'` |
| what lies near a spot | `arc read SHEET.dxf texts@400,3000,50 dims@400,3000,50` |
| each size: value, what it says, does it fit | `arc read SHEET.dxf dims`: the first line names those crowded or saying another value |
| part numbers: which, where, pointing at what | `arc read SHEET.dxf balloons`: the first line names numbers missing or twice |
| layers and what is on each | `arc read SHEET.dxf layers` |
| units, limits, layouts, paper, counts | `arc read SHEET.dxf extents` |
| views, sizes and notes inside a view | `arc read SHEET.dxf views`, `view1`, `view1@40,20,5` |
| the whole sheet with a handle on everything: views, groups by name, sizes and the edges they end on, leaders, parts list rows | `arc read SHEET.dxf sheet`, then `sheet.part=NAME`, `sheet.layer=NAME`, `sheet@X,Y,R`, `sheet.handles=2A,2B`; `--layout Model` for another layout |
| one sheet of a set by itself | `arc read SET.dxf views --layout NAME`; `arc verify SET.dxf` checks every sheet, `arc render SET.dxf --to pdf` prints every sheet |
| how a region looks | `arc render SHEET.dxf --view view1@40,20,30 --to png` |
| page count or text of the PDF | the PDF is plotted from the DXF: read the DXF |
