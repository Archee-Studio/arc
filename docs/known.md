# Known faults

What is wrong or incomplete in Arc. If you find something that is not here, please [open an issue](https://github.com/Archee-Studio/arc/issues).

## Checks

- A pass is not an engineer's signature. Look at the drawing, and at the numbers without a source that `arc show FILE` lists.
- `arc check` works out one part of a file: the one named like the file, or else the last. It says `rules not run` when that part needs inputs. The rules of every other part are checked where it is used.
- A `test` fails when a part in it breaks a rule, so a test cannot expect a rule to break. Give the part a switch, such as `enforce: false`, and test the value.
- `arc test --fea` knows one steady case per part: no bolts pressed together, no contact between parts, no fatigue. Both `test` blocks (via `part.fea.{stress, moved, limit, reserve}`) and a part's own body `require` (via `fea.{stress, moved, limit, reserve}`) can read its answer under `arc check --fea` / `arc test --fea`, and report `not run` without `--fea` or when the mesh has not converged.
- A paired fit such as `40 mm @ H7/k6` counts as its nominal size in a rule because it names both a hole and a shaft. Give the hole and the shaft their own fits to use `.min`, `.max`, or full-band comparisons.
- Proofs cover plain arithmetic, `sqrt`, `min`, `max`, and constant `.min`/`.max`/`.nominal` limits on toleranced or fitted sizes. A test that calls a function is `unsupported`. The Lean export writes the statement and leaves the proof open.

## Solids

- None listed.

## Drawings

- On a full sheet a line can run through a text. `arc build` names the place.
- Some `cad.*` record hints (such as `cad.layers`, `cad.margins`, and `cad.style` overrides) are reported as build notes instead of failing the check.

## Solvers

- Built in: `Elliptic`, `Eigen` and `ConservationFlow`. `Algebraic`, `DynamicsContact` and `ProofOpt` need an outside solver.

## Platforms

- Arc is developed on macOS with Apple chips. CI covers macOS, Linux, and Windows.
