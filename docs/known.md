# Known faults

What is wrong or incomplete in Arc. If you find something that is not here, please [open an issue](https://github.com/Archee-Studio/arc/issues).

## Checks

- A pass is not an engineer's signature. Look at the drawing, and at the numbers without a source that `arc show FILE` lists.
- `arc check` reads types and units but does not work the numbers out. A rule that is broken shows in `arc build`.
- `arc test --fea` knows one steady case per part: no bolts pressed together, no contact between parts, no fatigue. A `require` cannot read its answer yet.
- A size with a fit counts as its nominal size in a rule. It has no `.min` and `.max`.
- `arc diff` compares parts lists and tolerances. It does not see a changed size inside a shape.
- `overlap` of a join covers two parts. A shape written directly in the part that holds the join still shows as a clash; put that shape in a part of its own.
- Proofs cover plain arithmetic, `sqrt`, `min` and `max`. A test that calls a function is `unsupported`. The Lean export writes the statement and leaves the proof open.

## Solids

- `.air` does not hold the solids, so two designs can have the same `body_id`.
- Arc cannot read back the STEP file it writes for a drawn part.
- There is no hollow-out of a solid, no blend between two outlines, and `sweep` makes only round bars and pipes.

## Drawings

- On a full sheet a line can run through a text. `arc build` names the place.
- A misspelled setting is not always refused.

## Solvers

- Built in: `Elliptic`, `Eigen` and `ConservationFlow`. `Algebraic`, `DynamicsContact` and `ProofOpt` need an outside solver.

## Platforms

- Arc is developed on macOS with Apple chips. CI covers macOS and Linux. Windows is not tested regularly.
