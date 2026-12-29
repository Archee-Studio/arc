---
name: arc
description: Write, check, gate, verify, link, and emit Arc (.arcl 0.1.0) physical-systems code using the 2D-paper -> 3D-solid -> sim/mfg pipeline, exact SI-8 units, typed effort-flow ports, undirected solve/eq constraints, four-origin provenance, and Terraform-style needs/provide layers.
---

# Arc `.arcl 0.1.0` Agent Skill

One `.arcl` source compiles to sealed `.air 0.1.0` IR and downstream engineering views (`2d`, `3d`, `cam`, `pcb`, `robot`, `bom`, `wasm`, `ir`, `doc`). Use workspace-relative paths with `arc` (`core/sys/src/fs` rejects paths escaping cwd).

## Rule #1: 2D Paper -> 3D Solid -> Sim/Mfg Pipeline

Follow the human engineering order strictly. Never jump to 3D solids, FEA, or CAM on an unchecked drawing:

1. **Stage 1 — `L1-Paper` (`arc check`, `arc build --release`):** parse, SI-8 typecheck, lint (`0` errors), datums/fits/tolerances, 2D sheet load, and `lint_2d` report (`std.paper.sheet` + DWG/DXF workflow).
2. **Stage 2 — `L2-Solid` (`arc test <FILE>`):** lift to 3D B-Rep / watertight manifold meshes (`det(J) > 0`), check static clashes, swept motion clashes, assembly order, and seat conflicts.
3. **Stage 3 — `L3-Verify` (`arc test <FILE> --fea`):** run FEA/simulation (`ProblemIr -> SolverRegistry -> VerificationCertificate`), `test` invariants, interval B&B proofs, and emit manufacturing artifacts (`step`, `stl`, `glb`, `dwg`, `dxf`, `svg`, `pdf`, `png`, `gcode`, `urdf`, `bom`).

```text
arc check <FILE> && arc build <FILE> --release --emit svg && arc test <FILE>
arc guide [index|pipeline|paper|std|solvers|quick|full]
```

## Inner Loop vs Finish Gate

- **Self-teaching:** `arc guide [index|pipeline|paper|std|solvers|quick|full]`.
- **Inner loop:** `arc check <file.arcl>` (`arc c`), `arc test <file.arcl>` (`arc t`, flags: `--seed N`, `--replay TOKEN`, `-x`), `arc build <file.arcl> --release --emit svg`.
- **Finish gate:** `arc fmt --check <file.arcl>`, `arc check --strict-release <file.arcl>`, `arc test <file.arcl>` (`--strict-assumptions`, `--export-lean DIR`, `--fea`), `arc build --release --emit <list> <file.arcl>` (`typst`, `latex`, `svg`, `dxf`, `dwg`, `pdf`, `png`, `step`, `gcode`, `urdf`, optional `--drawing-backend builtin|cadaver|auto` / `ARC_DRAWING_BACKEND`).
- **Compare & Review:** `arc diff <before.arcl> <after.arcl>` (`--strict` exits `3` on breaking BOM/tolerance changes), `arc run [FILE]` (`--port N`, `--knobs DIR`). One named file in `arc test` also runs clash, assembly-order, and motion checks (`--steps N`, `--clearance-mm X`, `--max-bodies N`).
- **Inspect:** `arc show --deps --ports --assumptions`, `arc show <SYM> --sig --ports --provenance --docs`, `arc guide <cli|syntax|units|formats|per>`.
- **Machine output:** add `--json` or `--format=compact` on any verb.
- **MCP (`arc mcp`, 10 tools):** `arc_parse`, `arc_fmt`, `arc_norm_ref`, `arc_check`, `arc_sig`, `arc_verify`, `arc_skill`, `arc_workload`, `arc_playground_knob`, `arc_playground_list`.

## Write / Not Anti-Transfer Table

| Write (`.arcl 0.1.0`) | Not (Rust / Python / CAD / legacy) | Why |
| --- | --- | --- |
| `arcl 0.1.0` | `arc v1` / omitted header | Version header required (`ARC-L001`). |
| `2450 Nm` and `0.5 * d * omega / (1 rad)` | `2450 N*m` or `0.5 * d * omega` | Torque is `J/rad`, distinct from energy `J` in SI-8. |
| `16 * tau * (1 rad) / (pi * d^3)` | `16 * tau / (pi * d^3)` | Cancel `rad^-1` explicitly for shear stress. |
| `20 degC - 10 degC` (delta `K`) | `20 degC + 10 degC` | Affine temperatures cannot be added (`AffineAdd`). |
| `40 mm @ H7/k6 per "ISO 286-2:2010#Table-1"` | `standard("ISO 286-2", "H7/k6")` | Normative fit `@` + dated `per` citation. |
| `40 mm +- 0.05 mm` or `40 mm (+0.025 / -0.000 mm)` | `tol(40, 0.05)` | Tolerances compile to exact `Interval<Q>`. |
| `per "NASA-STD-5012B:2019#4.2"` | `per "NASA-STD-5012B"` | Edition year required; undated triggers `ARC-L003`. |
| `per iso_286_2_2010.clause("Table-1")` | hard-coded standard enum | Standards live in `std/norms/*` as typed `NormRef`. |
| `join a in b { ... }` / `join a on b { ... }` | `connect a -> b` for CAD mates | `join` places geometry; `connect` wires conservation nets. |
| `connect inlet -> outlet` | `connect(inlet, outlet)` | Effort-flow conservation (`sum flow = 0`, shared effort). |
| `rel coaxial(a, b)` | `eq a == b` for geometry | `rel` expresses geometric/kinematic predicates. |
| `solve d: Length in 24 mm..80 mm` + `eq ... == ...` | `let d = solve(...)` | Undirected unknowns live in BLT solver partitions. |
| `needs { FluidEnv }` + `provide { Water20C } { ... }` | global constants or singletons | Static lexical layer injection (Terraform provider model). |
| `.MechanicalFace` | `SealType::MechanicalFace` | Leading-dot enum variant inference. |
| newline-separated multi-line blocks | mandatory commas on every line | Multi-line lists omit trailing commas (`arc fmt` style). |
| `pub fn f(x: Length) -> Length { x }` | `return x;` | Implicit last expression; no `return` keyword. |
| `pub type Wall = Length where self >= 2.0 mm` | runtime assert in constructor | Refinement types checked statically. |
| `Inducer { tip_dia: 124 mm, ..base }` | mutating `base.tip_dia = 124 mm` | Pure immutable values with struct spread. |
| `arc import` / `arc build --into` / `arc build --emit` | `look` / `lift` / `keep` | Standard verb taxonomy. |
| `workspace.arcl` `grants: []` | implicit ambient FS/GPU/FFI | Zero ambient I/O; capability grants are root-only. |

## Five Core Laws & Infinite Solver Seam

1. **SI-8 Exactness:** Dimensions `[L, M, T, I, Theta, N, J, angle]` with `DIM_STEP = 6` support exact rational roots (`m^(1/2)`). Torque (`rad^-1`) never mixes with energy; affine temperatures never add.
2. **Directed DAG vs Undirected `solve`/`eq`:** `let` is acyclic; `solve` + `eq` creates BLT constraint partitions (`ARC-L006` catches unconstrained `solve`).
3. **Spatial `join` vs Port `connect` vs Relational `rel`:** Placement, conservation nets, and GD&T/kinematic predicates stay distinct.
4. **Four-Origin Provenance:** `given "..."`, `measured "..."`, `assumed "..."` (`ARC-L002` under `--strict-release`), or dated `per "..."` / `per mod.clause("...")` (`ARC-L003`).
5. **Terraform Provider Model:** Zero domain nouns in core `.arcl`. Callers bind `needs { ... }` lexically with `provide { ... } { ... }`; `grants` default to empty.

**`ProblemIr -> SolverRegistry -> VerificationCertificate`** (`pkg/sim/src/solver_ir.rs`, `std/core/solver.arcl`):
- 6 canonical forms: `Algebraic`, `Elliptic`, `Eigen`, `DynamicsContact`, `ConservationFlow`, `ProofOpt`.
- Untrusted research or external solvers, AI surrogate, and GPU backends implement `SolverBackend` (`trusted: false`). `verify_candidate` checks true residual & conservation error before sealing a BLAKE3 `VerificationCertificate` (`arc.physics.cert.0.1.0`); failures automatically fall back to deterministic classical solvers (`used_fallback: true`, e.g. `arc.builtin.pcg`).

## 10-Domain First-Principles `std/` + 5 Norm Packs

1. **`core`** (`ports`, `norm`, `budget`, `reliability`, `solver`, `dimension`) — SI-8 ports, GD&T/fits, `SolverForm`, `VerificationPolicy`, dimensional realms.
2. **`control`** (`feedback`) — feedback loops, stability margins, control contracts.
3. **`physics`** (`body`, `cloth`, `contact`, `electromag`, `field`, `fluid`, `thermal`, `waves`) — continuum laws.
4. **`math`** (`mechanics`, `elec`, `opt`) — first-principles equations & optimization.
5. **`mcad`** (`shape`, `material`, `mesh`, `tolerance`, `bearings/`, `drives/`, `fasteners/`, `seals/`).
6. **`ecad`** (`circuit`, `pcb`) — KCL/KVL/Ohm/Joule, `Rail`/`SignalBus`, PCB stackup/DRC.
7. **`robotics`** (`kinematics`, `safety`, `actuators/`, `drives/`) — SE(3) frames, ISO/TS 15066.
8. **`cam`** (`process`) — setups, tools, feeds/speeds, G-code process specs.
9. **`bim`** (`structure`) — structural members, grids, envelopes, civil load paths.
10. **`paper`** (`sheet`) — `Cad`, `Title`, `Table`, `Dim`, `Mark`, `Detail`, `Open`, `Medium`, `Split` + DWG/DXF drafting (`--emit dwg`, switchable `--drawing-backend builtin|cadaver|auto` or `ARC_DRAWING_BACKEND`, zero overlap, fits, sections, cutaways).

Environment layers: `std/env/{ambient,fluid,shop,code}.arcl`. Norm packs (`std/norms/`, 50 `.arcl` files): **`ISO`**, **`TCVN`**, **`ASME`**, **`IEC`**, **`IPC`**.

## Everyday `std` Signature Card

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
- **`std.math`** (`std/math/{mechanics,elec,opt}.arcl`)
  - `tip_speed`, `hoop_stress`, `shaft_shear`, `slenderness_ratio`, `safety_factor`, `min_wall_thin_shell`, `ohms_power`, `buck_duty_cycle`, `inductor_ripple_current`
<!-- END GENERATED: guide-std -->

## Deep References

- [references/](references/): `language.md`, `traps.md`, `packages.md`, `errors.md`.
- Signature indexes (`arc-dev gen-sig`): `std.sig`, `pkg.sig` (`ISO`/`TCVN`/`ASME`/`IEC`/`IPC`), `kits.sig`.
- First-party kits: [../../std/kits/gearbox/](../../std/kits/gearbox/) (`{calc,shafts,housing,sheet}`).
