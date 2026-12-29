---
id: linker
version: 0.1.0
owns: [compiler/src/mid/link, package.arcl, workspace.arcl]
topics: [link, seal_id, eco, port-nets, conservation, icf, grants, needs, provide, world_digest]
---

# Linker (`compiler/src/mid/link`)

`compiler/src/mid/link` links sealed package artifacts (`Air<Unit>`) into one closed `Air<Linked>` by zero-copy reading **only** the Hot Tier (`0x01..0x04`) plus lazy ICF body refs (`0x14`), never parsing Warm/Cold geometry or mesh blobs ([ir.md](../lang/ir.md)).

## Link Passes

1. **Hot-Tier decode & seal verify:** zero-copy `HotUnitView<'a>` verifies `phase == Unit` and `seal_id` without heap string allocation.
2. **Package & SemVer coherence:** rejects duplicate package names, missing deps, incompatible SemVer, and `DepSeal` mismatches.
3. **Capability grants:** packages default to `grants = 0`; every requested bit (`FsRead`, `FsWrite`, `GpuCompute`, `NativeFfi`, `Process`) must be approved in root `workspace.arcl` (no silent transitive grants).
4. **Static `needs`/`provide` resolution:** resolves every required service to a unique layer digest; rejects missing or ambiguous providers.
5. **Cross-package port binding & conservation nets:** validates endpoint existence, `PortDomain`, exact SI-8 `effort_dims`/`flow_dims`, direction compatibility, and `Interval` validity; forms conservation nets ($\sum \text{flow} = 0$, shared effort) via path-compressed `u32` DSU and rejects unconnected required ports.
6. **Identical Body Folding (ICF):** folds identical `body_digest` instances across packages into one canonical body + transforms (`mold` ICF pattern).
7. **Deterministic `world_digest` & `Air<Linked>` emit:** hashes sorted `(package, seal_id, body_id)`, resolved layers, and conservation nets (`arc.link.world.0.1.0`) and writes `0x13 PORT_NETS`.

## Invalidation & ECO Classification

- **`0x30 SPANS` edit:** `seal_id` and `body_id` unchanged -> zero re-link, zero re-solve.
- **Private body edit:** `body_id` changes, `seal_id` unchanged -> downstream packages skip re-link.
- **Public ABI edit:** `seal_id` changes -> `diff_interfaces` (exhaustive struct destructuring over `PortSignature` and `ExportedSymbol`) emits typed `EcoChange`s classifying `Patch` / `Minor` / `Major` ECO.
