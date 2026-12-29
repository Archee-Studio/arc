---
id: sys
version: 0.1.0
owns: [sys/fs, sys/io, sys/mem, sys/hw]
topics: [sys, fs, memfs, nativefs, overlayfs, tracked-fs, io, wire, aligned, diag, arena, slotmap, interner, soa, hw, simd, gpu]
---

# System Substrate (`sys/`)

`sys/` is separate from `std/`. `std/` is pure `.arcl` library code; `sys/` is the privileged Rust/Blood host and hardware substrate powering `kernel/`, `compiler/`, and granted `pkg/*` backends across native OS, WASI, and `wasm32`.

## Crates

| Crate | Path | Owns |
| --- | --- | --- |
| `arc-sys-fs` | `sys/fs` | `Fs` trait, path-escaped `NativeFs`, `MemFs`, `OverlayFs` with whiteouts, `TrackedFs` (`arc.sys.fs.trace.0.1.0` 256-bit BLAKE3 over reads + absences) |
| `arc-sys-io` | `sys/io` | Zero-copy 8B `AlignedView<'a>`, canonical LE `WireReader`/`WireWriter` (`-0.0` normalized), structured `DiagSink` |
| `arc-sys-mem` | `sys/mem` | Typed `Arena<T>` + `Id<T>`, generational `SlotMap<T>`, flat-buffer `Interner` + `Sym(u32)`, `SoaVec3`/`SoaScalar` |
| `arc-sys-hw` | `sys/hw` | `HwProfile` (`Neon`, `Avx2`, `WasmSimd128`, `Scalar`), deterministic ordered thread pool (`DeterministicPool`), `GpuDevice` capability trait |

## Laws

- Zero Arc dependencies in `sys/`; `kernel/` may depend only on `sys/mem` and `sys/hw`.
- `unsafe_code = "forbid"` workspace-wide by default; any future `unsafe` requires an isolated audited module with measured benchmark proof.
- Zero ambient environment reads inside `sys/`; every root path and capability passes explicitly from `compiler/session`.
