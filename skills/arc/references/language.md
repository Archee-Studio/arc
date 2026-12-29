# `.arcl` Language Reference

One unified source extension (`.arcl`, including `package.arcl` and `workspace.arcl`), zero domain keywords, immutable pure expressions.

## Words

| Group | Words |
| --- | --- |
| Names | `use`, `pub` |
| Declarations | `part`, `fn`, `type`, `enum`, `trait`, `layer`, `port` |
| Bindings | `let`, `join` |
| Rules & surroundings | `require`, `needs`, `provide`, `test` |
| Control | `if`, `else`, `match`, `for`, `in`, `self` |
| Origin & literals | `per`, `true`, `false` |

Meaningful in one position only and free as names elsewhere: `on` in a join, `given`/`measured`/`assumed` after `per`, `package`/`workspace` at the top of a manifest. Attributes: `@budget(...)`, `@deprecated(...)`, `@note(...)`.

## Operators (21 ASCII)

| Category | Operators |
| --- | --- |
| Logic & comparison | `&&`, `||`, `!`, `==`, `!=`, `<`, `<=`, `>`, `>=` |
| Arithmetic & power | `+`, `-`, `*`, `/`, `^` |
| Ranges, arrows & pipes | `..`, `..=`, `->`, `=>`, `\|>` |
| Physical | `@` (ISO fit / finish), `+-` (symmetric tolerance) |

Additional punctuation: `%` (percent tolerance / modulo), `=` (binding / default), `#` (`TopoId` anchor like `housing#mating_face`).

## Imports

```arcl
use std.core.ports.{Duct, Rotational}
use std.core.norm.FitCategory
use std.env.ambient.EarthSeaLevel
use std.env.fluid.Water20C
use std.env.shop.Cnc5Axis
use std.env.code.NormStandard
use std.math.mechanics.{hoop_stress, shaft_shear}
use std.mcad.drives.gear
use std.mcad.bearings.bearing
use std.mcad.fasteners.bolt
use std.robotics.actuators.actuator
use std.robotics.safety
use pkg.iso.iso_286_2_2010
```

First-class norm packs live under `std/norms/` (inside `arc-std`): `ISO`, `TCVN`, `ASME`, `IEC`, and `IPC`.

Multi-line lists are newline-separated; commas are only required when two items share one line. `arc fmt` omits trailing commas on multi-line lists. Underscore separators work in numbers (`1_000_000 Pa`, `0.000_195 Pa * s`).

## Types, Units, Tolerances & Fits

- **SI-8 dimensions:** `[L, M, T, I, Theta, N, J, angle]` with `DIM_STEP = 6` (`m`, `kg`, `s`, `A`, `K`, `mol`, `cd`, `rad`). Exact rational roots supported (`15 MPa * m^(1/2)`).
- **Physical literals:** `42 kg/s`, `28 MPa`, `3351 rad/s`, `90.19 K`, `2450 Nm`, `500 kHz`, `4.7 uH`, `10 kOhm +- 1%`.
- **Ranges:** half-open `38..46 kg/s` and inclusive `2 mm..=12 mm`.
- **Tolerances:** symmetric (`40 mm +- 0.05 mm`, `10 kOhm +- 1%`), bilateral/asymmetric (`40 mm (+0.025 / -0.000 mm)`), limit (`39.975..=40.025 mm`).
- **ISO fits:** `40 mm @ H7/k6 per "ISO 286-2:2010#Table-1"`.
- **Refinements:** `pub type PumpWall = Length require self >= 2.0 mm`.
- **Enums & leading dot:** `pub enum SealType { Labyrinth, FloatingRing, MechanicalFace }`, inferred as `.MechanicalFace`.
- **Type aliases:** PascalCase and lowercase aliases accepted (`Length`/`length`, `Pressure`/`pressure`, `MassFlow`/`mass_flow`, `AngularVelocity`/`angular_velocity`, `Temp`/`temp`, `Stress`/`stress`).
- **Named quantities as units:** `pub type bar = 1e5 Pa`.

## Core Declarations

| Decl | Shape | Purpose |
| --- | --- | --- |
| `part` | `part Name(params) needs { Layers } contracts { members }` | Reusable physical assembly; supports recursion and spread `{ field: val, ..base }`. |
| `port` | `port Name { domain, direction, effort, flow, ... }` | Typed effort-flow interface (`Mechanical`, `Fluid`, `Thermal`, `Electrical`, `Signal`). |
| `fn` | `fn name(params) -> T needs { Traits } require ... { expr }` | Pure physical computation; implicit tail expression. |
| `type` | `type Name = T require expr` | Dimensioned or refined alias. |
| `enum` | `enum Name { A, B }` | Closed variant set; referenced with `.A`. |
| `trait` | `trait Env { field: T, fn m(...) -> R }` | Capability interface (Terraform provider seam). |
| `layer` | `layer Water20C: FluidEnv { field = val }` | Concrete digest-pinned trait implementation. |
| `test` | `test "label" (x: T in lo..hi)? { ... }` | Runs in `arc test`; with inputs it runs on generated values and `arc prove` proves it. |

## Equations, Relations, Placement & Ports

- **Directed DAG binding:** `let p_out: Pressure = inlet_p + stage_rise`
- **Unknown & law:** `wall_t: PumpWall in 2.5 mm..14 mm` paired with `require discharge_p * inner_r / wall_t == sigma_allow`. Exactly one value in the range must fit, or the build stops and says why.
- **Geometric / kinematic relation:** `require coaxial(lox_in, lox_out)`, `require concentric(bore_fit, seal.shaft_port)`.
- **Spatial placement:** `join flange on housing { ... }` or `join bearing in bore { ... }`.
- **Conservation net:** `join a, b` (validates `PortDomain`, exact SI-8 `effort_dims`/`flow_dims`, direction compatibility, and `Interval` validity).
- **Conditional & recursive `part`:** `if stages > 1 { next_stage = Stage { stages: stages - 1, ... } }` with a statically decreasing measure.
- **Surroundings:** `part Pipe(...) needs { FluidEnv } { ... FluidEnv.density ... }`; the caller writes `provide { Water20C } { ... }` or lists `FluidEnv` in its own `needs`.

## Provenance (`per`)

- `per given("engine cycle deck rev 4")` — external requirement input.
- `per measured("CMM lot IN718-042", n: 12)` — physical bench or metrology record.
- `per assumed("purge barrier differential")` — temporary placeholder (`ARC-L002` error under `--strict-release`).
- `per "ISO 286-2:2010#Table-1"` — RFC-5141 dated citation (`ARC-L003` if undated or conflicting edition within file).
- `per iso_286_2_2010.clause("Table-1")` — typed `NormRef` expression from a `std/norms/*` standard module (imported as `pkg.*`).

## Control & Verification

- Pure `if cond { a } else { b }` and `match val { .Labyrinth => 0.18 kg/s, _ => 0.08 kg/s }` (supports range patterns `..2300 => ...`).
- `require expr, "message"` in the header of a `fn` or `part`; naming `result` makes it a promise about the output.
- `require expr per "...", "message"` inside a `part` or `test`.
- Quantifiers: `all(for b in bolts { b.preload >= 18 kN })`, `any(for p in paths { ... })`.
- `///` doc-strings attach to declarations for `arc show --docs` and generated dossiers.
