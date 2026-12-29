# The language

Source files end in `.arcl`. To write a part, start with [the first drawing](first-drawing.md); this page is the reference.

## Words

| Group | Words |
| --- | --- |
| Names | `use` `pub` |
| Declarations | `part` `fn` `type` `enum` `trait` `layer` `port` |
| Bindings | `let` `join` |
| Rules and surroundings | `require` `needs` `provide` `test` |
| Control | `if` `else` `match` `for` `in` `self` |
| Origin and literals | `per` `true` `false` |

`on` in a join, `given`, `measured` and `assumed` after `per`, and `package` and `workspace` at the top of a manifest mean something only there. They are free as names elsewhere.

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

pub part Pipe(p: Pressure = 10 MPa per given("line rating"), r: Length = 50 mm, seal: Seal = .Lip) {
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
| `per given("customer, rev 4")` | an input from outside |
| `per measured("rig 12", n: 5)` | a measurement |
| `per assumed("until the first test")` | a guess. `arc check --strict-release` refuses it |
| `per "ISO 286-2:2010#Table-1"` | a clause of a standard. Without its year, `--strict-release` refuses it |

`per` can follow a value, a rule or a declaration.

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

## Joins and ports

`join a on b` and `join a in b` place things; [the first drawing](first-drawing.md#joins) lists the options. `join a, b` puts shapes in a row, and connects two ports when `a` and `b` are ports. Connected ports share one effort, such as pressure, and their flows add up to zero.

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
