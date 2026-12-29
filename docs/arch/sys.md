---
id: sys
version: 0.1.0
owns: [core/sys]
topics: [sys, fs, memfs, nativefs, io, json, hash, xml, wire, diag]
---

# System Substrate (`core/sys`, `arc-sys`)

`core/sys` is separate from `std/`. `std/` is pure `.arcl` library code; `core/sys` (`arc-sys`) is the privileged Rust host and hardware substrate powering `core/kernel`, `compiler`, and `pkg/*` across native OS, WASI, and `wasm32`.

## Modules

| Module | Path | Owns |
| --- | --- | --- |
| `fs` | `core/sys/src/fs` | `Fs` trait, path-escaped `NativeFs`, `MemFs`, `normalize_path` |
| `io` | `core/sys/src/io` | Canonical `json` codec/parser, `hash`, `xml`, canonical LE `WireReader`/`WireWriter` (`-0.0` normalized), structured `DiagSink` |

## Laws

- Zero Arc dependencies in `core/sys`; it is the bottom crate of the 11-crate workspace DAG.
- `unsafe_code = "forbid"` workspace-wide by default; any future `unsafe` requires an isolated audited module with measured benchmark proof.
- Zero ambient environment reads inside `core/sys`; every root path and capability passes explicitly from `compiler/src/front/cache`.
