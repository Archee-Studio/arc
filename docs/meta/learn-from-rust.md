---
id: learn-from-rust
version: 0.1.0
owns: [Cargo.toml]
topics: [rust, no_std, lowering, traits, monomorphization, lockfile, diagnostics]
---

# What Arc Takes from Rust

Reference: [rustc-dev-guide](https://rustc-dev-guide.rust-lang.org/), [Cargo](https://doc.rust-lang.org/cargo/), [Salsa](https://salsa-rs.github.io/salsa/).

## Adopt

1. **`no_std`-style platform layering:** `core/kernel` and `compiler` execute zero OS syscalls directly; host I/O sits behind `core/sys` traits so native and `wasm32` share one codebase.
2. **Strict IR lowering (`AST -> HIR -> Air<Unit|Linked|Solved> -> Views`):** surface sugar never leaks into solvers; target handles never leak into types.
3. **Coherent traits & static monomorphization:** domain behavior attaches via typed `port`s, `trait`s, and `layer`s resolved statically before numerical hot loops—zero string-keyed bags.
4. **Deterministic lockfiles (`Arc.lock`) & integrated CLI:** reproducible offline-first resolution without external tool sprawl.
5. **Span-precise diagnostics with causal blame:** every error names the span, SI-8 dims/tolerances, and `given`/`measured`/`assumed`/`per` provenance chain.

## Do Not Copy

- Explicit lifetimes or borrow syntax in `.arcl` (values and equations are pure and immutable).
- Coarse crate-only recompilation units (use fine-grained `compiler/src/front/cache` + `.air` Hot-Tier seals).
- Opaque procedural macros and $2^N$ boolean feature-flag matrices (use pure typed `part`s and `provide` layers).
