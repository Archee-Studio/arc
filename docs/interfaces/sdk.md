---
id: sdk
version: 0.1.0
owns: [sdk/api, sdk/*]
topics: [sdk, api, seam, rust, python, blood, ezdxf, cli, mcp, lsp]
---

# Public API Seam & SDKs (`sdk/api`, `sdk/*`)

Every surface that drives Arc speaks to one narrow seam: `arc-api` (`sdk/api`). Moved out of `compiler/` so the 12 compiler crates carry zero `pkg/*` dependencies, `arc-api` composes the compiler pipeline with domain writers (`pkg/mcad`, `pkg/paper`). CLI (`arc`), MCP server, LSP server, the Rust SDK, the Python SDK, and the Blood SDK call the same operations over the same deterministic `Fs` boundary and wire contract.

## One Seam (`sdk/api`, `arc-api`)

`ArcSession<F: Fs>` owns the filesystem backend (`MemFs` for pure in-memory or WASM execution, `NativeFs` for rooted disk access) and exposes the compiler and emitter pipeline without leaking internal crate boundaries:

| Operation | Purpose |
| --- | --- |
| `check` | Parse, type/dimension-check, compile `.air`, and collect seal/body digests and lint warning count |
| `eval_part` | Evaluate a part declaration, its fields, `TopoId`, and invariant outcomes |
| `fmt` | Format `.arcl` source idempotently through the lossless CST formatter |
| `lint` | Run static governance rules with optional strict release enforcement |
| `map` | Extract module docs, parts, ports, assumptions, and canonical normative references |
| `rewrite_pin_norm` | Pin undated `per` citations to an explicit edition via syntax-checked CST edits |
| `norm_ref` | Parse and canonicalize normative citations (`body`, `code`, `edition`, `clause`) |
| `emit_views` | Compile, link, and write deterministic BLAKE3-stamped `ir`, `bom`, `dossier`, `wat`, `stl`, `obj`, `glb`, `svg`, `dxf`, and `step` outputs into `F` |
| `link_units` | Compile and Hot-Tier link multiple `.air` units, returning the world digest and package/port metrics |

## Wire Contract

`arc-api` ships a zero-dependency deterministic JSON encoder (`encode_check_json`, `encode_map_json`, `encode_emit_json`, `encode_norm_ref_json`, `json_escape`). Key ordering is fixed so identical inputs yield byte-identical JSON across CLI, MCP, LSP, Python, and Blood callers.

## Clients Over the Seam

- **CLI, MCP, and LSP:** thin protocol adapters forwarding arguments into `ArcSession` and returning the shared JSON contract or human-readable diagnostics.
- **Rust SDK (`sdk/rust`, `arc-sdk`):** fluent `ArcClient<F: Fs>` wrapper with `ArcClient::in_memory()` and `ArcClient::native(root)`, re-exporting `arc-api` output types and codecs plus `read_artifact(path)`.
- **Python SDK (`sdk/python`):** binds the same `arc-api` operations and JSON wire contract for headless automation and scientific/CAD interop with `ezdxf` (post-processing emitted DXF sheets), `numpy`, and `scipy` (parameter sweeps, numerical studies, and solver checks).
- **Blood SDK (`sdk/blood`):** mirrors the `arc-api` session contract and deterministic JSON envelopes so Blood tooling and `Rust 0 -> Blood 0` verification paths consume identical outputs.

## Determinism & Purity

- Zero ambient I/O or network access: every artifact is written atomically through `F: Fs`.
- Every emitted artifact records its byte length and BLAKE3 hex digest alongside the linked `world_digest`.
- Errors surface as structured `ApiError` variants rather than panics.
