---
title: Open-Source Foundations & Ecosystem Credits
version: 0.1.0
owns: [Cargo.toml, pkg, sdk, cli, mirror/blood]
topics: [oss, credits, rust, blood, opentofu, kani, mujoco, calculix, gmsh, ezdxf, open3d, ngspice, kicad]
---

# Open-Source Foundations & Ecosystem Credits

Arc stands on decades of open-source systems programming, formal verification, computational geometry, physics simulation, and CAD/EDA engineering. This document records the core projects, libraries, and open standards Arc builds on, mirrors, or interoperates with.

## Languages, Compilers & Verification

| Project | Role in Arc | License | Link |
| --- | --- | --- | --- |
| **Rust** | Core compiler, kernel, CLI, packages, and WASM target (`edition 2024`, `unsafe_code = "forbid"`) | Apache-2.0 / MIT | [rust-lang.org](https://www.rust-lang.org) |
| **Blood** | Algebraic-effect reference language and parallel `Rust 0 -> Blood 0 -> Rust 1` verification mirror (`mirror/blood/`, `sdk/blood/`) | Apache-2.0 / MIT | [anomalyco/blood](https://github.com/anomalyco/blood) |
| **OpenTofu** | Declarative desired-state DAG, plan/diff/gate workflow, thin-core provider protocol, and open-governance design model (`docs/meta/opentofu.md`) | MPL-2.0 | [opentofu/opentofu](https://github.com/opentofu/opentofu) |
| **Kani / CBMC** | Bounded model checking for SI-8 units, exact rational/interval math, and `.air` binary framing | Apache-2.0 / MIT | [model-checking/kani](https://github.com/model-checking/kani) |
| **BLAKE3** | Content-addressed digests for `.air` seals, `TopoId` anchors, and reproducible artifact manifests | CC0 / Apache-2.0 | [BLAKE3-team/BLAKE3](https://github.com/BLAKE3-team/BLAKE3) |
| **thiserror** | Structured zero-boilerplate error enums across workspace crates | MIT / Apache-2.0 | [dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| **prek / pre-commit** | Git hook runner invoking Arc's compiled `arc-dev audit-size --staged` 5,000-token file guard | MIT | [j178/prek](https://github.com/j178/prek) |

## Computational Geometry, 2D Drafting & CAD Interop

| Project | Role / Reference Pattern | License | Link |
| --- | --- | --- | --- |
| **ezdxf** | Python SDK DXF inspection, strict `AC1015`/`AC1032` structural auditing, and AutoCAD round-trip verification | MIT | [mozman/ezdxf](https://github.com/mozman/ezdxf) |
| **acadrust** | Fallback pure-Rust DXF/DWG backend (`AcadrustCodec`) for associative `DIMENSION`, `HATCH`, `LEADER`, and `TOLERANCE` tables | MPL-2.0 | [crates.io/crates/acadrust](https://crates.io/crates/acadrust) |
| **cadaver** | Primary headless DWG/DXF CLI engine (`CadaverCodec`, `--drawing-backend cadaver`) | Apache-2.0 | [Archee-Studio/cadaver](https://github.com/Archee-Studio/cadaver) |
| **boolmesh / robust / rstar** | Pure-Rust exact geometric predicates, R-tree spatial indexing, and manifold mesh Boolean ecosystem (`boolmesh` MPL-2.0) | MPL-2.0 / MIT / Apache-2.0 | [georust/robust](https://github.com/georust/robust) |
| **Open3D** | 3D point-cloud, mesh reconstruction, and metrology interop target (`PLY`, `XYZ`, `STL`, `OBJ`, `glTF`) | MIT | [isl-org/Open3D](https://github.com/isl-org/Open3D) |
| **resvg / vello_cpu** | Pure-Rust, zero-C-dependency 2D vector SVG/path rasterization (replaces Cairo/librsvg bloat) | MPL-2.0 / Apache-2.0 / MIT | [linebender/vello](https://github.com/linebender/vello) |
| **pdf-writer / hayro / ttf-parser** | Permissive pure-Rust PDF writing, PDF verification/rendering, and zero-alloc TrueType font parsing (zero AGPL dependencies) | Apache-2.0 / MIT | [typst/pdf-writer](https://github.com/typst/pdf-writer) |
| **OpenCASCADE (OCCT)** | Industry B-Rep STEP AP242 / IGES interoperability reference | LGPL-2.1 | [Open-Cascade-SAS/OCCT](https://github.com/Open-Cascade-SAS/OCCT) |
| **text-to-cad** | Open benchmark inspiration for multi-part mechanical assemblies, PBR/animated GLB, and CalculiX stress checks | MIT | [earthtojake/text-to-cad](https://github.com/earthtojake/text-to-cad) |

## Simulation, Physics & Robotics

| Project | Role in Arc | License | Link |
| --- | --- | --- | --- |
| **MuJoCo** | Native `MJCF` compilation target (`pkg/cad/src/robotics`) and live rigid-body, contact, closed-loop, and tendon simulation bridge (`pkg/sim/src/mujoco`, `sdk/python`) | Apache-2.0 | [google-deepmind/mujoco](https://github.com/google-deepmind/mujoco) |
| **CalculiX (`ccx`)** | 3D solid linear static FEA `.inp` / `.frd` solver adapter paired with Arc's built-in pure-Rust Tet4/Tet10 solver (`pkg/sim/src/calculix`) | GPL-2.0 | [Dhondtguido/CalculiX](https://github.com/Dhondtguido/CalculiX) |
| **Gmsh** | `.msh` tetrahedral/hexahedral mesh import/export and element quality inspection (`pkg/sim/src/fea`) | GPL-2.0 | [gmsh.info](https://gmsh.info) |
| **VTK / ParaView** | `.vtk` unstructured grid and field visualization interchange (`pkg/sim/src/fea`) | BSD-3-Clause | [vtk.org](https://vtk.org) |
| **OpenFOAM** | CFD mesh and boundary-condition interoperability target (`pkg/sim`) | GPL-3.0 | [openfoam.org](https://openfoam.org) |
| **URDF / SDF (Gazebo)** | Open robotics kinematics and dynamics interchange emitted by `pkg/cad/src/robotics` | Apache-2.0 | [sdformat.org](http://sdformat.org) |

## Electronics, EDA & PCB

| Project | Role in Arc | License | Link |
| --- | --- | --- | --- |
| **KiCad** | `.kicad_sch` schematic and `.kicad_pcb` board S-expression exchange (`pkg/cad/src/ecad`) | GPL-3.0 | [kicad.org](https://www.kicad.org) |
| **ngspice** | SPICE netlist and DC/AC/transient circuit simulation bridge (`pkg/cad/src/ecad`, `pkg/sim/src/spice`) | BSD-3-Clause | [ngspice.sourceforge.io](https://ngspice.sourceforge.io) |
| **IPC-2581 / Gerber X2 / Excellon** | Open PCB fabrication, drill, and assembly exchange formats (`pkg/cad/src/ecad`) | Open Spec | [ipc2581.com](https://www.ipc2581.com) |

## Open Standards & Agent Architecture

| Project / Spec | Role in Arc | License / Body | Link |
| --- | --- | --- | --- |
| **ISO / ASME / TCVN / IPC** | Pure `.arcl` norm packs under `std/norms/` governing fits, GD&T, drafting, tolerances, and PCB clearances | ISO / ASME / TCVN / IPC | [iso.org](https://www.iso.org) |
| **glTF 2.0 / STEP AP242 / 3MF / IFC 4.3** | Open 3D PBR/animated, B-Rep/PMI, additive, and BIM interchange formats (`pkg/cad/src/{mcad,bim}`) | Khronos / ISO / 3MF / buildingSMART | [khronos.org/gltf](https://www.khronos.org/gltf/) |
| **Model Context Protocol (MCP) & LSP** | Standard agent and editor server protocols built into `cli/arc/src/{mcp,lsp}` | MIT | [modelcontextprotocol.io](https://modelcontextprotocol.io) |

## Licensing Boundary

Arc's 11-crate workspace (`core/sys`, `core/kernel`, `compiler`, `std`, `pkg/{paper,cad,sim,playground}`, `sdk/rust`, `cli/arc`, `cli/dev`) is Apache-2.0 and links **zero** strong-copyleft (`GPL`/`LGPL`/`AGPL`) C/C++ or Python libraries. File-level weak-copyleft Rust dependencies (`acadrust` and `boolmesh`, both MPL-2.0) and bundled fonts (`ArcLettering.ttf`, OFL-1.1) are recorded in `NOTICE`. For native PDF/SVG rasterization and verification, Arc uses permissive pure-Rust crates (`pdf-writer`, `vello_cpu`, `ttf-parser`). External GPL/BSD solver binaries (`CalculiX`, `Gmsh`, `ngspice`, `OpenFOAM`, `KiCad`) are strictly optional user-installed tools invoked across clean file or subprocess boundaries.
