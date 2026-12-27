check: lint
    cargo test --locked --workspace --no-fail-fast

lint:
    bun run .github/notice.ts --check
    bun run .github/check.ts
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets -- --deny warnings

notice:
    bun run .github/notice.ts
