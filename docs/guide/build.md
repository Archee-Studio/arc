# From what it must do to what holds it

List what the machine has to do first. This page gives the usual answer to each function. Finish one shaft or slide before the next. `arc search NAME` shows what each takes.

## Ask before you draw

Seven questions, in this order. Each answer names a force, a motion, heat, oil, a tool or a hand. A shape without such a reason is taste: take the plain one.

| Ask | It leads to | Not when |
| --- | --- | --- |
| 1. What load goes where, down to the floor? | metal on that line: a rib from seat to foot, the bolt as close to the force as a spanner allows; costly metal only where its property works | the sum shows the plain wall holds |
| 2. What moves? | two supports well apart, one stop each way, a gap around the whole path | |
| 3. What gets warm? | one support holds both ways, the other slides with a gap over `12e-6 x length x rise` for steel | short and cool: each support stops one way, with play |
| 4. What must be sealed or oiled? | a way to fill, read the level, drain at the lowest point, breathe; a ring between grease and oil | dry, or greased for life |
| 5. How is each part made? | cast: round corners (`round = 5 mm` on each join), draft, even wall that follows what is inside; milled: a cutter radius in each inner corner; welded: plain plates, room for the torch | |
| 6. How does it get in? | an opening wider than all that passes it: a split through the axis, or a cartridge in a larger bore; no screw hole on a joint line; two pins where halves are bored together | it passes the bore of its own bearing: bore and cover; `arc read FILE --steps` gives the order it goes together and names what has no way in |
| 7. Who sets, checks, repairs it? | one adjuster (shim, nut, screw) for a gap that adds up many parts, named in the notes; a way to push a glued joint apart; a lifting point above the centre of mass from about 25 kg | one part alone sets the gap |

The same questions, two unlike machines:

| | Shaft of a hot water pump | Bench vise |
| --- | --- | --- |
| load | belt pull across, water push along | jaw force bends the fixed jaw: thick at its root |
| moves | turns in two bearings | slides: long guide, a stop at the end |
| warm | yes: bearing at the belt holds, the other slides | no: nothing to do |
| oil, seal | packing to the water, grease in the bearings, a ring between | a drop of oil, no seal |
| made | frame cast | few: milled; many: cast |
| gets in | from the belt end, bores step down | jaw slides on from the front |
| set, repaired | packing nut, reached by hand | a strip with screws takes up wear; jaw plates come off |

## Choose the drive

| Need | Usual choice | But |
| --- | --- | --- |
| slow down, shafts side by side | helical `gear_wheel`, up to about 6 in one step, 35 in two | spur if a wheel slides or nothing may push along the shaft |
| turn the corner | `bevel_pair`, up to about 4 in one step | |
| 8 to 80 in one step, shafts square and apart | `worm_pair`; worm below the wheel up to about 5 m/s so oil reaches it, above if faster, as the ready `worm_line` lies | 10 to 30 percent becomes heat |
| shafts far apart | belt first after the motor: fast side, quiet, slips when jammed; chain on the slow side: no slip | |
| turn into push | `lead_screw` slow and may hold by itself; `rack` fast and long; cylinder for force | |
| join two shafts | in one frame: none or rigid; motor on its own feet: `jaw_coupling`; at an angle: universal joint | |

## Carry the shaft

| Load | Bearing |
| --- | --- |
| mostly across | `bearing` (deep groove), takes some push too |
| heavy across | `cylinder_bearing`, free along the shaft, so it is also the loose end |
| across and along (helical, bevel, worm) | `taper_bearing` or `angular_bearing`, always two against each other |
| only along | `thrust_bearing` beside two that carry across |
| housings apart, shaft bends | self-aligning |

How the two work together:

1. **Short shaft, up to about 300 mm, little heat:** each bearing stops one way. Shoulders push the inner rings, covers push the outer ones, with 0.2 to 0.5 mm play set by shims. Two taper bearings the same way, set to the maker's play.
2. **Long or warm shaft, worm:** one end fixed both ways, on both rings; the other free to slide in the housing, or a `cylinder_bearing`.
3. **Gear outside the two bearings:** a taper pair back to back, as far apart as you can, adjusted with a `lock_nut`.

The ring that turns under the load sits tight, the other slides in. The overhang stays short.

## Hold, locate, seal

| Function | Usual | Instead |
| --- | --- | --- |
| stop along the shaft | a shoulder on one side; on the other a `spacer` up to the next ring | `circlip` for light push; `lock_nut` and `tab_washer` for heavy or adjusted; plate and screw at a shaft end |
| carry torque | `key`; hub 1 to 1.5 d long, the seat 2 mm shorter than the hub so the ring presses the hub | `spline` for shock, both ways or sliding; press fit if never taken off; two keys carry about 1.5 times one |
| clamp | bolt and nut if both sides are open | cap screw into a blind hole, seldom opened; `stud` in iron or aluminium, opened often |
| place | two `dowel` pins, far apart, not symmetric; screws never place | spigot in a bore for round parts |
| stop a nut | enough stretch, 4 to 5 d between head and nut | glue, wedge washer, `cotter`, `tab_washer`; a split spring washer does not hold a strong bolt |
| seal a turning shaft | `seal`, lip to the oil, under about 10 m/s | dust: second lip or felt; fast: labyrinth |
| seal a cover or split | `cover` with gasket or shims; paste on a split that sets a bore | `o_ring` for pressure |
| feed with oil | gears dip one tooth to a third of the radius and splash from about 3 m/s; bearings get the mist | grease below that, room 1/3 to 1/2 full, with a ring to keep oil out |
| care for oil | `inspection_cover` to fill and look, `vent` on top, `oil_plug` lowest, `dipstick` | |
| adjust | shims under a cover, slots and a push screw under a motor, a tensioner on the slack side | |

## Put it together and make it

- The shaft steps down from its thickest place to both ends, so every part slides on past seats it does not touch. Chamfer each end; the radius at a shoulder is smaller than the corner of the ring.
- Leave room for a puller behind a bearing, a spanner (wall at least 1.5 d from the bolt centre) and the screw to come out.
- Few made: weld plates, then machine. Many: cast, walls from 8 mm in iron, pads under bolt heads. Weld seams never cross.
- A rib carries load along its plane, from the loaded face down to the floor: `rib = extrude { length = 10 mm, view = "left", outline = [[0 mm, 0 mm], [run, 0 mm], [run, toe], [tip, rise], [0 mm, rise]], draft = 2 deg, pull = "up" }`, joined on both faces; `length` is its thickness, `toe` and `tip` its blunt ends. Cast walls lean 1 to 3 deg: `draft` along the axis, `pull = "up"` when the part leaves the mould upward; a pocket opens to its mouth.
- Round or bevel an edge last, by what meets there, so it follows when sizes change: `foot = fillet { r = 4 mm, edges = ["boss.side base.top"] }`, all upright corners `"base vertical outer"`, a pocket's floor `"pocket level inner"`; upright corners first, then the rim, which follows round them. Too large, and the answer names the largest that fits. A list worked out as empty rounds nothing. Refused: a bent edge, as where a pipe meets a pipe, and one that ends on a slanted face.

## Assembly accessories & design-intent checklist

| Need | Field / `std` part |
| --- | --- |
| Breather / vent | `vent` (`M10`..`M24`, 6× radial pinholes) on `inspection_cover` or lid |
| Oil-level gauge | dual-knurl `dipstick`, or level `oil_plug`; `oil_sight` when it runs three shifts |
| Drain plug | `oil_plug` + `sealing_ring` (DIN 7603) at sump low |
| Cast bolt seat | `spotface` (`std/hole`, DIN 974 / ISO 273) |
| Flat cover seal | `flat_gasket` (`std/gasket`) |
| Medium / level marks | `cad.medium = [{ of, kind = "oil", mode = "bath", high, low, up, vented }]` (`cad.oil` deprecated alias) |
| Lifting (`>= 25 kg`) | `eye_bolt` / lugs; `casing_size.heavy` |
| 2 asymmetric dowels | `dowel` / `taper_pin` (unequal offset) |
| Jacking / pry | flange jacking thread (`shell.arcl` `jack`) |
| Adjustment shims | `shim_pack` under covers / cartridges |
| Grease/oil barrier | `oil_ring` beside greased bearing; `seal` |
| Fasteners | `bolt` + `spring_washer` (DIN 127) + `nut`; cap screws blind |
| Joint clarity | `section_top` / `open`; `whole = true` on shafts, pins, keys |

---
## Example: one shaft, its inner rings held

The checks keep the contacts when a size changes. Covers then hold the outer rings.

```arcl
arc 0.1.0

use std/bearing
use std/gear
use std/key
use std/ring

part shaft {
  material = "C45"
  seat = cylinder { d = 30 mm @ k6, length = 30 mm, start_chamfer = 1 mm }
  wheel = cylinder { d = 35 mm @ k6, length = 38 mm }
  collar = cylinder { d = 42 mm, length = 8 mm }
  neck = cylinder { d = 36 mm, length = 6 mm }
  far = cylinder { d = 30 mm @ k6, length = 16 mm, end_chamfer = 1 mm }
  join seat, wheel, collar, neck, far
  slot = keyway { d = wheel.d, length = 28 mm }
  join slot in wheel.side { at = 5 mm }
}

part wheel {
  material = "C45"
  rim = gear_wheel { module = 3 mm, teeth = 40, width = 40 mm, bore = 35 mm }
  slot = hub_keyway { d = 35 mm, length = 40 mm }
  join slot on rim
}

part line {
  shaft = shaft {}
  wheel = wheel {}
  key = key { d = 35 mm, length = 28 mm }
  sleeve = spacer { bore = 30 mm, d = 38 mm, length = 12 mm }
  near = bearing { size = "6206" }
  far = bearing { size = "6206" }

  join wheel on shaft.wheel { at = -2 mm }
  join key in shaft.wheel.side { at = 5 mm, lift = key.size.height - key.size.shaft_depth }
  join sleeve on shaft.wheel { at = -14 mm }
  join near on shaft.wheel { at = -14 mm - near.table.width }
  join far on shaft.far

  proof_bearing = bearing_life { size = "6206", speed = 900 rpm, radial = 1.5 kN, hours = 5000 h }
  proof_key = key_stress { torque = 60 Nm, d = 35 mm, length = 28 mm }

  check gap(point(wheel.rim.end), point(shaft.collar.start)) < 0.01 mm, "the gear does not sit on its collar"
  check gap(point(near.inner.end), point(sleeve.sleeve.start)) < 0.01 mm, "the bearing does not reach the sleeve"
}
```

A wheel that is large beside its bore is recessed with holes, a pinion stays solid; `gear_wheel` decides. `arc init drive design` writes a whole starter: a split housing, two shaft lines and a gear pair. A finished machine to read is [gearbox](https://github.com/Archee-Studio/gearbox).
