# File formats

`arc build FILE --emit LIST -o DIR` writes any of these. Separate them with commas.

| `--emit` | Writes |
| --- | --- |
| `svg` `pdf` `png` `dxf` `dwg` | the drawing |
| `step` `stl` `obj` `ply` `glb` | the solid |
| `bom` | the parts list of the solved machine, as CSV and JSON |
| `dossier` `typst` `latex` | a report in Markdown, Typst or LaTeX |
| `ir` | the compiled `.air` file with a summary |
| `wat` | every size of the design as WebAssembly text |

`arc build FILE --into drawing.pdf` writes one file and takes the format from its name. `arc build -h` lists every format with what it does not carry. `dwg-r2013` or `dxf-r12` picks an older release.

`dwg` and `dxf` come from [cadaver](https://github.com/Archee-Studio/cadaver) when linked or installed, otherwise from the built-in writer. `--drawing-backend` or `ARC_DRAWING_BACKEND` picks one.

Build with `cargo build -p arc-cli --features cadaver` for in-memory conversion. Install Blood 0.0.30 or set `CADAVER_LIB_DIR` to a matching static library. An explicit `CADAVER_BIN` selects the command-line adapter. Decoding and provenance reading parse ASCII DXF natively and convert DWG or binary DXF through cadaver when linked or installed; sheet construction and the fallback built-in engine still use acadrust. For repeated work, keep one `arc_paper::codec::cadaver::Session` per worker. Start with `Session::sheet(&sheet)` or `Session::open(&bytes)`. For new points, lines, circles, arcs and text, pass a `Draft` to `Session::draft`. Call `query` for handles, `sources` for unambiguous source spans, then `audit`, `diff`, `png` or `save` on the same drawing. The session keeps the last kind and layer filter.

`arc import FILE` reads STEP, IGES, 3MF, PLY, XYZ, DXF, DWG, Gmsh `.msh`, NASTRAN `.bdf`, ANSYS `.cdb` and VTK, and reports what it left out. It knows a file by its first bytes, then by its ending. It cannot mesh the curved faces of a STEP file yet, and says so.

## In the packages

Tests cover these too, but no command writes them for a drawn part.

| Package | Formats |
| --- | --- |
| `pkg/cad` | IGES, 3MF |
| `pkg/sim` | Gmsh `.msh`, NASTRAN `.bdf`, ANSYS `.cdb`, VTK `.vtk`, CalculiX `.inp` and `.frd` |

A format is one row, `arc_sys::format::Format`, in the package that reads or writes it: `FORMATS` in `pkg/paper`, `pkg/cad`, `pkg/sim` and the compiler. The command line takes its list from those rows.

## Check the flange

With `arc` and `cadaver` on PATH, run the [exchange test](../sdk/python/tests/exchange.py) from the repository root.

```sh
uv run --no-project --python 3.13 --with cadquery-ocp --with ezdxf python sdk/python/tests/exchange.py
```

Open CASCADE reads, rewrites and rechecks the solid against the flange dimensions. ezdxf checks the DXF and the drawing returned through DWG. Repairs fail the test. Set `ACCORE` to the absolute path of an English AutoCAD Core Console to audit each conversion and save a copy as DWG 2018. The R10 check allows for two omitted viewports. Counts alone cannot establish drawing fidelity.
