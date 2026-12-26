check: rust
    bun run .github/notice.ts --check
    bun run .github/check.ts

rust:
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets -- --deny warnings
    cargo test --locked --workspace --no-fail-fast

notice:
    bun run .github/notice.ts
