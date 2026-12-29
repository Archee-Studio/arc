---
id: syntax
version: 0.1.0
owns: [compiler/src/front/syntax, compiler/src/front/check, compiler/src/mid/eval, docs/lang/grammar.md]
topics: [syntax, terraform-model, rust, blood, units, tolerances, topo-id, quantifiers, layers, provenance, proofs]
---

# `.arcl` 0.1.0 Syntax Reference

Core `.arcl` follows the **Terraform Provider Model** for physical hardware: the core language knows zero domain nouns (no bolts, PCBs, gears, turbines, steel beams, or ISO/TCVN tables). Every physical catalog, standard, and view enters through `std/norms/*` / `engines/*` packages and lexical `layer`/`provide` blocks.

## Keyword Budget (46 Core Keywords, Zero Domain Nouns)

- **Core 40:** `arcl`, `use`, `as`, `pub`, `package`, `workspace`, `part`, `port`, `fn`, `type`, `enum`, `trait`, `layer`, `let`, `solve`, `eq`, `rel`, `join`, `connect`, `invariant`, `prop`, `spec`, `test`, `requires`, `ensures`, `needs`, `provide`, `if`, `else`, `match`, `for`, `in`, `where`, `self`, `given`, `measured`, `assumed`, `per`, `true`, `false`.
- **6 General Additions:** `unit` (package unit alias), `forall`, `exists` (quantifiers), `case` (load-case blocks), `minimize`, `maximize` (optimization objectives).
- **Contextual / Attribute Forms (zero new reserved words):** `on`, `guess`, `within`, `decreases`, `proof`, `expect_fail`, `sweep`, `at`, `step`, `@budget(...)`, `@deprecated(...)`, `@note(...)`.

## Language Surface (`0.1.0`)

### A. Lexer & Literal Ergonomics (`compiler/src/front/syntax`)
- **Comments engineering (line-local only, no `/* */`):** `//` trivia (invisible to `green_hash`/`seal_id`), `///` outer item doc-comments (`arc show --docs`, LSP hover, dossiers; `////` stays trivia), `//!` inner module doc-comments (`arc map --docs`). Engineering rationales belong in checked `given`/`measured`/`assumed`/`per` origins, not dead comments.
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
- Package-defined unit aliases (`pub unit bar = 1e5 Pa`, `pub unit mil = 25.4 um`).
- Generic `part` and `fn` type parameters (`fn clamp<Q>(val: Q, lo: Q, hi: Q) -> Q`) and associated trait types/default methods.
- Struct/part spread (`Inducer { tip_dia: 124 mm, ..baseline }`), field-init shorthand, tuple/record destructuring (`let { voltage, current } = rail_28v`), inline expression blocks, and `match` range patterns & guards (`..2300 => .Laminar`, `2300..=4000 => .Transitional`).
- Layer composition (`provide { Water20C + Cnc5Axis + IsoDrawing } { ... }`) and `standards { TCVN 5575 = "2012" }` edition pins + `views { ... }` recipes in `workspace.arcl`/`package.arcl`.

### C. Equations, Multi-Physics Nets & Load Cases (`compiler/src/front/syntax`, `compiler/src/front/check`, `compiler/src/mid/eval`, `compiler/src/back/solve`)
- Unit-checked `as` casts (`p_discharge as bar`, `t_wall as in`).
- Solver hints & objectives: `solve mach: Ratio in 1.0..5.0 guess 2.2`, `eq f(x) == 0 within 1e-9 Pa`, `minimize total_mass where sf >= 1.5`.
- Differential & AD builtins (`d(x)/dt`, `grad(expr, var)`, `margin(expr)`, `stackup.worst_case()`, `stackup.rss(sigma: 3)`).
- Multi-branch conservation `connect header -> [b1, b2, b3]`, spatial part placement `join a on host { ... }` / `join a in host { ... }` / `join a, b, c`, port array indexing/slicing (`mcu.spi[0..4] -> imu.spi[0..4]`), `case MaxQ { ... }` load-case blocks, and `sweep wall_t in 2 mm..8 mm step 0.5 mm`.

### D. Provenance, Quantifiers & Formal Verification (`compiler/src/front/syntax`, `compiler/src/front/provenance`, `compiler/src/front/check`, `compiler/src/back/prove`, `compiler/src/front/lint`)
- Multi-citation `per ["NASA-STD-5012B:2019#4.2", "ASME BPVC VIII-1:2023#UG-27"]`, digest-pinned `per "..." @ blake3("...")`, and structured provenance metadata (`measured "..." (n: 12, sigma: 0.008 mm)`, `assumed "..." (until: "CDR", owner: "propulsion")`).
- Universal & existential quantifiers (`forall b in bolts { b.preload >= 18 kN }`, `exists p in paths { ... }`).
- Ghost proof bindings (`proof let ...`), explicit termination (`decreases n`), and negative test assertions (`test "overload" expect_fail { ... }`).
- Declarative `rewrite.arcl` rules and `@deprecated` migration hooks for `arc rewrite --apply`.

### E. Mechanical Tolerances & GD&T Annotations (Core Primitives + `std/norms/{iso,asme}` / `engines/paper` / `engines/cad/src/mcad`)
- **Dimensional tolerances** compiling to exact `Interval<Q>`: symmetric (`40 mm +- 0.05 mm`, `10 kOhm +- 1%`), asymmetric/bilateral (`40 mm (+0.025 / -0.000 mm)`), limit (`39.975..=40.025 mm`), ISO 286 fits (`40 mm @ H7/k6 per "ISO 286-2:2010#Table-1"`), general tolerance layers (`provide { Iso2768mK }`), and stackup modes (`.worst_case()`, `.rss(sigma: 3)`).
- **GD&T feature-control frames** (ASME Y14.5-2018 / ISO 1101:2017) built from `#anchor` `TopoId`s + `rel` + `per`: datums (`datum A = housing#base_face`), form (`flatness`, `cylindricity`), profile (`profile_surface`), orientation (`perpendicularity`, `parallelism`), location (`position` with `.MMC`/`.LMC`/`.RFS` bonus tolerance & `.Projected`), runout (`circular_runout`, `total_runout`), and surface finish (`shaft#journal @ Ra(0.4 um) per "ISO 21920-1:2021"`).
- **Zero compiler hardcoding:** `std/norms/iso` and `std/norms/asme` own fit deviation tables and GD&T frame semantics; `engines/paper` emits feature-control frames and datum flags onto SVG/DXF sheets; `engines/cad/src/mcad` carries AP242 PMI tags.
