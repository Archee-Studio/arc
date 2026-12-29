---
id: ir
version: 0.1.0
owns: [compiler/src/mid/air, .air]
topics: [air, phases, header, sections, hot-tier, warm-tier, cold-tier, seal_id, body_id, file_digest, blake3]
---

# Arc IR (`.air` 0.1.0)

One little-endian, 8-byte-aligned binary IR carries all three compile-time phases: `Air<Unit>` (`0`), `Air<Linked>` (`1`), and `Air<Solved>` (`2`). Informed by [MLIR](https://arxiv.org/abs/2002.11054), [egglog](https://arxiv.org/abs/2304.04332), [RVSDG](https://arxiv.org/abs/1912.05036), [Taichi/DiffTaichi](https://arxiv.org/abs/1910.00935), [ThinLTO](https://research.google/pubs/thinlto-scalable-and-incremental-lto/), [mold](https://github.com/rui314/mold), and [WASM Component Model](https://component-model.bytecodealliance.org/).

## Fixed Header (128 bytes = 2 cache lines)

| Offset | Size | Field | Spec |
| --- | --- | --- | --- |
| `0x00` | 4 | `magic` | `b"AIR\0"` |
| `0x04` | 2 | `format_major` | `u16 = 0` |
| `0x06` | 1 | `phase` | `0 = Unit`, `1 = Linked`, `2 = Solved` |
| `0x07` | 1 | `flags` | `bit0: zstd_cold`, `bit1: has_proofs`, `bit2: has_spans` |
| `0x08` | 4 | `section_count` | `u32` entries at `0x80` (each 32 bytes, sorted by `kind`) |
| `0x0C` | 4 | `endian_mark` | `0x01020304` |
| `0x10` | 32 | `seal_id` | Full 256-bit BLAKE3 (`arc.air.seal.0.1.0`, Hot Tier `0x01..0x04`) |
| `0x30` | 32 | `body_id` | Full 256-bit BLAKE3 (`arc.air.body.0.1.0`, Warm+Cold `0x10..0x24`) |
| `0x50` | 32 | `file_digest` | Full 256-bit BLAKE3 of `0x70..EOF` |
| `0x70` | 4 | `format_minor`, `format_patch` | `u16 = 1`, `u16 = 0` (`0x74..0x80` zeroed) |

`SectionEntry` (32 bytes): `kind: u16`, `schema_ver: u16`, `codec: u8` (`0=raw`, `1=zstd`), `pad: [u8; 3]`, `offset: u64` (8B aligned), `stored_len: u64`, `unpacked_len: u64`.

## Section Tiers

| Tier | Kind | Name | Contents |
| --- | --- | --- | --- |
| Hot (raw only; linker reads only this) | `0x01` | `STRINGS` | Interned UTF-8 pool |
| Hot | `0x02` | `TYPES` | SI-8 dims, `Interval<Q>`, enums, refinements, `PortTrait`s |
| Hot | `0x03` | `INTERFACE` | Package id, SemVer, exports, Port ABI, envelopes, `TopoId`s, dep seals |
| Hot | `0x04` | `EFFECTS_GRANTS` | `needs`/`provide` rows, `GrantSet` bitmask, lockfile dep digests |
| Warm (lazy-loaded) | `0x10` | `REGIONS_DAG` | RVSDG hierarchical regions and acyclic directed DAG (SoA) |
| Warm | `0x11` | `EQUATIONS` | Hash-consed `eq` e-graph terms and BLT partitions |
| Warm | `0x12` | `RELATIONS` | Geometric/kinematic `rel` constraints and `invariant`/`prop` predicates |
| Warm | `0x13` | `PORT_NETS` | `connect` edges and conservation nets (`Air<Linked>`) |
| Warm | `0x14` | `GEOM_OPS` | Constructive B-Rep ops, ICF body instances, `TopoId` lineage |
| Warm | `0x15` | `PROVENANCE` | `given`/`measured`/`assumed`/`per`/`derived` CSR blame DAG |
| Cold (`Air<Solved>` only) | `0x20`–`0x24` | `SOLVED_VALS`, `BREP_BLOB`, `MESH_BLOB`, `FIELD_TABLE`, `PROOFS` | Converged base SI-8 values, B-Rep, SoA meshes, physics fields, certificates |
| Debug (strippable) | `0x30` | `SPANS` | Source spans and display-unit hints (excluded from `seal_id` and `body_id`) |
