---
id: kernel
version: 0.1.0
owns: [core/kernel]
topics: [si-8, units, interval, affine, dual, ad, tape, blt, brep, topo-id, mesh, lbvh, physics, fea, cfd, modal, prove]
---

# Kernel (`core/kernel`, `arc-kernel`)

Domain-free mathematical, geometric, and numerical substrate depending only on `arc-sys` (`core/sys`). Zero ISO/TCVN/ASME/IEC/IPC tables, zero CAD/EDA file codecs (`STEP`, `DXF`, `GLB`, `Gerber`, `URDF`), and zero manufacturing/DFM proofs (`sheet_metal` lives in `engines/cad/src/cam`; `reach`, `cast_proof`, and `dfm_proofs` live in `engines/cad/src/mcad`).

## Modules

| Module | Path | Owns |
| --- | --- | --- |
| `units` | `core/kernel/src/units` | Exact SI-8 `Dims([i16; 8])` (`[L, M, T, I, Θ, N, J, angle]`, `DIM_STEP = 6`), checked mul/div/pow/root, affine temperature (`degC`/`degF` vs `K`), compound unit parser |
| `math` | `core/kernel/src/math` | Outward-rounded `Interval` (`next_down`/`next_up`), correlation-preserving `Affine`, forward/sparse `Dual` AD, deterministic seeded `Tape`/`Pcg32`/`SplitMix64` PRNG + noise, Tarjan SCC / BLT causalization, bracketed Newton-Raphson |
| `geom` | `core/kernel/src/geom` | `Vec3`, `Aabb3`, `Transform3`, arena-backed B-Rep topology (`SolidId`, `FaceId`, `EdgeId`, `VertexId`), analytic curves/profiles, NURBS curves/surfaces, loft/sweep, `fillet3d`, composable spatial fields & SDFs (`field.rs`), exact analytic mass/inertia, BLAKE3 persistent `TopoId` (`topo`, `topo/name.rs`) |
| `solid` | `core/kernel/src/solid` | Exact-tolerance (`NEAR`) 3D solid primitives (`Body`, `Leaf`, `Trim`, `overlap`, `touch`, `leaves_disjoint`), `Curve`/`FeatureKind`/`TaggedCurve`, `Outline`/`Edge`/`Vertex`, `Shape`, planar `slice`, `trace`, `Shade`/`Last`, `Box3`/`Pose`/`V3` |
| `mesh` | `core/kernel/src/mesh` | Conformal watertight surface tessellator tagging every triangle with its B-Rep `TopoId`, manifold validator, 3D Linear BVH (`Lbvh`), boolean operations, and assembly clash/order |
| `physics` | `core/kernel/src/physics` | Domain-free sparse CSR linear algebra (`PCG`), generalized effort-flow conservation networks, 3D structural FEA, modal natural frequencies, steady/transient thermal diffusion, 1D fluid/compressible laws, `collision`, `xpbd`, and `cert.rs` verification certificates |

## Core Invariants

- **Distinct physical types:** torque (`N*m/rad`, `angle = -6`) != energy (`J`, `angle = 0`); angular velocity (`rad/s`) != frequency (`Hz`); adding two affine temperatures is a compile error, subtracting them yields linear `K`.
- **Sound proof arithmetic:** `Interval` rounds lower bounds toward $-\infty$ and upper bounds toward $+\infty$; budget exhaustion in `compiler/src/back/prove` returns `Unknown`, never `Proved`.
- **Stable topology:** mates, datums, and FEA/CFD boundary conditions bind to `TopoId`, never raw face indices.
