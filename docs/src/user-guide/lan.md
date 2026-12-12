# LAN mode

Access services from phones and other devices on the same WiFi via mDNS
`.local` hostnames:

```sh
portless proxy start --lan
portless proxy start --lan --https
portless proxy start --lan --ip 192.168.1.42   # manual IP override
```

Make it permanent by adding `export PORTLESS_LAN=1` to your shell profile.

## Implementation

Portless runs a small built-in mDNS responder on UDP `5353`, so no external
`dns-sd` or `avahi` process is required. It answers A-record queries for
`<route-name>.local` with the LAN IP, on Linux, macOS, and Windows. If another
mDNS daemon already owns the multicast socket, Portless logs a warning and
continues without advertising.

Only route names (the first label of each registered hostname) are advertised;
the custom TLD (for example `.localhost`) is not exposed over mDNS. Requests
still resolve through the regular proxy route table.

## Framework notes

### Next.js

Add `allowedDevOrigins: ['myapp.local', '*.myapp.local']` to `next.config.js`
so LAN mode requests still work when Portless adds a git worktree prefix.

### Vite / React Router / SvelteKit / Astro

Handled automatically via `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS`.

### Expo / React Native

Add `NSAllowsLocalNetworking` to your `app.json` for iOS ATS:

```json
{
  "expo": {
    "ios": {
      "infoPlist": {
        "NSAppTransportSecurity": {
          "NSAllowsLocalNetworking": true
        }
      }
    }
  }
}
```
