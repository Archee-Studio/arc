# arc

Machines are just text now. Arc is a language for machines and the command that checks and draws them.

We build the agents that build the machines that build the world, so that more people get to build and more places get the pump. Its part: a machine written down as text can be read, checked and carried on by someone who never met the person who made it.

This is the layout. The code is not here yet. The documents describe what we decided to build, so follow them, and change them in the same pull request when a decision changes.

## Where things are

| Path | Holds |
| --- | --- |
| `compiler/syntax`, `compiler/design` | text to a tree, and a tree to a machine with every part in place |
| `compiler/rules`, `compiler/prove` | checks, and proofs that hold for every size in a tolerance |
| `compiler/solve` | the search for sizes that make every check hold |
| `compiler/geom`, `compiler/solid`, `compiler/mesh` | flat shapes, exact solids, triangles |
| `engines` | what can be done with a machine, one folder per subject |
| `files` | other people's files: drawings, solid models, scans, simulations and circuits |
| `tools/arc` | `arc`, the command |
| `tools/lsp`, `tools/vscode`, `tools/grammar` | Arc inside an editor |
| `tools/mcp`, `tools/skill` | Arc for agents |
| `tools/python` | Arc from Python |
| `std` | parts, robots, rules, standards, packs and templates, written in Arc |
| `examples/turbopump`, `examples/humanoid` | the two machines that test all of Arc |
| `docs` | how each part works |

## Read before you change

| Changing | Read |
| --- | --- |
| a word or a form in the language | [docs/language.md](docs/language.md) |
| an engine, or adding one | [docs/engines.md](docs/engines.md) |
| a check, or what it says | [docs/checks.md](docs/checks.md) |
| a file format, or adding one | [docs/files.md](docs/files.md) |
| a table, a standard part or a rule | [docs/data.md](docs/data.md) |
| a version or a release | [docs/release.md](docs/release.md) |

## Around it

| Repository | How it connects |
| --- | --- |
| [vellum](https://github.com/Archee-Studio/vellum) | will read and write DWG and DXF for it |
| [gearbox](https://github.com/Archee-Studio/gearbox) | the first real machine written in it, with every sum |
| [archee-studio](https://github.com/Archee-Studio/archee-studio) | the app, whose agents write machines in it |
| [linesman](https://github.com/Archee-Studio/linesman) | tests whether agents can draw proper mechanical work |
| [homebrew-tap](https://github.com/Archee-Studio/homebrew-tap) | will install it |

## Rules

- The text is the machine. Drawings and 3D files are made from it.
- Arc uses no other Archee code, so it works alone.
- `compiler` uses nothing outside `compiler`. `just check` will hold that line once there is code.
- Arc never reports a check it did not run.
- No comments in code. The reason for something goes in `docs`.
- A `.gitkeep` leaves with the first real file in its folder.
- Commits and pull request titles read `type(scope): what changed`, for example `fix(cad): keep a dimension off the part`.
- Commits, pull requests and issues credit people only.

## Check

`just check` needs [just](https://just.systems), [Bun](https://bun.sh) and [Rust](https://rustup.rs). It must pass before a pull request.
