# First drawing

One file is one machine or one part of it. This one is complete: save it as `flange.arcl`, and it builds with its drawing.

```arcl
use std.mcad.shape.{cylinder}
use std.paper.{Paper, View, Mark}

pub part Flange(bolts: Count = 8) {
    name = "Raised face flange"
    material = "P245GH"
    disc = cylinder(d: 220 mm, length: 22 mm)
    face = cylinder(d: 158 mm, length: 2 mm)
    bore = cut(cylinder(d: 107 mm, length: 24 mm))
    holes = cut(cylinder(d: 18 mm, length: 22 mm))
    join disc, face
    join bore in disc.start {
        centred = true
    }
    join holes in disc.start {
        r = 90 mm
        count = bolts
    }
    require 2 * 90 mm + 18 mm < disc.d, "the bolt holes break out of the disc"
    paper = Paper { size: "A2", standard: "ISO", views: [View { from: "front", cut: ["axis"] }, View { from: "left" }], marks: [Mark { of: "face", face: "end", ra: 3.2 }] }
}
```

```sh
arc check flange.arcl
arc build flange.arcl --release --emit pdf,step -o out
arc test flange.arcl
```

`check` reads the types and units. `build` works the numbers out, so a broken `require` shows there. Open `out/flange.pdf` and look at it before you go on: a passed check is not a signature.

How it reads:

- Every length has a unit. `22` alone is an error, `22 mm` is not.
- A shape adds material. `cut(shape)` takes it away.
- The first thing named stays where it is. Every other thing needs a `join` that leads back to it.
- `name` and `material` fill the title block.
- `ARC-L004` warnings on `name`, `material`, `paper` and shapes nobody refers to are harmless.

## Shapes

`use std.mcad.shape.{...}` with the names you need. Inputs are given by name. Those in **bold** are required.

| Shape | Inputs | Faces |
| --- | --- | --- |
| `cylinder` | **`d`**, **`length`**, `start_chamfer`, `end_chamfer`, `start_round`, `end_round`, `start_fillet`, `end_fillet` | `start` `end` `side` |
| `tube` | **`d`** outside, **`bore`** inside, **`length`**, `start_chamfer`, `end_chamfer`, `start_mouth`, `end_mouth` (chamfers of the bore), `start_round`, `end_round` | `start` `end` `side` |
| `cone` | **`d`** at the start, **`d_end`**, **`length`** | `start` `end` |
| `block` | **`length`** along the axis, **`width`** front to back, **`height`** bottom to top, `round`, `chamfer` (the four edges along the axis), `corners`, `start_chamfer`, `end_chamfer`, `start_round`, `end_round`, `draft`, `pull` | `start` `end` `front` `back` `top` `bottom` |
| `extrude` | **`outline`**, **`length`**, `start_chamfer`, `end_chamfer`, `start_round`, `end_round`, `draft`, `pull`, `along` | `start` `end` `side1` `side2` ... |
| `revolve` | **`outline`**, `sweep` (an angle, 360 deg if left out), `along` | `start` `end` |
| `sweep` | **`path`**, **`d`**, `bore`, `bend` (radius at the corners) | `start` `end` |
| `fillet` | **`r`**, **`edges`** | |
| `chamfer` | **`size`**, **`edges`** | |

- The axis of every shape runs from `start` to `end`.
- `extrude` takes corners as `[across, up]`, `revolve` as `[along, out]` where `out` is the distance from the axis. A third number rounds that corner: `[5 mm, 5 mm, 3 mm]`.
- `sweep` takes a path of `[x, y, z]` corners.
- `edges` names an edge by the two faces that meet there, `"base.end boss.side"`, or all edges of one face, `"boss.end"`. A `fillet` or `chamfer` needs no `join`.
- `along: "x"`, `"y"` or `"z"` turns the axis.

```arcl
use std.mcad.shape.{block, cylinder, tube, cone, extrude, revolve, sweep, fillet, chamfer}

pub part Bar() {
    body = cylinder(d: 30 mm, length: 60 mm, end_chamfer: 1 mm)
}

pub part Bush() {
    body = tube(d: 40 mm, bore: 30 mm, length: 25 mm, start_mouth: 1 mm)
}

pub part Taper() {
    body = cone(d: 40 mm, d_end: 20 mm, length: 30 mm)
}

pub part Bracket() {
    body = extrude(outline: [[0 mm, 0 mm], [40 mm, 0 mm], [40 mm, 5 mm], [5 mm, 5 mm, 3 mm], [5 mm, 40 mm], [0 mm, 40 mm]], length: 100 mm)
}

pub part Pulley() {
    body = revolve(outline: [[0 mm, 10 mm], [0 mm, 50 mm], [6 mm, 50 mm], [10 mm, 40 mm], [14 mm, 50 mm], [20 mm, 50 mm], [20 mm, 10 mm]])
}

pub part Pipe() {
    body = sweep(path: [[0 mm, 0 mm, 0 mm], [100 mm, 0 mm, 0 mm], [100 mm, 0 mm, 80 mm]], d: 20 mm, bore: 16 mm, bend: 30 mm)
}

pub part Post() {
    base = block(length: 10 mm, width: 80 mm, height: 80 mm)
    boss = cylinder(d: 30 mm, length: 40 mm)
    join boss on base.end
    root = fillet(r: 4 mm, edges: ["base.end boss.side"])
    rim = chamfer(size: 1 mm, edges: ["boss.end"])
}
```

Holes are in `std.mcad.fasteners.hole`: `hole(d:, depth:)`, and `tapped_hole(size:, thread:)` with a size from `BoltSize` in `std.mcad.fasteners.bolt`. They cut by themselves, so leave `cut` out.

## Joins

| Write | It means |
| --- | --- |
| `join a, b, c` | one after the other along the axis |
| `join a on b.end` | `a` stands on that face |
| `join a in b.start` | `a` goes into that face; use it for cuts and for a shaft in a bore |

Say where on the face in braces, one option per line:

| Option | Meaning |
| --- | --- |
| `centred = true` | in the middle of the face |
| `front` `back` `left` `right` `top` `bottom` | distance from that side of the host to the centre of a round thing. A side that points the same way as the face is refused, and the message lists the ones that work |
| `at`, `across` | on `start` and `end`: distance from the middle. On a side face: `at` counts from the start, `across` from the middle |
| `lift` | off the face |
| `r`, `count`, `around` | a ring: its radius, how many, the angle of the first |
| `grid = [3, 2]`, `step = [30 mm, 20 mm]` | rows and columns, spread evenly around the place `at` names |
| `mirror = "xz"` | a second copy on the other side of that plane |

## Paper

`paper = Paper { ... }` in the part you build. Leave out what you don't care about and Arc chooses it.

| Name | Takes |
| --- | --- |
| `Paper` | `size` (`"A3"`), `standard` (`"ISO"`, `"TCVN"`, `"ASME"`), `language`, `scale`, `title`, `views`, `marks`, `tables`, `notes` |
| `View` | `from` (`front` `top` `left` `right` `bottom` `iso`, or a face such as `"cover.top"`), `cut`, `of`, `scale`, `at`, `r`, `outline`, `whole`, `paper` |
| `Mark` | `of`, `face`, then one of: `datum`; `tolerance` with `value` and `to`; `ra` or `rz`; `sizes` |
| `Table` | `place`, `title`, `widths`, `row`, `rows` |

- `cut: ["axis"]` cuts through the axis, `cut: ["half"]` takes a quarter out. Both work from the front; `"axis"` also from the top.
- `of: "shaft.pinion"` draws one part. With `paper: "A3"` it gets a page of its own.
- `tolerance` is one of `straightness` `flatness` `roundness` `cylindricity` `line profile` `surface profile` `parallelism` `perpendicularity` `angularity` `position` `concentricity` `symmetry` `run-out` `total run-out`.
- A fit belongs to the size, and the drawing prints it with its limits: `d: 80 mm @ H7`.
- A `Mark` with only `ra` holds for every other surface.

```arcl
use std.mcad.shape.{block, cylinder}
use std.mcad.fasteners.hole.{hole}
use std.paper.{Paper, View, Mark}

pub part BearingBlock() {
    name = "Bearing block"
    material = "EN-GJL-250"
    body = block(length: 60 mm, width: 160 mm, height: 100 mm)
    seat = cut(cylinder(d: 80 mm @ H7, length: 60 mm))
    join seat in body.start {
        centred = true
    }
    bolts = hole(d: 11 mm, depth: 60 mm)
    join bolts in body.start {
        grid = [2, 2]
        step = [130 mm, 70 mm]
    }
    paper = Paper { size: "A3", standard: "TCVN", views: [View { from: "front", cut: ["axis"] }, View { from: "left" }, View { from: "iso" }], marks: [Mark { face: "body.bottom", datum: "A" }, Mark { of: "seat", face: "side", tolerance: "parallelism", value: 0.02 mm, to: "A" }, Mark { of: "seat", face: "side", ra: 1.6 }, Mark { ra: 12.5 }], notes: ["Break sharp edges 0.5 mm."] }
}
```

## Next

- [The language](language.md), [the commands](cli.md), [the file formats](formats.md)
- `arc run flange.arcl` opens the part in a 3D viewer on this computer.
