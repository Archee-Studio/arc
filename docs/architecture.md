# Architecture

One direction only: a folder uses what stands above it in this table, never what stands below.

| Folder | Holds |
| --- | --- |
| `core/sys` | files (`fs`) and byte formats (`io`: JSON, XML, hashes, diagnostics). The only place that touches the operating system |
| `core/kernel` | units, exact and interval math, curves and solids, meshes, physics. Knows no bolt and no standard |
| `compiler` | turns `.arcl` into `.air`. Uses no package |
| `std` | the library, written in Arc |
| `pkg/machine` | the solved machine: every part, its place, its solid |
| `pkg/paper` | drawings of that machine: views, layout, sizes, file writers |
| `pkg/cad` | exchange files, parts lists, checks for making (`mcad`), tool paths (`cam`) |
| `pkg/sim` | strength and vibration, and the seam to outside solvers |
| `pkg/playground` | the viewer behind `arc run` |
| `sdk` | the same doors for Rust, Python and Blood programs |
| `cli/arc`, `cli/dev`, `cli/editors` | the `arc` command, the `arc-dev` tools, editor support |

## From text to machine

| Step | Folder in `compiler/src` | Gives |
| --- | --- | --- |
| read | `syntax` | a tree that keeps every character, and the formatter |
| find packages | `resolve` | manifests, versions, the lock file |
| check | `check`, `lint` | types, units, missing layers, recursion that never ends, lint findings |
| origins | `provenance` | who says each number |
| work out | `eval`, `solve` | values, unknown sizes |
| prove | `prove` | proved, a counterexample, or undecided |
| write | `air`, `link`, `emit` | `.air` files, one linked design, lists and reports |

`pkg/machine` takes the evaluated part, follows its joins and places every solid. The drawing, the clash check, STEP, STL and GLB read those solids.

## Rules that hold everywhere

- The compiler reads files only through the `Fs` trait, so it runs the same on disk, in memory and in a browser.
- Interval math rounds outward. When a proof runs out of budget it is undecided, never proved.
- A face has a name that survives a change of size. Joins and marks use the name, never a number.
- An outside solver is not trusted. Its answer counts after the residual has been checked here, and the check is sealed with the result.

## The `.air` file

A little-endian binary file with 8-byte alignment. The header is 128 bytes and carries three BLAKE3 digests: `seal_id` for the public interface, `body_id` for the contents, `file_digest` for the whole file. A changed body with the same seal does not force the packages above it to link again.

| Sections | Hold | Read by |
| --- | --- | --- |
| hot, `0x01` to `0x04` | names, types, interface, needs and grants | the linker, which reads nothing else |
| warm, `0x10` to `0x15` | equations, rules, port nets, geometry steps, origins | later steps |
| cold, `0x20` to `0x24` | solved values, solids, meshes, fields, proofs | the last phase only |
| the machine, `0x25` | every part: place, material, sizes with limits, joins, reasons, placing order | `Machine::from_air` in `pkg/machine` |
| spans, `0x30` | places in the source | error messages; outside every digest except the file's |

`compiler/src/air/header.rs` is the exact layout.

## Linking

The linker checks each seal, finds every dependency, refuses a grant the workspace did not approve, finds one layer for each need, joins ports that match in kind, unit and direction, and folds bodies that are identical. Its `world_digest` names the linked design.
