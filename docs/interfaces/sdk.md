---
id: sdk
version: 0.1.0
owns: [sdk/rust, sdk/python, sdk/blood]
topics: [sdk, api, seam, rust, python, blood, ezdxf, cli, mcp, lsp]
---

# Public API Seam & SDKs (`sdk/rust`, `sdk/python`, `sdk/blood`)

Every programmatic surface that drives Arc through the shared seam speaks to `arc-sdk` (`sdk/rust`). Sitting outside `compiler` so `arc-compiler` carries zero `engines/*` dependencies, `arc-sdk` is the unified host facade and Rust client binding composing the compiler pipeline with domain engines (`engines/paper`, `engines/cad`). Today `cli/arc` (`arc-cli`) and Rust callers use `arc-sdk` over the deterministic `Fs` boundary and wire contract; the Python (`sdk/python`) and Blood (`sdk/blood`) SDKs mirror that contract. The built-in MCP (`cli/arc/src/mcp`) and LSP (`cli/arc/src/lsp`) servers call `arc-compiler` and `arc-kernel` directly.

## One Seam (`sdk/rust`, `arc-sdk`)

`ArcSession<F: Fs>` owns the filesystem backend (`MemFs` for pure in-memory or WASM execution, `NativeFs` for rooted disk access) and exposes the compiler and emitter pipeline without leaking internal module boundaries:

| Operation | Purpose |
| --- | --- |
| `check` | Parse, type/dimension-check, compile `.air`, and collect seal/body digests and lint warning count |
| `eval_part` | Evaluate a part declaration, its fields, `TopoId`, and invariant outcomes |
| `fmt` | Format `.arcl` source idempotently through the lossless CST formatter |
| `lint` | Run static governance rules with optional strict release enforcement |
| `map` | Extract module docs, parts, ports, assumptions, and canonical normative references |
| `rewrite_pin_norm` | Pin undated `per` citations to an explicit edition via syntax-checked CST edits |
| `norm_ref` | Parse and canonicalize normative citations (`body`, `code`, `edition`, `clause`) |
| `emit_views` | Compile, link, and write deterministic BLAKE3-stamped `ir`, `bom`, `dossier`, `wat`, `stl`, `obj`, `glb`, `svg`, `dxf`, and `step` outputs into `F` (`dwg`, `pdf`, and `png` sheets are emitted by `arc build --emit` / `arc export`) |
| `link_units` | Compile and Hot-Tier link multiple `.air` units, returning the world digest and package/port metrics |

Additional pure helpers exported from `arc-sdk` include `drawing_2d` (`extract_2d_sheet_from_source`, `render_2d_sheet_svg`) and `drawing_pack` (`plan_drawing_package`).

## Wire Contract

`arc-sdk` re-exports a zero-dependency deterministic JSON encoder (`encode_check_json`, `encode_map_json`, `encode_emit_json`, `encode_norm_ref_json`, `json_escape`) built on the canonical JSON codec in `core/sys/src/io/json.rs`. Key ordering is fixed so identical inputs yield byte-identical JSON across CLI, MCP, LSP, Python, and Blood callers.

## Clients Over the Seam

- **CLI (`cli/arc`, `arc-cli`):** calls `arc-sdk` for 2D sheet extraction/SVG rendering (`drawing_2d`), drawing packs, and error conversion, and invokes `arc-compiler` and `engines/*` directly for other subcommands.
- **MCP (`cli/arc/src/mcp`) and LSP (`cli/arc/src/lsp`):** built-in protocol servers inside `arc-cli` calling `arc-compiler` and `arc-kernel` directly (`check`, `eval`, `lint`, `provenance`, `syntax`, `units`).
- **Rust SDK (`sdk/rust`, `arc-sdk`):** fluent `ArcClient<F: Fs>` wrapper with `ArcClient::in_memory()` and `ArcClient::native(root)`, unified with `ArcSession<F>`, output types, codecs, and `read_artifact(path)`.
- **Python SDK (`sdk/python`):** binds the same `arc-sdk` operations and JSON wire contract for headless automation and scientific/CAD interop with `ezdxf` (post-processing emitted DXF sheets), `numpy`, and `scipy` (parameter sweeps, numerical studies, and solver checks).
- **Blood SDK (`sdk/blood`):** mirrors the `arc-sdk` session contract and deterministic JSON envelopes so Blood tooling and `Rust 0 -> Blood 0` verification paths consume identical outputs.

## Determinism & Purity

- Zero ambient I/O or network access: every artifact is written atomically through `F: Fs`.
- Every emitted artifact records its byte length and BLAKE3 hex digest alongside the linked `world_digest`.
- Errors surface as structured `ApiError` variants rather than panics.
