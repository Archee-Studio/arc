# Archee Arc

Arc compiles physical systems from one `.arcl 0.1.0` source of truth into verified IR (`.air 0.1.0`) and downstream engineering views (`2d`, `3d`, `cam`, `pcb`, `robot`, `cae`, `bim`, `wasm`, `doc`).

## Architecture DAG

Strict one-way dependencies across 11 Rust workspace crates, zero domain nouns in `core/` or `compiler/`, zero ambient OS I/O outside `core/sys`:

`core/sys` -> `core/kernel` -> `compiler` -> `std` -> `engines/{paper,cad,sim,playground}` -> `sdk/rust` & `cli/{arc,dev}`

- `core/sys` (`arc-sys`): `fs` (`Fs`, `MemFs`, `NativeFs`, `TrackedFs`), `hw` (`HwProfile`, `DeterministicPool`), `io` (canonical `json`, `hash`, `xml`, `wire`, `diag`) for native + `wasm32`.
- `core/kernel` (`arc-kernel`): `units` (exact SI-8, `DIM_STEP = 6`), `math`, `geom`, `solid`, `mesh`, `physics` primitives (domain proofs live in `engines/cad/{cam,mcad}`).
- `compiler` (`arc-compiler`): pure pipeline with `front/{syntax,provenance,resolve,check,lint,cache}`, `mid/{eval,air,link}`, `back/{solve,prove,emit}`; zero `engines/*` deps.
- `std` (`arc-std`): pure `.arcl` library across 11 domains (`std/{bim,cam,control,core,ecad,env,math,mcad,paper,physics,robotics}`), first-class norm packs `std/norms/{iso,tcvn,asme,iec,ipc}`, Rust shelf `std/src/{crosswalk,materials,norms}.rs`, and first-party pure `.arcl` hardware kits `std/kits/gearbox/{calc,shafts,housing,sheet}` (`grants: []`).
- `engines/paper` (`arc-paper`): `lower`, `project`, `layout`, `codec` (`CadaverCodec` primary + `AcadrustCodec` fallback), `ink`.
- `engines/cad` (`arc-cad`): `mcad`, `ecad`, `cam`, `bim`, `robotics`.
- `engines/sim` (`arc-sim`): `fea`, `calculix`, `mujoco`, `spice`, `solvers`.
- `engines/playground` (`arc-playground`): self-contained loopback interactive 3D viewer.
- `sdk/`: `sdk/rust` (`arc-sdk`, unified host facade + client bindings), `sdk/python`, `sdk/blood`.
- `cli/`: `cli/arc` (`arc-cli`, bin `arc`, with built-in `lsp` + `mcp`), `cli/dev` (`arc-dev`, bin `arc-dev`: `audit-size --staged`, `gen-sig`, `check-docs`, `check-examples`), `cli/editors` (`grammar/`, `vscode/`).
- `mirror/blood/`: 1:1 Blood 0 mirrors (`core/`, `compiler/`, `engines/`, `cli/`, `sdk/`) for `Rust 0 -> Blood 0 -> Rust 1`.

## Inner Loop vs Finish Gate

Run `arc` with workspace-relative paths (`core/sys/src/fs` rejects absolute paths outside cwd):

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
- `arc-dev audit-size` (including `--staged` pre-commit mode) enforces `< 5,000` tokens (`20,000` bytes) per non-generated source file; split along cohesion boundaries.
- Be skeptical of creating anything new (crate, module, helper, type, or doc). First prove it cannot fold into or reshape an existing home; only add something new when the boundary genuinely demands it, so the codebase stays sharp instead of piling up.
- Real industrial hardware only in docs, tests, and examples (turbopump, cryo injector, humanoid arm, flight PCB, steel tower).
- Unrun checks report `not run`, never `pass`.

## References

- Agent skill & anti-transfer rules: [skills/arc/SKILL.md](skills/arc/SKILL.md)
- Language, traps, packages, errors: [skills/arc/references/](skills/arc/references/)
- Generated signatures: `skills/arc/std.sig`, `skills/arc/pkg.sig`, `skills/arc/kits.sig` (via `arc-dev gen-sig`)
- Design & specs: [docs/](docs/) (`lang/`, `arch/`, `interfaces/`, `meta/`)
