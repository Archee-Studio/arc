---
id: syntax
version: 0.1.0
owns: [compiler/src/front/syntax, compiler/src/front/check, compiler/src/mid/eval, docs/lang/grammar.md]
topics: [syntax, terraform-model, rust, blood, units, tolerances, topo-id, quantifiers, layers, provenance, proofs]
---

# `.arcl` Syntax Reference

Core `.arcl` follows the **Terraform Provider Model** for physical hardware: the core language knows zero domain nouns (no bolts, PCBs, gears, turbines, steel beams, or ISO/TCVN tables). Every physical catalog, standard, and view enters through `std/norms/*` / `pkg/*` packages and lexical `layer`/`provide` blocks.

## Words (Zero Domain Nouns)

`use pub | part fn type enum trait layer port | let join | require needs provide test | if else match for in self | per true false`

[grammar.md](grammar.md) holds the shapes. `on`, `given`, `measured`, `assumed`, `package` and `workspace` mean something in one position only and stay free as names. `@budget(...)`, `@deprecated(...)` and `@note(...)` are attributes.

## Language Surface

### A. Lexer & Literal Ergonomics (`compiler/src/front/syntax`)
- **Comments engineering (line-local only, no `/* */`):** `//` trivia (invisible to `green_hash`/`seal_id`), `///` outer item doc-comments (`arc show --docs`, LSP hover, dossiers; `////` stays trivia), `//!` inner module doc-comments (`arc map --docs`). Engineering rationales belong in checked `per` origins, not dead comments.
- Newline-separated multi-line lists (Blood / Terraform HCL style): commas only required when two items share one line; parser still accepts optional commas, `arc fmt` omits trailing commas on multi-line lists.
- **Smart linear `0` & bidirectional inference:** bare `0` unifies with any linear SI-8 dimension (`back = 0`, `torque >= 0`, `force: Force = 0`) while strictly rejecting bare `0` on affine temperatures (`degC`/`degF`) and rejecting non-zero unitless numbers (`40` needs a unit). Bidirectional `.Variant`, `let` SI-8 type inference, and factored unit suffixes (`38..46 kg/s`, `[[0, 0], [60, 0]] mm`).
- Underscore numeric literals (`1_000_000 Pa`, `0.000_195 Pa * s`, `0xFF_00`).
- Raw strings (`r"..."`) and Blood-style string interpolation (`"stage $i: $p_out"`).
- Structured doc-strings (`///` attached to declarations for `arc show --docs` and dossiers).
- Attributes (`@budget(splits: 4096, timeout: 2 s)`, `@deprecated("...", replace: ...)`).
- Asymmetric tolerances (`40 mm (+0.025 / -0.000 mm)`) alongside symmetric `+-` (`10 kOhm +- 1%`) and ISO fits (`40 mm @ H7/k6`).
- Persistent `TopoId` anchors (`housing#mating_face`, `bore#axis`).

### B. Declarations, Visibility & Terraform Provider Seam (`compiler/src/front/syntax`, `compiler/src/front/check`)
- `pub(pkg)` package-private visibility (excluded from `.air` `seal_id`) and `pub use` facade re-exports.
- Named quantities as units (`pub type bar = 1e5 Pa`, `pub type mil = 25.4 um`).
- Generic `part` and `fn` type parameters (`fn clamp<Q>(val: Q, lo: Q, hi: Q) -> Q`) and associated trait types/default methods.
- Struct/part spread (`Inducer { tip_dia: 124 mm, ..baseline }`), field-init shorthand, tuple/record destructuring (`let { voltage, current } = rail_28v`), inline expression blocks, and `match` range patterns & guards (`..2300 => .Laminar`, `2300..=4000 => .Transitional`).
- Layer composition (`provide { Water20C + Cnc5Axis + IsoDrawing } { ... }`) and `standards { TCVN 5575 = "2012" }` edition pins + `views { ... }` recipes in `workspace.arcl`/`package.arcl`.

### C. Equations, Multi-Physics Nets & Load Cases (`compiler/src/front/syntax`, `compiler/src/front/check`, `compiler/src/mid/eval`, `compiler/src/back/solve`)
- Unknowns are fields with no value: `mach: Ratio in 1.0..5.0` with `require area_ratio(mach) == 4.0`. One value in the range must fit, or the build stops and says why.
- Differential & AD builtins (`d(x)/dt`, `grad(expr, var)`, `margin(expr)`, `stackup.worst_case()`, `stackup.rss(sigma: 3)`).
- Conservation nets `join header, branch`, spatial part placement `join a on host { ... }` / `join a in host { ... }` / `join a, b, c`, and port array indexing (`join mcu.spi[0], imu.spi[0]`).

### D. Provenance, Quantifiers & Formal Verification (`compiler/src/front/syntax`, `compiler/src/front/provenance`, `compiler/src/front/check`, `compiler/src/back/prove`, `compiler/src/front/lint`)
- Multi-citation `per ["NASA-STD-5012B:2019#4.2", "ASME BPVC VIII-1:2023#UG-27"]`, digest-pinned `per "..." @ blake3("...")`, and structured provenance metadata (`per measured("...", n: 12, sigma: 0.008 mm)`, `per assumed("...", until: "CDR")`).
- Universal & existential quantifiers (`all(for b in bolts { b.preload >= 18 kN })`, `any(for p in paths { ... })`).
- Tests with inputs (`test "x" (d: Length in 2 mm..9 mm) { ... }`) run on generated values and are proved by intervals.
- Declarative `rewrite.arcl` rules and `@deprecated` migration hooks for `arc rewrite --apply`.

### E. Mechanical Tolerances & GD&T Annotations (Core Primitives + `std/norms/{iso,asme}` / `pkg/paper` / `pkg/cad/src/mcad`)
- **Dimensional tolerances** compiling to exact `Interval<Q>`: symmetric (`40 mm +- 0.05 mm`, `10 kOhm +- 1%`), asymmetric/bilateral (`40 mm (+0.025 / -0.000 mm)`), limit (`39.975..=40.025 mm`), ISO 286 fits (`40 mm @ H7/k6 per "ISO 286-2:2010#Table-1"`), general tolerance layers (`provide { Iso2768mK }`), and stackup modes (`.worst_case()`, `.rss(sigma: 3)`).
- **GD&T feature-control frames** (ASME Y14.5-2018 / ISO 1101:2017) built from `#anchor` `TopoId`s + `require` + `per`: datums (`datum A = housing#base_face`), form (`flatness`, `cylindricity`), profile (`profile_surface`), orientation (`perpendicularity`, `parallelism`), location (`position` with `.MMC`/`.LMC`/`.RFS` bonus tolerance & `.Projected`), runout (`circular_runout`, `total_runout`), and surface finish (`shaft#journal @ Ra(0.4 um) per "ISO 21920-1:2021"`).
- **Zero compiler hardcoding:** `std/norms/iso` and `std/norms/asme` own fit deviation tables and GD&T frame semantics; `pkg/paper` emits feature-control frames and datum flags onto SVG/DXF sheets; `pkg/cad/src/mcad` carries AP242 PMI tags.
