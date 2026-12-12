# Environment variables

| Variable | Description | Default |
|----------|-------------|---------|
| `PORTLESS_PORT` | Proxy port | `443` (HTTPS) / `80` (HTTP) |
| `PORTLESS_HTTPS` | HTTPS on by default; set to `0` to disable (same as `--no-tls`) | on |
| `PORTLESS_LAN` | Set to `1` to always enable LAN mode (mDNS `.local` domains) | off |
| `PORTLESS_LAN_IP` | Override auto-detected LAN IP | auto |
| `PORTLESS_TLD` | Use a custom TLD instead of `.localhost` (e.g. `test`) | `localhost` |
| `PORTLESS_WILDCARD` | Enable wildcard subdomain routing | off |
| `PORTLESS_APP_PORT` | Use a fixed port for the app (skip auto-assignment) | random 4000–4999 |
| `PORTLESS_SYNC_HOSTS` | Set to `0` to disable auto-sync of `/etc/hosts` | on |
| `PORTLESS_TAILSCALE` | Enable Tailscale `serve` for this run | off |
| `PORTLESS_TAILSCALE_PORT` | Public HTTPS port for the Tailscale mount | `443` |
| `PORTLESS_FUNNEL` | Enable Tailscale Funnel (implies `--tailscale`) | off |
| `PORTLESS_DASHBOARD` | Serve the dashboard on this loopback port | off |
| `PORTLESS_STATE_DIR` | Override the state directory | platform data dir |
| `PORTLESS_FORCE` | Override an existing route on conflict | off |
| `PORTLESS` | Set to `0` to bypass the proxy | enabled |

## State directory

Portless stores state in the platform data directory:

- Linux: `$XDG_DATA_HOME/portless` or `$HOME/.local/share/portless`
- macOS: `$HOME/Library/Application Support/portless`
- Windows: `%APPDATA%\portless`

Override with `PORTLESS_STATE_DIR`.

### State files

| File | Purpose |
|------|---------|
| `routes.json` | Maps hostnames to ports |
| `proxy.pid` | PID of the running proxy |
| `proxy.port` | Port the proxy is listening on |
| `proxy.state` | Persisted proxy options (TLS, TLD, LAN, wildcard) |
| `proxy.log` | Daemon log output |
| `ca/ca.crt`, `ca/ca.key` | Local certificate authority |
| `certs/` | Per-hostname leaf certificates |
| `logs/` | Per-child stdout/stderr |

## Port assignment

Apps get a random port in the 4000–4999 range. Portless sets `PORT` and
usually `HOST` before running your command. Most frameworks respect `PORT`
automatically. For frameworks that ignore it (Vite, Astro, React Router,
Angular, Expo, React Native), Portless auto-injects the right `--port` flag
and, when needed, a matching `--host` flag.
