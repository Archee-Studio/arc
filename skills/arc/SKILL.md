---
name: arc
description: Write, check, draw and test mechanical parts and machines in Arc (.arcl) with units, fits, rules and ISO, TCVN, ASME or IEC drawings. Use it for any .arcl file or when someone wants a machine part, a drawing, a STEP file, turning CAM or castability proof from text.
---

# Arc

An `.arcl` file is a machine. Arc draws it, builds its solid and checks its rules.

## Start here

Run `arc guide part` first. It prints one complete part with its drawing, and the inputs of every shape, join and view. Copy it and change it: do not guess the name of an input.

To inspect any symbol from `std` or your files without grepping, run `arc show <SYM>` (add `--sig`, `--ports`, `--docs`, or `--provenance`). It prints exact inputs, defaults, ports, geometry status (`solid` or `calc-only`), import path, and docstrings straight from the compiler.

Follow the 3-Altitude workflow:

1. **PowerGraph & semantic ports**: connect power, loads, fluids, and mounting interfaces through typed ports from `std/core/ports.arcl` and catalog parts (`HousingPort`, `BoltJoint`, `Rotational`, `AxialLoad`).
2. **Check & test**: verify units, rules, 2D sheet, watertight solids, clashes, swept motion, and disassembly order.
3. **Build & emit**: generate drawings, solids, BOM, turning CAM (`nc`), castability proof (`cast`), or IR.

```sh
arc check part.arcl
arc test part.arcl
arc build part.arcl --release --emit png,pdf,step,nc,cast -o out
```

1. Get the drawing right first. Open the PNG and look at it. Every size must be there once, and nothing may overlap.
2. Then the solid: `arc test` looks for clashes, motion collisions, and parts that cannot be taken out.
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
| `per "customer, rev 4"`, `per "ISO 286-2:2010#Table-1"` | a comment | sources are checked and listed |
| `2450 Nm` | `2450 N*m` | torque is not energy |
| `0.5 * d * omega / (1 rad)` | `0.5 * d * omega` | cancel the radian for a speed |
| `20 degC - 10 degC` | `20 degC + 10 degC` | temperatures cannot be added |
| `.Lip` | `Seal::Lip` | the type is known |
| the last expression of a `fn` | `return` | there is no `return` |
| `needs { FluidEnv }` and `provide { Water20C } { ... }` | a global constant | the caller picks the surroundings |

## When it fails

- Read the message. It names the file and the line, and often the right name.
- `arc check --explain ARC-L003` explains a lint code. `ARC-L004` on `name`, `material` or `paper` is harmless.
- `path escape rejected` means the path leaves the folder you are in. Use relative paths.
- Use real parts from `std` before you model your own: bearings, bolts, keys, seals, gears, fittings (`BreatherPlug`, `DrainPlug`, `OilDipstick`, `oil_ring`). Run `arc show <SYM>` or search `std.sig` for the name.
- Never write `per` for a number you chose yourself. `arc show FILE` lists the numbers a `require` uses that have no source.

## Library

`std/mcad` (shapes, materials, fittings, semantic mates, bearings, drives, fasteners, seals), `std/paper` (paper, views, marks), `std/core` (ports, norm, budget, reliability, safety, solver, dimension), `std/env` (fluids, air, workshops, codes), `std/cam` (process, casting, metrology), `std/sim.arcl`, and `std/norms` (ISO, TCVN, ASME, IEC).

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
- **`std.core.safety`** (`std/core/safety.arcl`) & **`std.core.dimension`** (`std/core/dimension.arcl`)
  - Safety factors, load envelopes, and 2D/3D/4D dimension-bridge contracts
- **`std.env`** (`std/env/{ambient,fluid,shop,code}.arcl`)
  - `EarthSeaLevel`, `EarthGravity`, `Water20C`, `MineralOilIsoVg46`, `Cnc5Axis`, `DefaultDrawingCode`, `DefaultSafetyCode`
- **`std.mcad.fittings`** (`std/mcad/fittings.arcl`)
  - Solid parts with `HousingPort`: `BreatherPlug`, `DrainPlug`, `OilDipstick`, `oil_ring`
  - Accessories: `BreatherGasket`, `DrainGasket`, `OilSightGlass`, `InspectionCover`, `InspectionGasket`, `GreaseNipple`
- **`std.cam`** (`std/cam/{process,casting,metrology}.arcl`)
  - Turning/milling cutting data, castability wall/draft audits (`--emit cast`), and metrology checks
- **`std.norms.iso`** (`std/norms/iso/{bearings,din7190,din743,drafting,drives_springs,fasteners,fits,fluid_power,gdt,gears,gears_6336,iso,machine_safety,materials,seals_o_rings,shafts_splines,thermal,vdi2230,welds_joints}.arcl`)
  - ISO 6336 gears, ISO 281 bearings, thermal balance, DIN 743 shafts, DIN 7190 press fits, VDI 2230 bolted joints, welds & joints
<!-- END GENERATED: guide-std -->

Guide pages: `arc guide index`, `arc guide part`, `arc guide pipeline`, `arc guide paper`, `arc guide std`, `arc guide solvers`, `arc guide quick`, `arc guide full`.

`std.sig`, `pkg.sig` and `kits.sig` beside this file list every public name, one per line. Each `part` line is tagged `[solid]` (3D geometry) or `[spec]` (calculation/record only) followed by any exposed `ports:`. More: `arc guide list`, [the language](../../docs/language.md), [the commands](../../docs/cli.md), [known faults](../../docs/known.md).
