---
id: learn-from-blood
version: 0.1.0
owns: [mirror/blood/*]
topics: [blood, rust0-blood0-rust1, query-store, effects, needs, provide, grants, kaizen]
---

# What Arc Takes from Blood

Reference: [anomalyco/blood](https://github.com/anomalyco/blood) (`docs/invariants.md`, `compiler/README.md`).

## Adopt

1. **Strict layer separation:** `core/`, `compiler/`, `std/`, `engines/`, `sdk/`, `cli/`. All domain engines and file codecs live in `engines/`.
2. **One store & pure tracked queries:** `Stage<R>` over `R: Reads`, length-framed 256-bit BLAKE3 keys recording reads and absences, one external `~/.cache/arc/0.1.0/` store, zero sidecar caches.
3. **Compile-time `needs`/`provide` layers:** static zero-cost resolution for environments (`Water20C`, `MineralOilIsoVg46`), shops (`Cnc5Axis`), solver fidelity (`FemLinear`), compliance codes (`TcvnDrawing`), and `Fs`/`MemFs`.
4. **Data-in-language manifests & grants:** `package.arcl` and `workspace.arcl` with explicit root-approved `grants` (`caps: []` default).
5. **Built-in fuzzing, shrinking, replay tokens, and mechanical `kaizen` lints:** delete obsolete pre-1.0 paths cleanly instead of adding compat shims.

## Dual-Implementation Loop (`Rust 0 -> Blood 0 -> Rust 1`)

1. **Rust 0:** working, tested, clippy-clean baseline + benchmark.
2. **Blood 0 (`mirror/blood/`):** 1:1 mirrored clean-room implementation (`blood check && blood test && blood lint` with 0 findings) to expose allocations, double-probing, and API bloat.
3. **Rust 1:** production Rust folding every Blood 0 layout/algorithmic win back in and verified against Rust 0 metrics.

## Do Not Copy

- Self-hosting compiler (Arc is declarative; host stays Rust with `cadaver` C ABI bridge).
- Imperative CFG/SSA IR (Arc uses phased `.air`).
- General-purpose HTTP/SQL stdlib (Arc `engines/` and `std/` are physical engineering).
