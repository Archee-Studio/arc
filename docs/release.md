# Release

`VERSION` is the version. `Cargo.toml` repeats it because Cargo needs it, and `just check` fails when they differ. The extension in `tools/vscode` and the name of its package carry it too.

1. Change the version everywhere, and give it a section in `CHANGELOG.md`, in one pull request.
2. After it merges, tag that commit `v` and the version, for example `v0.1.0`.
3. The release workflow checks the tag against `VERSION`, builds, and makes a draft.
4. A person reads the draft and publishes it.
5. Homebrew and Scoop pick up the new release within six hours. To do it now:

```sh
gh workflow run update -R Archee-Studio/homebrew-tap
gh workflow run update -R Archee-Studio/scoop-bucket
```

Each of them installs the new version on a clean computer first, and keeps the old one if that fails.

## What a draft holds

| File | For |
| --- | --- |
| `arc-VERSION-macos-arm64.tar.gz` | Macs with an Apple chip |
| `arc-VERSION-linux-x86_64.tar.gz` | Linux on Intel and AMD, glibc 2.35 or newer |
| `arc-VERSION-linux-arm64.tar.gz` | Linux on ARM, glibc 2.35 or newer |
| `arc-VERSION-windows-x86_64.zip` | Windows on Intel and AMD |
| `arc-VERSION-linux-*.deb` | Debian 12, Ubuntu 22.04, or newer |
| `arc-VERSION-linux-*.rpm` | Fedora |
| `arc-VERSION.vsix` | VS Code |
| `checksums.txt` | the SHA-256 of each file above |
| `arc.rb` | the Homebrew formula, with the same checksums |
| `archee-arc.json` | the Scoop manifest, with the same checksums |

Each build must print the right version and pass `examples/turbopump` before it is packed. `.github/packages.ts` makes the Linux packages from the `.tar.gz` files, and writes the last three files. `.github/install.sh` then installs every Linux package on a clean Debian, Ubuntu and Fedora, and only then is there a draft.

`arc` reads its library from inside itself, so one file is the whole install.

Ways to install that we left for later are in [one issue](https://github.com/Archee-Studio/arc/issues/1).
