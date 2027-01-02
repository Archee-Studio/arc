# The language

Source files end in `.arcl`. A complete part with its drawing: [examples/flange.arcl](../examples/flange.arcl).

## Words

| Group | Words |
| --- | --- |
| Names | `use` `pub` |
| Declarations | `part` `fn` `type` `enum` `trait` `layer` `port` |
| Bindings | `let` `join` |
| Rules and surroundings | `require` `needs` `provide` `test` |
| Control | `if` `else` `match` `for` `in` `self` |
| Origin and literals | `per` `true` `false` |

`on` in a join, and `package` and `workspace` at the top of a manifest mean something only there. They are free as names elsewhere.

Operators: `&&` `||` `!` `==` `!=` `<` `<=` `>` `>=` `+` `-` `*` `/` `^` `..` `..=` `->` `=>` `|>` `@` (fit) `+-` (tolerance).

## An example of each

```arcl
pub type Wall = Length require self >= 2 mm

pub enum Seal {
    Labyrinth
    Lip
}

/// Hoop stress in a thin pipe.
pub fn hoop(p: Pressure, r: Length, wall: Length) -> Stress
    require wall > 0 mm, "a pipe needs a wall"
    require result >= 0 MPa
{
    p * r / wall
}

pub part Pipe(p: Pressure = 10 MPa per "line rating", r: Length = 50 mm, seal: Seal = .Lip) {
    wall: Length in 2 mm..=40 mm
    require hoop(p: p, r: r, wall: wall) == 160 MPa
    leak = match seal {
        .Labyrinth => 0.2 kg/s
        .Lip => 0 kg/s
    }
    require leak < 1 kg/s, "too much leaks"
}

test "the wall is thick enough" {
    let pipe = Pipe()
    require pipe.wall > 3 mm
}

test "stress falls as the wall grows" (wall: Length in 2 mm..20 mm) {
    10 MPa * 50 mm / wall <= 251 MPa
}
```

- **Values.** Nothing changes after it is set. The last expression of a `fn` is its result.
- **Unknowns.** `wall` above has a type and a range but no value. The equation that names it settles it. Exactly one value in the range must fit, or the build stops and says why.
- **Rules.** `require` in a header is what the caller must give. When it names `result` it is a promise about the output. In a body it is a rule of the part. After a `type` it limits every value of that type.
- **Tests.** A `test` with inputs runs on generated values, and `arc test` also tries to prove it for the whole range.
- **Lists.** One item per line needs no comma.
- **Comments.** `//` is ignored. `///` describes the declaration below it, and `arc show --docs` prints it.

## Numbers and units

| Write | For |
| --- | --- |
| `40 mm`, `28 MPa`, `2450 Nm`, `90 K`, `3351 rad/s`, `42 kg/s` | a quantity |
| `38..46 kg/s`, `2 mm..=12 mm` | a range, without and with its upper end |
| `40 mm +- 0.05 mm`, `40 mm (+0.025 / -0.000 mm)` | a tolerance |
| `40 mm @ H7`, `40 mm @ H7/k6` | an ISO 286 fit |

- Torque is energy per radian. Tip speed is `0.5 * d * omega / (1 rad)`, shaft shear is `16 * t * (1 rad) / (pi * d^3)`.
- Temperatures in `degC` can be subtracted, not added. The difference is in `K`.
- A bare `0` fits any unit except `degC` and `degF`.
- A toleranced or single-fit size exposes `.min`, `.max`, and `.nominal` with the same unit (for example, `(25 mm @ H7).max == 25.021 mm`). In `<`, `<=`, `>`, `>=`, and `in`, both toleranced sizes and single ISO 286 fits check their full limit band. A paired fit such as `40 mm @ H7/k6` has no single limit band.

## Where a number comes from

| Write | For |
| --- | --- |
| `per "customer, rev 4"` | an input from outside |
| `per "rig 12" (n: 5)` | a measurement |
| `per "ISO 286-2:2010#Table-1"` | a clause of a standard. Without its year, `--strict-release` refuses it |

`per` can follow a value, a rule or a declaration.

A number without `per` has no source. `arc check` counts those a `require` uses, and `arc show FILE` lists them with their lines. Do not write `per` for a number you chose yourself.

## Surroundings

A trait says what the surroundings must offer. A layer offers it. A part or `fn` lists what it `needs`, and the caller either provides it or lists the same need.

```arcl
use std.env.fluid.{FluidEnv, Water20C, MineralOilIsoVg46}

pub fn head(p: Pressure) -> Length needs { FluidEnv } {
    p / (FluidEnv.density * 9.80665 m/s^2)
}

test "head in water" {
    let h = provide { Water20C } { head(p: 100 kPa) }
    require h > 10 m && h < 10.5 m
}

test "head in oil" {
    let h = provide { MineralOilIsoVg46 } { head(p: 100 kPa) }
    require h > 11 m
}
```

The nearest `provide` wins. A missing one is an error at the caller that names the layers that fit.

## Shapes

- The first thing named stays where it is. Every other thing needs a `join` that leads back to it.
- A shape adds material. `cut(shape)` takes it away.
- `name` and `material` fill the title block.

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
| `join a in room.bottom` | `room` is a cut: `a` stands in it, and `room` leaves `a` whole. Metal joined to anything else is taken by every cut that reaches it. The order of the lines never matters |
| `join ribs on plate.top { left = [20 mm, 80 mm] }` | `ribs` is a list, such as `let ribs = for h in heights { Rib(high: h) }`: each part takes its own value of the list, or all take the one value. `ribs[0].web.top` names one of them |
| `top = if knob { Cap() }` | with no `else`, `top` is absent while `knob` is false: its joins, its row in the parts list and its marks go with it. A join on `top`, or a rule that reads its size, stops with a message that names `knob` and the fix. The same holds for `cut(if ...)` and for one item of a list |

Say where in braces, one option per line. A side that points the same way as the face is refused, and the message lists the ones that work.

| Option | Takes | Meaning | Example |
| --- | --- | --- | --- |
| `centred` | true or false | in the middle of the face, in every direction no side is given for | `join rib on plate.top { centred = true }` |
| `left` | a length, or a list of them for one copy each | from the left side of the host to the left side of the thing, or to the middle of a round one | `join pin on plate.top { left = [20 mm, 60 mm], front = 20 mm }` |
| `right` | a length, or a list of them for one copy each | the same from the right side | `join pin on plate.top { right = 20 mm, front = 20 mm }` |
| `front` | a length, or a list of them for one copy each | the same from the front | `join pin on plate.top { front = 20 mm, centred = true }` |
| `back` | a length, or a list of them for one copy each | the same from the back | `join pin on plate.top { back = 20 mm, centred = true }` |
| `top` | a length, or a list of them for one copy each | the same from the top; `front` and `back` faces take it | `join pin on plate.front { top = 10 mm, left = 20 mm }` |
| `bottom` | a length, or a list of them for one copy each | the same from the bottom | `join pin on plate.front { bottom = 10 mm, left = 20 mm }` |
| `from` | the thing or the face to measure from | the sides are those of this thing, not of the host | `join pin on rib.top { from = plate, left = 80 mm, front = 40 mm }` |
| `pitch` | a length, or [left to right, front to back] on a `top` face | with `count`: a row with this spacing | `join pin on plate.top { pitch = [25 mm, 0 mm], count = 3, left = 20 mm, front = 20 mm }` |
| `count` | a whole number | how many: in a row with `pitch`, or in a ring with `r` | `join pin on plate.end { r = 25 mm, count = 3 }` |
| `lift` | a length | off the face, out of the host. After `in` it lifts out too: a smaller number sinks deeper | `join slot in shaft.side { at = 30 mm, lift = 3 mm }` |
| `at` | a length, or a list of them for one copy each | on `start` and `end`: up or down from the middle. On a round or side face: from its start to the start of the thing | `join ring on shaft { at = 40 mm }` |
| `across` | a length, or a list of them for one copy each | beside `at`, square to it, from the middle | `join pin on plate.end { at = 10 mm, across = 5 mm }` |
| `centre` | two lengths, [at, across] | the middle of a ring or grid that is not in the middle of the face | `join pin on plate.end { centre = [5 mm, 0 mm], r = 20 mm, count = 3 }` |
| `r` | a length | the radius of a ring | `join pin on plate.end { r = 25 mm, count = 4 }` |
| `around` | an angle, or a list of them for one copy each | where the first of a ring stands, or where on a round side | `join pin on shaft.side { at = 30 mm, around = 90 deg }` |
| `grid` | two whole numbers, [rows, columns] | rows and columns, even around the place `centre` names | `join pin on plate.end { grid = [3, 2], step = [18 mm, 9 mm] }` |
| `step` | two lengths, [row, column] | the spacing of `grid` | `join pin on plate.end { grid = [2, 2], step = [30 mm, 9 mm] }` |
| `mirror` | "xy", "xz" or "yz" | a second copy on the other side of that plane of the host | `join pin on plate.end { across = 25 mm, mirror = "xz" }` |
| `angle` | an angle | turns the thing about its own axis | `join rib on plate.end { angle = 90 deg }` |
| `tilt` | an angle | leans the thing to the front on a `top` face, and against `across` on `start` and `end` | `join pin on plate.end { tilt = 30 deg, lift = 4 mm }` |
| `yaw` | an angle | leans the thing to the right on a `top` face, and in the direction of `at` on `start` and `end` | `join pin on plate.end { yaw = 30 deg, lift = 4 mm }` |
| `flip` | true or false | turns the thing end for end. `at` then names where its `end` comes, so it still counts to the low end | `join ring on shaft { at = 40 mm, flip = true }` |
| `facing` | "out" or "in" | `"in"` is `flip = true` | `join ring on shaft { at = 40 mm, facing = "in" }` |
| `gap` | a length | in a row, `join a, b`: the space between the first two | `join ring, pin { gap = 2 mm }` |
| `overlap` | true, a length, or the things that may share space | says that two parts are meant to run into each other. In a row a length says how far | `join pin on plate.end { lift = -5 mm, overlap = true }` |
| `round` | a radius | the two are cast in one piece and meet with this round, also on the floor of a cut | `join boss on plate.top { centred = true, round = 3 mm }` |
| `mesh` | true or false | two gears run in each other: `join wheel on pinion`. It sets the centre distance, or checks it when both already have a place, and puts a tooth in a gap. `around` says on which side | `join wheel on pinion { mesh = true }` |
| `when` | true or false | with `false` the join and what it places are left out | `join pin on plate.end { when = true }` |

A number that every copy shares is written once; a list gives each copy its own.

`view` on a solid says which way its axis runs: `cylinder(view: "top", ...)` stands up. A thing stands square on the face it is joined to, with or without a `view`, also when that face is slanted. In a row, `join a, b, c`, one `view` holds for all: write it on the first.

Two gears that run together are joined to each other. `mesh` sets the distance of their shafts from module, teeth and helix, or checks it when both already have a place, and turns a tooth into a gap. A key goes into the slot of its shaft, and the slot of the hub lies over it:

```arcl
use std.mcad.drives.gear.{gear}

use std.mcad.fasteners.key.{hub_keyway, key_stock, parallel_key, shaft_keyway}

use std.mcad.shape.{cylinder}

pub part Wheel() {
    body = gear(module: 2.5 mm, teeth: 40, width: 56 mm, bore: 38 mm)
    slot = hub_keyway(bore: 38 mm, length: 56 mm)
    join slot on body.rim
}

pub part Axle() {
    body = cylinder(d: 38 mm @ k6, length: 90 mm)
    slot = shaft_keyway(shaft_d: 38 mm, length: 45 mm)
    join slot in body.side {
        at = 20 mm
    }
}

pub part Pair() {
    axle = Axle()
    key = parallel_key(shaft_d: 38 mm, length: key_stock(45 mm))
    join key in axle.slot.end
    wheel = Wheel()
    join wheel.body.rim on axle.body {
        at = 15 mm
    }
    pinion = gear(module: 2.5 mm, teeth: 20, width: 60 mm, bore: 20 mm)
    join pinion on wheel.body {
        mesh = true
        around = 180 deg
    }
}
```

A shaft is a row of cylinders. `join end, seal, seat, collar { round = 1 mm }` gives every shoulder its round, `start_chamfer` and `end_chamfer` of `cylinder` cut its chamfers, and `relief_groove` in `std.mcad.fasteners.hole` is the groove for the grinding wheel.

`join a, b` also connects two ports when `a` and `b` are ports. Connected ports share one effort, such as pressure, and their flows add up to zero.

## Paper

`paper = Paper { ... }` in the part you build. Leave out what you don't care about and Arc chooses it.

| Name | Takes |
| --- | --- |
| `Paper` | `size` (`"A3"`), `standard` (`"ISO"`, `"TCVN"`, `"ASME"`), `language`, `scale`, `title`, `views`, `marks`, `tables`, `notes` |
| `View` | `from` (`front` `top` `left` `right` `bottom` `iso`, or a face such as `"cover.top"`), `cut`, `of`, `scale`, `at`, `r`, `outline`, `whole`, `paper` |
| `Mark` | `of`, `face`, then one of: `datum`; `tolerance` with `value` and `to`; `ra` or `rz`; `sizes` |
| `Table` | `place`, `title`, `widths`, `row`, `rows` |

- `cut: ["axis"]` cuts through the axis, `cut: ["half"]` takes a quarter out. Both work from the front; `"axis"` also from the top.
- `View { of: "drain", from: "front", cut: ["axis"] }` opens a window around one part in the view from the front and cuts it through the middle of that part; `from` can be another view on the sheet. `r` is half the width of the window. `outline: [[-30 mm, -12 mm], [20 mm, -12 mm], [20 mm, 14 mm], [-30 mm, 14 mm]]` draws its border instead, as places [right, up] from the middle of the part. `at` moves the cut towards the reader. `whole: ["drain"]` names what is not cut.
- `of: "shaft.pinion"` without `cut` and `outline` draws one part. With `paper: "A3"` it gets a page of its own.
- `tolerance` is one of `straightness` `flatness` `roundness` `cylindricity` `line profile` `surface profile` `parallelism` `perpendicularity` `angularity` `position` `concentricity` `symmetry` `run-out` `total run-out`.
- A fit belongs to the size, and the drawing prints it with its limits: `d: 80 mm @ H7`.
- A `Mark` with only `ra` holds for every other surface.

## Strength

`sim = Sim { ... }` in a part says what holds it and what acts on it. `arc test --fea FILE` answers with the greatest stress, the greatest movement and the reserve before the material yields.

```arcl
use std.mcad.shape.{block, cylinder}
use std.sim.{Sim, Load}

pub part Lug() {
    material = "S355"
    body = block(length: 200 mm, width: 50 mm, height: 5 mm)
    hole = cut(cylinder(d: 10 mm, length: 5 mm))
    join hole in body.top { centred = true }
    sim = Sim { supports: ["body.start"], loads: [Load { on: "body.end", force: [10 kN, 0 N, 0 N] }] }
}
```

- `supports` names the faces that are held: they do not lift and do not slide as a whole.
- `bearings` names round sides that run in a bearing, such as `"journal.side"`: they stay on their line and are free to tilt and turn. The first one also stops the part along its axis.
- `Load` takes `on`, the face, and `force` (the total, along the part's x, y and z), `pressure` or `torque` (around the axis of the face).
- `material` must name a grade Arc knows, such as `C45`. Without it the answer is `not run`.
- The part is solved on two meshes. When they disagree by more than 5 % the answer is `not run`, and says so.

## Packages

`package.arcl` names a package. `workspace.arcl` lists the packages that belong together.

```arcl
package {
    name: "pump"
    version: "0.1.0"
    grants: []
    deps: ["std"]
}
```

A package may do nothing outside its own files unless it asks for a grant (`FsRead`, `FsWrite`, `GpuCompute`, `NativeFfi`, `Process`) and the workspace approves it. `arc pkg lock` writes `arc.lock` with a digest of every package. With `--locked` a command stops when the lock is missing or does not match.

## Standard library

| Folder | Holds |
| --- | --- |
| `std/mcad` | shapes, materials, bearings, drives, fasteners, seals |
| `std/paper` | paper, views, marks, tables, drafting standards |
| `std/core` | ports, tolerances, reliability |
| `std/env` | fluids, air, workshops, codes |
| `std/cam` | machining processes |
| `std/norms` | ISO, TCVN, ASME, IEC |

`skills/arc/std.sig` lists every public name, one per line.
