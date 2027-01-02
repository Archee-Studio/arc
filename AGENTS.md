# Arc

Arc turns `.arcl` files into drawings, solids and checks for mechanical work. [First principles](docs/first-principles.md) says why it is the way it is. [Architecture](docs/architecture.md) says what each folder holds and which way the dependencies go.

## Work

- An `.arcl` file: `arc check FILE`, then `arc build FILE --release --emit png -o out`, look at the picture, then `arc test FILE`. Before you finish: `arc fmt --check FILE` and `arc check --strict-release FILE`. Paths are relative.
- Rust: `cargo check -p CRATE` and the tests of that crate while you work, `just check` before you finish. GitHub runs it after the merge, and before that only for a pull request from a fork, once one of us starts it.
- After a change to a public name in `std` or `pkg`: `just sig` writes the `.sig` lists again.

## House Rules

- `unsafe_code = "forbid"` workspace-wide; clippy denies `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `indexing_slicing`, `as_conversions`, and wildcard imports.
- No comments in code, except `///` in `.arcl`, which `arc show --docs` prints.
- Versions have three numbers. The one in `VERSION` is the only one.
- Source file size stays under the `cmass` ratchet (`just mass`, backed by `code-mass`).
- Before you add a crate, module, helper, type, page or word, prove that an existing one cannot hold it.
- Real industrial hardware only in docs, tests and examples: a flange, a bearing housing, a turbopump. No toys.
- Unrun checks report `not run`, never `pass`.

## Where to read

- Write a part: copy [examples/flange.arcl](examples/flange.arcl); [docs/language.md](docs/language.md) lists every shape, join and paper setting
- [Commands](docs/cli.md), [file formats](docs/formats.md), [use from a program](docs/sdk.md)
- [Known faults](docs/known.md), and [what is decided and not built](docs/next.md)
- [The agent skill](skills/arc/SKILL.md)

## Docs

- A page says only what the code does. A plan goes in `docs/next.md` and nowhere else.
- One home for each fact. No dates of ours, no counts that go stale, no history.
- Every `.arcl` example passes `arc check`. A file format is listed only when a test writes or reads it.
