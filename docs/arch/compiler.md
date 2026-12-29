---
id: compiler
version: 0.1.0
owns: [compiler/*]
topics: [pipeline, store, query, red-green, cache-key, views, wasm, cli, solve, prove, provenance]
---

# Compiler (`compiler/`)

12 pure compiler crates that turn `.arcl` files into immutable `Air<Solved>` and core compiled views. Zero `pkg/*` dependencies, zero engineering standards, zero domain catalogs, and zero ambient I/O. The host facade `arc-api` sits outside `compiler/` in `sdk/api/`.

## Pipeline & Canonical Owners (12 Pure Crates)

| Stage | Crate | Owns | Precedent |
| --- | --- | --- | --- |
| 1. Syntax | `compiler/syntax` | Lexer, lossless Green/Red CST, Pratt parser, formatter | [Roslyn](https://learn.microsoft.com/en-us/dotnet/csharp/roslyn-sdk/) |
| 2. Store & Query | `compiler/session` | `~/.cache/arc/0.1.0/` BLAKE3 store, `Stage<R>` red-green early cutoff | [Salsa](https://salsa-rs.github.io/salsa/), [Blood](https://github.com/anomalyco/blood) |
| 3. Provenance | `compiler/provenance` | `given`/`measured`/`assumed`/`per` `NormRef` DAG, `0x15` codec | [W3C PROV](https://www.w3.org/TR/prov-dm/), [RFC 5141](https://www.rfc-editor.org/rfc/rfc5141) |
| 4. Resolve & Check | `compiler/resolve`, `compiler/check` | Symbols, ports, recursive termination, SI-8, refinements, `needs`/`provide` | [Flux](https://arxiv.org/abs/2207.04034), [Koka](https://dl.acm.org/doi/10.1145/3473576) |
| 5. Eval & Air | `compiler/eval`, `compiler/air` | Evaluate & lower checked HIR -> sealed `Air<Unit>` (`.air` 0.1.0) | [MLIR Bytecode](https://mlir.llvm.org/docs/BytecodeFormat/) |
| 6. Link | `compiler/link` | Hot-Tier linking, port conservation nets, ICF -> `Air<Linked>` | [ThinLTO](https://research.google/pubs/thinlto-scalable-and-incremental-lto/), [mold](https://github.com/rui314/mold) |
| 7. Solve & Sim | `compiler/solve` + `pkg/*` | BLT causalization, 2D `gcs`, optimization (`opt`), Monte Carlo stackup (`stackup_mc`), multi-physics fixed point -> `Air<Solved>` | [Rumoca](https://arxiv.org/abs/2606.14998) |
| 8. Prove & Lint | `compiler/prove`, `compiler/lint` | Interval B&B (`bnb`), worst-case corners (`corners`), SAT (`sat`), `VerificationCertificate`, Lean 4 export (`lean4`); static rules (`ARC-L001`..`ARC-L007`), rewrites, ratchets | [egglog](https://arxiv.org/abs/2304.04332), [Lean 4](https://lean-lang.org/) |
| 9. Emit & Drive | `compiler/emit` (downstream: `sdk/api`, `cli`) | Core compiled views (`ir`, `bom`, `dossier_model`, `dossier_typst`, `dossier_latex`, `wat`); `sdk/api` and `cli` compose `pkg/*` CAD/CAM/ECAD/robotics/sim/BIM writers | — |

## Query & Cache Soundness

- Every stage takes a canonical input struct + tracked `R: Reads`; every read and absence enters a length-framed, variant-tagged 256-bit BLAKE3 `CacheKey`.
- One external cache (`~/.cache/arc/0.1.0/ws/<key>/`, overridable via `ARC_CACHE_DIR`) with oldest-first pruning; zero sidecar caches.
- Dual WASM: compiler-in-WASM via `sys/fs` `MemFs`, and design-as-WASM via `arc build --emit wasm`.

## CLI Surface (`cli`)

- **Project:** `arc new`, `arc load`, `arc pkg`, `arc cache`, `arc fmt`, `arc doc`
- **Verify:** `arc check`, `arc test`, `arc prove`, `arc verify`, `arc lint`, `arc rewrite`
- **Build & Inspect:** `arc build [--emit ...]`, `arc playground`, `arc map`, `arc show`, `arc diff`, `arc import`, `arc export`, `arc lsp`, `arc mcp`
