# Language support

Portless is language-agnostic: it runs any executable and proxies HTTP to it.
The proxy, TLS, routing, streaming, SSE, and WebSocket support do not depend
on the language or framework behind the upstream.

Verified end-to-end with:

| Runtime | Command example | Result |
|---------|-----------------|--------|
| Python | `portless pyapp --app-port 8000 python server.py` | ✅ 200 |
| Node.js | `portless nodeapp --app-port 3000 node server.js` | ✅ 200 |
| Go | `portless goapp --app-port 8080 go run main.go` | ✅ 200 |
| Rust | Rust HTTP upstream (integration test) | ✅ 200 |

Browser-based JavaScript/TypeScript frameworks are also detected automatically
so Portless can inject the right `--port` and `--host` flags.

## The port contract

Portless picks a free port and tells the child process about it through
environment variables:

- `PORT` - the local upstream port.
- `HOST` - `127.0.0.1`.

Your server must listen on that port for automatic routing to work:

```python
import os
from http.server import HTTPServer, SimpleHTTPRequestHandler

HTTPServer(("127.0.0.1", int(os.environ["PORT"])), SimpleHTTPRequestHandler).serve_forever()
```

If the server cannot read `PORT`, pass the same port explicitly:

```sh
portless myapp --app-port 8000 python -m http.server 8000
```

Here `--app-port` tells Portless to register `8000` instead of choosing a
random port. The two values must match.

## Automatic framework flags

For known JavaScript/TypeScript frameworks (Next.js, Vite, Astro, Nuxt,
SvelteKit, Remix, React Router, Angular, Expo, and similar), Portless appends
`--port <n>` and `--host 127.0.0.1` when the command does not already include
them. Other runtimes rely on `PORT` or an explicit `--app-port`.

## What is not proxied

- Raw TCP or UDP services (databases, Redis, custom protocols).
- gRPC and other protocols that require HTTP/2 end-to-end to the upstream;
  the upstream hop is HTTP/1.1.
- Non-HTTP traffic.

Use `portless alias <name> <port>` to give an already-running service a
hostname; the underlying protocol still needs to be HTTP to work through the
proxy.
