# First drawing

From source code to a verified 2D engineering drawing and 3D solid of a two-stage worm-helical gear reducer, with every SI-8 unit and engineering law checked at compile time.

If anything goes another way than it says here, stop and read what `arc` said. It names the file, line, and failing law.

## 1. Look at the tool

```sh
arc --version
arc --skill index
arc --skill pipeline
```

`arc --skill` prints the built-in self-teaching guide for this exact version of Arc (`index`, `pipeline`, `paper`, `std`, `solvers`, `quick`, `full`).

## 2. Check the shipped gearbox kit

From the repository root:

```sh
arc check std/kits/gearbox/golden.arcl
arc test std/kits/gearbox/verify_laws.arcl
arc gate std/kits/gearbox/golden_gear.arcl --stage paper
```

`std/kits/gearbox` is a declarative constructor `WormHelicalReducer(duty, choices)` built on `std/` and first-class norm packs (`ISO`, `TCVN`, `ASME`, `IEC`, `IPC`).

- `std/kits/gearbox/golden.arcl` passes a 7.41 kW, 13.96 rpm conveyor duty and full reference choices.
- `std/kits/gearbox/second_duty.arcl` passes a 4.0 kW, 22 rpm duty with empty overrides so every shaft, bearing, key, housing wall, and fastener sizes itself from physical laws.

## 3. Build 2D paper drawings (SVG, DXF, DWG, PDF, PNG)

```sh
arc build std/kits/gearbox/golden_gear.arcl --emit svg,dxf,dwg,pdf,png -o out/gear
arc build std/kits/gearbox/golden.arcl --emit svg,pdf,dwg -o out/assembly
```

| File | For |
| --- | --- |
| `out/gear/golden_gear.svg` | vector review and git-friendly inspection |
| `out/gear/golden_gear.pdf` | reading and printing |
| `out/gear/golden_gear.dxf` | AutoCAD and 2D CAD tools |
| `out/gear/golden_gear.dwg` | native binary R2018 DWG |
| `out/gear/golden_gear.png` | quick raster preview |

Switch the CAD drawing backend between the built-in pure Rust DWG/DXF engine and the external `cadaver` CLI at any time:

```sh
arc build std/kits/gearbox/golden_gear.arcl --emit dwg --drawing-backend builtin -o out/gear
arc build std/kits/gearbox/golden_gear.arcl --emit dwg --drawing-backend cadaver -o out/gear
```

## 4. Build 3D geometry and inspect in Playground

```sh
arc build std/kits/gearbox/golden.arcl --emit step,stl,glb -o out/solid
arc playground std/kits/gearbox/golden.arcl
```

## 5. Run the 2D -> 3D -> Verify gate

```sh
arc gate std/kits/gearbox/golden_gear.arcl --stage all
```

Pure 2D workloads (`Dim0..Dim2`) stop cleanly after Stage 1 with zero 3D/simulation overhead. Workloads with explicit `Dim2 -> Dim3` or `Dim3 -> Dim4` bridges run Stage 2 (3D clash/motion/order) and Stage 3 (FEA, tests, interval proofs).

## 6. Hand it over

A passed check is not a signature. Review the drawing, inspect every `assumed` binding (`arc lint --strict-release`), and sign off as the responsible engineer before manufacturing.

## Next

- `arc --skill paper` for 2D-first drafting, `lint_2d`, and drawing backends.
- `arc --skill std` for the full `std/` catalog across mechanics, fluids, thermal, ECAD, CAM, BIM, and robotics.
- [CLI Reference](interfaces/cli.md) and [First Principles](first_principles.md).
