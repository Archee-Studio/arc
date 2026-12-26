# Language

An `.arcl` file holds parts. An `.arql` file holds rules.

```arcl
arc 0.1.0

use std/hole

part plate(length = 160 mm, width = 90 mm, edge = 20 mm) {
  material = "S235"
  body = block { length = length, width = width, height = 10 mm }

  corners = hole { d = 11 mm, depth = body.height }
  join corners in body.top { left = edge, right = edge, front = edge, back = edge }
}
```

- Say how parts touch. Arc works out where they go.
- Every number has a unit.
- Lines inside a part can be in any order.
- A number has one home. Everything else refers to it.
- A machine is a folder: sizes in `calc`, bodies in `parts`, and the assembly beside them.
- The first line names the language version, so an old file keeps its meaning.

The language has its own version, apart from the version of the `arc` command. `arc` 0.1.0 reads files that start with `arc 0.1.0` up to `arc 0.2.0`. `arc migrate PATH --dry-run` shows what a newer version would change in a file. The whole language is on one page in [guide/guide.md](guide/guide.md).
