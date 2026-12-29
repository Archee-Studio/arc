# Using Arc from a program

| Language | Folder | How it works |
| --- | --- | --- |
| Rust | `sdk/rust` | calls the compiler directly |
| Python | `sdk/python` | runs the `arc` command and reads its JSON |
| Blood | `sdk/blood` | builds the command line and reads its JSON |

## Rust

`ArcClient::in_memory()` keeps every file in memory. `ArcClient::native(root)` works inside one folder.

| Call | Gives |
| --- | --- |
| `check` | errors, warnings and digests |
| `eval_part` | the values of one part and the outcome of its rules |
| `fmt`, `lint`, `map` | formatted source, findings, a map of the package |
| `norm_ref`, `rewrite_pin_norm` | a parsed citation, a citation with its year added |
| `emit`, `read_artifact` | written files, and their bytes |
| `link` | several packages linked into one design |

Every failure is an `ApiError`. The same input gives the same bytes, and each written file comes with its BLAKE3 digest.

## Python

`ArcClient` has `check`, `check_source`, `fmt`, `lint`, `map`, `show`, `emit` and `sweep_check`. With the `cad` extra, `open_ezdxf` opens a written DXF in ezdxf.
