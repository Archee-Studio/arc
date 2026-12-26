# Release

`VERSION` is the version. `Cargo.toml` repeats it because Cargo needs it, and `just check` fails when they differ. The extension in `tools/vscode` and the name of its package carry it too.

1. Change the version everywhere, and give it a section in `CHANGELOG.md`, in one pull request.
2. After it merges, tag that commit `v` and the version, for example `v0.1.0`.
3. The release workflow checks the tag against `VERSION`, builds, and makes a draft.
4. A person reads the draft and publishes it.
5. Copy `arc.rb` from the release to `Formula` in [homebrew-tap](https://github.com/Archee-Studio/homebrew-tap).

## What a draft holds

| File | For |
| --- | --- |
| `arc-VERSION-macos-arm64.tar.gz` | Macs with an Apple chip |
| `arc-VERSION-linux-x86_64.tar.gz` | Linux on Intel and AMD, glibc 2.35 or newer |
| `arc-VERSION-linux-arm64.tar.gz` | Linux on ARM, glibc 2.35 or newer |
| `arc-VERSION.vsix` | VS Code |
| `checksums.txt` | the SHA-256 of each file above |
| `arc.rb` | the Homebrew formula, with the same checksums |

Each build must print the right version and pass `examples/turbopump` before it is packed. `.github/formula.ts` writes the last two files from the first four.

`arc` reads its library from inside itself, so one file is the whole install.
