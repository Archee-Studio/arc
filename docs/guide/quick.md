# Arc quick card

Cold start: canonical `.arcl`, laws, commands.

## Canonical example

```arcl
arc 0.2.0

part bracket(span = 120 mm, hole_d = 11 mm) {
  material = "S235"
  body = block { length = span, width = 60 mm, height = 10 mm, round = 6 mm, corners = ["upright"] }
  mount = hole { d = hole_d, depth = 10 mm }
  join mount in body.top { left = 16 mm, right = 16 mm, centred = true }
  check span > 4 * hole_d, "edge room"
  cad = { standard = "ISO", general = "ISO 2768-mK", roughness = "Ra 6.3", sheet = "A4" }
}

part sleeve(bore = 11 mm) {
  material = "S235"
  body = tube { d = 22 mm, bore = bore, length = 8 mm }
  check body.d > bore, "positive wall"
}

part assembly(span = 120 mm, hole_d = 11 mm) {
  plate = bracket { span = span, hole_d = hole_d }
  spacer = sleeve { bore = hole_d }
  join spacer on plate.body.top { left = 16 mm, centred = true }
  cad = { standard = "ISO", general = "ISO 2768-mK", roughness = "Ra 6.3", sheet = "A4", views = ["front", "top", "left"] }
}
```

## Write | Not

| Write | Not |
| --- | --- |
| `cut bore = cylinder { ... }` | `cut = true` |
| `d @ H7` / `d @ H7/k6` | `fit(d, "H7")` |
| `export seal wall = 10 mm` | mutable top `let` |
| `[[0, 0], [40, 0]] mm` | repeated `mm` |
| `arc verify x --only fail` | `arc verify x \| head` |

## Five laws

1. `arc 0.2.0` header (`0.1.0` legacy); units on nonzero lengths.
2. Solids in one `part` merge; separate parts for separate pieces.
3. Use `join ... on|in <face>`, bare `0` offsets.
4. Put `check ... within` near inputs; split via `use ./calc/plan`, `use ./parts/wheel`.
5. Run `arc fix` / `arc fmt --fix` before hand-chasing errors.

## Core commands

- `arc init drive design` (`--list`) | `arc doc --test` | `arc help all` lists every command
- `arc check --agent FILE` | `arc fix FILE`
- `arc verify FILE --fast --only fail` | `--params o.json` | `--solve p=lo..hi`
- `arc test --sweep p=v1,v2` (no file cloning)
- `arc read FILE a.b --fields path,value,unit --compact` | `arc read std --sig`
- `arc --skill PAGE --summary` | `arc read std --card --llm` | `arc search --idiom`
- `arc render design/main.arcl --to dxf,pdf,png --parts --dossier pdf -o outputs`
