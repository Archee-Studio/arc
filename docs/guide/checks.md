# Reading the checks

## Failed checks

```text
pin.arcl:9 pin: wall too thin
    needs (outer - bore) / 2 (5 mm) >= wall (8 mm)
    off by 3 mm; rests on d = 20 mm, given "the shaft"; wall = 8 mm, assumed "typical press fit"; outer = 30 mm, given "the housing"
    way out: wall = 5 mm (now 8 mm, assumed); every other check holds there
    leave as they are: outer = 36 mm (now 30 mm, given) breaks `outer <= 30 mm`; d = 14 mm (now 20 mm, given) breaks `bore >= 20 mm`
```

- `way out` is a change Arc tried on the whole design: one number you chose or assumed, or two together. Use it only if the new value makes sense for the job, then write why.
- `needs the customer's agreement` changes a given or measured value. Try your own choices first. If none works, build with the smallest such change, keep the given wording beside it, and name it as the one decision in your answer.
- `cannot hold together` is proven: no value of the free inputs meets those checks. Stop trying sizes: take another shape or layout. Only a check that is itself wrong may change, with the reason written down.
- `no way out found` is only a search, from a tenth to ten times each input. Another shape may still work.

A number can move when it stands alone after a name, such as `in d = 20 mm`. Numbers inside a list or a formula stay. Whole plain numbers move in whole steps. The search takes about 2 s and says so when it stops; `--json` has all of it in `failures`.

`arc verify --fast` runs parse, type, formula and rule checks without 3D meshing; `arc check --agent FILE` gives a compact one-call digest, `arc inspect FILE --ascii|--bounds|--mating` shows geometry/mating, `arc query faces FILE PART` lists joinable faces, `arc eval EXPR` tests expressions/fits, `arc fix FILE` applies safe machine fixes, and `arc fmt --fix` canonicalizes legacy syntax (`cut = true`, `fit()`, `0 mm`). Search recipes with `arc search --idiom`, live cards with `arc read std --card --llm` / `--examples`, doctests with `arc doc --test`, and `std/*.arql` packs with `arc search WORDS`.

## Does it go together

`arc verify` finds these without a rule file. Each names the place, the two contacts or the tool, and the way out.

| Finding | It means | It is fine when |
| --- | --- | --- |
| `seated twice` | one part rests on another at two heights, or once directly and once through a part between them; by tolerance only one touches | the part between is set at assembly, squeezed or preloaded: write `adjusts = true` in it (a shim, a gasket); a seal or ring that opens says `bends = true` |
| `held twice` | two mounts stop one shaft the same way | one floats, or each takes one way |
| `no tool can turn` | no socket, open spanner or hexagon key fits round the head, not even before the parts that come off first are on | you use another tool: `tool = { d = 12 mm, length = 60 mm }` in the part that holds the screw |
| `cannot come off` | a loop with `endless = true` (belt, band) runs round a part held on both sides of it | the loop is joined in place: leave out `endless` |
| `closed hollow` | a part with `cad.kind = "cast"` holds a core that cannot come out | never |
| `below its least_wall` | a cast wall is thinner than `least_wall = 6 mm`, which you write in the part from the foundry's word | never |
| `root sum square` | the tolerances round a gap leave `play = { of = "ring", to = "lid", least = 0.1 mm, most = 0.4 mm }`, written in the part that holds both; the smallest gap counts, or the one `toward = "right"` | a tighter size, or a part fitted at assembly |
| `removes no solid material` / `completely buried` / `thin skin` | a cut misses its solid, is sealed inside with no opening, or sits under `<= 1.0 mm` of skin | it is an intentional internal cavity: write `cad = { internal = true }` |
| `is a hole right through` | a cut with `cad = { thru = true }` ends in metal | it is blind: leave out `thru` |
| `get no oil` | in a room with oil neither wheel of a pair reaches the low mark, and no part with `brings = "oil"` rolls on one | never |
| `threaded fastener` / `thread mismatch` / `bottom clearance` | a fastener lacks a mating nut or tapped hole, differs in diameter or pitch, or leaves `< 1.5 * pitch` (`< 1.0 * pitch` with `cad.bottoming_tap = true`) in a blind hole | match the thread, add a nut, or deepen the hole |
| `does not match 3D size` | a `code`, `item_code` or `bom_code` triple differs from the solid bounds by more than `1.5 mm` | update the code or solid dimensions to match |
| `duplicate placement` | two bodies have identical shape and pose within `0.05 mm` | remove or offset the duplicate |
| `near-coplanar faces` / `disconnected solid islands` | faces sit `0.02–0.25 mm` apart (Z-fighting) or cuts split one body into separate solids | align flush or step `> 0.25 mm`; join the body (`cad.overlap` or `cad.whole = true` opts out) |

A tolerance chain reads `cad.tolerances = { length = 0.1 mm }` on each solid, or its fit, else the `cad.general = "ISO 2768-mK"` of its part; a size with neither, or a bought part, is `not checked`. `belt_travel` of std/belt compares motor slots with what a V-belt needs to go on and stay tight.

## Review a drawing

Asked if a drawing is right, run `arc verify SHEET.dxf` (or `.dwg`) first: it compares what is written with what is drawn and each view with the others, and gives the place, the numbers and a fix for each mistake. `measured` is a fact; look at a `likely` one before you report it. Then read `not checked`. To look at it, `arc render SHEET.dxf --to png` plots the whole sheet as AutoCAD prints it; `--view NAME` picks another layout, `--view view1` a close-up with rulers.

## Unchecked: what a pass does not cover

`arc verify` ends with `not checked` (`unchecked` in `--json`): rules matching nothing, engines without records, a data part of your own that no rule or engine reads (with the rule file that does), and unchecked items. A rule that matches nothing does not fail; check the list when you expected `std/dfm_{cnc,sheet,mold,cast,weld,am,asm}.arql`, `spec.arql` `need` blocks, or graph-fact rules (`role`, `has_role`, `touches`, `joined_to`) to fire. Project manifests (`Arc.toml` + `Arc.lock`) verify locked pack contents before checks run. Unknown words in `cad`, `cae`, `cfd`, `dfm`, `cam` or `mesh` fail.

`arc diff OLD NEW [--json|--md]` compares two designs or project folders semantically after an edit.

`arc read SHEET.dxf -o part.arcl` (or `.dwg`) turns a sheet of one flat or turned part into text. Any other: `arc read SHEET views`, then `view1`, lists it. Write the part, run `arc verify FILE --against SHEET` until it agrees, then `arc render FILE --view left --into SHEET -o OUT` adds a view.

Editors and coding agents start `arc lsp` for errors while typing, hover, jump, rename and completion.
