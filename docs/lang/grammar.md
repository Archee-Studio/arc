---
id: grammar
version: 0.1.0
owns: [compiler/src/front/syntax, .arcl]
topics: [syntax, keywords, ebnf, part, port, fn, unknown, join, require, test, per, needs, provide]
---

# `.arcl` Grammar

One unified source extension (`.arcl`, including `package.arcl` and `workspace.arcl`), zero domain keywords, Rust/Blood ergonomics, and Verus/Dafny/Lean dual-track verification ([Verus](https://arxiv.org/abs/2303.05491), [Programmable PBT](https://arxiv.org/abs/2602.18545)).

## Words

| Group | Words |
| --- | --- |
| Names | `use`, `pub` |
| Declarations | `part`, `fn`, `type`, `enum`, `trait`, `layer`, `port` |
| Bindings | `let`, `join` |
| Rules & surroundings | `require`, `needs`, `provide`, `test` |
| Control | `if`, `else`, `match`, `for`, `in`, `self` |
| Origin & literals | `per`, `true`, `false` |

`package` and `workspace` open a manifest only as the first item of `package.arcl` or `workspace.arcl`, `given`, `measured` and `assumed` are origins only right after `per`, and `on` places a join. All of them are ordinary names elsewhere. The `edition` in `package.arcl` names the language edition; a file on its own uses the current one.

Operators match Rust/Blood: `&&`, `||`, `!`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, `/`, `^`, `..`, `..=`, `->`, `=>`, `|>`, `@` (fit), `+-` (tolerance).

## Core EBNF

```text
file           := package_decl | workspace_decl | item*
item           := use_decl | attr* pub? (part_decl | port_decl | fn_decl | type_decl
                | enum_decl | trait_decl | layer_decl) | test_decl
use_decl       := "use" path ("." "{" IDENT ("," IDENT)* ","? "}")?
part_decl      := "part" IDENT ("(" param_list? ")")? header "{" part_member* "}"
fn_decl        := "fn" IDENT "(" param_list? ")" ("->" type_expr)? header "{" stmt* expr "}"
header         := (needs | require | origin)*
needs          := "needs" "{" path ("," path)* "}"
require        := "require" expr origin? ("," STRING)?
part_member    := "let"? IDENT (":" type_expr)? "=" expr origin?
                | IDENT ":" type_expr ("in" expr)?
                | "port" IDENT ":" path ("(" arg_list? ")")?
                | "join" expr ("," expr)* (("on" | "in") expr ("," expr)*)? ("{" join_opt* "}")?
                | require
                | "provide" "{" path ("," path)* "}" "{" part_member* "}"
                | "if" expr "{" part_member* "}" ("else" "{" part_member* "}")?
                | "for" IDENT "in" expr "{" part_member* "}"
type_decl      := "type" IDENT "=" (type_expr ("require" expr)? | quantity)
enum_decl      := "enum" IDENT "{" IDENT ("," IDENT)* ","? "}"
trait_decl     := "trait" IDENT "{" trait_field* "}"
layer_decl     := "layer" IDENT ":" path "{" binding* "}"
test_decl      := "test" STRING ("(" test_input ("," test_input)* ")")? header "{" stmt* expr? "}"
test_input     := IDENT ":" type_expr ("in" expr)?
origin         := "per" (STRING | expr | "[" (STRING | expr) ("," (STRING | expr))* "]"
                | ("given" | "measured" | "assumed") "(" STRING ("," IDENT ":" expr)* ")")
```

## Key Semantics

- **`require`:** in a header it is a condition on the inputs, or a promise when it names `result`. In a body it is a rule of the part.
- **Tests with inputs:** `test "x" (a: Length in 1 mm..5 mm) { ... }` runs on generated values in `arc test` and is proved by intervals in `arc prove`. A test that ends in an expression passes when it is true.
- **`needs` and `provide`:** a part or fn lists the traits it reads and reads them by trait name, `FluidEnv.density`. Whoever uses it provides a layer or lists the same trait. A missing layer is a check error at the caller that names the layers that fit. The nearest `provide` wins.
- **Unknowns:** a member with a type and no value is an unknown: `wall: Length in 2 mm..40 mm` with `require p * r / wall == 160 MPa`. It needs a range and as many `require a == b` equations as unknowns, and exactly one value in the range may fit. Otherwise the build stops and says why. Whole numbers are not solved.
- **`join`:** `join a, b` connects ports pair by pair along the list, `join a on b` and `join a in b` place parts.
- **Recursive & higher-order `part`:** `part` instantiates itself under `if`/`else` and accepts `part(...)` parameters.
- **Provenance (`per`):** follows any value, rule or declaration: `per "ISO 286-2:2010#Table-1"`, `per tcvn_5575_2012.clause("7.4.1")`, `per given("cycle deck rev 4")`, `per measured("rig 12", n: 5)`, `per assumed("until CDR")`.
- **Physical literals:** `42 kg/s`, `28 MPa`, `10 kOhm +- 1%`, `40 mm @ H7/k6`, `38..46 kg/s`, `15 MPa * m^(1/2)`.
