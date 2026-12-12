# `portless clean`

```sh
portless clean
```

Stops the proxy if it is running, removes the Portless CA from the OS trust
store when Portless installed it, deletes allowlisted files under the
platform state directory or `PORTLESS_STATE_DIR`, and removes the
Portless-managed block from `/etc/hosts`. May prompt for elevated privileges.

Custom `--cert` / `--key` paths are not removed.

## What gets deleted

- The state directory (`routes.json`, `proxy.pid`, `proxy.port`, `proxy.state`, `proxy.log`)
- `ca/ca.crt`, `ca/ca.key`, `certs/`
- Hosts file block (`# >>> portless >>> begin` … `# <<< portless <<< end`)
- OS service (systemd unit, launchd plist, scheduled task)
- Tailscale `serve` registrations created by Portless

## What does NOT get deleted

- Custom certs and keys passed via `--cert` / `--key`
- Project-local files (the project itself, `node_modules/`, `dist/`, etc.)
