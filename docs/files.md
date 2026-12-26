# Files

Most of the world's machines are not written in Arc. `files` is how they get in, and `engines` is how they get out.

## What we mean to read

| Folder | Formats |
| --- | --- |
| `files/drawing` | DXF, DWG, PDF |
| `files/model` | STEP, Parasolid, JT, SolidWorks, Rhino, OpenSCAD |
| `files/scan` | STL, OBJ, PLY, XYZ, E57 |
| `files/simulation` | Nastran, Ansys, Gmsh, CGNS, Modelica, MATLAB, SDF, QIF |
| `files/circuit` | KiCad, IPC-2581, SPICE |

## What we mean to write

| For | Formats |
| --- | --- |
| drawings | DXF, DWG, SVG, PDF, PNG |
| solids and printing | STEP, STL, 3MF, GLB, glTF |
| machines and robots | G-code, URDF, MJCF |
| reports | PDF, Word, LaTeX, Typst |

## How far a format goes

A format has one of three levels, and `arc` always says which one it reached.

1. **Looks**: says what is in the file.
2. **Lifts**: turns it into Arc, and lists what it could not carry over.
3. **Keeps**: edits the file in place and leaves everything else as it was.

- A new format is one module in one of these folders, with a real file that has to pass.
- The same text always gives the same file.
- Arc opens no network connection.
