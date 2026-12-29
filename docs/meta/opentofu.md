---
id: opentofu
version: 0.1.0
owns: [compiler/src/resolve, compiler/src/link, pkg/sim, cli/arc]
topics: [opentofu, declarative, dag, plan-diff-gate, providers, modules, lockfile, open-governance]
---

# What Arc Takes from OpenTofu

Reference: [opentofu/opentofu](https://github.com/opentofu/opentofu) (Linux Foundation, MPL-2.0).

Rust shapes Arc's compiler and Blood shapes Arc's purity; OpenTofu shapes Arc's **declarative engineering workflow**—treating physical machines as versioned, reviewable desired state rather than GUI click-history.

## Adopt

1. **Declarative desired-state DAG:** Authors declare what a machine *is* (parts, mates, tolerances, fits, loads, invariants), never imperative GUI operations. `compiler/src/link` builds and orders the dependency graph automatically.
2. **Plan / Diff / Gate before cutting metal:** Like `tofu plan`, `arc diff` and `arc gate --stage paper|solid|verify` show exact geometric, BOM, fit, mass, and stress deltas before any drawing sign-off, CNC setup, or PCB fab.
3. **Thin core + typed provider/solver protocol:** OpenTofu keeps its core small and talks to providers over a strict wire protocol. Arc keeps `core/` and `compiler/` domain-free and talks to external engines (`cadaver`, `CalculiX`, `Gmsh`, `MuJoCo`, `ngspice`, future arXiv/AI solvers) through sealed `.air` / `ProblemIr` + `VerificationCertificate`.
4. **Composable modules with contracts:** Reusable hardware kits (`std/`, `gearbox/`) take typed inputs (`duty`, `choices`), enforce `invariant` preconditions/postconditions, and expose typed outputs—parallel to OpenTofu modules with `validation`, `precondition`, `postcondition`, and `check` blocks.
5. **Reproducible lockfiles & open governance:** `Arc.lock` pins exact content-addressed digests (`BLAKE3`); Apache-2.0 core and open file formats (`.arcl`, `.air`, `SVG`, `DXF`, `STEP`, `IFC`, `glTF`) prevent proprietary CAD vendor lock-in.

## Do Not Copy

- **Mutable remote state files (`*.tfstate`):** Physical artifacts are pure functions of `.arcl` + `Arc.lock`; Arc compiles statelessly into content-addressed `.air` seals with zero state-locking server.
- **Untyped dynamic HCL blocks and string-interpolation workarounds:** Every quantity, fit, and citation in `.arcl` is statically checked with SI-8 dimensions and `NormRef` provenance.
- **Imperative escape-hatch provisioners (`local-exec`):** Builds default to `grants: []` with zero ambient shell or network side effects.
