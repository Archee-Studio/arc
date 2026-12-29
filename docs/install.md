# Install

Each way gives you one command, `arc`. Pick the first one that fits the computer.

| Computer | Way |
| --- | --- |
| Mac with an Apple chip | [Homebrew](#homebrew) |
| Windows | [Scoop](#windows) |
| Debian 12, Ubuntu 22.04, or newer | [apt](#apt) |
| Fedora | [dnf](#dnf) |
| any other Linux with glibc 2.35 or newer | [Homebrew](#homebrew), or [the plain program](#the-plain-program) |
| anything else | [build it yourself](#build-it-yourself) |

Then build [examples/flange.arcl](../examples/flange.arcl): `arc build examples/flange.arcl --emit pdf -o out`, and open `out/flange.pdf`.

## Homebrew

```sh
brew install archee-studio/tap/arc
```

Later, `brew upgrade arc`.

## Windows

[Scoop](https://scoop.sh) needs no admin password.

```powershell
scoop bucket add archee https://github.com/Archee-Studio/scoop-bucket
scoop install archee/archee-arc
```

Later, `scoop update archee-arc`.

## apt

Add our packages once:

```sh
curl -fsSL https://packages.archee.studio/apt/archee.sources | sudo tee /etc/apt/sources.list.d/archee.sources > /dev/null
sudo apt update
sudo apt install archee-arc
```

From then on `sudo apt upgrade` brings new versions. In a container you are often root already: leave out `sudo`, and get `curl` first with `apt install curl ca-certificates`.

## dnf

```sh
curl -fsSL https://packages.archee.studio/rpm/archee.repo | sudo tee /etc/yum.repos.d/archee.repo > /dev/null
sudo dnf install archee-arc
```

From then on `sudo dnf upgrade` brings new versions.

## The plain program

The [newest release](https://github.com/Archee-Studio/arc/releases/latest) has it for each system, in a `.tar.gz`, or a `.zip` with `arc.exe` for Windows. It is one file: put it where your system looks for commands.

## Build it yourself

You need [Rust](https://rustup.rs), a C compiler, and git.

```sh
git clone https://github.com/Archee-Studio/arc
cd arc
cargo build --release --locked --package arc-cli --bin arc
```

The program is `target/release/arc`. Copy it to where your system looks for commands.

## How to check a download

`checksums.txt` in each release has the SHA-256 of every file. The lists that `apt` and `dnf` read are signed with [this key](../.github/packages/key.asc):

```text
73C0 0905 98EA 74AE F22B  6A30 BA07 DD8D 0E7D 51AC
```

A checksum tells you the file is the one we published. It does not tell you the code is good: for that, read it, and build it yourself.

## Two programs named arc

The packages are called `archee-arc`, because Debian, Fedora, and Scoop already have a file archiver called `arc`. Both want to be the command `arc`, so a computer can have only one of them. `apt` removes the archiver for you and says so. `dnf` stops, and goes on with `--allowerasing`.
