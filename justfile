check: clippy test docs audit arcl

clippy:
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo test --workspace

audit:
    cargo run -p arc-dev -- audit-size

docs:
    cargo run -p arc-dev -- check-docs

sig:
    cargo run -p arc-dev -- gen-sig std --out skills/arc/std.sig
    cargo run -p arc-dev -- gen-sig pkg --out skills/arc/pkg.sig
    cargo run -p arc-dev -- gen-sig kits --out skills/arc/kits.sig

arcl:
    cargo build -p arc-cli --bin arc
    ./target/debug/arc check $(find std -name '*.arcl' | sort)
    ./target/debug/arc test $(find std -path 'std/norms/*' -prune -o -name '*.arcl' -print | sort)
