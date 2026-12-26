# Examples

Two machines are written here in Arc. Neither is whole yet: each folder holds the part that can be checked honestly today, and says which numbers come from a source and which are assumed.

| Folder | What is there | What is not there yet |
| --- | --- | --- |
| `turbopump` | the turbine end of a rocket turbopump: the shaft, the first turbine wheel, and the pins and bolts between them | blades and their slots, the second wheel, both pumps, bearings, seals, the housing |
| `humanoid` | the upper arm: the tube from shoulder to elbow, and the rings it is screwed to | joints, motors, gears, the forearm, the hand and the rest of the body |

Check one:

```sh
cd examples/turbopump
arc verify turbopump.arcl std/trace.arql --strict-rules
```

`std/trace.arql` fails a design whose sources have no title or no page.

## Where the numbers come from

The turbopump takes three numbers from the F-1 engine: 52,900 hp, 5488 rpm and a blade speed of 840 ft/s. They are in [NASA SP-8107](https://ntrs.nasa.gov/citations/19750012398), table III on page 5. The torque, 68.6 kNm, and the size of the wheel, about 0.89 m across the middle of its blades, follow from those three. The shape is ours. It is not a copy of the F-1 part.

The arm holds 20 lb straight out. That is the least [Robonaut 2](https://ntrs.nasa.gov/citations/20120001665) can lift, on slide 18. The reach, the weight of the forearm and the limits are assumed.

Every other number that carries a check is marked `assumed` with its reason, and `arc verify` lists them, heaviest first. The strength sums are the short ones from a textbook. They leave out heat, fatigue and the stress around holes, so nobody should build from these files.
