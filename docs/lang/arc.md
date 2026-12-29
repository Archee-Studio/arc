---
id: arc
version: 0.1.0
owns: [workspace.arcl, std/]
topics: [philosophy, frontiers, pillars, equations, relations, purity, type-system, views, abstraction, modularity, provenance, per]
---

# Arc

Machines are physical systems, not pictures. Drawings, 3D solids, simulation meshes, G-code, PCB Gerbers, URDF models, firmware pin headers, interactive `.wasm` modules, and engineering dossiers are **compiled views** of one `.arcl` source of truth ([grammar.md](grammar.md)).

## Three Frontiers, One Abstract Core

| Frontier | Disciplines (`pkg/*`) | Effort / Flow Port Pairs |
| --- | --- | --- |
| **Mechanics** | CAD, 2D drafting (`paper`), CAM/CNC, FEA/CAE, CFD/Thermal, DFM, DFA, ECO, BOM | Force / Velocity, Torque / Angular velocity, Pressure / Mass flow, Temp / Heat flux |
| **Robotics** | Kinematics, MBD dynamics, actuators, sensors, URDF/MJCF, safety statecharts | Joint torque / Joint velocity, Pose / Twist, Signal / Event |
| **Electronics** | Schematics, SPICE, SI/PI, PCB DRC/Gerber/ODB++, harnesses, MCU pin codegen | Voltage / Current, MMF / Flux, Temp / Joule heat |

Civil, AEC, and BIM are ordinary packages on the same core.

## Seven Pillars

1. **Equations:** acyclic directed bindings (`x = expr`) stay separate from explicit undirected laws (`solve`, `eq lhs == rhs`) solved in BLT partitions.
2. **Relations:** geometric/kinematic predicates (`rel`), physical port conservation nets (`connect a -> b`), and pure relational `invariant` queries.
3. **Purity:** bit-identical outputs, zero ambient I/O or network, four-origin provenance (`given`, `measured`, `assumed`, `per` normative citation per [W3C PROV](https://www.w3.org/TR/prov-dm/) & [RFC 5141](https://www.rfc-editor.org/rfc/rfc5141)).
4. **Type System:** exact SI-8 dimensions (`[L, M, T, I, Θ, N, J, angle]`, `DIM_STEP = 6`), `Interval<Q>` tolerances, SMT-checked refinements (`where`), typed physical `port`s, static `needs`/`provide` layers.
5. **Compiled Views:** one immutable `Air<Solved>` emits `2d`, `3d`, `cam`, `pcb`, `robot`, `bom`, `wasm`, `ir`, and `doc` ([compiler.md](../arch/compiler.md)).
6. **Abstraction:** zero "engines" and zero domain knowledge inside `sys/`, `kernel/`, or `compiler/`; domains live in `pkg/*` and `std/`.
7. **Linkable Modularity:** separate `.air` compilation units with 256-bit BLAKE3 interface seals, cross-package port linking, ICF, and root-approved `grants` ([linker.md](../arch/linker.md)).

## Engineering Craft

- **Formal Verification of Arc itself:** core kernel and `.air` invariants carry machine-checked [Kani](https://model-checking.github.io/kani/) CBMC proof harnesses, [Lean 4](https://lean-lang.org/) proof obligations from `arc-prove`, and 1:1 Blood 0 mirrors (`Rust 0 -> Blood 0 -> Rust 1`).
- **First-Principles Thinking:** physical laws (SI-8 lattice, conservation networks, outward-rounded intervals, persistent `TopoId`s) replace ad-hoc tables and heuristics.
- **Seam Engineering:** every host and compiler boundary sits behind one narrow trait or binary tier (`Fs`, `GpuDevice`, `ViewEmitter`, `HotUnitView<'a>`).
- **Deep Modules, Lean Interfaces:** heavy solvers and parsers hide behind minimal `src/lib.rs` facades; every source file stays under 5,000 tokens (`maxtok`).

## Layer Boundaries

| Layer | Owns | Allowed Dependencies | Forbidden |
| --- | --- | --- | --- |
| `sys/` | `fs`, `io`, `mem`, `hw` (all OS/GPU I/O seams) | Rust std / OS | kernel, compiler, std, pkg, domain nouns |
| `kernel/` | `units`, `math`, `geom`, `solid`, `mesh`, `physics` | `sys/` | compiler, std, pkg, domain nouns |
| `compiler/` | 12 pure passes (`syntax`..`session`, zero `pkg/*`; `sdk/api` moved to `sdk/`) | `sys/`, `kernel/` | `pkg/`, `kits/`, `sdk/`, `cli/`, domain nouns |
| `std/` | Pure `.arcl` library (`core/{ports,norm}`, `env/{ambient,fluid,shop,code}`, `math/{mechanics,fluid,elec}`, `mcad/{shape,fasteners,bearings,drives,seals}`, `paper/sheet`, `robotics/{actuators,drives,safety}`) | language/units only | `pkg/`, `kits/`, Rust backends |
| `pkg/` | Domain writers, proofs & first-class norm crate (`mcad`, `paper`, `cam`, `ecad`, `robotics`, `sim`, `bim`, `playground`, `norms` / `arc-norms`) | `sys/`, `kernel/`, `compiler/`, `std/` | `kits/`, `sdk/`, `cli/` |
| `kits/` | Pure `.arcl` parametric machine constructors (`gearbox/{calc,shafts,housing,sheet}`) | `std/` only (`grants: []`) | Rust code, `pkg.paper` or any `pkg.*` import |
| `sdk/` & `cli/` | Host facade (`sdk/api`), 3 SDKs (`sdk/rust`, `sdk/python`, `sdk/blood`), `cli/`, `tools/` | All layers below | — |

## Iron Laws

- Strict one-way DAG: `sys/` -> `kernel/` -> `compiler/` (12) -> `std/` -> `pkg/` & `kits/` -> `sdk/` & `cli/`.
- Pure `.arcl` library: `std/` ships `core/{ports,norm}`, `env/{ambient,fluid,shop,code}`, `math/{mechanics,fluid,elec}`, 20 mechanical modules under `std/mcad/{shape,fasteners,bearings,drives,seals}`, 8 robotics modules under `std/robotics/{actuators,drives,safety}`, and drawing sheet records in `std/paper/sheet`; `pkg/norms/` (`arc-norms`) is a first-class workspace crate supplying 50 dated standard-pack files across `ISO`, `TCVN`, `ASME`, `IEC`, and `IPC`.
- Interactive review: `pkg/playground` embeds a self-contained loopback viewer (`arc playground`) with `Metal`/`CAD` modes, Arc Texture rendering, and live agent-driven sliders backed by `.knobs.json` (`arc_playground_knob`).
- One canonical owner per concern; zero duplicate parsers, unit tables, or sidecar caches.
- SemVer `0.1.0` everywhere (`major` = breaking, `minor` = additive, `patch` = fix).
- Unrun checks report `not run`, never `pass`.
- Real industrial hardware only in docs, tests, and benchmarks (turbopump, cryo injector, humanoid actuator, flight-controller PCB)—never toys.
