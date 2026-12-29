# Known faults

What we know is wrong or incomplete in Arc today. If you find something that is not here, please [open an issue](https://github.com/Archee-Studio/arc/issues).

## Checks and proofs

- A pass is not a substitute for engineering sign-off. Review every `assumed` provenance tag (`arc lint --strict-release`) and inspect the emitted drawings before cutting metal.
- `arc prove` lowers bounded arithmetic inequalities (`<=`, `<`, `>=`, `>`, `+`, `-`, `*`, `/`, `^ 2`, `sqrt`, `min`, `max`) to outward-rounded interval branch-and-bound. Properties using function calls, enums, trig, or `let` blocks report `unsupported` instead of claiming a proof.
- Cross-file `ARC-L003` edition conflict checking and full AIR provenance DAG edges are still being expanded.

## Drawings

- `pkg/paper` still uses an internal vendor bridge (`pkg/paper/vendor/`) for solid placement during drafting; removing it completely is tracked for the next release.
- On dense sheets, the sign placer can occasionally allow a leader-vs-leader crossing; `arc gate --stage paper --json` reports exact `(x, y)` coordinates in `lint_2d.findings`.
- Always inspect a drawing visually before sending it to a workshop.

## Solvers

- Built-in verified backends currently cover `Elliptic` (PCG), `ConservationFlow` (Kirchhoff network), and `Eigen` (modal). `Algebraic`, `DynamicsContact`, and `ProofOpt` use external or crate-level solvers; opaque payloads without an independent residual verifier fail closed.

## Platforms

- Arc is developed and tested primarily on Apple Silicon macOS. Core Rust crates and CI target macOS and Linux; Windows builds are not yet regularly tested.
