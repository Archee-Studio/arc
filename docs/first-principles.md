# First principles

A machine is a text file. Drawings, solids, parts lists and strength checks are read from it, so they cannot disagree with each other.

Arc is for mechanical work: design (CAD), analysis (CAE) and manufacture (CAM).

## Ideas

1. **Say what, not how.** You state parts, sizes, joins and rules. Arc works out the order, the unknown sizes and the views.
2. **Everything is a part.** A bolt, a gearbox and a factory line are parts made of parts. A part may contain itself, as long as it counts down.
3. **Place one thing, relate the rest.** The first thing stands still. Everything else is joined to it, directly or through others.
4. **A fact is stated once.** Hatching, hidden lines, centre lines and the parts list follow from the part and the drafting standard. Nobody draws them.
5. **Every number can say where it comes from.** `per` names a standard, a measurement, a customer or a guess.
6. **Units are types.** Torque is not energy, 20 °C plus 10 °C means nothing, and both are errors before anything is built.
7. **Rules live in the file.** `require` stops a design that breaks them. A check that did not run says `not run`, never `pass`.
8. **Same file, same bytes.** No clock, no network, no randomness without a seed.
9. **The language knows no bolts.** Bearings, gears and standards are ordinary Arc files in `std`. Few words, many parts.

## Levels

A design uses the lowest level that answers its question.

| Level | It is about |
| --- | --- |
| 0D | numbers: power, torque, life |
| 1D | a chain of sizes and fits |
| 2D | paper |
| 3D | the solid |
| 4D | behaviour over time or through the body: stress, heat, motion |

Going up adds something you must supply, such as a depth or a material. Going down loses something, such as what is hidden behind a face. A flat design never starts the solid engine.

## Where a thing belongs

Ask whether a completely different machine would use it. If not, it stays with its machine. If two machines already do, it belongs in `std`.
