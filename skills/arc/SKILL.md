---
name: arc
description: Write, check, draw and test mechanical parts and machines in Arc (.arcl) with units, fits, rules and ISO, TCVN or ASME drawings. Use it for any .arcl file or when someone wants a machine part, a drawing or a STEP file from text.
---

# Arc

An `.arcl` file is a machine. Arc draws it, builds its solid and checks its rules.

## Start here

Run `arc guide part` first. It prints one complete part with its drawing, and the inputs of every shape, join and view. Copy it and change it: do not guess the name of an input.

```sh
arc check part.arcl
arc build part.arcl --release --emit png,pdf,step -o out
arc test part.arcl
```

1. Get the drawing right first. Open the PNG and look at it. Every size must be there once, and nothing may overlap.
2. Then the solid: `arc test` looks for clashes and parts that cannot be taken out.
3. Say what was not checked. `not run` is not a pass.

`arc check` does not work the numbers out. A broken `require` shows in `arc build`.

## Write this, not that

| Write | Not | Why |
| --- | --- | --- |
| `22 mm` | `22` | every length has a unit |
| `cylinder(d: 30 mm, length: 60 mm)` | `h`, `radius`, `diameter` | inputs have one name |
| `cut(cylinder(...))` | a negative size | `cut` takes material away |
| `join pin on base.end` | `join pin, base` | `on` and `in` place a thing on a face; a plain list puts things in a row |
| `d: 80 mm @ H7` | a note that says H7 | the drawing prints the fit and its limits |
| `require wall >= 8 mm, "the wall is too thin"` | `assert`, `invariant` | one word for every rule |
| `wall: Length in 2 mm..=40 mm` with `require ... == ...` | a solver call | a field with no value is an unknown |
| `per given("customer")`, `per "ISO 286-2:2010#Table-1"` | a comment | origins are checked |
| `per assumed("until the test")` | a silent guess | `--strict-release` finds it |
| `2450 Nm` | `2450 N*m` | torque is not energy |
| `0.5 * d * omega / (1 rad)` | `0.5 * d * omega` | cancel the radian for a speed |
| `20 degC - 10 degC` | `20 degC + 10 degC` | temperatures cannot be added |
| `.Lip` | `Seal::Lip` | the type is known |
| the last expression of a `fn` | `return` | there is no `return` |
| `needs { FluidEnv }` and `provide { Water20C } { ... }` | a global constant | the caller picks the surroundings |

## When it fails

- Read the message. It names the file and the line, and often the right name.
- `arc check --explain ARC-L002` explains a lint code. `ARC-L004` on `name`, `material` or `paper` is harmless.
- `path escape rejected` means the path leaves the folder you are in. Use relative paths.
- Use real parts from `std` before you model your own: bearings, bolts, keys, seals, gears. Search `std.sig` for the name.
- Use only numbers you were given, measured or can cite. Mark the rest `per assumed("...")`.

## Library

`std/mcad` (shapes, materials, bearings, drives, fasteners, seals), `std/paper` (paper, views, marks), `std/core` (ports, norm, budget, reliability, solver, dimension), `std/env` (fluids, air, workshops), `std/cam`, and `std/norms` (ISO, TCVN, ASME, IEC).

<!-- BEGIN GENERATED: guide-std -->
- **`std.core.ports`** (`std/core/ports.arcl`)
  - Enums: `PortDirection { Inlet, Outlet, Bidirectional }`, `FluidPhase { Liquid, Gas, TwoPhase, Supercritical }`
  - Refined types: `PositiveLength`, `PositiveArea`, `PositivePressure`, `PositiveMassFlow`, `PositiveVoltage`, `PositiveCurrent`, `PositiveResistance`, `PositiveTemp`, `UnitRatio` (`0..=1`)
  - Ports: `Rotational`, `Frame6Dof`, `AxialLoad`, `Duct`, `ThermalFace`, `Rail`, `SignalBus`
  - Invariants: `compatible_pressure_rating(p_src, p_dst)`, `compatible_voltage_rail(v_src, v_dst, tol)`
- **`std.core.norm`** (`std/core/norm.arcl`)
  - Enums: `ToleranceMode`, `FitCategory`, `MaterialMod`, `DatumAxis`, `GdtCharacteristic`
  - Traits: `Standard`, `Norm`, `StandardBridge`
  - Functions: `worst_case_span`, `rss_stackup_2`, `mmc_bonus`, `mmc_bonus_shaft`, `effective_tol`, `classify_fit`
- **`std.env`** (`std/env/{ambient,fluid,shop,code}.arcl`)
  - `EarthSeaLevel`, `EarthGravity`, `Water20C`, `MineralOilIsoVg46`, `Cnc5Axis`, `DefaultDrawingCode`, `DefaultSafetyCode`
<!-- END GENERATED: guide-std -->

`std.sig`, `pkg.sig` and `kits.sig` beside this file list every public name, one per line. More: `arc guide list`, [the language](../../docs/language.md), [the commands](../../docs/cli.md), [known faults](../../docs/known.md).
