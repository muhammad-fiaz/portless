# Public API

Portless is a binary-first project, but the core library can also be embedded
into custom tooling. Depend on it directly from the `main` branch on GitHub.

## Library

```toml
[dependencies]
portless = { git = "https://github.com/muhammad-fiaz/portless", branch = "main" }
```

```rust
use portless::state::Registry;

#[tokio::main]
async fn main() -> portless::Result<()> {
    let registry = Registry::in_memory();
    let _ = registry.len();
    Ok(())
}
```

## Modules

- [`cli`](https://github.com/muhammad-fiaz/portless/tree/main/src/cli) - clap-based command line.
- [`proxy`](https://github.com/muhammad-fiaz/portless/tree/main/src/proxy) - hyper-util-based HTTPS reverse proxy.
- [`tls`](https://github.com/muhammad-fiaz/portless/tree/main/src/tls) - local CA and per-hostname certificate generation.
- [`routing`](https://github.com/muhammad-fiaz/portless/tree/main/src/routing) - hostname parsing, validation, and wildcard matching.
- [`process`](https://github.com/muhammad-fiaz/portless/tree/main/src/process) - child process supervision and lifecycle.
- [`config`](https://github.com/muhammad-fiaz/portless/tree/main/src/config) - `portless.json` and `package.json` configuration.
- [`state`](https://github.com/muhammad-fiaz/portless/tree/main/src/state) - persistent route registry.
- [`dashboard`](https://github.com/muhammad-fiaz/portless/tree/main/src/dashboard) - admin dashboard.
- [`service`](https://github.com/muhammad-fiaz/portless/tree/main/src/service) - OS service integration.
- [`hosts`](https://github.com/muhammad-fiaz/portless/tree/main/src/hosts) - `/etc/hosts` synchronization.
- [`worktree`](https://github.com/muhammad-fiaz/portless/tree/main/src/worktree) - git worktree detection.
- [`tailscale`](https://github.com/muhammad-fiaz/portless/tree/main/src/tailscale) - Tailscale serve/funnel integration.
- [`discovery`](https://github.com/muhammad-fiaz/portless/tree/main/src/discovery) - project and monorepo detection.
- [`metrics`](https://github.com/muhammad-fiaz/portless/tree/main/src/metrics) - operational metrics.
- [`platform`](https://github.com/muhammad-fiaz/portless/tree/main/src/platform) - OS-specific helpers.
- [`common`](https://github.com/muhammad-fiaz/portless/tree/main/src/common) - shared types and errors.

## Crate attributes

```rust
#![forbid(unsafe_code)]
#![deny(rust_2018_idioms)]
#![warn(missing_docs)]
#![warn(missing_debug_implementations)]
#![warn(unreachable_pub)]
```

## See also

- [Source on GitHub](https://github.com/muhammad-fiaz/portless/tree/main/src) - full API source.
- [Architecture](./architecture.md) - module overview.
