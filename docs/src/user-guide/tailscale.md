# Tailscale

Share any Portless app over your Tailscale network with zero framework
config. Portless registers a background `tailscale serve` mount that forwards
the node's HTTPS endpoint to the app's local upstream port.

```sh
portless myapp --tailscale next dev
# -> https://<node>.<tailnet>.ts.net
```

Or globally:

```sh
PORTLESS_TAILSCALE=1 portless myapp next dev
```

The default public HTTPS port is `443`. Set `PORTLESS_TAILSCALE_PORT` (or run
one app at a time) to avoid conflicts when several apps are served from the
same node. Tailscale routes by node, not by subdomain, so the returned URL is
the node's DNS name rather than `<app>.<tailnet>`.

## Funnel

Expose apps to the public internet through Tailscale Funnel:

```sh
portless myapp --funnel next dev
# -> https://<node>.<tailnet>.ts.net
# (publicly accessible)
```

`--funnel` implies `--tailscale`. Also configurable via `PORTLESS_FUNNEL=1`.
Funnel only permits HTTPS ports `443`, `8443`, and `10000`.

## Environment

When Tailscale is active, the child process receives `PORTLESS_TAILSCALE_URL`
containing the Tailscale HTTPS URL, so apps can self-reference their public
address.

## Cleanup

`portless prune` removes orphaned Tailscale `serve` entries left behind by
dead CLI sessions. `portless clean` tears down all Tailscale `serve`/`funnel`
registrations alongside the usual CA and hosts-file cleanup.
