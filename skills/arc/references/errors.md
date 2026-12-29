# Arc Error & Diagnostic Reference

Use `arc check --explain ARC-L00X` for inline explanations. Default lint level is `warn`; `--strict-release` and `--strict-assumptions` promote `ARC-L002` and `ARC-L003` to `error`.

## Lint Codes (`ARC-L001`..`ARC-L007`)

| Code | Raised when | Fix |
| --- | --- | --- |
| `ARC-L001` | File omits the `arcl 0.1.0` language header (`MissingHeader`) | Add `arcl 0.1.0` on line 1. |
| `ARC-L002` | Declaration, param, or invariant uses `assumed "..."` provenance (`UnsettledAssumption`) | Replace with `given`, `measured`, or dated `per`; or run `arc check --fix --binding NAME --origin ORIGIN`. |
| `ARC-L003` | `per "..."` lacks an edition year, is malformed, or conflicts with an earlier edition of the same standard family in the file (`UndatedNormCitation`) | Use `<BODY> <CODE>:<YYYY>#<CLAUSE>` (e.g. `per "ISO 286-2:2010#Table-1"`) or `arc check --fix --body B --code C --edition YEAR`. |
| `ARC-L004` | Private `let` or assignment binding is never referenced in scope (`UnusedPrivateBinding`) | Reference it in an `eq`/`invariant`/`connect`, remove it, or prefix with `_`. |
| `ARC-L005` | Same port pair is connected more than once inside a part or test (`DuplicateConnection`) | Remove the duplicate `connect a -> b` statement. |
| `ARC-L006` | `solve` unknown lacks an `in lo..hi` domain bound, lacks any `eq`/`rel`/`invariant` reference, or both (`UnconstrainedSolveVar`) | Add both a domain bound (`in lo..hi`) and a referencing constraint, or remove the `solve` variable. |
| `ARC-L007` | `invariant`, `prop`, or `spec` contains an empty constraint block (`EmptyInvariantBlock`) | Add at least one boolean constraint expression inside the block. |

## `CheckError` (`compiler/src/front/check`)

| Code | Raised when | Fix |
| --- | --- | --- |
| `Parse` | Lexer or parser error in `.arcl` source | Fix syntax near reported span; check matching braces, `arcl 0.1.0`, and operators. |
| `DuplicateSymbol` | Two declarations share the same name in one scope | Rename one declaration or split into separate modules. |
| `UnresolvedSymbol` | Identifier, part, port, or layer cannot be found | Add `use` import, check spelling, or define the symbol. |
| `UnguardedRecursion` | Recursive `part` calls itself unconditionally | Guard the recursive instantiation with `if cond { ... }`. |
| `NonDecreasingRecursion` | Recursive call does not strictly decrease its measure parameter | Pass a strictly smaller count/size (e.g. `stages: stages - 1`). |
| `UnknownType` | Referenced type name is undefined | Import or declare the type, or use a built-in SI-8 type alias. |
| `UnknownUnit` | Unit token or expression fails to parse | Use SI-8 unit symbols (`m`, `mm`, `kg`, `s`, `Pa`, `MPa`, `Nm`, `K`, `rad/s`, `Ohm`, `H`). |
| `DimensionMismatch` | Binary/comparison op combines incompatible SI-8 dimensions | Align dimensions (e.g. divide tip speed by `1 rad`; multiply torque shear by `1 rad`). |
| `TypeMismatch` | Expression type does not match annotation, contract, or return type | Fix expression type or update the annotation. |
| `InvalidPortDomain` | Port `domain` is not a recognized physical domain | Use `Mechanical`, `Fluid`, `Thermal`, `Electrical`, or `Signal`. |
| `InvalidPortDirection` | Port `direction`/`dir` is unrecognized | Use `In`, `Out`, or `Bidirectional` (aliases: `inlet`, `outlet`, `inout`, `bidi`). |
| `InvalidPortConnection` | `connect a -> b` fails port compatibility checks | Verify both endpoints exist, share domain & SI-8 dims, and have compatible directions. |
| `InvalidNormRef` | Normative citation string fails RFC-5141 `NormRef` parsing | Use `<BODY> <CODE>:<EDITION>#<CLAUSE>`. |
| `Provenance` | Invalid provenance metadata or origin expression | Supply a valid string or `NormRef` expression for the origin. |
| `Air` | Lowering checked HIR into `.air 0.1.0` failed | Inspect preceding diagnostics and re-run `arc check`. |

## `UnitError` (`core/kernel/src/units`)

| Code | Raised when | Fix |
| --- | --- | --- |
| `DimOverflow` | SI-8 dimension exponent overflows `i16` | Simplify or restructure intermediate powers. |
| `NonExactRoot` | Root `n` does not evenly divide fixed-point `DIM_STEP = 6` exponent | Ensure the dimension exponent is divisible by `n`. |
| `ZeroExponentDenominator` | Rational exponent denominator is `0` | Use a non-zero denominator in unit exponents. |
| `DimensionMismatch` | Expected and actual `Dims` differ | Convert or fix formula units. |
| `AffineAdd` | Adding two affine quantities (e.g. `20 degC + 10 degC`) | Subtract to compute a delta, or use absolute `K`. |
| `AffineMulDiv` | Multiplying, dividing, or exponentiating an affine quantity | Convert to absolute `K` first. |
| `MixedAffineLinear` | Mixing affine and linear quantities of the same dimension | Keep absolute scale and difference quantities separate. |
| `ParseError` | Invalid syntax inside unit expression string | Fix unit token spelling, spacing, or parentheses. |
| `NonFiniteValue` | `NaN` or `Inf` scalar value | Guard division by zero and out-of-range inputs. |

## `LinkError` (`compiler/src/mid/link`)

| Code | Raised when | Fix |
| --- | --- | --- |
| `Air` | `.air` binary failed decoding or phase check | Re-run `arc check` to regenerate valid `Air<Unit>`. |
| `EmptyWorkspace` | Link invoked with zero packages | Add at least one package unit. |
| `DuplicatePackage` | Two units declare the same package name | Rename one package or deduplicate inputs. |
| `MissingDependency` | Declared dep is absent from link set | Include the dependency unit or add it to `workspace.arcl`. |
| `VersionConflict` | Found dep version is below required SemVer | Align dependency versions (`0.1.0` SemVer rules). |
| `SealMismatch` | Dependent `seal_id` differs from linked artifact seal | Rebuild dependent units against the updated interface seal. |
| `UnknownGrantBits` | Package requests unrecognized capability bitmask | Use only known grants (`FsRead`, `FsWrite`, `GpuCompute`, `NativeFfi`, `Process`). |
| `UnapprovedGrant` | Package requests a capability not approved in root `workspace.arcl` | Approve it explicitly in root `workspace.arcl` or remove the requirement. |
| `MissingEffectProvider` | `needs` service has no matching `provide` layer in scope | Wrap the instantiation in `provide { Layer } { ... }`. |
| `AmbiguousEffectProvider` | Multiple providers satisfy the same `needs` service | Narrow `provide` scope so exactly one layer applies. |
| `UnknownConnectionPackage` | Cross-package connection names an absent package | Check package name and link inputs. |
| `UnknownPort` | Connection references a missing port on a package | Check exported port name with `arc show --ports`. |
| `PortDomainMismatch` | Connected ports belong to different physical domains | Connect only matching domains (`Fluid` to `Fluid`, etc.). |
| `PortDimensionMismatch` | Connected ports differ in SI-8 `effort` or `flow` dims | Align port effort/flow type signatures. |
| `PortDirectionMismatch` | Incompatible directions (e.g. `Out` to `Out`) | Connect `Out` -> `In` or use `Bidirectional`. |
| `InvalidPortTolerance` | Port tolerance interval is inverted or non-finite | Ensure `lo <= hi` and finite bounds. |
| `UnconnectedRequiredPort` | Required port has no connection in the linked net | Wire the port or mark `required: false`. |

## CLI JSON Envelopes & Exit Codes

- **Diagnostics (`--format=json` / `--json`):**
  - Per-diagnostic object: `{"severity":"error|warning|note|help","code":"...","message":"...","span":{"file":"...","line":1,"col":1}|null}`
  - Usage/host error envelope: `{"ok":false,"exit_code":2,"error":"..."}`
  - `arc check --json` ok: `{"ok":true,"units":[{"file":"...","ok":true,"package":"...","air_version":"0.1.0","seal_id":"...","body_id":"...","file_digest":"...","symbols":N,"parts":N,"ports":N,"lint_errors":0,"lint_warnings":N}]}`
  - `arc check --json`: `{"ok":true,"units":[...],"errors":0,"warnings":N,"ratchet_ok":true,"findings":[{"file":"...","line":N,"col":N,"rule":"ARC-L00X","severity":"warning|error","message":"..."}]}`

| Exit Code | Meaning |
| --- | --- |
| `0` | Success (all checks, proofs, tests, and strict lints passed). |
| `1` | Engineering or compiler failure (`Check`, `Syntax`, `Air`, `Link`, `Lint`, `Eval`, `Solve`, `Emit`, `Prove`, `Rewrite`, `Unit`, `Provenance`, codec failure, test failure, `--check` drift). |
| `2` | CLI usage error, missing file, `core/sys/src/fs` path escape, `Pkg`/`Store`/`Fs`/`Core` error, lockfile drift under `--locked`/`--frozen`, or host I/O error. |
