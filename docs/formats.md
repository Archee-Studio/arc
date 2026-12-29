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

`dwg` and `dxf` come from [cadaver](https://github.com/Archee-Studio/cadaver) when it is installed, otherwise from the built-in writer. `--drawing-backend` or `ARC_DRAWING_BACKEND` picks one.

`arc import FILE` reads STEP, IGES, 3MF, PLY, XYZ, DXF, DWG, Gmsh `.msh`, NASTRAN `.bdf`, ANSYS `.cdb` and VTK, and reports what it left out. It knows a file by its first bytes, then by its ending. It cannot mesh the curved faces of a STEP file yet, and says so.

## In the packages

Tests cover these too, but no command writes them for a drawn part.

| Package | Formats |
| --- | --- |
| `pkg/cad` | IGES, 3MF |
| `pkg/sim` | Gmsh `.msh`, NASTRAN `.bdf`, ANSYS `.cdb`, VTK `.vtk`, CalculiX `.inp` and `.frd` |

A format is one row, `arc_sys::format::Format`, in the package that reads or writes it: `FORMATS` in `pkg/paper`, `pkg/cad`, `pkg/sim` and the compiler. The command line takes its list from those rows.
