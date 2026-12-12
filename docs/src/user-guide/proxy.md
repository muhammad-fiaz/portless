# `portless proxy`

## Start

```sh
portless proxy start [flags]
```

The proxy auto-starts on first `portless run`, but you can start it manually
with custom options.

### Flags

| Flag | Description |
|------|-------------|
| `-p, --port <number>` | Proxy port (default: 443, or 80 with `--no-tls`). Auto-elevates with `sudo`. |
| `--no-tls` | Disable HTTPS (use plain HTTP on port 80). |
| `--https` | Enable HTTPS (default, accepted for compatibility). |
| `--lan` | Enable LAN mode (mDNS `.local` domains for real device testing). |
| `--ip <address>` | Override auto-detected LAN IP (use with `--lan`). |
| `--dashboard <port>` | Serve the admin dashboard and Prometheus metrics on `127.0.0.1:<port>`. |
| `--tld <tld>` | Use a custom TLD instead of `.localhost` (e.g. `test`). |
| `--cert <path>` | Custom TLS certificate. |
| `--key <path>` | Custom TLS private key. |
| `--foreground` | Run in foreground instead of daemon mode. |

By default the proxy binds to `127.0.0.1`. With `--lan` it binds to
`0.0.0.0` so other devices on the network can reach it. Ports below 1024
(for example the default `443`) require elevated privileges on Unix; use
`sudo portless proxy start` or pick a higher port with `--port`.

## Stop

```sh
portless proxy stop
```

## Status

```sh
portless proxy status
```

Reports the current state: running/not-running, port, HTTPS mode, TLD, LAN
mode, PID, and uptime.

## Dashboard

```sh
portless proxy start --dashboard 1355
# with an already-running proxy, restart it with the flag
```

The dashboard is served on `127.0.0.1:1355` (loopback only):

| Path | Description |
|------|-------------|
| `/` | HTML dashboard listing routes and counters |
| `/api/status` | JSON snapshot: routes, proxy state, metrics |
| `/api/metrics` | Prometheus text exposition |
| `/healthz` | Liveness probe (`ok`) |
