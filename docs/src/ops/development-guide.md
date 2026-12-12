# Development Guide

## Prerequisites

- Latest stable Rust (`rustup default stable`).
- A C toolchain (`cc`) and `cmake`: required to build the `aws-lc-rs`
  cryptography provider used by `rustls`.
- On Linux: `build-essential`.
- On macOS: `xcode-select --install`.
- On Windows: Visual Studio Build Tools 2022 with the "Desktop development
  with C++" workload.

## Setup

```sh
git clone https://github.com/muhammad-fiaz/portless
cd portless
cargo build
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

## Common tasks

### Run the CLI from source

```sh
cargo run -- run npm run dev
```

### Run the examples

```sh
cargo run --example hello_upstream -- 3000
cargo run --example proxy_roundtrip
cargo run --example register_alias -- redis 6379
```

### Build release binaries

```sh
cargo build --release
# binary at target/release/portless
```

### Cross-compile (Linux only)

```sh
cargo install cross
cross build --release --target aarch64-unknown-linux-musl
```

### Generate docs

```sh
cargo doc --no-deps --all-features --open
mdbook serve docs    # user guide
```

### Run a single test

```sh
cargo test --lib tls::ca::tests::regenerate_changes_fingerprint
```

### Profile with flamegraph

```sh
cargo install flamegraph
cargo flamegraph --bin portless -- run cargo run
```

## CI

CI runs on GitHub Actions:

- `cargo fmt --check`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `cargo test --all-features`
- `cargo build --release`
- `cargo audit`
- `cargo doc --no-deps --all-features`

See `.github/workflows/ci.yml`.

## Debugging tips

- Set `RUST_LOG=portless=debug` for verbose logging.
- The proxy daemon log is `$STATE/proxy.log`.
- Per-child logs are in `$STATE/logs/<hostname>.log`.
- The registry is `$STATE/routes.json` (JSON, human-readable).
- The CA is `$STATE/ca/{ca.crt,ca.key}`.

## Performance

We optimize for cold-start latency, not steady-state throughput. Benchmarks
must be added under `benches/` (none are checked in yet) and run with
`cargo bench`.

Key design choices:

- `DashMap` for concurrent route lookup.
- `ArcSwap` for lock-free reads.
- On-disk cert cache for the cold path; in-memory for the hot path.
- The registry is refreshed by a lightweight mtime poller rather than a
  platform-specific file watcher.

## Release process

1. Bump version in `Cargo.toml`.
2. Tag the commit: `git tag -s v0.X.Y -m "v0.X.Y"`.
3. Push: `git push origin main --tags`.
4. CI creates a GitHub release with auto-generated notes. The release notes
   are the canonical changelog.
