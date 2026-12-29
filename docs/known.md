# Known faults

What we know is wrong or incomplete in Arc today. If you find something that is not here, please [open an issue](https://github.com/Archee-Studio/arc/issues).

## Checks and proofs

- A pass is not a substitute for engineering sign-off. Review every `assumed` provenance tag (`arc check --strict-release`) and inspect the emitted drawings before cutting metal.
- `arc test` lowers bounded arithmetic inequalities (`<=`, `<`, `>=`, `>`, `+`, `-`, `*`, `/`, `^ 2`, `sqrt`, `min`, `max`) to outward-rounded interval branch-and-bound. Properties using function calls, enums, trig, or `let` blocks report `unsupported` instead of claiming a proof.
- Cross-file `ARC-L003` edition conflict checking and full AIR provenance DAG edges are still being expanded.

## Drawings

- On dense sheets, the sign placer can occasionally allow a leader-vs-leader crossing; `arc build --release --emit svg` reports the exact `(x, y)` of each refusal.
- Always inspect a drawing visually before sending it to a workshop.

## Solvers

- Built-in verified backends currently cover `Elliptic` (PCG), `ConservationFlow` (Kirchhoff network), and `Eigen` (modal). `Algebraic`, `DynamicsContact`, and `ProofOpt` use external or crate-level solvers; opaque payloads without an independent residual verifier fail closed.

## Platforms

- Arc is developed and tested primarily on Apple Silicon macOS. Core Rust crates and CI target macOS and Linux; Windows builds are not yet regularly tested.
