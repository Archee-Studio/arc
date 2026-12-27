# First drawing

From nothing to the drawing of a gear reducer, with every sum behind it. It takes a few minutes. The steps are written for an agent, and a person can follow them just as well.

If anything goes another way than it says here, stop and read what `arc` said. It names the line and what to do.

## 1. Look at the tool

```sh
arc --version
arc --skill guide
```

The second command prints how Arc works, for the version on this computer.

## 2. Start from a machine that works

In an empty folder of your own:

```sh
mkdir drawing && cd drawing
arc init drive reducer
arc verify reducer
```

**Go on when** the answer starts with `pass` and says `536 checks pass`. That is a gearbox with two shafts, two gears, four bearings and a cast housing, sized for a motor of 3 kW.

## 3. Give it a real job

Ask the person three things: what it drives, how strong the motor is, and how fast the motor turns. The answers go in `reducer/calc/plan.arcl`. The first two lines to change are:

```text
in power = 3 kW assumed "replace with the brief's power"
in speed = 1450 rpm assumed "replace with the brief's speed"
```

Write `given` for a number somebody gave you, and where it came from:

```text
in power = 11 kW given "what the person asked for"
```

Write `assumed` for a number you chose, and why. If nobody answers, take 11 kW, keep 1450 rpm, and tell them so:

```text
in power = 11 kW assumed "no answer; the example in Arc's first drawing"
```

What it drives stands further down in the same file, twice, as `machine = "belt conveyor"`. It can be `fan`, `belt conveyor`, `chain conveyor`, `pump`, `reversing`, `crusher` or `hoist`. If you leave it, say so.

## 4. Let it fail

```sh
arc verify reducer --only fail
```

The gearbox was made for 3 kW. At 11 kW Arc finds six problems: the teeth are too weak, and with the thicker shafts the bearing covers run into each other. The first one says:

```text
the tooth faces pit; use harder steel, a larger centre distance or wider wheels
```

Never change the power to make that go away. Change the design. Bigger teeth are stronger and move the shafts further apart, so one change fixes all six. Make `module` 4 mm:

```text
in module = 4 mm assumed "3 mm pits at 11 kW"
```

## 5. Hold the size others count on

The shafts now stand 168 mm apart. Whoever makes the frame counts on that number, so write it in `reducer/contract.json`, in place of the empty `sizes`:

```json
"sizes": [{ "name": "centre", "target_mm": 168.0, "tol_mm": 0.1, "part": "plan" }],
```

From now on `arc verify` fails when that size moves, and says what it was and what it is. When you meant the change, write the new number. When you did not, you found a mistake. Hold only the sizes somebody else needs.

**Go on when** `arc verify reducer` starts with `pass`.

## 6. Draw it

```sh
arc render reducer/drive.arcl --to dxf,pdf,png,step -o out/drive
```

| File | For |
| --- | --- |
| `out/drive.pdf` | reading and printing |
| `out/drive.dxf` | AutoCAD and other drawing programs |
| `out/drive.step` | any 3D program |
| `out/drive.png` | a quick look |

**Look at the picture** before you show it. You should see three views, a parts list of 31 lines, and 11 kW in the table called Technical data.

## 7. Hand it over

Show the person `out/drive.pdf`, and tell them:

- what you changed, and why;
- which numbers are still assumed. `arc verify reducer` lists them, heaviest first;
- what Arc did not check. It is at the end of the same answer.

A passed check is not a signature. An engineer still has to agree before anyone makes it.

## Next

- `arc --skill calc` for the full report with every sum.
- `arc --skill draw` to choose what the drawing shows.
- [The gearbox](https://github.com/Archee-Studio/gearbox) for a whole machine made this way.
