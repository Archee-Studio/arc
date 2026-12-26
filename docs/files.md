# Files

Most of the world's machines are not written in Arc. `files` is how they get in, and `engines` is how they get out.

## How far a format goes

A format has one of three levels.

1. **Looks**: says what is in the file.
2. **Lifts**: turns it into Arc, and lists what it could not carry over.
3. **Keeps**: edits the file in place and leaves everything else as it was.

## What Arc reads today

| Folder | Format | Level | Command |
| --- | --- | --- | --- |
| `files/drawing` | DXF, DWG | keeps | `arc read`, `arc verify`, `arc render --change` |
| `files/drawing` | PDF with lines in it | lifts one part | `arc read` |
| `files/scan` | STL, OBJ, PLY, XYZ | lifts | `arc read`, `arc scan` |
| `files/scan` | E57 | lifts the outline of a room | `arc scan lidar` |
| `files/model` | STEP | looks | `arc inspect`, `arc render --to glb` |
| `files/model` | Parasolid, JT, Rhino, OpenSCAD | looks | `arc read` |
| `files/simulation` | Nastran, Ansys, Gmsh, CGNS, Modelica, SDF, QIF | looks | `arc read` |
| `files/circuit` | KiCad board | lifts a case around the board | `arc read` |
| `files/circuit` | IPC-2581, SPICE | looks | `arc read` |

Drawings are the part we trust most. The simulation, circuit and solid model readers have only met small files, so expect gaps with a file from a real project, and send us the ones that fail. SolidWorks and MATLAB have a module here that no command uses yet.

## What Arc writes today

| For | Formats | Command |
| --- | --- | --- |
| drawings | DXF, DWG, SVG, PDF, PNG | `arc render --to` |
| solids and printing | STEP, STL, 3MF, GLB, glTF | `arc render --to` |
| machines and robots | G-code, URDF, MJCF | `arc render --to` |
| reports | PDF, Word, LaTeX, Typst | `arc render --dossier` |

G-code needs one part that names its stock and its operations. A PDF report needs [Typst](https://typst.app) on the computer.

## Rules

- A new format is one module in one of these folders, with a real file that has to pass.
- The same text always gives the same file.
- Arc opens no network connection.
