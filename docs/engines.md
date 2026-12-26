# Engines

`compiler` turns text into a machine. `engines` is what can be done with that machine.

| Engine | Answers |
| --- | --- |
| `cad` | what do the drawings look like |
| `cae` | is it strong enough, and will it shake |
| `cfd` | how do air, oil and heat move through it |
| `cam` | how is it cut |
| `dfm`, `dfa` | can it be made, and can it be put together |
| `mbd` | how does it move, and what do its motors need |
| `eda` | do the boards, wires and power fit |
| `bom`, `eco` | what is in it and what does it cost, and what a change touches |
| `aec`, `bim` | does the building around it hold, and does anything clash |
| `dossier` | the report, with every calculation |

- Every engine has the same shape: it takes a finished machine and gives back results, files or failed checks.
- An engine may use `compiler`. The compiler never uses an engine.
- An engine never uses another engine. What two of them need moves into `compiler`.
- A new subject is a new folder in `engines` and one line in the list `tools/arc` keeps.
- An engine ships when its answers match cases with a known answer and its data can be published. Until then `arc` says it did not run.
