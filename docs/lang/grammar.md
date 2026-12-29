---
id: grammar
version: 0.1.0
owns: [compiler/src/front/syntax, .arcl]
topics: [syntax, keywords, ebnf, part, port, fn, solve, eq, rel, connect, invariant, prop, spec, per, needs, provide]
---

# `.arcl` 0.1.0 Grammar

One unified source extension (`.arcl`, including `package.arcl` and `workspace.arcl`), zero domain keywords, Rust/Blood ergonomics, and Verus/Dafny/Lean dual-track verification ([Verus](https://arxiv.org/abs/2303.05491), [Programmable PBT](https://arxiv.org/abs/2602.18545)).

## Keywords

| Group | Keywords |
| --- | --- |
| Modules & manifests | `arcl`, `use`, `as`, `pub`, `package`, `workspace` |
| Declarations | `part`, `port`, `fn`, `type`, `enum`, `trait`, `layer` |
| Equations & relations | `let`, `solve`, `eq`, `rel`, `join`, `connect` |
| Verification & effects | `invariant`, `prop`, `spec`, `test`, `requires`, `ensures`, `needs`, `provide` |
| Pure control | `if`, `else`, `match`, `for`, `in`, `where`, `self` |
| Provenance & literals | `given`, `measured`, `assumed`, `per`, `true`, `false` |

Operators match Rust/Blood: `&&`, `||`, `!`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, `/`, `^`, `..`, `..=`, `->`, `=>`, `|>`, `@` (fit), `+-` (tolerance).

## Core EBNF

```text
file           := ("arcl" INT "." INT "." INT)? item*
item           := use_decl | package_decl | workspace_decl
                | pub? (part_decl | port_decl | fn_decl | type_decl | enum_decl
                      | trait_decl | layer_decl | invariant_decl | prop_decl
                      | spec_decl | test_decl)
use_decl       := "use" path ("as" IDENT | "." "{" use_item ("," use_item)* ","? "}")?
part_decl      := "part" IDENT "(" param_list? ")" needs_clause? contract* "{" part_member* "}"
part_member    := "let" IDENT (":" type_expr)? "=" expr origin?
                | "port" IDENT ":" path ("(" arg_list? ")")?
                | "solve" IDENT ":" type_expr ("in" expr)?
                | "eq" expr "==" expr | "rel" expr | "connect" path "->" path
                | "join" expr ("," expr)* (("on" | "in") expr ("," expr)*)? ("{" join_opt* "}")?
                | "invariant" expr origin? ("," STRING)?
                | "if" expr "{" part_member* "}" ("else" "{" part_member* "}")?
                | IDENT (":" type_expr)? "=" expr origin?
fn_decl        := "fn" IDENT "(" param_list? ")" ("->" type_expr)? needs_clause? contract* "{" expr "}"
type_decl      := "type" IDENT "=" type_expr ("where" expr)?
enum_decl      := "enum" IDENT "{" IDENT ("," IDENT)* ","? "}"
trait_decl     := "trait" IDENT "{" trait_field* "}"
layer_decl     := "layer" IDENT ":" path "{" binding* "}"
invariant_decl := "invariant" IDENT "(" param_list? ")" origin? "{" expr "}"
prop_decl      := "prop" IDENT "(" prop_param_list? ")" origin? "{" expr "}"
spec_decl      := "spec" IDENT origin? "{" origin? ("invariant" expr origin? ("," STRING)?)+ "}"
test_decl      := "test" STRING ("(" param_list? ")")? "{" stmt_or_expr* "}"
origin         := ("given" | "measured" | "assumed") STRING | "per" (STRING | expr)
```

## Key Semantics

- **Recursive & higher-order `part`:** `part` instantiates itself under `if`/`else` with a statically decreasing measure and accepts `part(...)` parameters.
- **Dual-track `prop`:** runs as seeded fuzzing + shrinking in `arc test` and as interval B&B / SMT / Lean4 proof in `arc prove`.
- **Normative provenance (`per`):** accepts RFC-5141 shorthand (`per "ISO 286-2:2010#Table-1"`) or typed `NormRef` (`per tcvn_5575_2012.clause("7.4.1")`) with zero hardcoded standard enums.
- **Physical literals:** `42 kg/s`, `28 MPa`, `10 kOhm +- 1%`, `40 mm @ H7/k6`, `38..46 kg/s`, `15 MPa * m^(1/2)`.
