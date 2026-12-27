# Known faults

What we know is wrong or missing in Arc today. If you find something that is not here, please [open an issue](https://github.com/Archee-Studio/arc/issues).

## Checks

- A pass is not proof of strength. Arc checks the sums the design holds, and ends with what it did not check. An engineer still has to look at a machine before anyone builds it.
- A hole that is half outside its part gets a note, not a failure, when nothing else covers the other half. A split bearing seat looks the same from one side.
- A shaft and its bore are compared for bearings, keyed hubs, and pins and holes that both name a fit. A plain bush that is loose on its shaft is not found.
- `contract.json` can hold the power of each shaft, and Arc does not compare it with the machine.
- An unknown material gets a note. Its mass and strength are then missing from the answer.

## Drawings

- `examples/turbopump` is told eight times that its pins need another view, once for each pin.
- A datum letter can land on an extension line when its face is short. Arc says so; `view` in the mark moves it.
- Look at a sheet before you send it to a workshop. Arc finds most texts that touch something, not all.

## The command

- `arc explain` does not know the codes that start with `ARC`, such as `ARC1002`. They are in [guide/errors.md](guide/errors.md).
- `arc --help` lists more commands than a person needs, and `init` and `new` do nearly the same. Some will go before 1.0.
- `arc read` rebuilds one simple part from a drawing or a scan, not a whole machine.

## Platforms

- Arc is made on a Mac with an Apple chip. The tests also pass on Linux and Windows.
- **Do not trust 0.1.0 on Windows.** It can check the wrong part and still say it passed. Use 0.1.1 or newer.
- There is no build for Windows on ARM or for Macs with an Intel chip.
