<div align="center">

# Portless

**`localhost:3000` → `https://myapp.localhost`.**

[![Website](https://img.shields.io/badge/website-muhammad--fiaz.github.io%2Fportless-blue)](https://muhammad-fiaz.github.io/portless)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Build Status](https://github.com/muhammad-fiaz/portless/workflows/CI/badge.svg)](https://github.com/muhammad-fiaz/portless/actions)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg)](https://www.rust-lang.org)
<a href="https://github.com/sponsors/muhammad-fiaz"><img src="https://img.shields.io/badge/GitHub%20Sponsors-Sponsor-181717?logo=github" alt="GitHub Sponsors"></a>

</div>

> [!TIP]
> **Replacing ports with stable, named `.localhost` URLs for local development.**
> For humans and agents.

```diff
- "dev": "next dev"                    # http://localhost:3000
+ "dev": "portless run next dev"       # https://myapp.localhost
```

> [!NOTE]
> This project concept is inspired by [vercel-labs/portless](https://github.com/vercel-labs/portless).
> Portless is an independent Rust-native reimplementation, not a fork. All credits go to the [Vercel Labs](https://github.com/vercel-labs) team for the original concept and design.

## Why Portless?

Local development with port numbers is fragile:

- **Port conflicts** - two projects default to the same port and you get `EADDRINUSE`.
- **Memorizing ports** - was the API on `3001` or `8080`?
- **Wrong app on refresh** - stop one server, start another on the same port, and your open tab is now a different app.
- **Cookie / storage collisions** - cookies set on `localhost` bleed across apps.
- **Hardcoded ports in config** - CORS allowlists, OAuth redirect URIs, `.env` files all break when ports shift.
- **Agent / AI guess-work** - agents guess or hardcode the wrong port, especially in monorepos.
- **Browser history mess** - `localhost:3000` history is a jumble of unrelated projects.

Portless gives every dev server a stable, named `https://<name>.<tld>` URL.

## Installation

### From GitHub (main branch, recommended)

```sh
cargo install --git https://github.com/muhammad-fiaz/portless --branch main
```

### From a local clone

```sh
git clone https://github.com/muhammad-fiaz/portless
cd portless
cargo install --path .
```

## Quick start

```sh
# 1. Trust the local CA (one-time, password may be required)
portless trust

# 2. Run any command through the proxy
portless myapp next dev
# -> https://myapp.localhost

# 3. Or auto-discover the dev script
portless
```

## Features

<details>
<summary><strong>Click to expand the full feature list</strong></summary>

- **Stable local URLs** - `https://myapp.localhost` instead of `http://localhost:3000`.
- **Automatic HTTPS** - local CA, per-hostname certs, automatic trust.
- **HTTP/1.1 and HTTP/2** - negotiated over ALPN; HTTP/2 by default for browsers.
- **Streaming, SSE, and WebSockets** - request/response bodies are streamed end-to-end and protocol upgrades are tunneled.
- **Cross-platform** - Linux, macOS, Windows.
- **Language-agnostic** - runs any executable (`cargo run`, `uv run`, `go run`, `npm run dev`, etc.).
- **Framework-agnostic** - auto-detects Next.js, Vite, Astro, Nuxt, SvelteKit, Angular, etc.
- **Zero-config mode** - `portless` in any project dir.
- **Subdomains** - `https://api.myapp.localhost`.
- **Wildcard routing** - opt-in `tenant1.myapp.localhost` → `myapp.localhost`.
- **Git worktree support** - `fix-ui.myapp.localhost` for linked worktrees.
- **Monorepo support** - pnpm, npm, yarn, bun workspaces.
- **Custom TLD** - `--tld test` (recommended), `--tld internal`, etc.
- **LAN mode** - built-in mDNS responder for `name.local` on real devices.
- **OS service** - `portless service install` for startup-on-boot.
- **Dashboard** - `portless proxy start --dashboard 1355` serves the admin UI and Prometheus metrics on a loopback port.
- **Tailscale sharing** - `--tailscale` for tailnet URLs, `--funnel` for public.
- **Auto /etc/hosts sync** - Safari compatibility, opt-out with `PORTLESS_SYNC_HOSTS=0`.
- **Prometheus metrics** - exposed by the dashboard at `/api/metrics`.

</details>

## Language support

Portless is language-agnostic: every command runs through the same proxy.
The child process receives `PORT` and `HOST`; if it honors those, routing is
automatic. Runtimes that cannot read `PORT` can be pinned with
`--app-port <port>` (the value must match what the server binds). Known
JavaScript/TypeScript frameworks get `--port` / `--host` injected
automatically. See the [language support guide](docs/src/user-guide/languages.md)
for details and limitations.

## Commands

```
portless                                  # Auto: run dev script through proxy
portless run                              # Same as above
portless run [cmd...]                     # Infer name from project
portless <name> <cmd> [args...]           # Run app at https://<name>.<tld>
portless get <name>                       # Print the URL for a service
portless alias <name> <port>              # Static alias (e.g. for Docker)
portless alias --remove <name>            # Remove alias
portless list                             # Show active routes
portless trust                            # Trust local CA
portless untrust                          # Remove trust
portless clean                            # Full reset (state, CA, hosts, service)
portless prune                            # Kill orphan dev servers
portless hosts sync                       # Add routes to /etc/hosts
portless hosts clean                      # Remove from /etc/hosts
portless proxy start                      # Start HTTPS proxy
portless proxy start --dashboard 1355     # Also serve the admin dashboard
portless proxy stop                       # Stop proxy
portless proxy status                     # Proxy status
portless service install                  # Install OS startup service
portless service uninstall                # Uninstall service
portless service status                   # Service status
portless doctor                           # Diagnose environment issues
portless version                          # Print version
portless help                             # Show help
```

## Environment variables

| Variable                  | Description                                          | Default            |
|---------------------------|------------------------------------------------------|--------------------|
| `PORTLESS`                | Set to `0` to bypass the proxy                       | enabled            |
| `PORTLESS_PORT`           | Proxy port                                           | `443` / `80`       |
| `PORTLESS_HTTPS`          | `0` to disable HTTPS                                 | enabled            |
| `PORTLESS_LAN`            | `1` to enable LAN mode                               | off                |
| `PORTLESS_LAN_IP`         | Pinned LAN IP                                        | auto               |
| `PORTLESS_TLD`            | Custom TLD (e.g. `test`)                             | `localhost`        |
| `PORTLESS_WILDCARD`       | `1` to enable wildcard subdomain routing             | off                |
| `PORTLESS_SYNC_HOSTS`     | `0` to disable /etc/hosts auto-sync                  | on                 |
| `PORTLESS_TAILSCALE`      | `1` to share on Tailscale                            | off                |
| `PORTLESS_TAILSCALE_PORT` | Public HTTPS port for the Tailscale mount            | `443`              |
| `PORTLESS_FUNNEL`         | `1` to share via Tailscale Funnel                    | off                |
| `PORTLESS_DASHBOARD`      | Dashboard port when the proxy starts                 | off                |
| `PORTLESS_STATE_DIR`      | Override state directory                             | platform data dir  |
| `PORTLESS_APP_PORT`       | Use a fixed port for the child process               | random 4000-4999   |
| `PORTLESS_URL`            | Injected into child: the public URL                  | -                  |
| `PORTLESS_TAILSCALE_URL`  | Injected into child: the Tailscale URL               | -                  |

## Configuration

`portless.json` (or `package.json` `"portless"` key) at the project root:

```json
{
 "name": "myapp",
 "script": "dev",
 "apps": {
 "apps/web": { "name": "web" },
 "apps/api": { "name": "api" }
 }
}
```

| Field      | Type     | Description                                  |
|------------|----------|----------------------------------------------|
| `name`     | string   | Base app name                                |
| `script`   | string   | Default script to run                        |
| `appPort`  | number   | Fixed port for the child process             |
| `proxy`    | boolean  | Whether to route through the proxy           |
| `apps`     | object   | Per-workspace overrides (monorepo)           |
| `turbo`    | boolean  | Accepted for compatibility; Portless runs each workspace's `dev` script itself |

## Architecture

Portless is a single-crate Rust project. The module tree:

```
src/
├── main.rs          # CLI entry point
├── lib.rs           # Crate root, public API
├── cli/             # Clap subcommand tree
├── proxy/           # HTTPS reverse proxy (hyper, rustls, h2)
├── tls/             # Local CA, per-hostname certs (rcgen)
├── routing/         # Hostname parsing, validation, routing table
├── process/         # Child process management
├── config/          # portless.json, package.json, env vars
├── state/           # Persistent route registry, proxy state
├── dashboard/       # Admin dashboard (HTTP/HTML)
├── service/         # OS service integration (systemd/launchd/Task Scheduler)
├── hosts/           # /etc/hosts synchronization
├── worktree/        # Git worktree detection
├── tailscale/       # Tailscale serve/funnel integration
├── discovery/       # Project & monorepo detection
├── metrics/         # Counters, gauges, histograms
├── platform/        # OS-specific helpers
├── common/          # Shared types, errors, helpers
└── trust.rs         # OS-level CA trust
```

## Cross-platform

| Platform | Service       | Hosts file path                                       |
|----------|---------------|-------------------------------------------------------|
| Linux    | systemd       | `/etc/hosts`                                          |
| macOS    | launchd       | `/etc/hosts`                                          |
| Windows  | Task Scheduler| `%WINDIR%\System32\drivers\etc\hosts`                 |

## Testing

```sh
cargo test
```

## Linting

```sh
cargo fmt
cargo clippy --all-targets --all-features -- -D warnings
```

## License

This project is licensed under the Apache-2.0 License. See the [LICENSE](LICENSE) file for details.

## Acknowledgements

- **[Portless by Vercel Labs](https://github.com/vercel-labs/portless)** - the original concept and design that inspired this project. This Rust reimplementation is independent and not a fork.
- All contributors - see [CONTRIBUTING.md](CONTRIBUTING.md).

## Support

If this project helps you, support its development through [GitHub Sponsors](https://github.com/sponsors/muhammad-fiaz).
