# Calculations and the report

A calculation is a shapeless part: `arc verify` judges it, the shape reads it, the report prints it. Write a number once.

Commands: `arc search bearing life`, `arc read FILE life.load`, `arc render FILE --dossier pdf`.

## Find the method

Plain words give the part, inputs and file to `use`:

```sh
arc search bearing life
arc search weld
arc read std/joint.arcl      # a card per part: inputs, parts, values
arc read std/joint.arcl bolt_joint --source   # one part's formulas, tables and sources
```

- `std/drive`: power, speed, torque; spur and helical gears, `gear_peak` for a jolt; chains; `pull_torque`, `load_cycle`, `power_table`
- `std/belt`: `v_belt` chooses section, pulleys, number of belts, tension, pull on the shafts
- `std/coupling`: `coupling_choice`; `std/lubricate`: `oil_choice`, `bearing_grease`; `std/seat`: `fit_choice`
- `std/lead`: lead screws: torque up and down, self-locking, nut pressure, buckling
- `std/motor`: motor frame, speed, torque from power and poles; `motor_choice` compares poles
- `std/worm`: slip, efficiency, tooth stress, forces, oil heat
- `std/bevel`: straight bevel tooth stress, forces
- `std/strength`: `shaft_loads` (reactions, top moment); shaft stress, fatigue, twist; beams, columns, plates; sections
- `std/joint`: bolts, keys, press fits, welds; `std/key`: key and slot sizes, `key_limits`
- `std/life`: bearing ratings, hours, `bearing_pair` (thrust of two facing bearings)
- `std/fit`: ISO 286 limits, clearance, interference
- `std/spring`: springs; `std/material`: steel strength, hardness

## Write it

```arcl
arc 0.1.0

use std/drive
use std/joint
use std/life
use std/material
use std/strength

part hoist {
  in power = 2.2 kW given "brief, page 1"
  in speed = 60 rpm given "brief, page 1"
  in hours = 10000 h assumed "two years in two shifts"
  in reach = 80 mm assumed "half the drum, until the frame is drawn"
  in pull = 5 kN assumed "rope force from the drum size"

  drum = drive_step { power = power, speed = speed }
  steel = steel_strength { name = "C45", state = "tempered" }
  moment = pull * reach
  strength = shaft_fatigue { d = body.d, moment = moment, torque = drum.torque, tensile = steel.tensile }
  grip = key_stress { d = body.d, length = 80 mm, torque = drum.torque }
  life = bearing_life { size = "6210", speed = speed, radial = pull, hours = hours }

  material = "C45"
  body = cylinder { d = 50 mm, length = 300 mm }
}
```

- `given`, `measured` or `assumed` on every load, speed and life (if vague, assume usual values, say why); `arc verify` lists what rests on each.
- Omitted inputs keep the usual value (`safety`), shown in the report.
- A failed check names the gap and a way out Arc tried.
- `arc read FILE life.load life.hours key.pressure`: many results; one path or `--why` adds formula and sources.
- `sums: N still missing`: each line names a part or a typed number with no sum behind it, and its fix. Add it, sizes read from the parts. The first draft may have them, the hand-over may not.

---
## Worm reducer

The worm heats, the wheel wears: `worm_strength`, `worm_force`, `worm_heat` go together on one module, teeth, `q`. Real machine: [gearbox](https://github.com/Archee-Studio/gearbox).

```arcl
arc 0.1.0

use std/bearing
use std/joint
use std/key
use std/life
use std/material
use std/strength
use std/worm

part worm_reducer {
  in torque = 250 Nm given "brief, page 1"
  in speed = 1450 rpm given "motor plate"
  in hours = 10000 h assumed "two years in two shifts"
  in module = 5 mm
  in teeth = 40
  in starts = 2
  in q = 10
  in reach = 40 mm assumed "from the wheel to each bearing, until the housing is drawn"

  strength = worm_strength { torque = torque, speed = speed, hours = hours, module = module, teeth = teeth, starts = starts, q = q }
  force = worm_force { torque = torque, wheel_d = pair.wheel.pitch_d, lead_angle = strength.mesh.lead_angle, friction_angle = strength.mesh.friction_angle }
  heat = worm_heat { loss = strength.mesh.loss, centre = pair.centre, fan = 29 W/m^2/K assumed "a fan on the motor end of the worm, 1500 rpm" }

  across = force.wheel_tangential / 2
  up = force.radial / 2 + force.wheel_axial * pair.wheel.pitch_d / (4 * reach)
  load = sqrt(across^2 + up^2)
  steel = steel_strength { name = "C45", state = "tempered" }
  bend = shaft_fatigue { d = shaft.wheel.d, moment = load * reach, torque = torque, tensile = steel.tensile }
  life = bearing_life { size = "6210", speed = speed / strength.mesh.ratio, radial = load, axial = force.wheel_axial, hours = hours }
  grip = key_stress { d = shaft.wheel.d, length = pair.wheel.width, torque = torque }

  pair = worm_pair { module = module, teeth = teeth, starts = starts, q = q, seat_d = 30 mm, bore = shaft.wheel.d }
  shaft = wheel_shaft { wheel_length = pair.wheel.width }
  near = bearing { size = "6210" }
  far = bearing { size = "6210" }
  join shaft.wheel on pair.wheel.body
  join near in shaft.near.start
  join far on shaft.collar.end
}

part wheel_shaft {
  in wheel_length = 45 mm
  material = "C45"
  near = cylinder { d = 50 mm k6, length = 30 mm }
  wheel = cylinder { d = 55 mm k6, length = wheel_length }
  collar = cylinder { d = 62 mm, length = 6 mm }
  far = cylinder { d = 50 mm k6, length = 60 mm }
  join near, wheel, collar, far
}
```

`reversing = true`: load turns both ways; `must_hold = true`: must not drive the worm back. Bronze not in the table: `contact_limit`, `root_limit`.

---
## Bevel reducer

The small gear overhangs, so its near bearing carries more than the tooth force.

```arcl
arc 0.1.0

use std/bevel
use std/drive
use std/life
use std/material
use std/roller
use std/strength

part bevel_reducer {
  in power = 4 kW given "motor plate"
  in speed = 960 rpm given "motor plate"
  in hours = 10000 h assumed "two years in two shifts"
  in module = 3 mm
  in teeth = 24
  in mate_teeth = 60
  in hardness = 250 assumed "C45 tempered, the softer gear"
  in overhang = 45 mm assumed "from the small gear to its first bearing"
  in between = 90 mm assumed "two times the overhang keeps the small gear straight"

  drive = drive_step { power = power, speed = speed, ratio = mate_teeth / teeth, efficiency = 0.96 }
  strength = bevel_strength { torque = drive.torque, speed = speed, module = module, teeth = teeth, mate_teeth = mate_teeth, hardness = hardness }
  force = bevel_force { torque = drive.torque, mean_d = strength.mean_d, cone = strength.cone }

  tilt = force.radial * overhang - force.axial * strength.mean_d / 2
  moment = sqrt((force.tangential * overhang)^2 + tilt^2)
  load = sqrt(force.tangential^2 + force.radial^2) * (overhang + between) / between
  steel = steel_strength { name = "C45", state = "tempered" }
  bend = shaft_fatigue { d = pinion_shaft.near.d, moment = moment, torque = drive.torque, tensile = steel.tensile }
  life = bearing_life { size = "30207", speed = speed, radial = load, axial = force.axial, hours = hours }

  pair = bevel_pair { module = module, pinion_teeth = teeth, wheel_teeth = mate_teeth, width = strength.width, pinion_bore = pinion_shaft.nose.d, wheel_bore = 40 mm }
  pinion_shaft = pinion_shaft { nose_length = pair.pinion.mount - pair.pinion.apex, between = between }
  near = taper_bearing { size = "30207" }
  far = taper_bearing { size = "30207" }
  join pinion_shaft on pair.pinion.opening
  join near on pinion_shaft.near
  join far on pinion_shaft.near { at = between + near.table.width, flip = true }
}

part pinion_shaft {
  in nose_length = 40 mm
  in between = 90 mm
  material = "C45"
  nose = cylinder { d = 26 mm k6, length = nose_length }
  collar = cylinder { d = 42 mm, length = 10 mm }
  near = cylinder { d = 35 mm k6, length = between + 20 mm }
  end = cylinder { d = 30 mm k6, length = 60 mm, end_chamfer = 1 mm }
  join nose, collar, near, end
}
```

---
## Lead screw

`screw_drive`: every sum of a trapezoidal screw and nut; parts `lead_screw`, `lead_nut`, `lead_flange_nut`.

```arcl
arc 0.1.0

use std/lead
use std/material

part feed {
  in force = 2 kN assumed "cutting force on the slide"
  in travel = 200 mm assumed "stroke of the slide"

  steel = steel_strength { name = "C45", state = "normalised" }
  drive = screw_drive { size = "Tr20x4", force = force, length = screw.length, nut_length = nut.length, yield = steel.yield, speed = 100 rpm, ends = "fixed_pinned" }

  screw = lead_screw { size = "Tr20x4", length = travel + 100 mm }
  nut = lead_flange_nut { size = "Tr20x4" }
  join nut on screw.body { at = 120 mm }
}
```

Oil and shaking let a self-locking screw creep: `must_hold = true` checks it, else add a brake. `collar_d`: a plain collar takes the thrust.

## Own method, when std has none

- Own part: inputs, formulas, `check`, `source = "book, equation"`, its range in `about`.
- Values from a table or a maker: inputs with `given "where it stands"`. Never invent a source.
- Loops, curves, fitting: `python3`, result in as an input with its origin.

```arcl
arc 0.1.0

part brake_heat {
  about = "how warm a steel brake disc gets in one stop"
  in mass: mass
  in speed: velocity
  in disc: mass
  in limit = 200 K

  source = "kinetic energy into the disc, no cooling; steel holds 460 J/(kg*K)"
  heat = mass * speed ^ 2 / 2
  rise = heat / (disc * 460 J/kg/K)
  check rise <= limit, "the disc gets too hot in one stop; make it heavier"
}

part brake {
  stop = brake_heat { mass = 900 kg given "brief", speed = 12 mps given "brief", disc = 6 kg }
}
```

`std` sizes first; it lacks profile-shifted spur or bevel teeth, spiral bevel, V-belts above section C, spring wire strength, weld fatigue, bolts under changing load. Say so; name who checks it.

---
## Dossier, the design report

```sh
arc render design/hoist.arcl --dossier pdf -o outputs/hoist.pdf
arc render design/hoist.arcl --dossier docx -o outputs/hoist.docx
```

Combining `--to pdf` and `--dossier pdf -o outputs` writes `outputs/<stem>.pdf` (drawing) and `outputs/<stem>.dossier.pdf` (report) with no filename collision.

`--part frame` picks the assembly the report is of. `--dossier` writes `pdf` (through `typst`), `docx` (Word equations, SVG figures), `tex` (`tectonic` or `xelatex` makes the PDF) or `typ` (same as `--to typ`). All four hold the same headings, values and formulas.

- Ready to hand in: title page, contents, overview with each deciding check, the brief, then one chapter per calculation: values it starts from, each step (why, formula in symbols, numbers, result), tables read, sizes tried, checks with margin, results. Assumed values, drawings, conclusion and references close it. `cad.language` sets its language.
- A failed check, or strength nobody proved, stands on the first page.
- Chapters come from the parts that calculate. A step shows the branch and the terms that count in this design; equal sums share one table. A part may hold `let signs = { contact = "sigma_H" }` for its symbols and `let notes = { contact = "why we look at it" }` for its reasons. In a report of another language `let labels = { worm_input_torque = "..." }` names your own values in it. The render lists every text of yours in another language than the report. A std check, and one of yours that starts as a fault ("too thin", "cannot turn"), reads "Guards against" while it holds.
- A library part may put its sums in a shared chapter: `dossier = { chapter = "Lubrication", rank = 4, shows = ["grade"], gaps = ["when to change the oil comes from its maker"] }`; `shows` limits the results worked out, `gaps` are named as not proven. `dossier = { why = "..." }` on a drawn part is its reason. Cast parts get their sections and the parts around them a chapter of their own.
- Headings come from `name` and `about`, checks from their words: write those for the reader. A `job.md` beside the design joins in, and there a backticked value such as `hoist.power` prints its number.
- Names, project and number come from `cad.title`; `dossier = { revision = "B", date = "2026-12-21" }` adds the rest. Unknown stays empty.
- Never edit it; change the design, render again. Own words live in `report.typ` beside it, with `#include "hoist.typ"`; `#import "hoist.typ": value` then `#value("life.load")` prints a number of the design.
- Own look (typ and pdf only): `dossier = { look = "firm.typ" }`. That file redefines any of `chapter`, `section`, `part`, `sheet`, `step`, `check`, `choice`, `picture`, `gap`, `sources`, `front`, `lists`, `dossier`; the rest keeps the usual look. `typst compile --input show=short` leaves out the worked steps.
- Look: `typst compile outputs/hoist.typ 'scratch/page-{p}.png'`.
