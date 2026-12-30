# Next

What is decided and not in the code. Nothing here works. When a line works, it moves to the page it belongs to.

## Five levels on one part

`Duty` (0D, what must it do), `Fit` (1D, does it all fit in a row), `Paper` (2D, how is it drawn), `Block` (3D, what shape is it), `Sim` (4D, does it survive when it runs). `Paper` exists. All five are fields of a part, and none holds a word of one trade.

- A fact has one home: tolerance and fit on the number, material on the part, datum and surface on the face, motion on the join, force and life in the load.
- `Sim` uses the real solid, the real material and stated loads. A rule reads its answer. Nobody writes a mesh.

## Relations that stay alive

- A join carries what holds the two parts: a fit, bolts, a key, a weld, a gear mesh, a slide. Its options shrink to `at`, `turn`, `repeat` and `by`.
- When a shaft grows, a bearing left open is picked again from its table. One fixed by hand becomes an error that names the bearing that fits, and `arc check --fix` applies it.
- Arc finds candidates, `require` judges them, and the answer says why one was picked. The same loop serves catalogues, layouts and housings.

## One solved machine

- `.air` holds it: parts, solids, sizes with limits, materials, joins, loads. Another size gives another digest.
- Paper, exchange files, simulation, clash and the viewer read only that. `pkg/cad` and `pkg/sim` work without `pkg/paper`.
- The compiler has four stages, `syntax`, `check`, `solve`, `air`, and beside them `prove`, `per` and `lock`.

## Drawings

- Every stroke knows its part, its role, its feature and its view. `--layers outline,hatch` picks some of them, and the picture comes with a list of what is in it.
- Rectangle, polygon and slot are functions that return an outline. No new words.

## Unfold

The order "made" is done: `arc show FILE --unfold` writes the pages. Still to come: the rules that pass or fail on each page, the order "changed" (one page for each saved version, from `arc diff`), and `arc run` showing the pages with next and back.

## Proof

A rule with ranged inputs is proved for the whole range, through function calls. Three answers: proved, a counterexample with its numbers, not proved. Every proof leaves a certificate that a small separate checker reads again.

## File formats

A format is a row in the package that reads or writes it, with its name, its endings and a test on a real file. The command line knows no format by name. Wanted: IGES, 3MF, PLY and OBJ from a drawn part, solver files from `Sim`, and G-code from the real machine.

## A small surface

One generated file lists every name a person can type, and `just check` fails on a name that is not in it. Limits: 23 words, 10 commands, 4 shapes, 4 join options, 5 levels. Before a new name: can a part, a parameter or a layer say it? `port` becomes a part.

`std` keeps what two different machines use. A machine lives in its own repository, so `std/kits` leaves.
