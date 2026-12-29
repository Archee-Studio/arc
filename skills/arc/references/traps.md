# Arc Traps, Refusals & Honest Omissions

Brutally honest list of mistakes that fail `check`, `units`, `lint`, `link`, or the CLI, plus what core `.arcl` intentionally omits.

## Compile, Unit & Verification Traps

| Trap | What happens | Fix |
| --- | --- | --- |
| Writing `2450 N*m` or omitting `1 rad` in torque/speed math | `DimensionMismatch` because torque is `[L^2 M T^-2 rad^-1]` (`J/rad`), distinct from energy `J` | Write `2450 Nm`; compute tip speed as `0.5 * d * omega / (1 rad)` and shaft shear as `16 * t * (1 rad) / (pi * d^3)`. |
| Adding two affine temperatures (`20 degC + 10 degC`) | `UnitError::AffineAdd` | Subtract to get a delta (`20 degC - 10 degC`), or work in absolute `K`. |
| Multiplying, dividing, or raising an affine temperature | `UnitError::AffineMulDiv` | Convert to absolute `K` before scaling or ratios. |
| Mixing affine and linear quantities of temperature | `UnitError::MixedAffineLinear` | Keep absolute `K` and temperature deltas distinct. |
| Taking an inexact root (`sqrt(m)` or `m^(1/3)`) | `UnitError::NonExactRoot` (exponent not divisible by `DIM_STEP = 6`) | Check dimensions; only even/exact rational exponents represent valid SI-8 dimensions. |
| Confusing `..` and `..=` on boundary checks | Half-open `lo..hi` excludes `hi`, while `lo..=hi` includes `hi` | Use `..=` when the upper bound must be reachable in `solve` domains or `match` patterns. |
| Passing negative tolerance or `lo > hi` interval | `InvalidPortTolerance` or contract failure | Ensure `tol >= 0` and `upper >= lower` before building intervals. |
| Using `eq` on ports or `connect` for spatial mates | Wrong semantics: `connect` enforces effort-flow conservation; `join` places geometry | Use `join a in b` for spatial placement, `rel` for geometric predicates, `connect a -> b` for conservation nets. |
| Writing a port `domain` or `direction` outside the allowed set | `InvalidPortDomain` / `InvalidPortDirection` | Use `Mechanical`, `Fluid`, `Thermal`, `Electrical`, `Signal` and `In`, `Out`, `Bidirectional` (aliases `inlet`/`outlet`/`inout`/`bidi` accepted). |
| Connecting ports with mismatched domain, SI-8 dims, or directions | `InvalidPortConnection`, `PortDomainMismatch`, `PortDimensionMismatch`, or `PortDirectionMismatch` | Match both `effort` and `flow` SI-8 dimensions and compatible flow directions. |
| Unguarded or non-decreasing recursive `part` | `UnguardedRecursion` or `NonDecreasingRecursion` | Guard recursion with `if n > 1 { ... }` and pass a strictly decreasing measure (`n - 1`). |
| Leaving a `solve` variable without `in lo..hi` or without `eq`/`rel`/`invariant` | `ARC-L006` (`UnconstrainedSolveVar`) | Always provide both a finite domain bound and at least one referencing constraint. |
| Leaving an unused `let` binding inside a `part` or `test` | `ARC-L004` (`UnusedPrivateBinding`) | Reference the binding in an `eq`/`invariant`/`connect`, remove it, or prefix with `_`. |
| Repeating `connect a -> b` in the same scope | `ARC-L005` (`DuplicateConnection`) | Keep a single `connect a -> b` per port pair. |
| Using `assumed "..."` in release builds | `ARC-L002` promoted to error under `--strict-release` and `--strict-assumptions` | Replace with `given`, `measured`, or dated `per`, or run `arc check --fix --binding NAME --origin ORIGIN`. |
| Undated or mixed-edition `per "ISO 286-2"` citations | `ARC-L003` (`UndatedNormCitation`) promoted to error under `--strict-release` | Include `<BODY> <CODE>:<YYYY>#<CLAUSE>` and keep one edition per standard family in a file. |
| Omitting `arcl 0.1.0` on line 1 | `ARC-L001` (`MissingHeader`) | Start every `.arcl` file with `arcl 0.1.0`. |
| Empty `spec` or `invariant { }` block | `ARC-L007` (`EmptyInvariantBlock`) | Include at least one executable constraint expression. |
| Passing an absolute path outside cwd to `arc` | Exit `2`: `filesystem error: path escape rejected` | Run `arc` from the workspace root using relative paths. |
| Writing `needs { LocalLayer }` instead of `needs { LocalTrait }` | `CheckError::UnresolvedSymbol` (`unresolved trait`) | Reference the declared `trait` in `needs { ... }` and pass the concrete `layer` in `provide { ... }`. |
| Omitting the type name on a `port` field default (`domain: .Fluid = .Fluid`) | Parse error (`expected type expression`) | Declare an `enum` or type name first: `domain: Domain = .Fluid`. |
| Expecting exit `1` on lockfile drift or missing file | Exit `2`, not `1` | Exit `1` = engineering/compiler/lint/test/proof/fmt-drift failure; exit `2` = CLI usage, missing file, FS escape, or lockfile error. |
| Expecting `arc fmt --check` to ignore style on hand-written files | Exit `1` on formatting drift | Run `arc fmt <file>` before finish-gate checks. |
| Writing comments in `.arcl` examples or `.rs` code | Violates repo house rules (zero comments in code) | Rely on clear names, typed provenance strings, and `///` docs only where `arc show --docs` needs them. |
| Requesting `FsRead`/`GpuCompute`/`NativeFfi`/`Process` inside a dependency | `UnapprovedGrant` at link time | Approve the capability explicitly in root `workspace.arcl`; transitive grants never auto-approve. |

## What Core `.arcl` Intentionally Omits

By design (Terraform provider model), core `.arcl`, `core/sys`, `core/kernel`, and `compiler` contain **zero** domain knowledge:

- No hardcoded bolts, threads, bearings, gears, steel profiles, pipes, or PCB footprints.
- No hardcoded ISO, ASME, IPC, NASA, or TCVN tables or enums in the compiler.
- No ambient filesystem, network, clock, or randomness calls inside `.arcl`.
- No mutable variables, `return` statements, explicit lifetimes, borrow checking, or opaque proc macros.
- No OOP inheritance hierarchies or global singletons (use `trait` + `layer` + `needs`/`provide`).
- No built-in "CAD engine" or "EDA engine" inside `compiler` — every format codec lives in a leaf `pkg/*` crate.
