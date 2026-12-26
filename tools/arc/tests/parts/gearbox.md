---
type: job
status: open
---
# Gearbox

Slows a motor down and makes it turn harder, for a machine that runs all day.

| Need | Must hold | Given by | Shown by |
| --- | --- | --- | --- |
| N1 | the output is slower by `gearbox.ratio` | file: first gearbox.arcl | rule `speed_is_cut` |
| N2 | it carries `gearbox.power` at `gearbox.speed` | assumed | check `the key under the gear is crushed`, check `the key on the shaft end is crushed`, check `the shaft end twists too hard`; teeth and bearings open |
| N3 | nothing on a shaft slides along it | assumed | check `the gear does not sit on its collar`, check `the far bearing does not sit on its shoulder`, check `the open cover does not hold its bearing` |
| N4 | a warm shaft has room to grow by `line.play` | assumed | check `the shut cover leaves the shaft too much play` |
| N5 | oil stays in | assumed | rule `shaft_exit_is_sealed`; the split is open |
| N6 | oil stays clean | assumed | rule `wheel_stays_off_the_floor` |
| N7 | a workshop can open it without moving the motor | assumed | test: take the lid off the first one |

| Function | Done by |
| --- | --- |
| change speed and torque | `fast.wheel`, `slow.wheel`, their keys |
| carry the shafts | two bearings on each line |
| stop each shaft along its axis | collar, sleeve, shoulder, both covers |
| keep oil in and dirt out | seals, covers, `base`, `lid` |
| let hot air out, look inside, empty the oil | `vent`, `window`, `drain` |
| line up and close the housing | `pins`, then `bolts`, `washers`, `nuts` |

Out of scope: motor, couplings and their guards, frame, foundation bolts.

Goes together: gear, sleeve and bearings onto each shaft; both lines into the base; lid, pins, bolts; seals into covers; covers, screws.

## Open

- N2: do the teeth last in bending and surface pressure? Calculation, then an engineer.
- N2: do the bearings last the hours needed? Nobody gave the hours.
- N2: do the shafts bear bending and fatigue? Forces from the teeth come first.
- N5: what seals the split and the covers: paste or a gasket?
- How much oil, which oil, and how does a person see the level?
- Does splashed oil reach the bearings, and does the housing shed the heat?
- How is it lifted? It weighs too much for one person and has no eye bolts.
- Are the walls stiff and easy to cast? There are no ribs, drafts or rounded corners.
- The bores run through both halves: the sheet must say that they are bored with the lid pinned on.
- Can a socket reach every nut under the split, next to the wall?
- Which materials for the covers, sleeves and keys?
