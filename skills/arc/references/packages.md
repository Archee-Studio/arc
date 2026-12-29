# Packages, Layers, Lockfile & Format Atlas

Arc uses a **Terraform provider model** for physical engineering: core `.arcl` carries zero domain catalogs or standards; everything enters via digest-pinned packages (`std/norms/*`, `engines/*`) and lexical `layer`/`provide` bindings.

## Manifests (`package.arcl` & `workspace.arcl`)

`package.arcl` declares one package's identity, dependencies, and requested capability grants:

```arcl
arcl 0.1.0

package {
    name: "turbopump"
    version: "0.1.0"
    grants: []
    deps: ["std", "pkg.iso", "pkg.asme"]
    description: "Multi-stage LOX turbopump assembly"
}
```

`workspace.arcl` lists workspace members and is the **only** place capability grants can be approved:

```arcl
arcl 0.1.0

workspace turbopump_workspace {
    name: "turbopump_workspace"
    version: "0.1.0"
    grants: []
    members: [
        "std"
        "std/norms/iso"
        "std/norms/asme"
        "turbopump"
    ]
}
```

- **First-class norm packs (`std/norms`, `std/src/{crosswalk,materials,norms}.rs`):** bundles 50 dated pure-`.arcl` standard-pack files across `ISO` (`std/norms/iso`), `TCVN` (`std/norms/tcvn`), `ASME` (`std/norms/asme`), `IEC` (`std/norms/iec`), and `IPC` (`std/norms/ipc`).
- **Scalable `std/` and kits:** `std/` organizes pure `.arcl` modules across 11 domains: `core/{ports,norm,budget,reliability,solver,dimension}`, `env/{ambient,fluid,shop,code}`, `math/{mechanics,elec,opt}`, `physics/{body,cloth,contact,electromag,field,fluid,thermal,waves}`, `control/feedback`, `mcad/{material,mechanisms,mesh,shape,tolerance,bearings,drives,fasteners,seals}`, `ecad/{circuit,pcb}`, `robotics/{kinematics,safety,actuators,drives}`, `cam/process`, `bim/structure`, and `paper/sheet`. First-party hardware kits live under `std/kits/gearbox/{calc,shafts,housing,sheet}` (`grants: []`).
- Dependency sources encoded canonically in `DepSource`: `path:<rel>`, `registry:<semver>`, `git:<url>@<rev>`.
- Visibility: `pub(pkg)` stays package-private and excluded from `.air` `seal_id`; `pub use` re-exports facade items.

## Resolution, MVS & Single-Physical-Truth Rule

- `compiler/src/front/resolve` resolves workspaces deterministically using Minimum Version Selection (MVS) with SemVer `0.1.0` compatibility.
- **Single physical truth:** standard-truth packages (`is_standard_truth`) cannot appear at two different versions in one link graph (`StandardTruthConflict`).
- **Major-version rule:** conflicting major/incompatible versions (`IncompatibleVersion`) or conflicting sources (`ConflictingSource`) fail resolution immediately.
- **Acyclic graph:** dependency cycles fail with `DependencyCycle`.

## Capability Grants (Root-Only)

Packages default to `grants = 0` (`[]`). Known grant bits:

| Grant Name | Purpose |
| --- | --- |
| `FsRead` | Read workspace files |
| `FsWrite` | Write emitted outputs |
| `GpuCompute` | Dispatch GPU kernels |
| `NativeFfi` | Call approved native ABI bridges |
| `Process` | Invoke external host processes |

Dependencies cannot escalate silently. Every requested bit must be explicitly approved in root `workspace.arcl` (`UnapprovedGrant`), and unknown bits are rejected (`UnknownGrantBits`).

## `Arc.lock` 0.1.0 & Reproducible Flags

- Format version: `0.1.0` (`LOCK_FORMAT_VERSION`).
- Each locked entry records `name`, `version`, canonical `source`, BLAKE3 `content_digest`, and transitive `seal_id`.
- Whole lockfile is sealed by `lock_digest` (domain-framed BLAKE3 over sorted entries).
- Reproducibility flags accepted globally across `arc` verbs:
  - `--locked`: fail (exit `2`) if `Arc.lock` is missing or out of date.
  - `--frozen`: implies `--locked` + `--offline`.
  - `--offline`: forbid network fetches; resolve strictly from workspace/cache/vendor.
- Package commands: `arc pkg lock`, `arc pkg why <PKG>`, `arc pkg info [PKG]`.

## Linking & Hot-Tier Incremental Seals

`compiler/src/mid/link` reads only the `.air` Hot Tier (`0x01..0x04`) plus lazy ICF body references (`0x14`):

1. Verify `seal_id` without heap string allocation (`HotUnitView<'a>`).
2. Check SemVer coherence, `DepSeal` digests, and root-approved `grants`.
3. Resolve every `needs` requirement to a unique `provide` layer (`MissingEffectProvider` / `AmbiguousEffectProvider`).
4. Validate cross-package port connections and build conservation nets (`0x13 PORT_NETS`).
5. Fold identical bodies across packages (ICF) and hash deterministic `world_digest`.
6. Classify interface changes into `Patch` / `Minor` / `Major` ECO diffs (`arc link --eco OLD.air`).

## Format Model (Import / Export / Emit)

Three verbs separate lossy import, metadata-preserving export, and deterministic compilation:

- `arc import <FILE> [-o OUT.arcl] [--dry-run] [--report]` — explicit `ImportReport` listing imported and skipped entities.
- `arc export <FILE> [--in-place] [--format EXT] [-o OUT]` — preserves untouched foreign metadata with `--in-place`.
- `arc build --emit <LIST>` — deterministic BLAKE3-stamped views from `Air<Solved>`.

| Domain (`engines/*`, `std/norms/*`) | Primary Formats |
| --- | --- |
| Mechanical B-Rep (`engines/cad/src/mcad`) | `.step`/`.stp`, `.igs`/`.iges`, `.x_t`/`.x_b`, `.3dm`, `.jt`, `.sldprt`/`.sldasm`, `.scad` (plus `reach`, `cast_proof`, `dfm_proofs`) |
| 2D Drafting (`engines/paper`) | `.dxf`, `.svg`, `.dwg`, `.pdf`, `.png` (`CadaverCodec` primary + `AcadrustCodec` fallback) |
| 3D Meshes (`engines/cad/src/mcad`) | `.glb`, `.stl`, `.obj`/`.mtl`, `.gltf`, `.usd`/`.usda`/`.usdc` |
| Scanning & Additive (`engines/cad/src/mcad`) | `.3mf`, `.brep`/`.brp`/`.ply`, `.e57`, `.qif` |
| CAM / CNC (`engines/cad/src/cam`) | `.gcode`/`.nc`/`.tap` (plus `sheet_metal` unfolding) |
| Electronics / PCB (`engines/cad/src/ecad`) | `.gbr`, `.drl`/`.xln`, `.kicad_pcb`/`.kicad_sch`, `.ipc2581`, `.cir`/`.sp` |
| CAE / FEA / CFD (`engines/sim`) | `.msh`, `.bdf`/`.nas`, `.cdb`/`.ans`, `.vtk`/`.vtu`, `.cgns`, `.m`/`.mat` |
| Robotics (`engines/cad/src/robotics`) | `.urdf`/`.xacro`, `.mjcf`, `.sdf`, `.mo` |
| Civil / BIM (`engines/cad/src/bim`) | `.ifc` |
| Norm Packs (`std/norms`) | 50 pure `.arcl` files: `ISO`, `TCVN`, `ASME`, `IEC`, `IPC` |
| IR, Compute & Docs (`compiler/src/back/emit`) | `.air`, `.wat`/`.wasm`, `.typ` |

Full historical format atlas across all engineering domains: see [docs/interfaces/formats.md](../../../docs/interfaces/formats.md).
