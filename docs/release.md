# Release

`VERSION` is the version. `Cargo.toml` repeats it because Cargo needs it, and `just check` fails when they differ.

1. Change the version in both files, in one pull request.
2. After it merges, tag that commit `v` and the version, for example `v0.1.0`.
3. The release workflow checks the tag against `VERSION` and drafts the release.
4. A person reads the draft and publishes it.

The workflow does not build downloads yet.
