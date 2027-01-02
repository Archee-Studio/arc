# Known faults

What is wrong or incomplete in Arc. If you find something that is not here, please [open an issue](https://github.com/Archee-Studio/arc/issues).

## Checks

- A pass is not an engineer's signature. Look at the drawing, and at the numbers without a source that `arc show FILE` lists.
- `arc check` works out one part of a file: the one named like the file, or else the last. It says `rules not run` when that part needs inputs. The rules of every other part are checked where it is used.
- A `test` fails when a part in it breaks a rule, so a test cannot expect a rule to break. Give the part a switch, such as `enforce: false`, and test the value.
- `arc test --fea` knows one steady case per part: no bolts pressed together, no contact between parts, no fatigue. A `require` cannot read its answer yet.
- A size with a fit counts as its nominal size in a rule. It has no `.min` and `.max`.
- `arc diff` compares parts lists and tolerances. It does not see a changed size inside a shape.
- Proofs cover plain arithmetic, `sqrt`, `min` and `max`. A test that calls a function is `unsupported`. The Lean export writes the statement and leaves the proof open.

## Solids

- `.air` does not hold the solids, so two designs can have the same `body_id`.
- `arc-kernel` supports hollow/shell (`shell_solid`, `shell_skin`), multi-section loft (`loft_sections`), and general-profile sweeps with holes along 3D arc and filleted polyline spines (`sweep_profile`, `sweep_profile_with_holes`). In `.arcl` drawings and `std.mcad.shape`, `sweep` still builds only round bars and pipes, and `shell`/`loft` are not yet projected onto paper sheets.

## Drawings

- On a full sheet a line can run through a text. `arc build` names the place.
- A misspelled setting is not always refused.

## Solvers

- Built in: `Elliptic`, `Eigen` and `ConservationFlow`. `Algebraic`, `DynamicsContact` and `ProofOpt` need an outside solver.

## Platforms

- Arc is developed on macOS with Apple chips. CI covers macOS and Linux. Windows is not tested regularly.
