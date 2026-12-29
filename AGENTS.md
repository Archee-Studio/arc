# Archee Arc

Arc compiles physical systems from one `.arcl 0.1.0` source of truth into verified IR (`.air 0.1.0`) and downstream engineering views (`2d`, `3d`, `cam`, `pcb`, `robot`, `cae`, `bim`, `wasm`, `doc`).

## Architecture DAG

Strict one-way dependencies, zero domain nouns in core crates, zero ambient OS I/O outside `sys/`:

`sys/{fs,io,mem,hw}` -> `kernel/{units,math,geom,solid,mesh,physics}` -> `compiler/` (12) -> `std/` -> `pkg/` & `kits/` -> `sdk/` & `cli/`

- `sys/`: `Fs`, `GpuDevice`, diagnostics, memory/hardware seams (native + `wasm32`).
- `kernel/`: exact SI-8 units (`DIM_STEP = 6`), intervals, math, geometry, solids, meshes, physics primitives (domain proofs live in `pkg/cam` and `pkg/mcad`).
- `compiler/`: 12 pure crates (`syntax`, `provenance`, `check`, `eval`, `solve`, `prove`, `air`, `link`, `emit`, `lint`, `resolve`, `session`), zero `pkg/*` deps.
- `std/`: pure `.arcl` library organized as `std/{bim,cam,control,core,ecad,env,math,mcad,paper,physics,robotics}`.
- `pkg/`: all domain formats, manufacturing proofs, and standards (`mcad`, `paper`, `cam`, `ecad`, `robotics`, `sim`, `bim`, `playground`, and first-class `norms` / `arc-norms`: `ISO`, `TCVN`, `ASME`, `IEC`, `IPC`).
- `kits/`: first-party pure `.arcl` hardware kits (`gearbox/{calc,shafts,housing,sheet}`), zero Rust, `grants: []`.
- `sdk/`: host facade and client bindings (`sdk/api` as `arc-api`, `sdk/rust` as `arc-sdk`, `sdk/python`, `sdk/blood`).
- `mirror/blood/`: 1:1 Blood 0 mirrors (`Rust 0 -> Blood 0 -> Rust 1`).
- `cli/`: `arc` binary crate (`arc-cli`).
- `tools/`: `maxtok` (5,000-token file guard), `dev` (dev tooling including `arc-dev gen-sig`), `lsp` (`arc-lsp`), `mcp` (`arc-mcp`).

## Inner Loop vs Finish Gate

Run `arc` with workspace-relative paths (`sys/fs` rejects absolute paths outside cwd):

- **Inner loop (`.arcl`):** `arc check path/to/file.arcl`, `arc test path/to/file.arcl`
- **Finish gate (`.arcl`):** `arc fmt --check path/to/file.arcl`, `arc lint --strict-release path/to/file.arcl`, `arc prove path/to/file.arcl`, `arc build --emit ir,bom,step path/to/file.arcl`
- **Inspect:** `arc map --deps --ports --assumptions`, `arc show --sig --ports --provenance SYM`, `arc guide list`
- **Compiler (Rust):** `cargo test --workspace`
- **Mirror (Blood 0):** `blood check && blood test && blood lint`
- **Skill sigs:** `arc-dev gen-sig`

## House Rules

- `unsafe_code = "forbid"` workspace-wide; clippy denies `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `indexing_slicing`, `as_conversions`, and wildcard imports.
- Zero comments in code (`.rs` and `.arcl`), except doc-strings `///` in `.arcl` where extracted by `arc show --docs`.
- SemVer `0.1.0` everywhere (`major` = breaking, `minor` = additive, `patch` = fix).
- `maxtok` enforces `< 5,000` tokens (`20,000` bytes) per non-generated source file; split along cohesion boundaries.
- Real industrial hardware only in docs, tests, and examples (turbopump, cryo injector, humanoid arm, flight PCB, steel tower).
- Unrun checks report `not run`, never `pass`.

## References

- Agent skill & anti-transfer rules: [skills/arc/SKILL.md](skills/arc/SKILL.md)
- Language, traps, packages, errors: [skills/arc/references/](skills/arc/references/)
- Generated signatures: `skills/arc/std.sig`, `skills/arc/pkg.sig`, `skills/arc/kits.sig` (via `arc-dev gen-sig`)
- Design & specs: [docs/](docs/) (`lang/`, `arch/`, `interfaces/`, `meta/`)
