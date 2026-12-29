---
id: first-principles
version: 0.1.0
owns: [core/kernel, std, engines]
topics: [si-8, dimensions, determinism, math, mesh, physics, solvers, fields, control, norms, emit, mcad, ecad, robotics, layers]
---

# Arc 0.1.0 — First-Principles Architecture Reference

Every engineering domain in Arc collapses to a minimal mathematical invariant, a pure `.arcl` library surface (`std/`), and a deterministic Rust backend (`core/kernel`, `engines/*`). Zero domain nouns leak into `core/sys`, `core/kernel`, or `compiler`.

---

## 1. Units & Deterministic Math (`core/kernel/src/units`, `core/kernel/src/math`)

Two non-negotiable axioms govern all computation: **dimensional soundness** and **bit-exact determinism**.

```text
  SI-8 Dims([i16; 8], DIM_STEP = 6)        Seed (u64)
  [ L, M, T, I, Th, N, J, angle ]             |
     +--> Torque = N*m/rad (angle = -6)   SplitMix64 -> Pcg32 (pure)
     +--> Energy = J       (angle =  0)       |
     +--> Omega  = rad/s   != Hz              +--> Seeded Tape / MC
     +--> Temp   = affine degC vs K           +--> 2D/3D Value / FBM / Curl Noise
```

- **SI-8 Lattice (`core/kernel/src/units`)**: `Dims([i16; 8])`, `DIM_STEP = 6` supports exact rational roots (`1/2`, `1/3`, `1/6`, e.g. `Pa*m^(1/2)`). Separating `angle` catches `Torque` vs `Energy` at compile time. Adding affine temperatures (`degC + degC`) is rejected; subtracting yields linear `K`.
- **Sound Proof Math (`core/kernel/src/math`)**: outward-rounded `Interval` (`next_down`/`next_up`), correlation-preserving `Affine`, forward/sparse `Dual` AD, Tarjan SCC / BLT causalization, and bracketed Newton-Raphson.
- **Deterministic PRNG/Noise (`core/kernel/src/math/{rand,noise}.rs`, NOT `sys/rand`)**: `Pcg32`, `SplitMix64`, and 2D/3D Value/FBM/Curl Noise are pure `f(seed, x) -> y` with zero OS syscalls or thread entropy — identical IEEE-754 output across native, WASI, and `wasm32`, preserving BLAKE3 `CacheKey` and `.air` `seal_id` soundness.

### 1.1 Dimensional Realms (`Dim0..Dim4`) & Honest Cross-Dimensional Bridges

Physical models inhabit the lowest dimensional realm that preserves their invariants. Moving between realms requires an explicit `DimBridge` witness (`core/kernel/src/units`) that declares what information is added or dropped:

```text
  Dim0 (0D Scalar/Lumped)    Equations, SI-8 algebra, KCL/KVL circuits, lumped thermal/fluid
         |
         v  Lift (Enriched)
  Dim1 (1D Axial/Stackup)    Tolerance chains, fits, datums, axial seats (Interval / RSS)
         |
         v  Lift (Enriched)
  Dim2 (2D Paper/Planar)     Native 2D drawings, PCB layouts, planar profiles (no 3D kernel)
         |  ^
   Lift  |  |  Project
(Enriched)  (LossyProjection)
         v  |
  Dim3 (3D Solid/Mesh)       B-Rep solids, SDFs, watertight 2-manifolds, SE(3) assemblies
         |
         v  Lift (Enriched)
  Dim4 (4D Space-Time/Field) Dynamics, FEA, XPBD/cloth, contact, robotics, control loops
```

- **Honest Bridge Fidelity**:
  - `Lift` (`Dim_n -> Dim_m`, `m > n`) is **`Enriched`**: it introduces degrees of freedom and assumptions (extrusion depth, plane normal, constitutive law, or time step) absent from the lower realm.
  - `Project` (`Dim_m -> Dim_n`, `m > n`) is **`LossyProjection`**: flattening a 3D solid onto a 2D sheet or reducing a field to a scalar drops information (hidden depth, occluded faces, curvature, or transient harmonics) and never claims to be lossless.
  - `CrossDomain` stays within a realm while naming the physical coupling assumption (e.g., Joule loss $I^2 R$ driving a thermal face).
- **Native 2D Fast Path**: Pure `Dim0..Dim2` workloads (`is_pure_2d_or_below()`) never activate 3D solid, mesh, or 4D simulation engines. Pure `Dim2` drawings run natively in 2D via `engines/paper/src/layout/native_2d.rs` and `CadaverCodec` (with `AcadrustCodec` fallback); `arc gate --stage all` detects the workload statically and skips 3D/4D stages automatically.

---

## 2. Infinite Math & Infinite Solvers (The Abstraction Moat)

Arc decouples **what physical equation is solved** from **who solves it**. Any new arXiv method, neural surrogate, GPU kernel, or external CAE binary plugs behind one verification seam:

```text
  +------------+   +---------------+   +------------------+   +-------------------------+
  | Problem IR |-->| SolverBackend |-->| ResidualVerifier |-->| VerificationCertificate |
  | (6 forms)  |   | arXiv/AI/GPU  |   | R(x) <= tol?     |   | BLAKE3 sealed proof     |
  +------------+   +---------------+   +------------------+   +-------------------------+
                          |                      |
                          | fail / R(x) > tol    | pass
                          +-----> Classical <----+
                                  Fallback
```

- **6 Canonical Solver Forms** (`engines/sim/src/solver_ir.rs`, `std/core/solver.arcl`):
  1. **Linear** $A x = b$
  2. **Nonlinear Root** $F(x) = 0$
  3. **Eigenvalue** $(K - \lambda M)\phi = 0$
  4. **ODE / DAE** $M\dot{y} = f(t, y)$
  5. **Constrained Optimization** $\min_x f(x)\text{ s.t. }g(x) \le 0,\ h(x) = 0$
  6. **Spatial Field PDE** $\mathcal{L}(u) = f$ on $\Omega$ with `TopoId` BCs
- **Zero-Trust Verification (`core/kernel/src/physics/cert.rs`)**: `seal_certificate` hashes `solver_kind`, canonical inputs, `residual_norm`, `conservation_error`, `tolerance`, and `dim_tags` with BLAKE3 (`arc.physics.cert.0.1.0`). Untrusted AI/GPU/arXiv solvers accelerate search; if a candidate violates residual or conservation bounds, Arc rejects it and falls back automatically to a deterministic classical solver.

---

## 3. Composable Spatial Fields & SDFs (`core/kernel/src/geom/field.rs`)

Geometry extends beyond explicit B-Rep faces into pure, queryable 3D implicit fields:

```text
  ScalarField3: (x,y,z) -> f64    VectorField3: (x,y,z) -> Vec3    Sdf: |grad f| = 1
       |                               |                                 |
       +--> Gyroid / TPMS lattice      +--> Curl wind / flow             +--> CSG Union/Sub/Int
       +--> Density / temp / stress    +--> Force / gradient fields      +--> SmoothUnion (smin)
```

- `ScalarField3`, `VectorField3`, and `Sdf` compose algebraically (`Union`, `Subtract`, `Intersect`, `SmoothUnion`, shell, offset, Gyroid lattices) without fragile boolean topology failures, feeding meshing, FEA grading, and additive infill from one continuous definition.

---

## 4. Mesh (`core/kernel/src/mesh`, `std/mcad/mesh.arcl`)

A mesh discretizes continuous B-Rep or SDF fields into an indexed manifold graph (`vertices[]`, `indices[]`, persistent `TopoId`).

```text
  B-Rep / SDF + Mesh Policy (std/mcad/mesh.arcl)
       |
       v
  [1. Watertight 2-man] -> [2. det(J) > 0 quality] -> [3. Sag + Checker] -> [4. 3D LBVH]
```

1. **Manifold Topology**: closed watertight 2-manifold (`validate_watertight`) — every edge has exactly 2 oppositely oriented faces.
2. **Element Quality**: `det(J) > 0`, bounded aspect ratio and dihedral angles for well-conditioned stiffness matrices.
3. **Adaptive + Checkerboard Diagonals**: sag-driven refinement with alternating quad diagonals `(i + j) & 1` eliminates anisotropic fold bias:
   ```text
   BAD (sawtooth bias): | / | / |   GOOD (isotropic bend): | / | \ |
                        | / | / |                          | \ | / |
   ```
4. **Spatial Index**: 3D Linear BVH (`Lbvh`) and spatial hash give $O(\log N)$ raycasts, closest-point projections, and self-collision/clash queries.

---

## 5. CAE & Physics (`core/kernel/src/physics`, `engines/sim`, `std/physics/`)

Every continuum and multi-body solver specializes **one universal conservation equation**:

$$M\ddot{u} + C\dot{u} + K(u)u = F_{\text{ext}}$$

| Domain | Reduction | Owner |
| --- | --- | --- |
| **Static FEA** | $M = 0, C = 0 \implies K u = F_{\text{ext}}$ | `core/kernel/src/physics/fea.rs`, `engines/sim/src/{fea,calculix}` |
| **Modal Analysis** | $C = 0, F = 0 \implies (K - \omega^2 M)\phi = 0$ | `core/kernel/src/physics/modal.rs`, `engines/sim/src/modal_frf.rs` |
| **Thermal Diffusion** | $M = 0 \implies C_{\text{th}}\dot{T} + K_{\text{th}}T = Q_{\text{ext}}$ | `core/kernel/src/physics/thermal.rs`, `std/physics/thermal.arcl` |
| **Conservation Nets** | $A^T G A \cdot e = f_{\text{src}}$ (effort/flow) | `core/kernel/src/physics/{network,fluid}.rs`, `std/physics/fluid.arcl` |
| **XPBD / Cloth / Contact** | Implicit $C(x) = 0$, $\alpha = \tilde{\alpha}/\Delta t^2$ | `std/physics/`, `core/kernel/src/physics/{collision,xpbd}.rs` |

Four pillars run in order: **Boundary/Collision** (`TopoId` anchors, `Lbvh` pairs) -> **Constitutive Material** (`E, nu, rho, k, sig_y`) -> **Solver** (CSR+PCG / Direct / Lanczos / XPBD) -> **Verification** (residual bound, safety factor, BLAKE3 certificate). Binding BCs to persistent `TopoId` anchors prevents parameter edits from shifting loads or fixtures.

---

## 6. MCAD, ECAD & Robotics

- **MCAD (`std/mcad/`, `engines/cad/src/mcad`)**: separates continuous B-Rep (`shape.arcl`), constitutive properties (`material.arcl`), tessellation policy (`mesh.arcl`), and stackups (`tolerance.arcl`: worst-case `Interval<Q>`, RSS $3\sigma$, seeded `Pcg32` MC).
- **ECAD (`std/ecad/`, `engines/cad/src/ecad`)**: couples lumped KCL/KVL/Ohm/Joule MNA + ngspice (`solve_dc_op`, `Rail`, `SignalBus`) with PCB stackup DRC, IPC-2152 temp rise, and $Z_0(w, h, \varepsilon_r)$. Joule loss $I^2 R$ drives `ThermalFace` BCs directly.
- **Robotics (`std/robotics/`, `engines/cad/src/robotics`)**: `Frame6Dof(SE3) -> RevoluteJoint -> RigidLink -> Frame6Dof(SE3) -> ISO/TS 15066` safety gate. Core sizing laws in `kinematics.arcl`: $\tau_g = m g \ell / (1\text{ rad})$, $P = \tau\omega$, $\tau_m = \tau_{\text{load}} / (N\eta)$, $v_{\text{tip}} = \omega r / (1\text{ rad})$. Emits verified URDF / MJCF / SDF.

---

## 7. Control, Multi-Physics, CAM, BIM, Norms & Emit Capabilities

Every cross-cutting discipline shares the same SI-8, `TopoId`, and determinism contracts:

| Layer | File / Module | First-Principles Contract |
| --- | --- | --- |
| **Control & Signals** | `std/control/feedback.arcl` | PID / LQR / state-space loops, stability margins, discrete sample time `dt` |
| **Thermal Physics** | `std/physics/thermal.arcl` | Fourier conduction, Newton convection, Stefan-Boltzmann radiation |
| **Fluid Physics** | `std/physics/fluid.arcl` | Continuity, Darcy-Weisbach head loss, Reynolds regime, dynamic pressure |
| **CAM Process** | `std/cam/process.arcl` | Chip load, MRR, spindle power, feed/speed limits, stock allowance |
| **BIM Structure** | `std/bim/structure.arcl` | Load paths, section moduli, beam deflection, limit-state checks |
| **Cross-Standard Norms** | `std/src/crosswalk.rs` | ISO / ASME / IEC / IPC / TCVN clause mapping with typed edition tags |
| **Emit Capabilities** | `compiler/src/back/emit/capability.rs` | Exhaustive `EmitFormat -> TargetCapability` registry over 9 `ArtifactFamily` values |

**Target Capability Registry (`compiler/src/back/emit/capability.rs`)**: `capability_of(EmitFormat)` is an exhaustive `match` forcing every output format across `Geometry3D`, `Drawing2D`, `Manufacturing`, `Electronics`, `Robotics`, `Simulation`, `Documentation`, `Executable`, and `Interchange` to declare its `extension`, `deterministic_digest`, `preserves_si_units`, `preserves_topo_ids`, and `human_readable` contract at compile time.

---

## 8. Stack Composition Map

Strict one-way DAG across 11 Rust crates (`core/sys -> core/kernel -> compiler -> std -> engines/* -> {sdk/rust, cli/{arc,dev}}`):

```text
  +==================================================================================+
  | core/sys    arc-sys: fs, hw, io (json, hash, xml, wire, diag) — ZERO Arc deps    |
  +==================================================================================+
                                          |
                                          v
  +==================================================================================+
  | core/kernel arc-kernel: units, math, geom, solid, mesh, physics                  |
  |             (SI-8, Pcg32/Noise, Interval/Dual, B-Rep/SDF, Lbvh, CSR/FEA, Cert)   |
  +==================================================================================+
                                          |
                                          v
  +==================================================================================+
  | compiler    arc-compiler: front/{syntax,provenance,resolve,check,lint,cache}     |
  |             -> mid/{eval,air,link} -> back/{solve,prove,emit} (capability.rs)    |
  +==================================================================================+
                                          |
                                          v
  +==================================================================================+
  | std         arc-std: 11 pure .arcl domains + std/norms/{iso,tcvn,asme,iec,ipc}   |
  |             + std/src/{crosswalk,materials,norms}.rs + std/kits/gearbox          |
  +==================================================================================+
                                          |
                                          v
  +==================================================================================+
  | engines/    arc-paper (lower, project, layout, codec, ink)                       |
  |             arc-cad (mcad, ecad, cam, bim, robotics)                             |
  |             arc-sim (fea, calculix, mujoco, spice, solvers) | arc-playground     |
  +==================================================================================+
                                          |
                                          v
  +==================================================================================+
  | sdk/ & cli/ sdk/rust (arc-sdk), sdk/python, sdk/blood                            |
  |             cli/arc (arc + lsp + mcp), cli/dev (arc-dev), cli/editors            |
  +==================================================================================+
```

| Law | Rule |
| --- | --- |
| **No Upward Imports** | `core/sys -> core/kernel -> compiler -> std -> engines/* -> {sdk/rust, cli/{arc,dev}}` is strictly acyclic. |
| **No Domain Nouns Below `std/`** | Bolts, gears, PCBs, joints, and ISO/IPC tables exist only in `std/` and `engines/`. |
| **No Ambient Nondeterminism** | Zero OS clocks, wall randomness, or untracked FS reads in `core/kernel` or `compiler`. |
| **One Source, Many Views** | Every STEP, GLB, SVG, Gerber, SPICE, URDF/MJCF, WASM, and Dossier compiles from `Air<Solved>`. |
