# Known faults

What we know is wrong or missing in 0.1.0. If you find something that is not here, please [open an issue](https://github.com/Archee-Studio/arc/issues).

## Checks

- A pass is not proof of strength. Arc checks the sums the design holds, and ends with what it did not check. An engineer still has to look at a machine before anyone builds it.
- A hole that is half outside its part gets a note, not a failure, when nothing else covers the other half. A split bearing seat looks the same from one side.
- A shaft and its bore are compared for bearings, keyed hubs, and pins and holes that both name a fit. A plain bush that is loose on its shaft is not found.
- `contract.json` can hold the power of each shaft, and Arc does not compare it with the machine.
- An unknown material gets a note. Its mass and strength are then missing from the answer.

## Drawings

- In a second section of a round part, the outline of the shaft can be missing. View A-A of `examples/turbopump` shows it.
- The same example is told eight times that its pins need another view, once for each pin.
- A datum letter can land on an extension line when its face is short. Arc says so; `view` in the mark moves it.
- Two size texts can stand close together on a crowded sheet. Look at a sheet before you send it to a workshop.

## The command

- `arc explain` does not know the codes that start with `ARC`, such as `ARC1002`. They are in [guide/errors.md](guide/errors.md).
- `arc --help` lists more commands than a person needs, and `init` and `new` do nearly the same. Some will go before 1.0.
- `arc read` rebuilds one simple part from a drawing or a scan, not a whole machine.

## Platforms

- Arc is made on a Mac with an Apple chip. The tests also pass on Linux.
- **Do not trust 0.1.0 on Windows.** With a path written with `\`, it can check the wrong part and still say it passed. We took that program down. [install.md](install.md#windows) has more.
- There is no build for Windows on ARM or for Macs with an Intel chip.
