# Install

Each way gives you one command, `arc`.

## Mac, and Linux with Homebrew

```sh
brew install archee-studio/tap/arc
```

Later, `brew upgrade arc`. It needs a Mac with an Apple chip.

## Windows

With [Scoop](https://scoop.sh), which needs no admin password:

```powershell
scoop bucket add archee https://github.com/Archee-Studio/scoop-bucket
scoop install archee/archee-arc
```

Later, `scoop update archee-arc`.

## Debian, Ubuntu and Mint

Download the `.deb` for your computer from the [newest release](https://github.com/Archee-Studio/arc/releases/latest). `x86_64` is Intel and AMD, `arm64` is ARM. Then, in the folder it landed in:

```sh
sudo apt install ./arc-*-linux-x86_64.deb
```

It needs Debian 12, Ubuntu 22.04, or newer.

## Fedora

Download the `.rpm` from the same page. Then:

```sh
sudo dnf install ./arc-*-linux-x86_64.rpm
```

`apt` and `dnf` do not look for new versions of these packages. To update, download the next one and install it the same way.

## Two programs named arc

The packages are called `archee-arc`, because Debian, Fedora and Scoop already have a file archiver called `arc`. Both want to be the command `arc`, so a computer can have only one of them. `apt` removes the archiver for you and says so. `dnf` stops, and goes on with `--allowerasing`.

## Anywhere else

The release page also has the plain program for each system, in a `.tar.gz` or a `.zip`. It is one file: put it where your system looks for commands. `checksums.txt` lets you check any download.
