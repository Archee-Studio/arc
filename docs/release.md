# Release

`VERSION` is the version. `Cargo.toml` repeats it because Cargo needs it, and `just check` fails when they differ. The extension in `tools/vscode`, the name of its package and `tools/python` carry it too, and are checked the same way.

1. Change the version everywhere, and give it a section in `CHANGELOG.md`, in one pull request.
2. After it merges, tag that commit `v` and the version, for example `v0.1.0`.
3. The release workflow checks the tag against `VERSION`, builds, and makes a draft.
4. A person reads the draft and publishes it. After that nobody can change its files or its tag, so a mistake needs a new version. Only an admin can make a version tag.
5. The `packages` workflow puts it in the apt and dnf lists by itself. Homebrew and Scoop pick it up within six hours. To do it now:

```sh
gh workflow run update -R Archee-Studio/homebrew-tap
gh workflow run update -R Archee-Studio/scoop-bucket
```

Each of them installs the new version on a clean computer first, and keeps the old one if that fails.

## The apt and dnf lists

`.github/packages/repository.sh` makes both lists from the last ten releases and signs them. They live on GitHub Pages. `worker.js` answers at `packages.archee.studio`: it passes the lists on, and sends a download to the release that holds it. If Pages ever has to go, only that file changes, and nobody has to add us again.

The signing key is in the `packages` environment on GitHub, which only `main` and version tags can use. The owners hold a copy and a certificate that revokes it. If the key is lost or stolen:

1. Publish the certificate, and say so in a release and in the README.
2. Make a new key, put it in the environment and in `.github/packages/key.asc`, and change the fingerprint in [install.md](install.md).
3. Run `packages`. Everybody has to add us again, because their computer rightly refuses the new key.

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

Each build must print the right version and pass `examples/turbopump` before it is packed. `.github/packages/make.ts` makes the Linux packages from the `.tar.gz` files, and writes the last three files. `.github/packages/install.sh` then installs every Linux package on a clean Debian, Ubuntu and Fedora and follows [first-drawing.md](first-drawing.md) there. The Windows program goes through every test of the command, on Windows, as the exact file we publish. Only then is there a draft.

`arc` reads its library from inside itself, so one file is the whole install.

Ways to install that we left for later are in [one issue](https://github.com/Archee-Studio/arc/issues/1).
