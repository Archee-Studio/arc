# Install

Each way gives you one command, `arc`. Pick the first one that fits the computer.

| Computer | Way |
| --- | --- |
| Mac with an Apple chip | [Homebrew](#homebrew) |
| Windows | not yet, see [Windows](#windows) |
| Debian 12, Ubuntu 22.04, or newer | [apt](#apt) |
| Fedora | [dnf](#dnf) |
| any other Linux with glibc 2.35 or newer | [Homebrew](#homebrew), or [the plain program](#the-plain-program) |
| anything else | [build it yourself](#build-it-yourself) |

Then make your [first drawing](first-drawing.md).

## Homebrew

```sh
brew install archee-studio/tap/arc
```

Later, `brew upgrade arc`.

## Windows

Do not use Arc 0.1.0 on Windows, and do not build it there. We published a Windows program for less than an hour and took it down. With a path written the Windows way, such as `work\pump.arcl`, it can check the wrong part of a design and still say it passed. If you have it, run `scoop uninstall archee-arc` or delete `arc.exe`, and check again what it checked for you.

It comes back in a version that passes every test on Windows. Until then, use Arc inside [WSL](https://learn.microsoft.com/windows/wsl/install), as on any other Ubuntu.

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

It shows our key and asks you to accept it. From then on `sudo dnf upgrade` brings new versions.

## The plain program

The [newest release](https://github.com/Archee-Studio/arc/releases/latest) has it for Mac and Linux in a `.tar.gz`. It is one file: put it where your system looks for commands. The `.deb` and `.rpm` are there too. None of these update themselves.

## Build it yourself

This is for Mac and Linux. You need [Rust](https://rustup.rs), a C compiler and git. The repository names the version of Rust, and `rustup` fetches it.

```sh
git clone --depth 1 --branch v0.1.0 https://github.com/Archee-Studio/arc
cd arc
cargo build --release --locked --package arc
```

The program is `target/release/arc`. Copy it to where your system looks for commands.

## How to check a download

`checksums.txt` in each release has the SHA-256 of every file. The lists that `apt` and `dnf` read are signed with this key, which is also [in this repository](../.github/packages/key.asc):

```text
73C0 0905 98EA 74AE F22B  6A30 BA07 DD8D 0E7D 51AC
```

A checksum tells you the file is the one we published. It does not tell you the code is good: for that, read it, and build it yourself.

## Two programs named arc

The packages are called `archee-arc`, because Debian and Fedora already have a file archiver called `arc`. Both want to be the command `arc`, so a computer can have only one of them. `apt` removes the archiver for you and says so. `dnf` stops, and goes on with `--allowerasing`.
