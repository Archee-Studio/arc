---
id: formats
version: 0.1.0
owns: [compiler/src/back/emit, engines/cad, engines/paper, engines/sim, engines/playground, std/norms]
topics: [formats, codecs, import, export, emit, step, dxf, dwg, glb, gerber, spice, urdf, mjcf, gcode, nastran, gmsh, ansys, vtk, ifc]
---

# Engineering Formats Atlas 0.1.0

Arc maps engineering formats across physical-systems history (1956 MIT APT to `.air 0.1.0`) into one strict DAG: primary formats that drive fabrication, simulation, robotics, and review, alongside legacy, proprietary, and specialized formats. Every codec lives in a leaf `engines/*` crate—never inside `core/sys`, `core/kernel`, or `compiler`.

## Three Operations

- **`import`** (`arc import`) — translates an external file into `.arcl` / IR with an explicit `ImportReport` listing every entity imported and skipped (never silent loss); `--dry-run` summarizes container metadata without writing.
- **`export`** (`arc export`) — writes or updates an external format for a downstream tool (`--in-place` preserves untouched foreign metadata).
- **`emit`** (`arc build --emit`) — compiles deterministic, BLAKE3-stamped downstream views from `Air<Solved>` via `arc-sys` (`core/sys/src/fs`).

## Why One `.arcl` + `.air` Replaces Siloed Formats

1. **Live physical truth vs dead snapshots.** Legacy CAD/EDA/CAM files freeze one numeric instance after equations, tolerances, and normative citations are thrown away. `.arcl` keeps SI-8 dimensions, `Interval<Q>` bounds, `per` citations, and `invariant`/`prop` proofs live in `.air 0.1.0` and compiles every format as a downstream view.
2. **One multi-physics graph vs incompatible silos.** Mechanical B-Rep (STEP), circuits (SPICE/Gerber/IPC-2581), solvers (NASTRAN/ANSYS/Gmsh), robotics (URDF/MJCF/Modelica), and civil BIM (IFC) cannot share typed effort-flow ports. Arc links them in one conservation-checked graph with persistent BLAKE3 `TopoId`s.
3. **Hot-Tier incremental linking vs monolithic rewrites.** Legacy containers force full-file reparses on any edit. `.air 0.1.0` splits public `seal_id` (`0x01..0x04`) from private bodies (`body_id`), delivering sub-millisecond incremental relinks and exact ECO diffs.

## Domain Format Map

Bold extensions mark primary contracts. `Ops` states the compiler contract (`emit`, `import`, `import+emit`, `import+export+emit`, or `bridge` for proprietary vendor containers).

### 1. Mechanical B-Rep & Parametric CAD (`engines/cad/src/mcad`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.step`, `.stp`** | [ISO 10303-21](https://www.iso.org/standard/63141.html) STEP AP214/AP242 | 1994 | `import+emit` |
| **`.igs`, `.iges`** | ANSI IGES 5.3 | 1980 | `import+emit` |
| **`.x_t`, `.x_b`** | Siemens Parasolid XT | 1988 | `bridge` |
| **`.3dm`** | [OpenNURBS](https://www.rhino3d.com/features/developer/opennurbs/) / Rhino | 1998 | `import+emit` |
| **`.jt`** | ISO 14306 Siemens JT | 1997 | `import` |
| **`.sldprt`, `.sldasm`** | Dassault SolidWorks | 1995 | `bridge` |
| **`.scad`** | OpenSCAD CSG | 2010 | `import` |
| `.sat`, `.sab` | Spatial ACIS B-Rep | 1989 | `bridge` |
| `.catpart`, `.catproduct` | Dassault CATIA V5 | 1998 | `bridge` |
| `.prt`, `.asm` | PTC Creo / Siemens NX | 1987 | `bridge` |

`engines/cad/src/mcad` also supplies PMI diffs (`pmi_diff`, backing `arc diff`), involute gear tooth geometry (`involute_tooth`), 3D harness routing (`harness_route`), and manufacturing/DFM proofs (`reach`, `cast_proof`, `dfm_proofs`).

### 2. 2D Drafting, Drawings & Vector Sheets (`engines/paper`)

`engines/paper` (`arc-paper`: `lower`, `project`, `layout`, `codec`, `ink`) turns the 3D model of an `.arcl` file into a formal sheet. It is the only drawing engine:

- **Sheet:** `lower` reads the design; `project` projects views and sections; `layout` places sizes, tables, title block, paper and scale; `ink` draws primitives; `codec` writes SVG, DXF, DWG, PDF, and PNG using `CadaverCodec` (primary) with `AcadrustCodec` fallback.
- **Zoom:** `layout/zoom.rs` crops an SVG sheet to a named part or view (`arc build --focus`).
- **Plain views:** `plain.rs` draws three simple views from a bare mesh, for designs that have no sheet.

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.dxf`** | Autodesk DXF | 1982 | `import+export+emit` |
| **`.svg`** | [W3C SVG](https://www.w3.org/TR/SVG2/) 1.1 / 2 | 2001 | `emit` |
| **`.dwg`** | AutoCAD DWG | 1982 | `import+export+emit` |
| **`.pdf`** | ISO 32000 Vector Sheet / PRC | 1993 | `import+emit` |
| `.hpgl`, `.plt` | HP Graphics Language Plotter | 1977 | `import` |
| `.cgm` | ISO 8632 Metafile (S1000D/Aero) | 1987 | `import` |
| `.eps`, `.ps` | Adobe PostScript | 1984 | `import` |
| `.dgn` | Bentley MicroStation | 1984 | `bridge` |
| `.ai` | Adobe Illustrator Vector | 1987 | `bridge` |
| `.wmf`, `.emf` | Windows Metafile | 1988 | `import` |

### 3. 3D Meshes, Visual Assets & Real-Time Scenes (`engines/cad/src/mcad`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.glb`** | [Khronos glTF 2.0](https://registry.khronos.org/glTF/) Binary | 2017 | `emit` |
| **`.stl`** | 3D Systems Stereolithography | 1987 | `import+emit` |
| **`.obj`, `.mtl`** | Wavefront OBJ / Material | 1984 | `import+emit` |
| **`.gltf`** | Khronos glTF 2.0 JSON | 2015 | `emit` |
| **`.usd`, `.usda`, `.usdc`** | [OpenUSD](https://openusd.org/) | 2016 | `import+emit` |
| `.fbx` | Autodesk Filmbox | 1996 | `bridge` |
| `.dae` | ISO/PAS 17506 COLLADA | 2004 | `import` |
| `.abc` | Alembic Baked Geometry | 2011 | `import` |
| `.wrl`, `.x3d` | ISO 19776 VRML / X3D | 1994 | `import` |
| `.off` | Geomview Object File Format | 1990 | `import` |

### 4. 3D Scanning, Point Clouds, Metrology & Additive (`engines/cad/src/mcad`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.3mf`** | [3MF Consortium](https://3mf.io/) XML Model | 2015 | `import+emit` |
| **`.brep`, `.brp`, `.ply`** | OpenCASCADE BRep / Stanford PLY | 1994 | `import+emit` |
| **`.e57`** | ASTM E2807 LiDAR Imaging | 2011 | `import` |
| **`.qif`** | ISO 23952 Quality Information | 2013 | `import+emit` |
| `.xyz`, `.pts` | ASCII Point Cloud | 1985 | `import+emit` |
| `.las`, `.laz` | ASPRS LiDAR Point Cloud | 2003 | `import` |
| `.amf` | ISO/ASTM 52915 Additive | 2011 | `import` |
| `.cli`, `.sli` | Common Layer Interface Slices | 1994 | `emit` |
| `.dmis` | ISO 22093 CMM Inspection | 1985 | `import+emit` |
| `.vdb` | OpenVDB Sparse Voxels | 2012 | `import` |

### 5. CAM, CNC Machining & Tooling (`engines/cad/src/cam`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.gcode`, `.nc`, `.tap`** | ISO 6983 / RS-274D CNC | 1958 | `emit` |
| `.apt`, `.cl` | MIT APT / Cutter Location | 1956 | `import` |
| `.stpnc` | ISO 14649 STEP-NC | 2003 | `import+emit` |
| `.h` | Heidenhain Klartext CNC | 1976 | `emit` |
| `.mpf`, `.spf` | Siemens Sinumerik NC | 1985 | `emit` |
| `.eia` | Fanuc / Mazak EIA Tape | 1972 | `emit` |
| `.gtc` | ISO 13399 Generic Tool Catalog | 2014 | `import` |
| `.p21` | ISO 13399 Cutting Tool Data | 2006 | `import` |
| `.mtc` | ANSI/MTC1.4 MTConnect | 2008 | `import` |
| `.job` | Laser / Waterjet Nesting | 1995 | `emit` |

`engines/cad/src/cam` also includes sheet-metal unfolding (`sheet_metal` and `flat_pattern`), 2D `nesting`, and `trochoidal` clearing planners.

### 6. Electronics, PCB Fabrication & EDA (`engines/cad/src/ecad`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.gbr`** | [Ucamco Gerber](https://www.ucamco.com/en/gerber) RS-274X / X2 | 1980 | `emit` |
| **`.drl`, `.xln`** | Excellon NC Drill | 1979 | `emit` |
| **`.kicad_pcb`, `.kicad_sch`** | [KiCad](https://www.kicad.org/) S-Expression | 2013 | `import+export+emit` |
| **`.ipc2581`** | [IPC-2581](https://www.ipc2581.com/) Rev C Fab | 2004 | `import+emit` |
| **`.cir`, `.sp`** | UC Berkeley SPICE Netlist | 1973 | `import+emit` |
| `.odb`, `.tgz` | ODB++ PCB Manufacturing | 1995 | `bridge` |
| `.edif` | EIA-548 Schematic Interchange | 1985 | `import` |
| `.ibis` | IEEE 1497 I/O Buffer Model | 1993 | `import` |
| `.s2p`, `.snp` | Touchstone RF S-Parameters | 1984 | `import` |
| `.gds`, `.lef`, `.def` | Calma GDSII / IC Physical | 1971 | `import+emit` |

### 7. CAE, FEA, CFD & Scientific Simulation (`engines/sim`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.msh`** | [Gmsh](https://gmsh.info/) v4.1 Mesh | 2000 | `import+emit` |
| **`.bdf`, `.nas`** | NASA NASTRAN Bulk Data | 1968 | `import+emit` |
| **`.cdb`, `.ans`** | ANSYS APDL / CDB | 1970 | `import+emit` |
| **`.vtk`, `.vtu`** | [Kitware VTK](https://vtk.org/) Unstructured | 1994 | `import+emit` |
| **`.cgns`** | [AIAA/NASA CGNS](https://cgns.github.io/) CFD | 1994 | `import+emit` |
| **`.m`, `.mat`** | MathWorks MATLAB | 1984 | `import` |
| `.inp` | Abaqus / CalculiX FEA | 1978 | `import+emit` |
| `.k`, `.dyn` | LS-DYNA Explicit Dynamics | 1976 | `import+emit` |
| `.exo`, `.e` | Sandia Exodus II FEA | 1992 | `import+emit` |
| `.foam`, `.xdmf` | OpenFOAM / XDMF Fields | 2004 | `import+emit` |

`engines/sim` pairs these adapters (`fea`, `calculix`, `mujoco`, `spice`, `solvers`) with a built-in pure-Rust quadratic tet solver (`c3d10`), structural FEA (`fea`), and modal frequency response (`modal_frf`).

### 8. Robotics, Multibody Dynamics & Systems (`engines/cad/src/robotics`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.urdf`, `.xacro`** | [ROS URDF](https://wiki.ros.org/urdf) | 2009 | `import+emit` |
| **`.mjcf`** | [MuJoCo](https://mujoco.readthedocs.io/) MJCF XML | 2012 | `emit` |
| **`.sdf`** | [Open Robotics SDFormat](http://sdformat.org/) | 2011 | `import+emit` |
| **`.mo`** | [Modelica](https://modelica.org/) Acausal DAE | 1997 | `import+emit` |
| `.fmu` | FMI 2.0 / 3.0 Co-Simulation | 2010 | `emit` |
| `.srdf` | MoveIt Semantic Robot | 2012 | `emit` |
| `.slx`, `.mdl` | Simulink Block Diagrams | 1990 | `bridge` |
| `.sysml` | OMG SysML v2 Systems | 2023 | `import+emit` |
| `.mcap` | Foxglove / ROS 2 Telemetry | 2022 | `import` |
| `.bvh`, `.trc` | Kinematic Motion Capture | 1995 | `import` |

### 9. Civil, Architecture, BIM & Geospatial (`engines/cad/src/bim`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.ifc`** | [buildingSMART](https://www.buildingsmart.org/) ISO 16739 IFC4 | 1997 | `import+emit` |
| `.rvt`, `.rfa` | Autodesk Revit BIM | 2000 | `bridge` |
| `.bcf`, `.bcfzip` | BIM Collaboration Format | 2009 | `import+emit` |
| `.gbxml` | Green Building Energy XML | 2000 | `import` |
| `.citygml`, `.cityjson` | OGC 3D City Models | 2008 | `import+emit` |
| `.landxml` | Civil Alignment & Grading | 2000 | `import` |
| `.shp`, `.gpkg` | Esri Shapefile / OGC GeoPackage | 1998 | `import` |
| `.geojson` | RFC 7946 Geospatial JSON | 2008 | `import+emit` |
| `.kml`, `.kmz` | OGC Keyhole Markup | 2005 | `import` |
| `.cobie` | NBIMS Facility Handover | 2007 | `emit` |

### 10. IR, Compute, Proofs, BOM & Dossiers (`compiler/src/back/emit`)

| Ext | Format / Spec | Era | Ops |
| --- | --- | --- | --- |
| **`.air`** | Arc IR `0.1.0` ([ir.md](../lang/ir.md)) | 2026 | `import+emit` |
| **`.wat`, `.wasm`** | [W3C WebAssembly](https://webassembly.github.io/spec/) | 2017 | `emit` |
| **`.typ`** | [Typst](https://typst.app/) Dossier Typesetter | 2023 | `emit` |
| `.tex` | Knuth LaTeX | 1978 | `emit` |
| `.csv`, `.json` | ICF-Folded BOM & Tables | 1972 | `emit` |
| `.docx`, `.odt` | ISO 29500 / ODF Reports | 2006 | `emit` |
| `.spdx`, `.cdx` | ISO 5962 / CycloneDX HBOM | 2011 | `emit` |
| `.smt2` | SMT-LIB 2 Solver Queries | 2010 | `emit` |
| `.lean` | [Lean 4](https://lean-lang.org/) Proof Certificates | 2021 | `emit` |
| `.h5`, `.nc` | HDF5 / NetCDF Field Archives | 1989 | `import+emit` |

### 11. Interactive Playground (`engines/playground`)

`engines/playground` embeds a self-contained, zero-CDN loopback HTTP server launched via `arc playground [FILE] [--port N] [--knobs DIR]` (default `127.0.0.1:4173`). It serves:

- **Viewer & Arc Texture:** interactive GLB scene with `Metal` and `CAD` modes, self-hosted typography, and toggleable Arc Texture surface rendering.
- **Live agent-driven sliders:** discovers `.knobs.json` specs (editable by agents via MCP `arc_playground_knob` and listed via `arc_playground_list`) and rebuilds parametric previews on slider change.
- **Loopback endpoints:** `GET /health`, `GET /knobs`, `GET /model`, `GET /live` (SSE reload), `POST /check`, `POST /full`, `POST /edges`, and `POST /glb`.

### 12. Normative Standard Packs (`std/norms`, `std/src/norms.rs`)

`std/norms` lives inside `arc-std` (`std`) and ships 50 dated pure-`.arcl` standard-pack files behind explicit `NormRef` provenance citations, backed by `std/src/{crosswalk,materials,norms}.rs`:

| Pack | Path | Scope |
| --- | --- | --- |
| **ISO** | `std/norms/iso` | Fits (`ISO 286-2:2010`), general tolerances, GD&T, gears, bearings, fasteners, seals, materials, drafting, robotics |
| **TCVN** | `std/norms/tcvn` | Drafting (`TCVN 3821`), steel structures (`TCVN 5575`), bridges, cranes/conveyors, welds/castings, QCVN electrical and safety |
| **ASME** | `std/norms/asme` | GD&T (`Y14.5`), fits (`B4`), threads (`B1`), shafts/keys (`B17`), BPVC VIII, piping (`B31`), springs/welds, bridges |
| **IEC** | `std/norms/iec` | Insulation, IP enclosures, EMC, power/motors, batteries/sensors, machine safety |
| **IPC** | `std/norms/ipc` | Clearance, trace ampacity, land patterns, flex bend, high-speed/thermal, assembly/soldering |
