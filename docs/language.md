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

Say where on the face in braces, one option per line:

| Option | Meaning |
| --- | --- |
| `centred = true` | in the middle of the face |
| `front` `back` `left` `right` `top` `bottom` | distance from that side of the host to the centre of a round thing. A side that points the same way as the face is refused, and the message lists the ones that work |
| `at`, `across` | on `start` and `end`: distance from the middle. On a side face: `at` counts from the start, `across` from the middle |
| `lift` | off the face |
| `round = 4 mm` | the two are cast in one piece and meet with that round, also on the floor of a cut |
| `r`, `count`, `around` | a ring: its radius, how many, the angle of the first |
| `grid = [3, 2]`, `step = [30 mm, 20 mm]` | rows and columns, spread evenly around the place `at` names |
| `mirror = "xz"` | a second copy on the other side of that plane |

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
- `of: "shaft.pinion"` draws one part. With `paper: "A3"` it gets a page of its own.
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
