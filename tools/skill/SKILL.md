---
name: arc
description: Design, check and draw machines written as text with the `arc` command. Use it when a folder holds `.arcl` or `.arql` files, when someone asks for a part, a machine, a drawing, a STEP file or a strength check, and when a DXF or DWG drawing has to be read, reviewed or changed.
---

# Arc

A machine is a folder of `.arcl` files. `arc` works out where every part goes, checks it and draws it. The text is the machine: never edit a drawing or a 3D file that Arc wrote, change the text and write it again.

`arc` carries its own guide, for the version that is installed. Read `arc --skill guide` before you write Arc for the first time.

## Work in this order

1. Start: `arc init plate design`. `arc init --list` names every starter. `arc help all` lists every command.
2. Find a part or a sum: `arc search tapped hole`. Then `arc read std/screw.arcl tapped_hole` shows what it needs.
3. Write one part, then check it: `arc verify design --only fail`.
4. Read back what you made: `arc read design/plate.arcl` shows where everything landed.
5. Hand over: `arc render design/plate.arcl --to dxf,pdf,step -o out/plate`.

## Rules

- Every number has a unit and one home. Say where it came from: `in load = 20 kN given "brief, page 2"`. Use `assumed "why"` when nobody gave it.
- Never invent a source. Never change a `given` number to make a check pass. Say which one stands in the way.
- A failed check prints a `way out` that Arc tried on the whole machine. Use it when it makes sense for the job.
- `arc verify` exits 0 when all holds, 1 when a check failed, 2 when the file cannot be read. A pipe hides that code.
- Read `not checked` at the end of `arc verify` and pass it on. A check that did not run is not a pass.
- Look at the drawing once before you hand it over: `arc render design/plate.arcl --to png -o out/plate.png`.

## Pages

`arc --skill PAGE` prints one page.

| Page | Read it when |
| --- | --- |
| `guide` | you write Arc |
| `build` | you choose how a machine is held, driven and sealed |
| `calc` | you size something, or write the report |
| `checks` | a check fails and you do not see why |
| `errors` | a message has a code |
| `draw`, `sheet` | you choose what a drawing shows |
| `autocad` | someone hands you their DXF or DWG |

## Over MCP

`arc mcp` serves `arc_verify`, `arc_check`, `arc_read`, `arc_fmt`, `arc_sig`, `arc_explain` and the scan tools over standard input and output. It is the same program, so the answers are the same.
