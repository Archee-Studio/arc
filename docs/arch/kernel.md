---
id: kernel
version: 0.1.0
owns: [kernel/*]
topics: [si-8, units, interval, affine, dual, ad, tape, blt, brep, topo-id, mesh, lbvh, physics, fea, cfd, modal, prove]
---

# Kernel (`kernel/`)

Domain-free mathematical, geometric, and numerical substrate depending only on `sys/mem` and `sys/hw`. Zero ISO/TCVN/ASME/IEC/IPC tables, zero CAD/EDA file codecs (`STEP`, `DXF`, `GLB`, `Gerber`, `URDF`), and zero manufacturing/DFM proofs (`sheet_metal` lives in `pkg/cam`; `reach`, `cast_proof`, and `dfm_proofs` live in `pkg/mcad`).

## Crates

| Crate | Path | Owns |
| --- | --- | --- |
| `arc-units` | `kernel/units` | Exact SI-8 `Dims([i16; 8])` (`[L, M, T, I, Θ, N, J, angle]`, `DIM_STEP = 6`), checked mul/div/pow/root, affine temperature (`degC`/`degF` vs `K`), compound unit parser |
| `arc-math` | `kernel/math` | Outward-rounded `Interval` (`next_down`/`next_up`), correlation-preserving `Affine`, forward/sparse `Dual` AD, deterministic seeded `Tape` PRNG + shrinker, Tarjan SCC / BLT causalization, bracketed Newton-Raphson |
| `arc-geom` | `kernel/geom` | `Vec3`, `Aabb3`, `Transform3`, arena-backed B-Rep topology (`SolidId`, `FaceId`, `EdgeId`, `VertexId`), analytic curves/profiles (`analytic_curves`, `analytic_profile`), NURBS curves/surfaces (`nurbs`, `nurbs_basis`, `nurbs_surface`), loft/sweep (`loft_frames`, `loft_sweep`), `fillet3d`, exact analytic mass/inertia, BLAKE3 persistent `TopoId` (`topo`, `topo_name`) surviving splits and parameter edits |
| `arc-solid` | `kernel/solid` | Exact-tolerance (`NEAR`) 3D solid primitives (`Body`, `Leaf`, `Trim`, `overlap`, `touch`, `leaves_disjoint`), `Curve`/`FeatureKind`/`TaggedCurve`, `Outline`/`Edge`/`Vertex`, `Shape`, planar `slice`, `trace` (`fit`, `seams`), `Shade`/`Last`, `Box3`/`Pose`/`V3` |
| `arc-mesh` | `kernel/mesh` | Conformal watertight surface tessellator tagging every triangle with its B-Rep `TopoId`, manifold validator, 3D Linear BVH (`Lbvh`), boolean operations (`boolean`, `boolean_split`), and assembly clash/order (`clash`, `assembly_order`) |
| `arc-physics` | `kernel/physics` | Domain-free sparse CSR linear algebra (`PCG`), generalized effort-flow conservation networks, 3D structural FEA, modal natural frequencies, steady/transient thermal diffusion, and 1D fluid/compressible laws |

## Core Invariants

- **Distinct physical types:** torque (`N*m/rad`, `angle = -6`) != energy (`J`, `angle = 0`); angular velocity (`rad/s`) != frequency (`Hz`); adding two affine temperatures is a compile error, subtracting them yields linear `K`.
- **Sound proof arithmetic:** `Interval` rounds lower bounds toward $-\infty$ and upper bounds toward $+\infty$; budget exhaustion in `compiler/prove` returns `Unknown`, never `Proved`.
- **Stable topology:** mates, datums, and FEA/CFD boundary conditions bind to `TopoId`, never raw face indices.
