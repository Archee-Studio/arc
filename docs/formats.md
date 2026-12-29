# File formats

`arc build FILE --emit LIST -o DIR` writes any of these. Separate them with commas.

| `--emit` | Writes |
| --- | --- |
| `svg` `pdf` `png` `dxf` `dwg` | the drawing |
| `step` `stl` `glb` | the solid |
| `bom` | the parts list, as CSV and JSON |
| `dossier` `typst` `latex` | a report in Markdown, Typst or LaTeX |
| `ir` | the compiled `.air` file with a summary |
| `wat` | the compiled design as WebAssembly text |

`arc build FILE --into drawing.pdf` writes one file and takes the format from its name.

`dwg` and `dxf` come from [cadaver](https://github.com/Archee-Studio/cadaver) when it is installed, otherwise from the built-in writer. `--drawing-backend` or `ARC_DRAWING_BACKEND` picks one.

`arc import FILE` reads STEP, IGES, 3MF, PLY and XYZ and reports what it left out.

## In the packages

Tests cover these too, but no command writes them for a drawn part.

| Package | Formats |
| --- | --- |
| `pkg/cad` | IGES, 3MF, PLY, OBJ |
| `pkg/sim` | Gmsh `.msh`, NASTRAN `.bdf`, ANSYS `.cdb`, VTK `.vtk`, CalculiX `.inp` and `.frd` |
