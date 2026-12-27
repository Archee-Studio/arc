# Start

Make a plate, check it, break it and draw it. This takes about five minutes.

```sh
arc init plate demo
arc verify demo/plate.arcl
```

`demo` now holds the plate in `plate.arcl`, one rule in `spec.arql` and the settings in `Arc.toml`. The check ends with a line like this:

```text
pass: 1 bodies placed, 0 clashes, 3 of 3 checks hold, 1 of 1 rule tests hold
```

Open `demo/plate.arcl` in any editor. Make the plate thinner: change `in thick = 12 mm` to `in thick = 7 mm`. Check again:

```text
spec.arql:5 plate: adapter plate must remain flat under fastener preload
    needs p.thick (7 mm) >= 8 mm
    off by 1 mm; rests on thick = 7 mm
    way out: thick = 8 mm (now 7 mm); every other check holds there
```

The rule in `spec.arql` says how thin the plate may get. Arc tried the way out on the whole plate before it offered it. Put `12 mm` back, then draw the plate:

```sh
arc render demo/plate.arcl --to dxf,pdf,step -o demo/plate
```

That writes `demo/plate.dxf` and `demo/plate.pdf` for the workshop, and `demo/plate.step` for any CAD program.

## Go on

- [First drawing](first-drawing.md) takes a gear reducer from nothing to its drawing.
- `arc init --list` names every starter.
- `arc --help` shows the nine commands to start with; `arc help all` lists every command.
- `arc --skill guide` teaches the language on one page. The pages it can print are in [guide](guide).
- `arc search tapped hole` finds a part, a sum or a word of the language.
- [examples](../examples) holds part of a rocket turbopump and part of a humanoid.
- [Arc in an editor](guide/editor.md) shows errors while you type.
