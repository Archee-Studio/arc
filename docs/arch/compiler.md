---
id: compiler
version: 0.1.0
owns: [compiler]
topics: [pipeline, store, query, red-green, cache-key, views, wasm, cli, solve, prove, provenance]
---

# Compiler (`compiler`, `arc-compiler`)

One pure compiler crate (`arc-compiler`) organized into `front/`, `mid/`, and `back/` stages that turn `.arcl` files into immutable `Air<Solved>` and core compiled views. Zero `engines/*` dependencies, zero engineering standards, zero domain catalogs, and zero ambient I/O. The unified host facade and client bindings sit outside `compiler` in `sdk/rust` (`arc-sdk`).

## Pipeline & Canonical Modules (`front/`, `mid/`, `back/`)

| Stage | Module | Owns | Precedent |
| --- | --- | --- | --- |
| 1. Syntax | `compiler/src/front/syntax` | Lexer, lossless Green/Red CST, Pratt parser, formatter | [Roslyn](https://learn.microsoft.com/en-us/dotnet/csharp/roslyn-sdk/) |
| 2. Store & Query | `compiler/src/front/cache` (re-exported as `session`) | `~/.cache/arc/0.1.0/` BLAKE3 store, `Stage<R>` red-green early cutoff | [Salsa](https://salsa-rs.github.io/salsa/), [Blood](https://github.com/anomalyco/blood) |
| 3. Provenance | `compiler/src/front/provenance` | `given`/`measured`/`assumed`/`per` `NormRef` DAG, `0x15` codec | [W3C PROV](https://www.w3.org/TR/prov-dm/), [RFC 5141](https://www.rfc-editor.org/rfc/rfc5141) |
| 4. Resolve & Check | `compiler/src/front/resolve`, `compiler/src/front/check` | Symbols, ports, recursive termination, SI-8, refinements, `needs`/`provide` | [Flux](https://arxiv.org/abs/2207.04034), [Koka](https://dl.acm.org/doi/10.1145/3473576) |
| 5. Lint | `compiler/src/front/lint` | Static rules (`ARC-L001`..`ARC-L008`), rewrites, ratchets | — |
| 6. Eval & Air | `compiler/src/mid/eval`, `compiler/src/mid/air` | Evaluate & lower checked HIR -> sealed `Air<Unit>` (`.air` 0.1.0) | [MLIR Bytecode](https://mlir.llvm.org/docs/BytecodeFormat/) |
| 7. Link | `compiler/src/mid/link` | Hot-Tier linking, port conservation nets, ICF -> `Air<Linked>` | [ThinLTO](https://research.google/pubs/thinlto-scalable-and-incremental-lto/), [mold](https://github.com/rui314/mold) |
| 8. Solve & Sim | `compiler/src/back/solve` (+ `engines/sim`) | BLT causalization, 2D `gcs`, optimization (`opt`), Monte Carlo stackup (`stackup_mc`), multi-physics fixed point -> `Air<Solved>` | [Rumoca](https://arxiv.org/abs/2606.14998) |
| 9. Prove | `compiler/src/back/prove` | Interval B&B (`bnb`), worst-case corners (`corners`), SAT (`sat`), `VerificationCertificate`, Lean 4 export (`lean4`) | [egglog](https://arxiv.org/abs/2304.04332), [Lean 4](https://lean-lang.org/) |
| 10. Emit & Drive | `compiler/src/back/emit` (downstream: `sdk/rust`, `cli/arc`) | Core compiled views (`ir`, `bom`, `dossier_model`, `dossier_typst`, `dossier_latex`, `wat`) and `capability.rs`; `sdk/rust` and `cli/arc` compose `engines/*` writers | — |

## Query & Cache Soundness

- Every stage takes a canonical input struct + tracked `R: Reads`; every read and absence enters a length-framed, variant-tagged 256-bit BLAKE3 `CacheKey`.
- One external cache (`~/.cache/arc/0.1.0/ws/<key>/`, overridable via `ARC_CACHE_DIR`) with oldest-first pruning; zero sidecar caches.
- Dual WASM: compiler-in-WASM via `core/sys/src/fs` `MemFs`, and design-as-WASM via `arc build --emit wasm`.

## CLI Surface (`cli/arc`, `cli/dev`)

- **Project:** `arc new`, `arc load`, `arc pkg`, `arc cache`, `arc fmt`, `arc doc`
- **Verify:** `arc check`, `arc test`, `arc prove`, `arc verify`, `arc lint`, `arc rewrite`
- **Build & Inspect:** `arc build [--emit ...]`, `arc gate`, `arc playground`, `arc map`, `arc show`, `arc diff`, `arc import`, `arc export`, `arc lsp`, `arc mcp`
- **Dev tooling (`cli/dev`):** `arc-dev audit-size --staged`, `gen-sig`, `check-docs`, `check-examples`
